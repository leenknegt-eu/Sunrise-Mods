//! The Slicer: a kinetic cutting machine with one tool slot.
//!
//! Upstream is `SlicerBlock` (a `KineticBlock` and `ICogWheel`), `SlicerBlockEntity` (a
//! `BasinOperatingBlockEntity` with a `PressingBehaviour`) and `SlicerItemHandler`. This
//! port keeps the block, its kinetic part, the tool slot and its automation, the tool swap
//! on use and the tool drop on removal. Belt and depot cutting runs through
//! `create::api::processing` (`crate::cutting::belt_process`), and basin cutting through
//! `create::api::basin` (`crate::basin`, driven from the block entity tick).

use mod_api::{
    BlockEntityPart, BlockPart, Compound, Hand, Host, HostSide, HostTransaction, InteractionResult,
    ItemKey, ItemStack, LevelRef, ModContainer, ModContainerInsertRule, PreRemoveSideEffectsEvent,
    Registrar, RegistrationContext, ServerHost, Tag, TagKey, UseItemOnEvent, UseWithoutItemEvent,
};
use std::sync::OnceLock;

/// The tool slot, upstream's only inventory slot.
pub const TOOL: u32 = 0;

/// The `allowed_tools` tag, resolved at registration.
static ALLOWED_TOOLS: OnceLock<TagKey<ItemKey>> = OnceLock::new();
/// Create's basin block, for the survival rule.
static BASIN: OnceLock<mod_api::BlockKey> = OnceLock::new();

/// Whether `stack` may go in the tool slot: a nonempty stack in `allowed_tools`
/// (`SlicerItemHandler.isItemValid`).
fn allowed(host: &dyn Host, stack: &ItemStack) -> bool {
    ALLOWED_TOOLS
        .get()
        .is_some_and(|tag| host.tags().is_in_tag(stack.item(), *tag) == Some(true))
}

pub fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let _ = ALLOWED_TOOLS.set(r.tag_key(crate::ids::ALLOWED_TOOLS).typed());
    let _ = BASIN.set(r.block_key("create:basin"));
    let block = r.block_key(crate::ids::SLICER);
    #[allow(clippy::needless_update)]
    r.block_container(
        &block,
        ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![TOOL as usize]),
            inputs: vec![TOOL as usize],
            outputs: vec![TOOL as usize],
            insert_rules: vec![ModContainerInsertRule::OnlyWhenEmpty],
            menu: None,
            // A field a later game build adds keeps its default.
            ..Default::default()
        },
    );
    let kind = r
        .block_entity_type("slicer")
        .blocks(&[crate::ids::SLICER])
        .build();
    if let Err(e) = r.block_entity_part(&kind, SlicerEntityPart) {
        log::error!("the slicer's block entity part was refused: {e:?}");
    }
    r.block_part(block, SlicerBlockPart);

    // Create's kinetic part: a shaftless cogwheel about Y, 4 stress units per RPM
    // (`BlockStressValues.IMPACTS.register(it) { 4.0 }`), meshing with cogs beside it.
    // The `create` crate is only present in a `cargo sunrise-mod` build (`--with`), not in
    // `cargo test`, as the sibling ports arrange it.
    #[cfg(not(test))]
    {
        use create::api::arms::{self, Input, InteractionPoint, Point, Transfer};

        fn insert(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
            let Some(entity) = transfer.host().block_entity(point.level, point.pos) else {
                return Some(stack);
            };
            if !allowed(transfer.host(), &stack) {
                return Some(stack);
            }
            match transfer {
                Transfer::Simulate(host) if slot_empty(host, entity) => None,
                Transfer::Commit(host) if slot_empty(host, entity) => {
                    if write_arm_slot(host, entity, Some(stack.clone())) {
                        None
                    } else {
                        Some(stack)
                    }
                }
                _ => Some(stack),
            }
        }

        fn extract(
            transfer: Transfer<'_>,
            point: Point,
            slot: u16,
            amount: u8,
        ) -> Option<ItemStack> {
            // `SlicerItemHandler.extractItem` hands over the whole held tool, whatever amount.
            if slot != 0 || amount == 0 {
                return None;
            }
            let entity = transfer.host().block_entity(point.level, point.pos)?;
            let taken = entity.item_slot(transfer.host(), TOOL).ok().flatten()?;
            if let Transfer::Commit(host) = transfer {
                if !write_arm_slot(host, entity, None) {
                    return None;
                }
            }
            Some(taken)
        }

        let point =
            InteractionPoint::new(|_, _| true, insert).with_input(Input::new(|_, _| 1, extract));
        if let Err(error) = arms::register_point(crate::ids::SLICER, point) {
            log::error!("the slicer's arm point was refused: {error}");
        }
        if let Err(e) =
            create::api::kinetics::register_part(r, crate::ids::SLICER, &kind, kinetic_part)
        {
            log::error!("the slicer's kinetic part was refused: {e}");
        }
        if let Err(e) = create::api::processing::register_belt_processing(
            crate::ids::SLICER,
            crate::cutting::belt_process,
        ) {
            log::error!("the slicer's belt processing was refused: {e}");
        }
    }
    #[cfg(test)]
    let _ = &kind;
}

fn slot_empty(host: &dyn Host, entity: mod_api::BlockEntityRef) -> bool {
    matches!(entity.item_slot(host, TOOL), Ok(None))
}

fn write_arm_slot(
    host: &mut dyn ServerHost,
    entity: mod_api::BlockEntityRef,
    stack: Option<ItemStack>,
) -> bool {
    let written = host.transaction(|host, tx| entity.set_item_slot(host, tx, TOOL, stack));
    if matches!(written, Ok(true)) {
        store_held_tool(host, entity);
        let _ = entity.sync(host);
        true
    } else {
        false
    }
}

/// The Slicer's kinetic part for every state: a shaftless small cogwheel about Y.
#[cfg(not(test))]
fn kinetic_part(
    _: &create::api::kinetics::PartQuery<'_>,
) -> Option<create::api::kinetics::KineticPart> {
    let mut part = create::api::kinetics::KineticPart::shaft(create::api::kinetics::Axis::Y)
        .with_cog(create::api::kinetics::Cog::Small)
        .with_impact(4.0);
    part.shafts = [false; 6];
    Some(part)
}

/// The Slicer's basin mode for one server tick (`crate::basin::tick`), over the basin two
/// blocks below through `create::api::basin`.
#[cfg(not(test))]
fn basin_tick(event: &mut mod_api::BlockEntityTickEvent<'_>) {
    let Some((pos, level, mut state)) = event.subject.with_view(|view| {
        (
            view.position(),
            view.level(),
            crate::basin::BasinState::read(view.nbt()),
        )
    }) else {
        return;
    };
    let host = event.subject.host();
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let inputs = crate::basin::Inputs {
        speed: create::api::kinetics::speed(&*host, level, pos).unwrap_or(0.0),
        ignore_rotation: crate::config::ignore_rotation(),
        game_time: level.game_time(&*host).unwrap_or(0),
    };
    let mut machine = GameBasin {
        host,
        level,
        below: [pos[0], pos[1] - 2, pos[2]],
        entity,
    };
    if crate::basin::tick(&mut state, inputs, &mut machine) {
        let _ = entity.merge_data_quiet(machine.host, state.to_data());
    }
}

/// The basin two below a Slicer and the Slicer's tool, as `crate::basin` asks for them.
#[cfg(not(test))]
struct GameBasin<'h> {
    host: &'h mut dyn ServerHost,
    level: LevelRef,
    below: [i32; 3],
    entity: mod_api::BlockEntityRef,
}

#[cfg(not(test))]
impl GameBasin<'_> {
    fn tool(&self) -> Option<ItemStack> {
        self.entity.item_slot(&*self.host, TOOL).ok().flatten()
    }
}

#[cfg(not(test))]
impl crate::basin::Machine for GameBasin<'_> {
    fn is_basin(&mut self) -> bool {
        create::api::basin::is_basin(&*self.host, self.level, self.below)
    }

    fn can_continue(&mut self) -> Option<bool> {
        create::api::basin::can_continue(&*self.host, self.level, self.below)
    }

    fn matching(&mut self) -> Option<Vec<String>> {
        let found = create::api::basin::matching_recipes(
            self.host,
            self.level,
            self.below,
            &[crate::cutting::TYPE],
        )?;
        Some(found.into_iter().map(|recipe| recipe.id).collect())
    }

    fn matches(&mut self, recipe: &str) -> Option<bool> {
        create::api::basin::recipe_matches(
            self.host,
            self.level,
            self.below,
            crate::cutting::TYPE,
            recipe,
        )
    }

    fn apply(&mut self, recipe: &str) -> Option<bool> {
        create::api::basin::apply_recipe(
            self.host,
            self.level,
            self.below,
            crate::cutting::TYPE,
            recipe,
        )
    }

    fn tool_allowed(&mut self) -> bool {
        self.tool().is_some_and(|tool| allowed(&*self.host, &tool))
    }

    fn has_tool(&mut self, recipe: &str) -> bool {
        let Some(tool) = self.tool() else {
            return false;
        };
        let host: &dyn Host = &*self.host;
        crate::cutting::by_id(host, recipe).is_some_and(|found| {
            found
                .recipe()
                .tool
                .as_ref()
                .is_some_and(|ingredient| ingredient.test(host, &tool))
        })
    }

    fn wear_tool(&mut self) {
        crate::cutting::wear_tool(self.host, self.entity, self.level);
    }
}

/// The block-side behaviour.
struct SlicerBlockPart;

/// The block-entity-side behaviour; a Part type attaches once per target.
struct SlicerEntityPart;

/// The level of a block hook's dimension.
fn level_of(host: &dyn Host, dimension: mod_api::LevelDimension) -> Option<LevelRef> {
    host.level(dimension.key().id())
}

/// The host behind a side.
fn host_of<'a>(side: &'a HostSide<'_>) -> &'a dyn Host {
    match side {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SlicerBlockPart {
    /// `SlicerBlock.useItemOn`: swap the held tool with the one in the slot.
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        // An empty hand passes to the block's `use_without_item`; anything else the slot
        // takes is swapped in, and a wrench or an item the slot refuses ends the click
        // (`SKIP_DEFAULT_BLOCK_INTERACTION`).
        let held = click.stack.cloned()?;
        if !allowed(host_of(&host), &held) {
            return Some(InteractionResult::Fail);
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = level_of(&*host, click.dimension)?;
        let entity = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let previous = entity.item_slot(&*host, TOOL).ok().flatten();
        let hand = click.hand;
        host.transaction(|host, tx| -> Result<(), ()> {
            entity
                .set_item_slot(host, tx, TOOL, Some(held.clone()))
                .map_err(|_| ())?;
            set_hand(host, player, hand, previous.clone())?;
            Ok(())
        })
        .ok()?;
        store_held_tool(host, entity);
        let _ = entity.sync(host);
        Some(InteractionResult::Success)
    }

    /// `SlicerBlock.useWithoutItem`: take the tool out.
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = level_of(&*host, click.dimension)?;
        let entity = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let previous = entity.item_slot(&*host, TOOL).ok().flatten();
        let hand = click.hand;
        host.transaction(|host, tx| -> Result<(), ()> {
            entity.set_item_slot(host, tx, TOOL, None).map_err(|_| ())?;
            set_hand(host, player, hand, previous.clone())?;
            Ok(())
        })
        .ok()?;
        store_held_tool(host, entity);
        let _ = entity.sync(host);
        Some(InteractionResult::Success)
    }

    /// `SlicerBlock.canSurvive`: a basin below keeps it from placing.
    fn can_survive(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::CanSurviveEvent,
    ) -> Option<bool> {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let host: &dyn mod_api::LevelHost = match &level {
            mod_api::LevelSide::Server(host) => &**host,
            mod_api::LevelSide::Client(host) => &**host,
        };
        let below = host.block_state([pos[0], pos[1] - 1, pos[2]])?;
        let basin = BASIN.get()?;
        Some(below.block() != *basin)
    }

    /// `SlicerBlock.isPathfindable`: false.
    fn is_pathfindable(&self, _: &dyn Host, event: &mut mod_api::IsPathfindableEvent) {
        event.pathfindable = false;
    }
}

/// The speed the client was last sent, in RPM (`create::api::kinetics::client::speed`): the
/// `create` crate is only present in a `cargo sunrise-mod` build.
#[cfg(not(test))]
fn client_speed(host: &dyn mod_api::ClientHost, pos: [i32; 3]) -> f32 {
    host.level(host.dimension())
        .and_then(|level| create::api::kinetics::client::speed(host, level, pos))
        .unwrap_or(0.0)
}

#[cfg(test)]
fn client_speed(_: &dyn mod_api::ClientHost, _: [i32; 3]) -> f32 {
    0.0
}

/// Puts `stack` in `player`'s hand, or clears it.
fn set_hand(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    hand: Hand,
    stack: Option<ItemStack>,
) -> Result<(), ()> {
    let living = host.living(player.entity()).ok_or(())?;
    living.set_hand_item(host, hand, stack).map_err(|_| ())?;
    Ok(())
}

/// The tool a saved `HeldTool` compound names: its item id and count.
fn saved_tool(tag: Option<&Tag>) -> Option<(String, i32)> {
    match tag {
        Some(Tag::Compound(tag)) => match (tag.get(&"id".into()), tag.get(&"count".into())) {
            (Some(Tag::String(id)), Some(Tag::Int(count))) => Some((id.to_string_lossy(), *count)),
            _ => None,
        },
        _ => None,
    }
}

/// Create's keys the client needs to draw the kinetic part, merged into our update tag.
#[cfg(not(test))]
fn kinetic_keys(data: &Compound) -> Compound {
    create::api::kinetics::synced_keys(data)
}

#[cfg(test)]
fn kinetic_keys(_: &Compound) -> Compound {
    Compound::new()
}

/// The saved client copy of the tool, upstream's `HeldItem` written by its `write`.
const HELD_TOOL: &str = "HeldTool";

/// The `HeldTool` value of the update tag: the saved tool, or an empty compound when the
/// slot holds none. The tag merges into the client's saved copy, so leaving the key out
/// would keep a tool the server no longer has; an empty compound decodes as no tool.
fn held_tool_tag(nbt: &Compound, has_tool: bool) -> Tag {
    match nbt.get(&HELD_TOOL.into()) {
        Some(Tag::Compound(tool)) if has_tool && !tool.is_empty() => Tag::Compound(tool.clone()),
        _ => Tag::Compound(Compound::new()),
    }
}

/// Writes the slot's stack into `HeldTool` for the client renderer: the block entity's
/// update tag carries it. An empty slot writes an empty compound, which decodes as none.
fn store_held_tool(host: &mut dyn ServerHost, entity: mod_api::BlockEntityRef) {
    let stack = entity.item_slot(&*host, TOOL).ok().flatten();
    let value = match stack.and_then(|stack| stack.to_nbt(&*host)) {
        Some(tag) => Tag::Compound(tag),
        None => Tag::Compound(Compound::new()),
    };
    let data = Compound::from([(HELD_TOOL.into(), value)]);
    let _ = entity.merge_data_quiet(host, data);
}

#[mod_api::sunrise_part]
impl BlockPart for SlicerEntityPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for SlicerEntityPart {
    /// Keeps the client's `HeldTool` copy current: the slot can change through automation
    /// as well as the block's own interactions (upstream's `SlicerItemHandler` calls
    /// `sendData` on every write).
    fn block_entity_tick(&self, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        #[cfg(not(test))]
        basin_tick(event);
        let Some((pos, level, saved, saved_present)) = event.subject.with_view(|view| {
            let tag = view.nbt().get(&HELD_TOOL.into());
            (
                view.position(),
                view.level(),
                saved_tool(tag),
                matches!(tag, Some(Tag::Compound(_))),
            )
        }) else {
            return;
        };
        let entity = {
            let host = event.subject.host();
            host.block_entity(level, pos)
        };
        let Some(entity) = entity else {
            return;
        };
        let now = {
            let host = event.subject.host();
            let current = entity.item_slot(&*host, TOOL).ok().flatten();
            current.as_ref().and_then(|view| {
                let item = view.item();
                Some((item.id(&*host)?.to_owned(), view.count() as i32))
            })
        };
        match now {
            Some(_) if now != saved => {
                let host = event.subject.host();
                store_held_tool(host, entity);
            }
            // A merge cannot remove a key, so the saved copy is cleared by the view.
            None if saved_present => {
                event.subject.with_view(|mut view| {
                    view.set_nbt(HELD_TOOL.into(), None);
                });
            }
            _ => return,
        }
        let host = event.subject.host();
        let _ = entity.sync(host);
    }

    /// The client's copy of the tool, as the renderer draws it (`HeldItem` upstream), and
    /// Create's synced kinetic keys: the game sends the first tag a type's parts give, and
    /// ours is attached before Create's part.
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = kinetic_keys(event.entity.nbt());
        tag.insert(
            HELD_TOOL.into(),
            held_tool_tag(event.entity.nbt(), event.entity.item_slot(TOOL).is_some()),
        );
        Some(tag)
    }

    /// `SlicerRenderer`: the cutting head turns with the machine, the tool is drawn four
    /// ways under it, and the head bobs with the press (at rest here, as the pressing
    /// behaviour is Create's, blocked with the processing).
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let rpm = client_speed(host, event.pos);
        // `getRenderedHeadRotationSpeed` for an idle machine: half its speed.
        let head_degrees = f64::from(rpm / 2.0) * 0.6;
        let draw = &mut *event.draw;
        // `getRenderedHeadOffset` at rest: the press's head offset 0, mode offset 1, plus 0.4.
        let head_offset = 0.4_f32;
        if let Some(tool) = match event.entity.nbt().get(&HELD_TOOL.into()) {
            Some(Tag::Compound(tag)) => ItemStack::from_nbt(host, tag),
            _ => None,
        } {
            draw.push();
            draw.translate([0.5, -head_offset, 0.5]);
            draw.scale([0.7; 3]);
            let angle = (draw.animation_time() * head_degrees % 360.0) as f32;
            for i in 0..4 {
                draw.push();
                draw.rotate_about([0.0, 1.0, 0.0], 90.0 * i as f32, [0.0; 3]);
                draw.rotate_about([0.0, 1.0, 0.0], angle, [0.0; 3]);
                draw.rotate_about([0.0, 0.0, 1.0], -200.0, [0.0; 3]);
                draw.translate([0.0, 0.0, 0.4]);
                let _ = draw.item(&tool, mod_api::ItemDisplayContext::Fixed, None, 0);
                draw.pop();
            }
            draw.pop();
        }
        let Some(model) = crate::client::model(crate::client::SLICER_HEAD) else {
            return;
        };
        draw.push();
        draw.translate([0.0, -head_offset, 0.0]);
        draw.spin([0.0, 1.0, 0.0], [0.5, 0.5, 0.5], head_degrees as f32, 0.0);
        let _ = draw.model(model, 0xFFFFFFFF);
        draw.still();
        draw.pop();
    }

    /// `SlicerBlock.onRemove`: the held tool drops at the block, with the default pickup
    /// delay, instead of the container's scatter.
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        event.effects.set_keep_contents(true);
        let Some(held) = event.entity.copy_item_slot(TOOL) else {
            return;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let at = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
        if let Err(e) = event.effects.spawn_item(held, at, None) {
            log::warn!("sliceanddice: the slicer's tool did not drop: {e:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_tool_reads_its_id_and_count() {
        assert_eq!(saved_tool(None), None);
        assert_eq!(saved_tool(Some(&Tag::Compound(Compound::new()))), None);
        assert_eq!(saved_tool(Some(&Tag::Int(3))), None);
        let tag = Tag::Compound(Compound::from([
            ("id".into(), Tag::String("farmersdelight:iron_knife".into())),
            ("count".into(), Tag::Int(1)),
        ]));
        assert_eq!(
            saved_tool(Some(&tag)),
            Some(("farmersdelight:iron_knife".to_owned(), 1))
        );
        let broken = Tag::Compound(Compound::from([("id".into(), Tag::Int(1))]));
        assert_eq!(saved_tool(Some(&broken)), None);
    }

    #[test]
    fn an_emptied_slot_clears_the_clients_held_tool() {
        let tool = Compound::from([
            ("id".into(), Tag::String("farmersdelight:iron_knife".into())),
            ("count".into(), Tag::Int(1)),
        ]);
        let saved = Compound::from([(HELD_TOOL.into(), Tag::Compound(tool.clone()))]);
        assert_eq!(held_tool_tag(&saved, true), Tag::Compound(tool));
        // The slot was emptied: an empty compound must overwrite the client's copy,
        // which decodes as no tool, or it keeps drawing the old one.
        assert_eq!(held_tool_tag(&saved, false), Tag::Compound(Compound::new()));
        // Nothing saved yet: nothing to draw.
        assert_eq!(
            held_tool_tag(&Compound::new(), true),
            Tag::Compound(Compound::new())
        );
    }

    #[test]
    fn the_player_casing_shape_is_the_14px_casing_open_down() {
        let json: mod_api::serde_json::Value = mod_api::serde_json::from_str(include_str!(
            "../data/sliceanddice/sunrise/block/slicer.json"
        ))
        .expect("the shipped slicer declaration parses");
        // Create's `AllShapes.CASING_14PX` is `box(0, 0, 0, 16, 14, 16)` oriented by
        // direction: `get(DOWN)` flips it about X through the block centre, so the casing
        // is open downward, `box(0, 2, 0, 16, 16, 16)`.
        let expected = mod_api::serde_json::json!([[0.0, 0.125, 0.0, 1.0, 1.0, 1.0]]);
        assert_eq!(
            json["outline_context_shapes"]["player"]["default"],
            expected
        );
        assert_eq!(
            json["collision_context_shapes"]["player"]["default"],
            expected
        );
        // Andesite's map colour is `MapColor.STONE` (11).
        assert_eq!(json["properties"]["map_color"], 11);
    }
}
