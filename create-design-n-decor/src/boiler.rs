//! The boiler and its structure blocks (`BoilerBlock`, `BoilerStructureBlock`).
//!
//! A boiler of the smallest size is one block. Every larger size fills the four cells around it
//! (off its axis) with invisible `dndecor:boiler_structure` blocks, which hold the part of the
//! boiler's shape that reaches out of its own cell, so a click or a pick there is the boiler's.
//! The wrench grows the boiler a size at a time, and shrinks it while sneaking. Break any structure
//! block and the whole boiler comes apart, and a boiler that goes takes its structure blocks away.
//!
//! The rules are in `engine.rs`; this reads the cells around a boiler and applies what they say.

use crate::engine::{self, Axis3, BoilerSize, BoilerWrench, Cell, Change, dir_offset};
use mod_api::{
    BlockPart, BlockState, BlockStates, BlockUpdateFlags, CanSurviveEvent,
    CloneItemStackEvent, Flow, Host, HostBlockStates, Identifier, InteractionResult, ItemStack,
    LevelHost, LevelRef, PlayerRef, LevelSide, LevelTicksHost, LevelWriteHost, NeighborChangedEvent,
    OnBlockExplodedEvent, OnDestroyedByPlayerEvent, OnPlaceEvent, Registrar, ServerHost,
    SoundSource, TickBlockEvent, UpdateShapeEvent,
};

/// The metals a boiler comes in: `dndecor:<metal>_boiler`.
const METALS: [&str; 8] = [
    "andesite",
    "brass",
    "copper",
    "gold",
    "industrial",
    "iron",
    "netherite",
    "zinc",
];

const STRUCTURE: &str = "dndecor:boiler_structure";

/// How far up a chain of structure blocks to follow a master. Upstream recurses without a limit,
/// but a chain is one block long in any world the rules built.
const MAX_CHAIN: usize = 8;

pub fn register(r: &mut dyn Registrar) {
    for metal in METALS {
        let key = r.block_key(&format!("dndecor:{metal}_boiler"));
        r.block_part(key, BoilerPart);
    }
    let key = r.block_key(STRUCTURE);
    r.block_part(key, StructurePart);
}

fn is_boiler(id: &str) -> bool {
    id.strip_prefix("dndecor:")
        .is_some_and(|path| path.ends_with("_boiler"))
}

fn is_structure(id: &str) -> bool {
    id == STRUCTURE
}

fn add(pos: [i32; 3], dir: &str) -> [i32; 3] {
    let d = dir_offset(dir);
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// A direction's name as the one `'static` string the rules use.
fn canonical(dir: &str) -> Option<&'static str> {
    engine::DIRECTIONS.into_iter().find(|d| *d == dir)
}

/// Reads the level around a boiler, from a hook's level or from a server host and a level handle.
trait Look {
    fn state(&self, pos: [i32; 3]) -> Option<BlockState>;
    fn id(&self, state: BlockState) -> Option<String>;
    fn facts(&self) -> BlockStates<'_>;
    fn has_fluid(&self, pos: [i32; 3]) -> bool;

    fn prop(&self, state: BlockState, name: &str) -> Option<String> {
        state
            .property(&self.facts(), name)
            .ok()
            .flatten()
            .map(str::to_owned)
    }

    /// `BlockState.liquid()`: a water or lava block (or a bubble column), as against a block that
    /// merely holds water, like a waterlogged slab or seagrass.
    fn is_liquid(&self, pos: [i32; 3], state: BlockState) -> bool {
        let facts = self.facts();
        self.has_fluid(pos)
            && facts.is_liquid_block_container(state) != Some(true)
            && facts.is_simple_waterlogged(state) != Some(true)
    }

    /// What stands at `pos`, as the boiler's rules see it. A cell that is not loaded is solid.
    fn cell(&self, pos: [i32; 3]) -> Cell {
        let Some(state) = self.state(pos) else {
            return Cell::Solid;
        };
        let facts = self.facts();
        let id = self.id(state).unwrap_or_default();
        if is_structure(&id) {
            return match self.structure_parts(state) {
                Some((facing, size)) => Cell::Structure { facing, size },
                None => Cell::Solid,
            };
        }
        if is_boiler(&id) {
            let size = self
                .prop(state, "size")
                .and_then(|s| BoilerSize::parse(&s))
                .unwrap_or(BoilerSize::Small);
            let axis = self
                .prop(state, "axis")
                .and_then(|a| Axis3::from_str(&a))
                .unwrap_or(Axis3::Y);
            return Cell::Boiler { size, axis };
        }
        if facts.is_air(state) == Some(true) {
            Cell::Air
        } else if facts.replaceable(state) == Some(true) {
            Cell::Replaceable {
                liquid: self.is_liquid(pos, state),
            }
        } else {
            Cell::Solid
        }
    }

    /// A structure block's `facing` and `size`.
    fn structure_parts(&self, state: BlockState) -> Option<(&'static str, BoilerSize)> {
        let facing = canonical(&self.prop(state, "facing")?)?;
        let size = BoilerSize::parse(&self.prop(state, "size")?)?;
        Some((facing, size))
    }

    /// `BoilerStructureBlock.getMaster`: where the boiler is, going on through structure blocks.
    fn master(&self, pos: [i32; 3], facing: &'static str) -> [i32; 3] {
        let (mut pos, mut facing) = (pos, facing);
        for _ in 0..MAX_CHAIN {
            let next = add(pos, facing);
            match self
                .state(next)
                .filter(|s| self.id(*s).is_some_and(|id| is_structure(&id)))
                .and_then(|s| self.structure_parts(s))
            {
                Some((f, _)) => {
                    pos = next;
                    facing = f;
                }
                None => return next,
            }
        }
        add(pos, facing)
    }

    /// `BoilerStructureBlock.stillValid`. `direct` is the call a structure block makes on another,
    /// which is not asked a second time.
    fn still_valid(
        &self,
        pos: [i32; 3],
        facing: &'static str,
        size: BoilerSize,
        direct: bool,
    ) -> bool {
        let master = add(pos, facing);
        let cell = self.cell(master);
        if !direct
            && let Cell::Structure {
                facing: f, size: s, ..
            } = cell
            && self.still_valid(master, f, s, true)
        {
            return true;
        }
        engine::structure_valid(facing, size, cell)
    }
}

/// The cells around the boiler at `pos`, as the rules ask for them.
fn sides<'a>(look: &'a impl Look, pos: [i32; 3]) -> impl Fn(&'static str) -> Cell + 'a {
    move |dir| look.cell(add(pos, dir))
}

/// A hook's level.
struct Lv<'a, L: ?Sized>(&'a L);

impl<L: LevelHost + ?Sized> Look for Lv<'_, L> {
    fn state(&self, pos: [i32; 3]) -> Option<BlockState> {
        self.0.block_state(pos)
    }
    fn id(&self, state: BlockState) -> Option<String> {
        self.0.state_block(state).map(str::to_owned)
    }
    fn facts(&self) -> BlockStates<'_> {
        self.0.block_states()
    }
    fn has_fluid(&self, pos: [i32; 3]) -> bool {
        self.0.fluid_state(pos).is_some_and(|f| !f.is_empty())
    }
}

/// A host and one of its levels.
struct Hs<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl Look for Hs<'_> {
    fn state(&self, pos: [i32; 3]) -> Option<BlockState> {
        self.level.block_state(self.host, pos)
    }
    fn id(&self, state: BlockState) -> Option<String> {
        state.block().id(self.host).map(str::to_owned)
    }
    fn facts(&self) -> BlockStates<'_> {
        self.host.block_states()
    }
    fn has_fluid(&self, pos: [i32; 3]) -> bool {
        self.level
            .fluid_state(self.host, pos)
            .is_some_and(|f| !f.is_empty())
    }
}

/// `Block.UPDATE_ALL`: neighbours and clients.
fn flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

fn position(pos: mod_api::BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

/// `BoilerBlock.checkBlocks`: put the structure blocks its size calls for around the boiler at
/// `pos`, and take away the ones it does not.
fn check_blocks<L: LevelWriteHost + ?Sized>(level: &mut L, pos: [i32; 3]) {
    let changes = {
        let look = Lv(&*level);
        let Some(state) = look.state(pos) else {
            return;
        };
        if !look.id(state).is_some_and(|id| is_boiler(&id)) {
            return;
        }
        let Some(size) = look.prop(state, "size").and_then(|s| BoilerSize::parse(&s)) else {
            return;
        };
        let axis = look
            .prop(state, "axis")
            .and_then(|a| Axis3::from_str(&a))
            .unwrap_or(Axis3::Y);
        engine::check_blocks(size, axis, sides(&look, pos))
    };
    for (dir, change) in changes {
        let target = add(pos, dir);
        let next = match change {
            Change::Remove => level.block_state_id("minecraft:air"),
            Change::Place { facing, size } => level.block_state_id(&format!(
                "{STRUCTURE}[facing={facing},size={}]",
                size.name()
            )),
        };
        if let Some(next) = next {
            level.set_block(target, next, flags());
        }
    }
}

struct BoilerPart;

#[mod_api::sunrise_part]
impl BlockPart for BoilerPart {
    /// `BoilerBlock.onPlace`: also when the wrench only changed the size.
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        check_blocks(level, position(event.pos));
    }

    /// `BoilerBlock.updateShape`: a neighbour changed, so look at the structure blocks again. A
    /// shape update cannot write blocks here, so the neighbour change does the same.
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        check_blocks(level, position(event.pos));
    }

    /// `BoilerBlock.canSurvive`: no boiler beside it and no other boiler's structure block.
    fn can_survive(&self, level: LevelSide, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let look = Lv(&*level);
        let axis = look
            .prop(event.state, "axis")
            .and_then(|a| Axis3::from_str(&a))
            .unwrap_or(Axis3::Y);
        Some(engine::boiler_survives(axis, sides(&look, position(event.pos))))
    }
}

struct StructurePart;

#[mod_api::sunrise_part]
impl BlockPart for StructurePart {
    /// `BoilerStructureBlock.updateShape`: a block with no boiler to hold it checks again next tick.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let pos = position(event.pos);
        let alive = {
            let look = Lv(&*level);
            look.structure_parts(event.state)
                .is_some_and(|(facing, size)| {
                    engine::structure_survives(size, look.cell(add(pos, facing)))
                })
        };
        if !alive {
            level.schedule_block_tick(pos, event.state.block(), 1);
        }
        None
    }

    /// `BoilerStructureBlock.tick`: the boiler it belonged to is gone.
    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = position(event.pos);
        let valid = {
            let look = Lv(&*level);
            let Some(state) = look.state(pos) else {
                return Flow::Continue;
            };
            look.structure_parts(state)
                .is_some_and(|(facing, size)| look.still_valid(pos, facing, size, false))
        };
        if !valid && let Some(air) = level.block_state_id("minecraft:air") {
            level.set_block(pos, air, flags());
        }
        Flow::Continue
    }

    /// `BoilerStructureBlock.playerWillDestroy` and `onRemove`: breaking any part of the boiler
    /// breaks the boiler, which drops as an item unless the player is in creative.
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let creative = player.is_creative(&*host) == Some(true);
        break_master(host, level, event.pos, event.state, !creative);
        None
    }

    /// An explosion that destroys a structure block destroys the boiler, with its drops.
    fn on_block_exploded(&self, host: &mut dyn ServerHost, event: &mut OnBlockExplodedEvent<'_>) {
        let Some(dimension) = event
            .explosion
            .dimension
            .id(&*host)
            .map(str::to_owned)
        else {
            return;
        };
        let Some(level) = host.level(&dimension) else {
            return;
        };
        break_master(host, level, position(event.pos), event.state, true);
    }

    /// `BoilerStructureBlock.getCloneItemStack`: the boiler's own.
    fn clone_item_stack(
        &self,
        host: &dyn Host,
        event: &mut CloneItemStackEvent<'_>,
    ) -> Option<ItemStack> {
        let level = host.level(event.dimension.key().id())?;
        let look = Hs { host, level };
        let (facing, _) = look.structure_parts(event.state)?;
        let master = look.master(position(event.pos), facing);
        let id = look.id(look.state(master)?).filter(|id| is_boiler(id))?;
        let item = host.item_key(&Identifier::parse(&id).ok()?)?;
        ItemStack::new(item, 1)
    }
}

/// Destroy the boiler a structure block at `pos` belongs to, if it still has one.
fn break_master(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    drop: bool,
) {
    let master = {
        let look = Hs {
            host: &*host,
            level,
        };
        let Some((facing, size)) = look.structure_parts(state) else {
            return;
        };
        if !look.still_valid(pos, facing, size, false) {
            return;
        }
        look.master(pos, facing)
    };
    let _ = level.destroy_block(host, master, drop, None, None, false);
}

/// The wrench on a boiler or one of its structure blocks (`BoilerBlock.onWrenched` and
/// `onSneakWrenched`; a structure block hands the click to its boiler). `None` when the block is
/// not one the wrench does anything to (a structure block with no boiler, which clears itself).
pub fn wrench(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: [i32; 3],
    state: BlockState,
    sneaking: bool,
    tool: Option<&ItemStack>,
) -> Option<InteractionResult> {
    let (target, target_state, size, axis, around) = {
        let look = Hs {
            host: &*host,
            level,
        };
        let id = look.id(state)?;
        let (target, target_state) = if is_structure(&id) {
            let (facing, size) = look.structure_parts(state)?;
            // A structure block with no boiler is not the wrench's: its own tick clears it.
            if !look.still_valid(pos, facing, size, false) {
                return None;
            }
            let master = look.master(pos, facing);
            (master, look.state(master)?)
        } else {
            (pos, state)
        };
        let Cell::Boiler { size, axis } = look.cell(target) else {
            return None;
        };
        let around: Vec<(&'static str, Cell)> = engine::DIRECTIONS
            .into_iter()
            .map(|d| (d, look.cell(add(target, d))))
            .collect();
        (target, target_state, size, axis, around)
    };
    let cell = |dir: &'static str| {
        around
            .iter()
            .find(|(d, _)| *d == dir)
            .map_or(Cell::Solid, |(_, c)| *c)
    };
    match engine::wrench_boiler(size, axis, sneaking, cell) {
        BoilerWrench::PickUp => {
            pick_up(host, level, player, target, tool);
            Some(InteractionResult::Success)
        }
        BoilerWrench::Fail => Some(InteractionResult::Fail),
        BoilerWrench::Resize(next) => {
            let next_state = {
                let facts = host.block_states();
                target_state.with(&facts, "size", next.name()).ok()?
            };
            // The write runs the boiler's `on_place`, which fits the structure blocks to the size.
            let _ = level.set_block(host, target, next_state, flags());
            let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) + 0.5;
            level.play_sound(
                host,
                "create:wrench_rotate",
                target.map(|v| f64::from(v) + 0.5),
                SoundSource::Blocks,
                1.0,
                pitch,
                None,
            );
            Some(InteractionResult::Success)
        }
    }
}

/// `IWrenchable.onSneakWrenched`: the block's drops, with the wrench, go to the player's
/// inventory unless the player is in creative; the block goes without dropping them again.
fn pick_up(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: [i32; 3],
    tool: Option<&ItemStack>,
) {
    if player.is_creative(&*host) != Some(true) {
        let drops = level
            .block_drops(host, pos, tool, Some(player.entity()))
            .ok()
            .flatten()
            .unwrap_or_default();
        for drop in drops {
            let _ = player.give_stack(host, drop);
        }
    }
    let _ = level.destroy_block(host, pos, false, None, None, false);
    // `WRENCH_REMOVE`: an item pickup and a netherite block's hit, at a pitch of
    // `nextFloat() * .5 + .5`.
    let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) * 0.5 + 0.5;
    for sound in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
        level.play_sound(
            host,
            sound,
            pos.map(|v| f64::from(v) + 0.5),
            SoundSource::Blocks,
            0.25,
            0.75 * pitch,
            None,
        );
    }
}

/// Whether `id` is a boiler or its structure block, the blocks `wrench` answers for.
pub fn handles(id: &str) -> bool {
    is_boiler(id) || is_structure(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/dndecor/sunrise/block");

    fn block_text(id: &str) -> String {
        let file = format!("{BLOCKS}/{id}.json");
        std::fs::read_to_string(&file).expect(&file)
    }

    /// The numbers of the boxes listed under `key` in a block's `shapes.values`.
    fn boxes(text: &str, key: &str) -> Vec<[f64; 6]> {
        let at = text
            .find(&format!("\"{key}\": ["))
            .unwrap_or_else(|| panic!("no shape {key}"));
        let rest = &text[at + key.len() + 4..];
        let mut depth = 0;
        let mut end = rest.len();
        for (i, c) in rest.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let numbers: Vec<f64> = rest[..end]
            .split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-')))
            .filter(|s| !s.is_empty())
            .map(|s| s.parse().expect(s))
            .collect();
        numbers
            .chunks(6)
            .map(|c| std::array::from_fn(|i| c[i]))
            .collect()
    }

    #[test]
    fn the_data_gives_every_boiler_the_shape_the_rules_name() {
        for metal in METALS {
            let text = block_text(&format!("{metal}_boiler"));
            for axis in [Axis3::X, Axis3::Y, Axis3::Z] {
                for size in ["small", "normal", "medium", "large"] {
                    let want = engine::boiler_boxes(BoilerSize::parse(size).unwrap(), axis)
                        .map(|b| b.map(|v| v / 16.0));
                    let got = boxes(&text, &format!("{},{size}", axis.name()));
                    assert_eq!(got.len(), 3, "{metal} {} {size}", axis.name());
                    for (g, w) in got.iter().zip(want) {
                        for (a, b) in g.iter().zip(w) {
                            assert!(
                                (a - b).abs() < 1e-9,
                                "{metal} {} {size}: {g:?} against {w:?}",
                                axis.name()
                            );
                        }
                    }
                }
            }
            assert!(text.contains("\"size\": \"small\""), "{metal} starts small");
        }
    }

    #[test]
    fn the_data_gives_every_structure_block_the_slab_the_rules_name() {
        let text = block_text("boiler_structure");
        for facing in engine::DIRECTIONS {
            for size in ["small", "normal", "medium", "large"] {
                let want = engine::structure_box(facing, BoilerSize::parse(size).unwrap());
                let got = boxes(&text, &format!("{facing},{size}"));
                assert_eq!(got.first().copied(), want, "{facing} {size}");
                assert!(got.len() <= 1);
            }
        }
        assert!(text.contains("\"push_reaction\": \"POPPED\""));
        assert!(text.contains("\"item\": false"));
    }

    #[test]
    fn every_metal_has_its_boiler_data() {
        for metal in METALS {
            let text = block_text(&format!("{metal}_boiler"));
            assert!(text.contains("\"axis\""), "{metal}");
        }
        // No boiler in the data goes without the part.
        let mut found: Vec<String> = std::fs::read_dir(BLOCKS)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|n| n.strip_suffix("_boiler.json").map(str::to_owned))
            .collect();
        found.sort();
        assert_eq!(found, METALS);
        assert!(handles("dndecor:brass_boiler"));
        assert!(handles(STRUCTURE));
        assert!(!handles("dndecor:brass_catwalk"));
        assert!(!handles("minecraft:iron_block"));
    }
}
