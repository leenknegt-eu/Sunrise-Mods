//! Create Goggles native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Any Create Goggles helmet, and any helmet with the goggle trim, counts as engineers' goggles
//! through `create::api::goggles`, so Create draws its own overlay for them.
//! Crafted `*_backtank` items are both wearable chestplates and placeable kinetic blocks that
//! preserve air, enchantments (including `create:capacity`), durability, trims, and dye colors.

mod create_tags;
mod create_kinetics;
mod engine;
mod placement;

use engine::{
    canonical_backtank_id, fill_tick, goggle_helmet_base, is_addon_backtank,
    is_addon_diving_helmet,
};
use mod_api::{
    self, AnalogOutputEvent, BlockDropsEvent, BlockEntityPart, BlockEntityTickEvent,
    BlockMetadata, BlockPart, BreakBlockEvent, ClientHost, CloneItemStackEvent, Compound,
    EntityRef, EquipmentSlot, Flow, GameMode, HasAnalogOutputEvent, Hooks, Host, HostBlockStates,
    HostSide, InteractionResult, ItemBarEvent, ItemPart, ItemStack, LevelHost, LevelRandomHost,
    LivingBreatheEvent, NeighbourUpdate, OnBlockPlacedByEvent,     PlayerRef, PlayerTickPreEvent, Registrar, RegistrationContext,
    ServerHost, SetPlacedByEvent, SoundSource, StackResult, Tag, UseWithoutItemEvent,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// A placed backtank's air (`BacktankBlockEntity.write`).
const AIR_KEY: &str = "Air";
/// A placed backtank's wait before its next fill (`BacktankBlockEntity.write`).
const TIMER_KEY: &str = "Timer";
/// A backtank item's air, under Create's own key (`AllDataComponents.BACKTANK_AIR`), which
/// Create reads and writes for every item in `#create:pressurized_air_sources`.
const ITEM_AIR_KEY: &str = "create:backtank_air";
const CAP_KEY: &str = "CapacityEnchantment";
const SAVED_COMPONENTS_KEY: &str = "SavedComponents";
const SAVED_DAMAGE_KEY: &str = "SavedDamage";
const MAX_AIR_SUPPLY: i32 = 300;
const BAR_COLOR: u32 = 0xEFEFEF;

const BACKTANK_IDS: [&str; 5] = [
    "creategoggles:chainmail_backtank",
    "creategoggles:diamond_backtank",
    "creategoggles:golden_backtank",
    "creategoggles:iron_backtank",
    "creategoggles:leather_backtank",
];

const PLACEABLE_TO_BACKTANK: [(&str, &str); 5] = [
    ("creategoggles:chainmail_backtank_placeable", "creategoggles:chainmail_backtank"),
    ("creategoggles:diamond_backtank_placeable", "creategoggles:diamond_backtank"),
    ("creategoggles:golden_backtank_placeable", "creategoggles:golden_backtank"),
    ("creategoggles:iron_backtank_placeable", "creategoggles:iron_backtank"),
    ("creategoggles:leather_backtank_placeable", "creategoggles:leather_backtank"),
];

const GOGGLE_HELMET_IDS: [&str; 10] = [
    "creategoggles:goggle_cardboard_helmet",
    "creategoggles:goggle_chainmail_helmet",
    "creategoggles:goggle_diamond_helmet",
    "creategoggles:goggle_diving_helmet",
    "creategoggles:goggle_golden_helmet",
    "creategoggles:goggle_iron_helmet",
    "creategoggles:goggle_leather_helmet",
    "creategoggles:goggle_netherite_diving_helmet",
    "creategoggles:goggle_netherite_helmet",
    "creategoggles:goggle_turtle_helmet",
];

const PRESERVED_COMPONENTS: [&str; 6] = [
    "minecraft:enchantments",
    "minecraft:trim",
    "minecraft:dyed_color",
    "minecraft:custom_name",
    "minecraft:repair_cost",
    "minecraft:unbreakable",
];

#[derive(Clone)]
struct SavedBacktankState {
    item_key: mod_api::ItemKey,
    air: i32,
    damage: Option<u32>,
    components: Compound,
}

thread_local! {
    /// Backtanks currently being broken so `block_drops` can attach air, damage, and components.
    static BREAKING: RefCell<HashMap<(String, [i32; 3]), SavedBacktankState>> = RefCell::new(HashMap::new());
    /// Player entity IDs whose diving helmet grants water breathing on this tick.
    static BREATHING: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    /// Players this port made immune to fire (`full_netherite`).
    static FIRE_GRANTS: RefCell<HashMap<u128, EntityRef>> = RefCell::new(HashMap::new());
    /// The local player, while this port predicts their fire immunity.
    static CLIENT_FIRE_GRANT: Cell<Option<EntityRef>> = const { Cell::new(None) };
}

fn stack_air(stack: &ItemStack) -> i32 {
    match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        // Backtanks from before the shared key kept it as `Air`.
        Some(Tag::Compound(c)) => match c
            .get(&ITEM_AIR_KEY.into())
            .or_else(|| c.get(&AIR_KEY.into()))
        {
            Some(Tag::Int(v)) => (*v).max(0),
            _ => 0,
        },
        _ => 0,
    }
}

fn stack_cap_level(stack: &ItemStack) -> i32 {
    let ench = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:enchantments".into()));
    match ench {
        Some(Tag::Compound(c)) => {
            let levels = match c.get(&"levels".into()) {
                Some(Tag::Compound(inner)) => inner,
                _ => c,
            };
            match levels.get(&"create:capacity".into()) {
                Some(Tag::Int(v)) => (*v).max(0),
                _ => 0,
            }
        }
        _ => 0,
    }
}

fn set_stack_air(stack: &mut ItemStack, air: i32) {
    let mut custom = match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert(ITEM_AIR_KEY.into(), Tag::Int(air.max(0)));
    custom.remove(&AIR_KEY.into());
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = stack.apply_components(&patch);
}

fn extract_preserved_components(stack: &ItemStack) -> (Compound, Option<u32>) {
    let mut saved = Compound::new();
    if let Some(comps) = stack.components() {
        let nbt = comps.as_nbt();
        for key in PRESERVED_COMPONENTS {
            if let Some(val) = nbt.get(&key.into()) {
                saved.insert(key.into(), val.clone());
            }
        }
    }
    (saved, stack.damage_component())
}

fn save_stack_to_nbt(stack: &ItemStack) -> Compound {
    let air = stack_air(stack);
    let cap = stack_cap_level(stack);
    let (saved_comps, damage) = extract_preserved_components(stack);
    let mut out = Compound::from([
        (AIR_KEY.into(), Tag::Int(air)),
        (CAP_KEY.into(), Tag::Int(cap)),
    ]);
    if !saved_comps.is_empty() {
        out.insert(SAVED_COMPONENTS_KEY.into(), Tag::Compound(saved_comps));
    }
    if let Some(dmg) = damage {
        out.insert(SAVED_DAMAGE_KEY.into(), Tag::Int(dmg as i32));
    }
    out
}

fn read_saved_from_nbt(item_key: mod_api::ItemKey, data: &Compound) -> SavedBacktankState {
    let air = match data.get(&AIR_KEY.into()) {
        Some(Tag::Int(a)) => (*a).max(0),
        _ => 0,
    };
    let damage = match data.get(&SAVED_DAMAGE_KEY.into()) {
        Some(Tag::Int(d)) if *d >= 0 => Some(*d as u32),
        _ => None,
    };
    let components = match data.get(&SAVED_COMPONENTS_KEY.into()) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    SavedBacktankState {
        item_key,
        air,
        damage,
        components,
    }
}

fn restore_saved_to_stack(stack: &mut ItemStack, saved: &SavedBacktankState) {
    if !saved.components.is_empty() {
        let _ = stack.apply_components(&saved.components);
    }
    if let Some(dmg) = saved.damage {
        stack.set_damage(dmg);
    }
    set_stack_air(stack, saved.air);
}

fn copy_helmet_components_without_goggle_trim(src: &ItemStack, dst: &mut ItemStack, strip_trim: bool) {
    if let Some(comps) = src.components() {
        let mut patch = Compound::new();
        for (k, v) in comps.as_nbt() {
            if strip_trim && k.to_string_lossy() == "minecraft:trim" {
                continue;
            }
            patch.insert(k.clone(), v.clone());
        }
        if !patch.is_empty() {
            let _ = dst.apply_components(&patch);
        }
    }
    if let Some(dmg) = src.damage_component() {
        dst.set_damage(dmg);
    }
}

const ARMOR_SLOTS: [EquipmentSlot; 4] = [
    EquipmentSlot::Head,
    EquipmentSlot::Chest,
    EquipmentSlot::Legs,
    EquipmentSlot::Feet,
];

/// `#create:pressurized_air_sources`, which this port's data pack adds its backtanks to.
fn is_air_source(host: &dyn Host, stack: &ItemStack) -> bool {
    mod_api::Identifier::parse("create:pressurized_air_sources")
        .ok()
        .and_then(|id| host.tags().key(&id))
        .is_some_and(|tag| host.tags().is_in_tag(stack.item(), tag.typed()) == Some(true))
}

/// `stack.has(DataComponents.FIRE_RESISTANT)`: its own `minecraft:damage_resistant`, else its
/// item's default one, resists fire.
fn is_fire_resistant(host: &dyn Host, stack: &ItemStack) -> bool {
    const ID: &str = "minecraft:damage_resistant";
    let own = stack.components().map(|c| c.as_nbt());
    if own.is_some_and(|c| c.contains_key(&format!("!{ID}").as_str().into())) {
        return false;
    }
    let component = own
        .and_then(|c| c.get(&ID.into()).cloned())
        .or_else(|| host.item_default_component(stack.item(), ID));
    matches!(component, Some(Tag::Compound(c)) if matches!(
        c.get(&"types".into()),
        Some(Tag::String(t)) if t.to_string_lossy() == "#minecraft:is_fire"
    ))
}

fn worn(host: &dyn Host, player: PlayerRef, slot: EquipmentSlot) -> Option<ItemStack> {
    host.living(player.entity())?
        .with_equipment(host, slot, |s| s.project())
        .flatten()
}

/// The worn tanks, in armour order (`BacktankUtil`'s supplier).
fn worn_tanks(host: &dyn Host, player: PlayerRef) -> Vec<engine::Tank> {
    ARMOR_SLOTS
        .iter()
        .enumerate()
        .filter_map(|(slot, &s)| {
            let stack = worn(host, player, s)?;
            is_air_source(host, &stack).then(|| engine::Tank {
                slot,
                air: stack_air(&stack).min(engine::max_air(stack_cap_level(&stack))),
                fire_resistant: is_fire_resistant(host, &stack),
            })
        })
        .collect()
}

/// `BacktankUtil.consumeAir` on the tank in armour slot `slot`; false when it could not be written.
fn consume_air(host: &mut dyn ServerHost, player: PlayerRef, slot: usize, amount: i32) -> bool {
    let (Some(mut stack), Some(living)) = (
        worn(&*host, player, ARMOR_SLOTS[slot]),
        host.living(player.entity()),
    ) else {
        return false;
    };
    let max = engine::max_air(stack_cap_level(&stack));
    let before = stack_air(&stack).min(max);
    let after = (before - amount).max(0);
    set_stack_air(&mut stack, after);
    if living.set_equipment(host, ARMOR_SLOTS[slot], Some(stack)).is_err() {
        return false;
    }
    for warning in engine::warnings(before, after, max) {
        warn_air(host, player, warning);
    }
    true
}

/// `BacktankUtil.sendWarning`: two sounds and a subtitle.
fn warn_air(host: &mut dyn ServerHost, player: PlayerRef, warning: engine::Warning) {
    if let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host)) {
        for (sound, source, volume, pitch) in [
            ("minecraft:block.note_block.bass", SoundSource::Players, 1.0, 0.625),
            ("create:steam", SoundSource::Neutral, 0.5, 0.5),
        ] {
            level.play_sound(host, sound, at, source, volume, pitch, None);
        }
    }
    let Some(name) = player.name(&*host).map(str::to_owned) else {
        return;
    };
    let commands = host.commands();
    commands.run_command(&format!("title {name} times 10 40 10"));
    commands.run_command(&format!(
        "title {name} subtitle {{\"text\":\"\u{26A0} \",\"color\":\"{}\",\"extra\":[{{\"translate\":\"{}\",\"color\":\"gray\"}}]}}",
        warning.color(),
        warning.key()
    ));
    commands.run_command(&format!("title {name} title \"\""));
}

/// `DivingHelmetItem.breatheUnderwater` for this port's own diving helmets: whether the helmet
/// gives breath this tick, a second's air taken from the emptiest worn tank. Create's helmets
/// are Create's to handle, with this port's backtanks among their tanks by tag.
fn breathe(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let Some(head) = worn(&*host, player, EquipmentSlot::Head) else {
        return false;
    };
    if !head.item().id(&*host).is_some_and(is_addon_diving_helmet) {
        return false;
    }
    let entity = player.entity();
    let eye_in_water = entity
        .eye_fluid(&*host)
        .flatten()
        .is_some_and(|f| f == "minecraft:water" || f == "minecraft:flowing_water");
    let water_breathing = host.effect_key("minecraft:water_breathing").is_some_and(|e| {
        host.living(entity)
            .is_some_and(|living| living.effect(&*host, e).is_some())
    });
    let invulnerable = matches!(
        player.game_mode(&*host),
        Some(GameMode::Creative | GameMode::Spectator)
    );
    let now = player
        .level(&*host)
        .and_then(|l| l.game_time(&*host))
        .unwrap_or(0);
    let breath = engine::breathe(
        is_fire_resistant(&*host, &head),
        entity.is_in_lava(&*host).unwrap_or(false),
        !eye_in_water || water_breathing || invulnerable,
        &worn_tanks(&*host, player),
        now,
    );
    if let Some(slot) = breath.consume
        && !consume_air(host, player, slot, 1)
    {
        return false;
    }
    breath.refill
}

/// `NetheriteDivingHandler` for this port's netherite diving helmet, a `DivingHelmetItem` like
/// Create's own: with a fire-resistant tank holding air and fire-resistant leggings and boots,
/// the wearer is immune to fire. Create grants it for its own helmet only.
fn full_netherite(host: &dyn Host, player: PlayerRef) -> bool {
    let resists = |slot| worn(host, player, slot).filter(|s| is_fire_resistant(host, s));
    resists(EquipmentSlot::Head)
        .is_some_and(|s| s.item().id(host).is_some_and(is_addon_diving_helmet))
        && resists(EquipmentSlot::Chest).is_some_and(|s| is_air_source(host, &s) && stack_air(&s) > 0)
        && resists(EquipmentSlot::Legs).is_some()
        && resists(EquipmentSlot::Feet).is_some()
}

struct BacktankPart;

#[mod_api::sunrise_part]
impl ItemPart for BacktankPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        if let Some(be) = host.block_entity(event.level, event.pos) {
            let _ = be.merge_data(host, save_stack_to_nbt(&event.stack));
        }
    }

    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let max = engine::max_air(stack_cap_level(event.stack));
        let air = stack_air(event.stack).clamp(0, max);
        let width = (13.0 * (air as f32 / max as f32)).round() as i32;
        *event.bar = Some((width, BAR_COLOR));
    }
}

#[mod_api::sunrise_part]
impl BlockPart for BacktankPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else {
            return;
        };
        if let Some(be) = host.block_entity(event.level, event.pos) {
            let _ = be.merge_data(host, save_stack_to_nbt(stack));
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let state = level.block_state(&*host, click.pos)?;
        let block_id = state.block().id(&*host)?.to_owned();
        if !is_addon_backtank(&block_id) {
            return None;
        }
        let player = host.player(click.player)?;
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            return None;
        }
        let living = host.living(player.entity())?;
        let item_key = host.item_key(&mod_api::Identifier::parse(&block_id).ok()?)?;
        let saved = host
            .block_entity(level, click.pos)
            .and_then(|be| be.data(&*host))
            .map(|d| read_saved_from_nbt(item_key, &d))
            .unwrap_or(SavedBacktankState {
                item_key,
                air: 0,
                damage: None,
                components: Compound::new(),
            });
        if living
            .with_equipment(&*host, EquipmentSlot::Chest, |_| ())
            .is_some()
        {
            return None;
        }
        let mut stack = ItemStack::new(item_key, 1)?;
        restore_saved_to_stack(&mut stack, &saved);
        if living.set_equipment(host, EquipmentSlot::Chest, Some(stack)).is_err() {
            return None;
        }
        let _ = level.destroy_block(host, click.pos, false, None, Some(player.entity()), false);
        level.play_sound(
            host,
            "minecraft:item.armor.equip_iron",
            [
                f64::from(click.pos[0]) + 0.5,
                f64::from(click.pos[1]) + 0.5,
                f64::from(click.pos[2]) + 0.5,
            ],
            SoundSource::Blocks,
            0.8,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }

    /// `BacktankBlock.getCloneItemStack`: the picked item keeps the tank's air and components.
    fn clone_item_stack(
        &self,
        host: &dyn Host,
        event: &mut CloneItemStackEvent<'_>,
    ) -> Option<ItemStack> {
        if !event.include_data {
            return None;
        }
        let id = mod_api::Identifier::parse(event.state.block().id(host)?).ok()?;
        let item_key = host.item_key(&id)?;
        let level = host.level(event.dimension.key().id())?;
        let data = host
            .block_entity(level, [event.pos.x, event.pos.y, event.pos.z])?
            .data(host)?;
        let mut stack = ItemStack::new(item_key, 1)?;
        restore_saved_to_stack(&mut stack, &read_saved_from_nbt(item_key, &data));
        Some(stack)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `BacktankBlock.getAnalogOutputSignal`.
    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(data) = level
            .block_entity(pos)
            .and_then(|be| level.block_entity_data(be))
        else {
            return;
        };
        event.output = engine::comparator_signal(
            nbt_int(&data, AIR_KEY),
            engine::max_air(nbt_int(&data, CAP_KEY)),
        );
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for BacktankPart {
    /// Create's `BacktankRenderer`, which upstream reuses: the copper backtank's shaft turning at
    /// the backtank's speed, and its cogs on the back, turned to its facing (as modelled, north),
    /// spinning about their own axis (x, through 6.5 and 11 sixteenths) at a quarter of its speed
    /// in degrees a tick.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let pos = event.pos;
        let rpm = create_kinetics::client_rpm(host, pos);
        let facing = create_kinetics::state_facing(host, event.state).unwrap_or(mod_api::Direction::North);
        let draw = &mut *event.draw;
        let shaft = create_kinetics::draw_create_partial(
            host,
            draw,
            pos,
            "part_copper_backtank_shaft",
            mod_api::Direction::Up,
            create_kinetics::TurnAxis::Y,
            false,
            rpm,
        );
        let (axis, pivot) = backtank_cog_axis(facing);
        draw.spin(axis, pivot, rpm / 4.0, 0.0);
        let cogs = create_kinetics::draw_state(
            host,
            draw,
            &format!(
                "create:part_copper_backtank_cogs[facing={}]",
                create_kinetics::direction_name(facing)
            ),
            pos,
        );
        draw.still();
        if shaft || cogs {
            create_kinetics::keep_unless_flashing(draw, pos);
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((state, pos, level, air, timer, cap)) = event.subject.with_view(|v| {
            let nbt = v.nbt();
            let [air, timer, cap] = [AIR_KEY, TIMER_KEY, CAP_KEY].map(|key| nbt_int(nbt, key));
            (v.state(), v.position(), v.level(), air, timer, cap)
        }) else {
            return;
        };
        let (waterlogged, rpm) = {
            let host = event.subject.host();
            let facts = host.block_states();
            let wl = state.property(&facts, "waterlogged").ok().flatten() == Some("true");
            let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, pos);
            (wl, rpm)
        };
        let Some((next, wait)) = fill_tick(air, timer, cap, rpm, waterlogged) else {
            return;
        };
        event.subject.with_view(|mut v| {
            v.set_nbt(AIR_KEY.into(), Some(Tag::Int(next)));
            v.set_nbt(TIMER_KEY.into(), Some(Tag::Int(wait)));
        });
        // `updateNeighbourForOutputSignal`, only when the signal moved.
        let max = engine::max_air(cap);
        if engine::comparator_signal(air, max) != engine::comparator_signal(next, max) {
            let host = event.subject.host();
            let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
        }
    }
}

struct LegacyPlaceablePart;

#[mod_api::sunrise_part]
impl ItemPart for LegacyPlaceablePart {
    fn use_on(&self, host: HostSide, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(id) = event.stack.item().id(&*host).map(str::to_owned) else {
            return None;
        };
        let target_id = canonical_backtank_id(&id)?;
        let player = host.player(event.player)?;
        let level = player.entity().level(&*host)?;
        let place_pos = [
            event.pos[0] + event.face[0],
            event.pos[1] + event.face[1],
            event.pos[2] + event.face[2],
        ];
        let Some(existing) = level.block_state(&*host, place_pos) else {
            return None;
        };
        let existing_id = existing.block().id(&*host).unwrap_or("");
        if existing_id != "minecraft:air" && existing_id != "minecraft:water" {
            return None;
        }
        let bk = host.block_key(target_id)?;
        let facts = host.block_states();
        let mut block_state = facts.default_state(bk).ok()?;
        if existing_id == "minecraft:water" {
            if let Ok(ws) = block_state.with(&facts, "waterlogged", "true") {
                block_state = ws;
            }
        }
        let _ = level.set_block(
            host,
            place_pos,
            block_state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
        if let Some(be) = host.block_entity(level, place_pos) {
            let _ = be.merge_data(host, save_stack_to_nbt(event.stack));
        }
        if player.is_creative(&*host) != Some(true)
            && let Some(living) = host.living(player.entity())
        {
            let next = event.stack.clone().shrink(1);
            let _ = living.set_hand_item(host, event.hand, next);
        }
        Some(InteractionResult::Success)
    }
}

#[derive(Default)]
struct CreateGoggles;

/// The backtank cogs' axis and a point on it, for a backtank facing `facing`: modelled facing north
/// about x through (6.5, 11) sixteenths, turned a quarter clockwise (seen from above) per step
/// from north, as Create's `BacktankRenderer` turns them.
fn backtank_cog_axis(facing: mod_api::Direction) -> ([f32; 3], [f32; 3]) {
    let turns = match facing {
        mod_api::Direction::East => 1,
        mod_api::Direction::South => 2,
        mod_api::Direction::West => 3,
        _ => 0,
    };
    let turn = |v: [f32; 2]| (0..turns).fold(v, |[x, z], _| [-z, x]);
    let [ax, az] = turn([1.0, 0.0]);
    let [px, pz] = turn([0.0, 11.0 / 16.0 - 0.5]);
    ([ax, 0.0, az], [px + 0.5, 6.5 / 16.0, pz + 0.5])
}

/// Whether `stack` has the goggle trim (`IGoggleHelmet.isGoggleHelmet`).
fn has_goggle_trim(stack: &ItemStack) -> bool {
    stack.components().is_some_and(|components| has_goggle_trim_component(components.as_nbt()))
}

/// The pattern and the material must both be this mod's, as upstream asks: the goggle template
/// used with a gold ingot is only a decoration.
fn has_goggle_trim_component(components: &Compound) -> bool {
    let Some(Tag::Compound(trim)) = components.get(&"minecraft:trim".into()) else {
        return false;
    };
    let named = |key: &str, inline: &str, id: &str| match trim.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string_lossy() == id,
        Some(Tag::Compound(c)) => {
            matches!(c.get(&inline.into()), Some(Tag::String(s)) if s.to_string_lossy() == id)
        }
        _ => false,
    };
    named("pattern", "asset_id", engine::GOGGLE_TRIM_PATTERN)
        && (named("material", "asset_name", engine::GOGGLE_TRIM_MATERIAL)
            || named("material", "asset_name", "goggle_material"))
}

fn nbt_int(data: &Compound, key: &str) -> i32 {
    match data.get(&key.into()) {
        Some(Tag::Int(v)) => (*v).max(0),
        _ => 0,
    }
}

#[mod_api::sunrise_mod]
impl Hooks for CreateGoggles {
    /// The blocks and items the port adds to Create's tags.
    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        create_tags::contribute(event.files);
    }

    /// Upstream's trim material names Create's goggles as its ingredient; since 1.21.5 the item
    /// names its material instead, and the smithing table makes no trim without it.
    fn modify_default_components(
        &self,
        _context: &dyn mod_api::DataLoadContext,
        event: &mut mod_api::ModifyDefaultComponentsEvent<'_>,
    ) {
        if event.item == "create:goggles" {
            event.components.insert(
                "minecraft:provides_trim_material".into(),
                engine::GOGGLE_TRIM_MATERIAL.into(),
            );
        }
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        #[cfg(not(test))]
        {
            use create::api::goggles::{add_is_wearing_predicate, add_wearing_item};
            for helmet in GOGGLE_HELMET_IDS {
                add_wearing_item(helmet).expect("addon helmet id is valid");
            }
            add_is_wearing_predicate(|query| query.head().is_some_and(|head| has_goggle_trim(&head)));
        }
        placement::register(r);
        for block_id in BACKTANK_IDS {
            let ik = r.item_key(block_id);
            r.item_part(ik, BacktankPart);
        }
        for (legacy_item, _) in PLACEABLE_TO_BACKTANK {
            let ik = r.item_key(legacy_item);
            r.item_part(ik, LegacyPlaceablePart);
        }
        let be = r
            .block_entity_type("goggle_backtank")
            .blocks(&BACKTANK_IDS)
            .build();
        let _ = r.block_entity_part(&be, BacktankPart);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{KineticPart, register_part};
            for block_id in BACKTANK_IDS {
                let _ = register_part(r, block_id, &be, |_| {
                    Some(KineticPart::half(mod_api::Direction::Up).with_impact(4.0))
                });
            }
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        if player.is_creative(&*host) == Some(true) {
            return Flow::Continue;
        }
        let Some(level) = player.entity().level(&*host) else {
            return Flow::Continue;
        };
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return Flow::Continue;
        };
        let pos = event.pos;
        let Some(block_id) = level
            .block_state(&*host, pos)
            .and_then(|s| s.block().id(&*host).map(str::to_owned))
        else {
            return Flow::Continue;
        };
        if !is_addon_backtank(&block_id) {
            return Flow::Continue;
        }
        let Some(ident) = mod_api::Identifier::parse(&block_id).ok() else {
            return Flow::Continue;
        };
        let Some(item_key) = host.item_key(&ident) else {
            return Flow::Continue;
        };
        if let Some(saved) = host
            .block_entity(level, pos)
            .and_then(|be| be.data(&*host))
            .map(|d| read_saved_from_nbt(item_key, &d))
        {
            BREAKING.with_borrow_mut(|m| m.insert((dim, pos), saved));
        }
        Flow::Continue
    }

    fn block_drops(&self, _host: &dyn mod_api::LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(saved) = BREAKING.with_borrow_mut(|m| m.remove(&(dim, pos))) else {
            return Flow::Continue;
        };
        for i in 0..event.drops.len() {
            if let Some(mut drop) = event.drops.get_mut(i)
                && let Some(mut stack) = drop.stack().and_then(|s| s.project())
                && stack.item() == saved.item_key
            {
                restore_saved_to_stack(&mut stack, &saved);
                let _ = drop.set_stack(stack);
            }
        }
        Flow::Continue
    }

    fn player_tick_pre(&self, host: HostSide, event: &mut PlayerTickPreEvent) {
        let player = event.player;
        let entity = player.entity();
        let host = match host {
            HostSide::Server(host) => host,
            HostSide::Client(host) => {
                if host.local_player() != Some(player) {
                    return;
                }
                let granted = CLIENT_FIRE_GRANT.get() == Some(entity);
                if full_netherite(host, player) {
                    if (granted || entity.fire_immune(host) != Some(true))
                        && entity.set_client_fire_immunity(host, true)
                    {
                        CLIENT_FIRE_GRANT.set(Some(entity));
                    }
                } else if CLIENT_FIRE_GRANT.take() == Some(entity) {
                    entity.set_client_fire_immunity(host, false);
                }
                return;
            }
        };
        let id = entity.id();
        let breathes = breathe(host, player);
        BREATHING.with_borrow_mut(|b| {
            b.retain(|e| *e != id);
            if breathes {
                b.push(id);
            }
        });

        let uuid = player.uuid();
        if full_netherite(&*host, player) {
            let granted = FIRE_GRANTS.with_borrow(|g| g.get(&uuid) == Some(&entity));
            if (granted || entity.fire_immune(&*host) != Some(true))
                && entity.set_fire_immunity(host, true)
            {
                FIRE_GRANTS.with_borrow_mut(|g| g.insert(uuid, entity));
            }
        } else if FIRE_GRANTS.with_borrow_mut(|g| g.remove(&uuid)) == Some(entity) {
            entity.set_fire_immunity(host, false);
        }
    }

    fn player_logged_out(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut mod_api::PlayerLoggedOutEvent<'_>,
    ) {
        FIRE_GRANTS.with_borrow_mut(|g| g.remove(&event.player));
    }

    fn living_breathe(&self, _host: &mut dyn ServerHost, event: &mut LivingBreatheEvent) {
        let eid = event.entity.entity().id();
        let granted = BREATHING.with_borrow_mut(|b| {
            let pos = b.iter().position(|e| *e == eid);
            pos.map(|i| b.swap_remove(i)).is_some()
        });
        if granted {
            event.can_breathe = true;
            event.refill = MAX_AIR_SUPPLY;
        }
    }

    fn anvil_update(&self, host: HostSide, event: &mut mod_api::AnvilUpdateEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(right) = event.inputs.right else {
            return Flow::Continue;
        };
        if right.item().id(&*host) != Some("creategoggles:modifier_remover") {
            return Flow::Continue;
        }
        let left = event.inputs.left;
        let Some(left_id) = left.item().id(&*host) else {
            return Flow::Continue;
        };
        let result_stack = if let Some(base_id) = goggle_helmet_base(left_id) {
            let Some(ident) = mod_api::Identifier::parse(base_id).ok() else {
                return Flow::Continue;
            };
            let Some(ik) = host.item_key(&ident) else {
                return Flow::Continue;
            };
            let Some(mut out) = ItemStack::new(ik, 1) else {
                return Flow::Continue;
            };
            copy_helmet_components_without_goggle_trim(left, &mut out, false);
            Some(out)
        } else if has_goggle_trim(left) {
            let mut out = left.clone();
            let _ = out.apply_components(&Compound::from([(
                "!minecraft:trim".into(),
                Tag::Compound(Compound::new()),
            )]));
            Some(out)
        } else {
            None
        };
        if let Some(out) = result_stack {
            event.edits.output = StackResult::Set(Some(out));
            event.edits.xp_cost = 1;
            event.edits.material_cost = 1;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_goggle_trim_needs_its_pattern_and_its_material() {
        let trim = |pattern: &str, material: &str| {
            Compound::from([(
                "minecraft:trim".into(),
                Tag::Compound(Compound::from([
                    ("pattern".into(), Tag::String(pattern.into())),
                    ("material".into(), Tag::String(material.into())),
                ])),
            )])
        };
        let goggles = |c: &Compound| has_goggle_trim_component(c);
        assert!(goggles(&trim("creategoggles:goggle", "creategoggles:goggle_material")));
        assert!(!goggles(&trim("creategoggles:goggle", "minecraft:gold")));
        assert!(!goggles(&trim("minecraft:sentry", "creategoggles:goggle_material")));
        assert!(!goggles(&Compound::new()));

        let inline = |key: &str, id: &str| {
            Tag::Compound(Compound::from([(key.into(), Tag::String(id.into()))]))
        };
        assert!(goggles(&Compound::from([(
            "minecraft:trim".into(),
            Tag::Compound(Compound::from([
                ("pattern".into(), inline("asset_id", "creategoggles:goggle")),
                ("material".into(), inline("asset_name", "goggle_material")),
            ])),
        )])));
    }

    #[test]
    fn create_goggles_are_the_goggle_trims_material() {
        // The recipe's addition must provide the material the predicate asks for.
        let read = |path: &str| -> mod_api::serde_json::Value {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
            mod_api::serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let recipe = read("data/creategoggles/recipe/goggle_armor_trimming_c.json");
        assert_eq!(recipe["addition"], "create:goggles");
        assert_eq!(recipe["pattern"], engine::GOGGLE_TRIM_PATTERN);
        read("data/creategoggles/trim_material/goggle_material.json");
        assert_eq!(engine::GOGGLE_TRIM_MATERIAL, "creategoggles:goggle_material");
    }

    #[test]
    fn backtank_cogs_turn_about_x_facing_north_and_z_facing_east() {
        let (axis, pivot) = backtank_cog_axis(mod_api::Direction::North);
        assert_eq!(axis, [1.0, 0.0, 0.0]);
        assert_eq!(pivot, [0.5, 6.5 / 16.0, 11.0 / 16.0]);
        let (axis, pivot) = backtank_cog_axis(mod_api::Direction::East);
        assert_eq!(axis, [0.0, 0.0, 1.0]);
        assert_eq!(pivot, [0.5 - (11.0 / 16.0 - 0.5), 6.5 / 16.0, 0.5]);
    }

    #[test]
    fn backtank_block_definitions_are_wearable_shaped_chestplates() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/creategoggles/sunrise/block");
        for name in [
            "leather_backtank",
            "chainmail_backtank",
            "iron_backtank",
            "golden_backtank",
            "diamond_backtank",
        ] {
            let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(
                &std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap(),
            )
            .unwrap();
            assert_eq!(v["item"], true, "{name}");
            assert_eq!(v["components"]["minecraft:max_stack_size"], 1, "{name}");
            assert_eq!(v["components"]["minecraft:equippable"]["slot"], "chest", "{name}");
            assert!(v.get("shapes").is_some(), "{name} missing shapes");
        }
    }

    #[test]
    fn goggle_helmets_have_material_specific_templates() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/creategoggles/sunrise/item");
        let expected = [
            ("goggle_leather_helmet", "minecraft:leather_helmet"),
            ("goggle_chainmail_helmet", "minecraft:chainmail_helmet"),
            ("goggle_iron_helmet", "minecraft:iron_helmet"),
            ("goggle_golden_helmet", "minecraft:golden_helmet"),
            ("goggle_diamond_helmet", "minecraft:diamond_helmet"),
            ("goggle_netherite_helmet", "minecraft:netherite_helmet"),
            ("goggle_turtle_helmet", "minecraft:turtle_helmet"),
            ("goggle_diving_helmet", "minecraft:copper_helmet"),
            ("goggle_netherite_diving_helmet", "minecraft:netherite_helmet"),
            ("goggle_cardboard_helmet", "minecraft:leather_helmet"),
        ];
        for (item, template) in expected {
            let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(
                &std::fs::read_to_string(dir.join(format!("{item}.json"))).unwrap(),
            )
            .unwrap();
            assert_eq!(v["template"], template, "{item}");
        }
    }

    /// Create reads a tank's air from `create:backtank_air` for every item in its tag; upstream's
    /// jar puts exactly the five backtanks there.
    #[test]
    fn worn_backtanks_share_their_air_with_create() {
        use mod_api::testing::FakeHost;
        let mut host = FakeHost::new();
        let id = mod_api::Identifier::parse("creategoggles:iron_backtank").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        let key = mod_api::prelude::ItemsHost::item_key(&host, &id).unwrap();
        let custom = |stack: &ItemStack| match stack
            .components()
            .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()).cloned())
        {
            Some(Tag::Compound(c)) => c,
            _ => Compound::new(),
        };

        let mut stack = ItemStack::new(key, 1).unwrap();
        set_stack_air(&mut stack, 640);
        assert_eq!(custom(&stack).get(&"create:backtank_air".into()), Some(&Tag::Int(640)));

        // A backtank saved before the shared key keeps its air, and moves to it.
        let mut old = ItemStack::new(key, 1).unwrap();
        let data = Compound::from([("Air".into(), Tag::Int(300))]);
        old.apply_components(&Compound::from([(
            "minecraft:custom_data".into(),
            Tag::Compound(data),
        )]))
        .unwrap();
        assert_eq!(stack_air(&old), 300);
        set_stack_air(&mut old, 299);
        assert_eq!(stack_air(&old), 299);
        assert_eq!(custom(&old).get(&"Air".into()), None);

        let tag: mod_api::serde_json::Value = mod_api::serde_json::from_str(include_str!(
            "../data/creategoggles/tags/item/create/pressurized_air_sources.json"
        ))
        .unwrap();
        assert_eq!(tag["values"], mod_api::serde_json::json!(BACKTANK_IDS));
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("creategoggles", Box::new(CreateGoggles))]
    }

    /// The game refuses to start over a part attached to one block twice, which
    /// `cargo sunrise-mod check` does not see: a block entity part is its blocks' part too.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
