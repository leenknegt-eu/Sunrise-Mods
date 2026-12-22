//! Create: Enchantment Industry native mod for Sunrise, compatible with `create-sunrise`.
// What only the registrations with Create use is not built into the tests.
#![cfg_attr(test, allow(dead_code))]

mod addons;
mod blaze;
mod classic;
mod clicks;
mod create_kinetics;
mod enchanter;
mod engine;
mod forger;
mod goggles;
mod grindstone;
mod hatch;
mod held;
mod lantern;
mod legacy;
mod lightning;
mod machine;
mod placement;
mod printer;
mod registry;
mod rules;
mod saved;
mod tank;

use blaze::{CLASSIC, ENCHANTER, FORGER};
use engine::{CEI_RECIPE_TYPES, bookshelf_power, cycle_axis, infusing, rotate};
use hatch::HATCH;
use lantern::LANTERN;
use machine::Machine;
use mod_api::{
    BlockChangedEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockPart,
    BlockState, BlockUpdateFlags, ChunkLoadEvent, Compound, Direction, EnchantPowerBonusEvent,
    EntityJoinLevelEvent, Flow, FluidKey, Hand, Hooks, Host, HostBlockStates, HostSide,
    InteractionResult, LevelHost, LevelRandomHost, LevelSide, ModContainer,
    ModFluidTanks, PreRemoveSideEffectsEvent, Registrar, RegistrationContext, ReloadContext,
    RightClickBlockEvent, RightClickItemEvent, ServerHost, ServerStoppedEvent, SoundSource,
    StateForPlacementEvent, TagsUpdateCause, TagsUpdatedEvent, Text,
};
use printer::PRINTER;
use std::sync::OnceLock;

const COMPOSER: &str = "create_enchantment_industry:blaze_composer";
const INFUSER: &str = "create_enchantment_industry:infuser";
const BAG: &str = "create_enchantment_industry:ender_woven_bag";
/// The Composer's and the Infuser's tank.
pub const KEPT_CAPACITY: u32 = 8000;

/// The blocks of `xp_fluid_machine`.
const MACHINES: [&str; 8] = [
    PRINTER, ENCHANTER, CLASSIC, FORGER, COMPOSER, HATCH, LANTERN, INFUSER,
];

#[derive(Default)]
struct EnchantmentIndustry;

#[mod_api::sunrise_mod]
impl Hooks for EnchantmentIndustry {
    /// A block gone takes what was remembered of it.
    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let old = level.state_block(event.old);
        if old == level.state_block(event.new)
            || !old.is_some_and(|b| b.starts_with("create_enchantment_industry:"))
        {
            return;
        }
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        legacy::forget_at(dim, pos);
        blaze::forget_at(dim, pos);
        goggles::forget_at(dim, pos);
    }

    /// A Grindstone Drain of an older version has a block entity of another type, which the game
    /// leaves out: asking for the block's makes the new one, which then takes the old one's
    /// experience.
    fn chunk_load(&self, host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        for pos in legacy::in_chunk(event.dimension, event.chunk) {
            if let Some(level) = host.level(event.dimension) {
                let _ = host.block_entity(level, pos);
            }
        }
    }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if event.kind == "minecraft:lightning_bolt"
            && !event.loaded_from_disk
            && let Some(level) = host.level(event.dimension)
        {
            lightning::strike(host, level, event.pos);
        }
        Flow::Continue
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            registry::forget();
            blaze::forget();
            grindstone::load(cx);
            printer::load(cx);
        }
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let _ = WATER.set(r.fluid_key("minecraft:water"));
        for (block, into) in [(HATCH, true), (LANTERN, false)] {
            // Before `placement`, whose answer would be the first otherwise.
            let key = r.block_key(block);
            r.block_part(key, ClickedFace { into });
        }
        placement::register(r);
        grindstone::register(r);
        saved::register(r, "create_enchantment_industry:machines");
        for id in CEI_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        for shelf in [
            "create_enchantment_industry:brass_bookshelf",
            "create_enchantment_industry:creative_bookshelf",
        ] {
            let key = r.block_key(shelf);
            r.block_part(key, CeiBookshelfPart);
        }
        register_machines(r);
    }

    fn level_load(&self, host: &mut dyn ServerHost, event: &mut mod_api::LevelLoadEvent<'_>) {
        saved::open(host, event.dimension, legacy::read);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut mod_api::WorldSavedEvent) {
        saved::save(host, legacy::write);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        legacy::clear();
        registry::forget();
        blaze::forget();
        goggles::forget();
        grindstone::forget();
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let points = match click.stack.item().id(&*host) {
            Some("create_enchantment_industry:super_experience_nugget") => 3,
            Some("create_enchantment_industry:experience_cake") => 300,
            Some("create_enchantment_industry:experience_cake_slice") => 75,
            _ => return Flow::Continue,
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        if !held::use_one(host, player, click.hand) {
            return Flow::Continue;
        }
        let _ = player.give_experience_points(host, points);
        let sound = "minecraft:entity.experience_orb.pickup";
        player.play_sound(host, sound, SoundSource::Players, 0.8, 1.2);
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Flow::Continue;
        };
        let (Some(player), Some(state)) = (
            host.player(click.player),
            level.block_state(&*host, click.pos),
        ) else {
            return Flow::Continue;
        };
        let block = state.block().id(&*host).unwrap_or_default().to_owned();
        if !block.starts_with("create_enchantment_industry:") {
            return Flow::Continue;
        }
        let sneaking = player.is_secondary_use_active(&*host) == Some(true);
        let wrench = click.stack.is_some_and(|stack| addons::is_wrench(&*host, stack));
        let mut machine = Machine {
            host,
            level,
            pos: click.pos,
        };
        let done = if wrench {
            !sneaking && turn(&mut machine, state)
        } else if block == BAG {
            let title =
                Text::translate("create_enchantment_industry.sunrise.ender_woven_bag.title", vec![]);
            let _ = player.open_ender_chest(machine.host, title);
            true
        } else if (block == COMPOSER || block == INFUSER)
            && let Some(stack) = click.stack
        {
            let item = machine::item_id(&*machine.host, stack);
            use_plain(&mut machine, &block, state, player, click.hand, &item)
        } else {
            false
        };
        if !done {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}

/// A wrench turns a block about its axis or to its next side.
fn turn(machine: &mut Machine<'_>, state: BlockState) -> bool {
    let next = {
        let facts = machine.host.block_states();
        if let Ok(Some(axis @ ("x" | "y" | "z"))) = state.property(&facts, "axis") {
            state.with(&facts, "axis", cycle_axis(axis)).ok()
        } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
            let any = state.with(&facts, "facing", "up").is_ok();
            state.with(&facts, "facing", rotate(facing, any)).ok()
        } else {
            None
        }
    };
    let Some(next) = next else {
        return false;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let _ = machine.level.set_block(machine.host, machine.pos, next, flags);
    let _ = create_kinetics::refresh(&*machine.host, machine.level, machine.pos);
    machine.sound("minecraft:block.lever.click", [0.7, 0.0], [1.2, 0.0]);
    true
}

/// A click with `item` on the Composer or the Infuser: liquid experience goes in whole, and pays
/// for what they make.
fn use_plain(
    machine: &mut Machine<'_>,
    block: &str,
    state: BlockState,
    player: mod_api::PlayerRef,
    hand: Hand,
    item: &str,
) -> bool {
    let Some(amount) = machine.data().and_then(|data| tank::experience(&data, 0)) else {
        return false;
    };
    if let Some(fuel) = rules::fuel(item) {
        let total = amount.saturating_add(fuel.experience);
        if total > KEPT_CAPACITY || !machine::take_held(machine.host, player, hand, 1) {
            return false;
        }
        machine.merge([("fluids", tank::experience_list(&[total]))]);
        if player.has_infinite_materials(&*machine.host) != Some(true)
            && let Some(leaves) = fuel.leaves.and_then(|id| machine::new_stack(&*machine.host, id))
        {
            machine::give(machine.host, machine.level, machine.pos, player, leaves);
        }
        machine.sound("minecraft:entity.experience_orb.pickup", [0.7, 0.0], [1.1, 0.0]);
        return true;
    }
    if block == COMPOSER && item == "create:blaze_cake" {
        let seething = {
            let facts = machine.host.block_states();
            state.with(&facts, "blaze", "seething").ok()
        };
        let Some(seething) = seething else { return false };
        if !machine::take_held(machine.host, player, hand, 1) {
            return false;
        }
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = machine.level.set_block(machine.host, machine.pos, seething, flags);
        machine.sound("minecraft:entity.blaze.ambient", [0.8, 0.0], [1.0, 0.0]);
        return true;
    }
    let made = if block == INFUSER {
        infusing(item)
    } else {
        (item == rules::TEMPLATE && blaze::is_seething(&*machine.host, machine.level, machine.pos))
            .then_some((500, rules::SUPER_TEMPLATE))
    };
    let Some((cost, made)) = made else {
        return false;
    };
    let (Some(left), Some(made)) = (
        amount.checked_sub(cost),
        machine::new_stack(&*machine.host, made),
    ) else {
        return false;
    };
    if !machine::take_held(machine.host, player, hand, 1) {
        return false;
    }
    machine.merge([("fluids", tank::experience_list(&[left]))]);
    machine::give(machine.host, machine.level, machine.pos, player, made);
    let sound = if block == INFUSER {
        "minecraft:entity.experience_orb.pickup"
    } else {
        "minecraft:block.enchantment_table.use"
    };
    machine.sound(sound, [0.75, 0.0], [1.2, 0.0]);
    true
}

/// A block's tanks and the faces (down, up, north, south, west, east) that reach them.
fn tanks_of(block: &str) -> Option<(Vec<i32>, [Vec<usize>; 6])> {
    let all = || std::array::from_fn(|_| vec![0]);
    Some(match block {
        // Both of a blaze machine's from below.
        ENCHANTER | CLASSIC | FORGER => (
            vec![blaze::CAPACITY as i32; 2],
            std::array::from_fn(|face| if face == 0 { vec![0, 1] } else { Vec::new() }),
        ),
        // `PrinterBlockEntity.registerCapabilities`: any side but the one it prints to.
        PRINTER => (
            vec![printer::CAPACITY as i32],
            std::array::from_fn(|face| if face == 0 { Vec::new() } else { vec![0] }),
        ),
        LANTERN => (vec![lantern::CAPACITY as i32], all()),
        COMPOSER | INFUSER => (vec![KEPT_CAPACITY as i32], all()),
        _ => return None,
    })
}

fn register_machines(r: &mut dyn Registrar) {
    for id in MACHINES {
        let key = r.block_key(id);
        if let Some((tanks, faces)) = tanks_of(id) {
            let mut fluids = ModFluidTanks::default();
            // Pipes fill the normal tank of a blaze machine alone.
            fluids.inputs = vec![0];
            fluids.outputs = (0..tanks.len()).collect();
            fluids.tanks = tanks;
            fluids.faces = faces;
            r.block_fluids(&key, fluids);
        }
        if blaze::slots(id) > 0 {
            // No side reaches the slots: hands and arms do.
            let slots = blaze::slots(id);
            r.block_container(&key, ModContainer { slots, ..ModContainer::default() });
            r.block_part(key, clicks::BlazeClicks(id));
        } else if id == PRINTER {
            r.block_part(key, printer::PrinterBlock);
        } else if id == HATCH {
            r.block_part(key, hatch::Hatch);
        }
    }
    let machines = r
        .block_entity_type("xp_fluid_machine")
        .blocks(&MACHINES)
        .build();
    if let Err(e) = r.block_entity_part(&machines, Machines) {
        log::error!("the machines' block entity was refused: {e:?}");
    }
    #[cfg(not(test))]
    {
        addons::register(r, &machines);
        goggles::register();
    }
}

/// The block entity of every machine but the grindstones.
struct Machines;

#[mod_api::sunrise_part]
impl BlockPart for Machines {}

#[mod_api::sunrise_part]
impl BlockEntityPart for Machines {
    fn can_place_item(&self, _event: &mut mod_api::CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(false)
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(goggles::update_tag(event.entity.nbt()))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some(state) = event.subject.with_view(|v| v.state()) else {
            return;
        };
        let block = state.block().id(&*event.subject.host()).unwrap_or_default().to_owned();
        match block.as_str() {
            ENCHANTER | CLASSIC | FORGER => blaze::tick(event, &block),
            PRINTER => printer::tick(event),
            LANTERN => lantern::tick(event),
            HATCH => hatch::tick(event),
            _ => plain_tick(event),
        }
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        give_back(event, 2);
    }
}

/// The Composer and the Infuser do nothing of their own.
fn plain_tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((level, pos, mut data)) = event
        .subject
        .with_view(|v| (v.level(), v.position(), v.nbt().clone()))
    else {
        return;
    };
    if let Some(now) = tank::experience(&data, 0)
        && let Some(amount) = legacy::take(level.dimension_id(), pos, now, false)
        && amount != now
    {
        let fluids = tank::experience_list(&[amount]);
        data.insert("fluids".into(), fluids.clone());
        event.subject.with_view(|mut v| v.set_nbt("fluids".into(), Some(fluids)));
    }
    goggles::sync(event.subject.host(), level, pos, &data);
}

/// A broken machine's liquid experience falls out of it (`SmartBlockEntityMixin`).
pub(crate) fn give_back(event: &mut PreRemoveSideEffectsEvent<'_>, tanks: usize) {
    let data = event.entity.nbt();
    let amount = tank::total_experience(data, tanks).saturating_add(hatch::kept(data));
    if amount > 0 {
        let at = machine::center([event.pos.x, event.pos.y, event.pos.z]);
        let _ = event.effects.award_experience(amount, at);
    }
}

static WATER: OnceLock<FluidKey> = OnceLock::new();

/// A block that faces by the side it is put on: `into` it for the hatch, away for the lantern.
struct ClickedFace {
    into: bool,
}

#[mod_api::sunrise_part]
impl BlockPart for ClickedFace {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let face = event.context.face;
        if self.into && matches!(face, Direction::Up | Direction::Down) {
            return Some(None);
        }
        let facing = if self.into { create_kinetics::opposite(face) } else { face };
        let facing = create_kinetics::direction_name(facing);
        let placed = level.state_with_property(event.state, "facing", facing)?;
        // An answer here replaces the game's own waterlogging too.
        let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
        let logged = level.state_with_property(placed, "waterlogged", &water.to_string());
        Some(Some(logged.unwrap_or(placed)))
    }
}

struct CeiBookshelfPart;

#[mod_api::sunrise_part]
impl BlockPart for CeiBookshelfPart {
    fn enchant_power_bonus(&self, host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        if let Some(id) = event.state.block().id(host)
            && let Some(power) = bookshelf_power(id)
        {
            event.power = power;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mod_registers() {
        // A part attached twice, or a container the game refuses, ends the game's start.
        let entry = mod_api::ModEntry::new(
            "create_enchantment_industry",
            Box::new(EnchantmentIndustry),
        );
        mod_api::testing::with_mods(vec![entry].into(), || {});
    }

    #[test]
    fn pipes_reach_a_machines_tanks_where_upstreams_do() {
        let faces = |block| tanks_of(block).unwrap().1.map(|tanks| tanks.len());
        assert_eq!(faces(FORGER), [2, 0, 0, 0, 0, 0]);
        assert_eq!(faces(PRINTER), [0, 1, 1, 1, 1, 1]);
        assert!(tanks_of(HATCH).is_none(), "it works the tank it is on");
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_enchantment_industry", Box::new(super::EnchantmentIndustry))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
