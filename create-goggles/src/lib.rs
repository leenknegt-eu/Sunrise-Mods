//! Create Goggles native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Wearing any Create Goggles helmet — or any helmet trimmed with `creategoggles:goggle` —
//! renders a Create-style kinetic HUD overlay right of the crosshair when looking at a `create:*`
//! kinetic block, and also shows the live readout on empty-handed right-click.
//! Crafted `*_backtank` items are both wearable chestplates and placeable kinetic blocks that
//! preserve air, enchantments (including `create:capacity`), durability, trims, and dye colors.

mod create_kinetics;
mod engine;
mod placement;

use engine::{
    HudLabels, backtank_kind, canonical_backtank_id, diving_helmet_kind, goggle_helmet_base,
    is_addon_backtank, is_addon_goggle_helmet, is_goggle_helmet, is_goggle_trim,
    kinetic_tooltip_lines, next_backtank_air,
};
use mod_api::{
    self, ArmorHurtEvent, BlockDropsEvent, BlockEntityPart, BlockEntityTickEvent, BlockMetadata,
    BlockPart, BreakBlockEvent, ClientHost, Compound, CrosshairTarget, DamageItemEvent, DrawContext,
    EquipmentSlot, Flow, GameMode, GuiLayerPlacement, Hand, Hooks, HostBlockStates, HostSide,
    InteractionResult, ItemBarEvent, ItemPart, ItemStack, LivingBreatheEvent,
    OnBlockPlacedByEvent, PlayerRef, PlayerTickPreEvent, RegisterGuiLayersEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, ServerHost, SetPlacedByEvent, SoundSource,
    StackResult, Tag, Text, UseWithoutItemEvent,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

const AIR_KEY: &str = "Air";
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
    /// Block currently hovered for fade-in animation `(pos, start_game_time)`.
    static HOVER: Cell<Option<([i32; 3], i64)>> = const { Cell::new(None) };
    /// Backtanks currently being broken so `block_drops` can attach air, damage, and components.
    static BREAKING: RefCell<HashMap<(String, [i32; 3]), SavedBacktankState>> = RefCell::new(HashMap::new());
    /// Player entity IDs whose diving helmet grants water breathing on this tick.
    static BREATHING: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn stack_air(stack: &ItemStack) -> i32 {
    match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => match c.get(&AIR_KEY.into()) {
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
    custom.insert(AIR_KEY.into(), Tag::Int(air.max(0)));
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

/// Consume `amount` air from the first worn backtank (`creategoggles:*_backtank` or `create:*_backtank`
/// if `allow_create_backtank` is true) that has enough air (or any air if `partial_ok`).
fn consume_worn_backtank_air(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    amount: i32,
    allow_create_backtank: bool,
    require_fire_resistant: bool,
) -> bool {
    if amount <= 0 {
        return true;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    const ARMOR_SLOTS: [EquipmentSlot; 4] = [
        EquipmentSlot::Head,
        EquipmentSlot::Chest,
        EquipmentSlot::Legs,
        EquipmentSlot::Feet,
    ];
    for slot in ARMOR_SLOTS {
        let Some(mut stack) = living
            .with_equipment(&*host, slot, |s| s.project())
            .flatten()
        else {
            continue;
        };
        let Some(id) = stack.item().id(&*host) else {
            continue;
        };
        let Some(fire_resistant) = backtank_kind(id) else {
            continue;
        };
        if !allow_create_backtank && !is_addon_backtank(id) {
            continue;
        }
        if require_fire_resistant && !fire_resistant {
            continue;
        }
        let air = stack_air(&stack);
        if air < amount {
            continue;
        }
        set_stack_air(&mut stack, air - amount);
        if living.set_equipment(host, slot, Some(stack)).is_ok() {
            return true;
        }
    }
    false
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

    fn damage_item(&self, host: &mut dyn ServerHost, event: &mut DamageItemEvent<'_>) -> Flow {
        if event.amount <= 0 {
            return Flow::Continue;
        }
        let Some(entity) = event.entity else {
            return Flow::Continue;
        };
        let Some(player) = entity.entity().uuid(host).and_then(|u| host.player(u)) else {
            return Flow::Continue;
        };
        let cost = event.amount.saturating_mul(2);
        if consume_worn_backtank_air(host, player, cost, false, false) {
            event.amount = 0;
            return Flow::Cancel;
        }
        Flow::Continue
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
        let already = living
            .with_equipment(&*host, EquipmentSlot::Chest, |s| s.project())
            .flatten();
        if already.is_some() {
            let _ = player.action_bar(
                host,
                Text::translate(
                    "creategoggles.sunrise.backtank_air",
                    vec![Text::literal(saved.air.to_string())],
                ),
            );
            return Some(InteractionResult::Success);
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
        let Some((state, pos, level, air, cap)) = event.subject.with_view(|v| {
            let nbt = v.nbt();
            let air = match nbt.get(&AIR_KEY.into()) {
                Some(Tag::Int(a)) => *a,
                _ => 0,
            };
            let cap = match nbt.get(&CAP_KEY.into()) {
                Some(Tag::Int(c)) => *c,
                _ => 0,
            };
            (v.state(), v.position(), v.level(), air, cap)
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
        let Some(next) = next_backtank_air(air, cap, rpm, waterlogged) else {
            return;
        };
        event
            .subject
            .with_view(|mut v| v.set_nbt(AIR_KEY.into(), Some(Tag::Int(next))));
    }
}

struct GoggleArmorPart;

#[mod_api::sunrise_part]
impl ItemPart for GoggleArmorPart {
    fn damage_item(&self, host: &mut dyn ServerHost, event: &mut DamageItemEvent<'_>) -> Flow {
        if event.amount <= 0 {
            return Flow::Continue;
        }
        let Some(entity) = event.entity else {
            return Flow::Continue;
        };
        let Some(player) = entity.entity().uuid(host).and_then(|u| host.player(u)) else {
            return Flow::Continue;
        };
        let cost = event.amount.saturating_mul(2);
        if consume_worn_backtank_air(host, player, cost, false, false) {
            event.amount = 0;
            return Flow::Cancel;
        }
        Flow::Continue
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

/// Whether `stack` has the `creategoggles:goggle` armor trim applied.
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

fn has_goggle_trim(stack: &ItemStack) -> bool {
    stack.components().is_some_and(|components| has_goggle_trim_component(components.as_nbt()))
}

fn has_goggle_trim_component(components: &mod_api::Compound) -> bool {
    let Some(Tag::Compound(trim)) = components.get(&"minecraft:trim".into()) else {
        return false;
    };
    match trim.get(&"pattern".into()) {
        Some(Tag::String(s)) => is_goggle_trim(&s.to_string_lossy()),
        Some(Tag::Compound(c)) => match c.get(&"asset_id".into()) {
            Some(Tag::String(s)) => is_goggle_trim(&s.to_string_lossy()),
            _ => false,
        },
        _ => false,
    }
}

fn read_client_stress(host: &dyn ClientHost, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<(f32, f32)> {
    let data = host.block_entity(level, pos)?.data(host)?;
    let net = match data.get(&"KineticState".into()) {
        Some(Tag::Compound(ks)) => match ks.get(&"Network".into()) {
            Some(Tag::Compound(n)) => Some(n),
            _ => None,
        },
        _ => None,
    }
    .or_else(|| match data.get(&"Network".into()) {
        Some(Tag::Compound(n)) => Some(n),
        _ => None,
    });
    let net = net?;
    let float = |k: &str| match net.get(&k.into()) {
        Some(Tag::Float(bits)) => {
            let v = f32::from_bits(*bits);
            v.is_finite().then_some(v)
        }
        _ => None,
    };
    Some((float("Stress")?, float("Capacity")?))
}

fn draw_goggle_overlay(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(head) = host
        .living(player.entity())
        .and_then(|l| l.with_equipment(host, EquipmentSlot::Head, |s| s.project()))
        .flatten()
    else {
        HOVER.set(None);
        return;
    };
    let head_id = head.item().id(host).unwrap_or("");
    // Keep the addon RPM readout exclusive to its helmets and trims.
    let addon_goggles =
        head_id != "create:goggles" && (is_addon_goggle_helmet(head_id) || has_goggle_trim(&head));
    if !addon_goggles {
        HOVER.set(None);
        return;
    }

    let Some(CrosshairTarget::Block { pos, state, .. }) = host.crosshair_target() else {
        HOVER.set(None);
        return;
    };
    let block_pos = [pos.x, pos.y, pos.z];
    let Some(level) = host.level(host.dimension()) else {
        HOVER.set(None);
        return;
    };
    // Create's client reads: for Create's blocks and, since `create::api` PR3, other mods' kinetic
    // parts too; the synced keys stay as a fallback for a block entity that sent them itself.
    let (rpm, over, stress) =
        if let Some(t) = create_kinetics::client_theoretical_speed(host, level, block_pos) {
            let ov = create_kinetics::client_overstressed(host, level, block_pos).unwrap_or(false);
            let actual = create_kinetics::client_speed(host, level, block_pos).unwrap_or(t);
            let _ = actual;
            let stress = read_client_stress(host, level, block_pos);
            (t, ov, stress)
        } else if let Some(tag) = host.block_entity(level, block_pos).and_then(|be| be.data(host))
            && let Some(Tag::Float(theory_bits)) = tag.get(&"Theory".into())
        {
            let ov = matches!(tag.get(&"Over".into()), Some(Tag::Byte(b)) if *b != 0);
            let stress = read_client_stress(host, level, block_pos);
            (f32::from_bits(*theory_bits), ov, stress)
        } else {
            HOVER.set(None);
            return;
        };

    let block_id = state.block().id(host).unwrap_or("create:kinetic");
    let block_label = block_id
        .split_once(':')
        .and_then(|(ns, path)| host.translate(&format!("block.{ns}.{path}")))
        .unwrap_or_else(|| block_id.to_owned());

    let t_over = host
        .translate("creategoggles.sunrise.hud.overstressed")
        .unwrap_or_else(|| "Network Overstressed!".into());
    let t_hint = host
        .translate("creategoggles.sunrise.hud.overstressed_hint")
        .unwrap_or_else(|| "Add more stress capacity or reduce speed.".into());
    let t_speed = host
        .translate("creategoggles.sunrise.hud.speed")
        .unwrap_or_else(|| "Speed:".into());
    let t_idle = host
        .translate("creategoggles.sunrise.hud.idle")
        .unwrap_or_else(|| "Idle".into());
    let t_cw = host
        .translate("creategoggles.sunrise.hud.clockwise")
        .unwrap_or_else(|| "Clockwise".into());
    let t_ccw = host
        .translate("creategoggles.sunrise.hud.counter_clockwise")
        .unwrap_or_else(|| "Counter-Clockwise".into());
    let t_stress = host
        .translate("creategoggles.sunrise.hud.stress")
        .unwrap_or_else(|| "Network Stress:".into());
    let labels = HudLabels {
        overstressed: &t_over,
        overstressed_hint: &t_hint,
        speed: &t_speed,
        idle: &t_idle,
        clockwise: &t_cw,
        counter_clockwise: &t_ccw,
        stress: &t_stress,
    };

    let lines = kinetic_tooltip_lines(&block_label, rpm, over, stress, &labels);
    let now = level.game_time(host).unwrap_or(0);
    let since = match HOVER.get() {
        Some((at, start)) if at == block_pos => start,
        _ => {
            HOVER.set(Some((block_pos, now)));
            now
        }
    };
    let fade = ((now - since) as f32 / 12.0).clamp(0.0, 1.0);
    let line_width = |draw: &dyn DrawContext, l: &[(String, u32)]| -> f32 {
        l.iter().map(|(t, _)| draw.text_width(t)).sum()
    };
    let [width, height] = draw.size();
    let w = lines
        .iter()
        .map(|l| line_width(draw, l))
        .fold(0.0f32, f32::max)
        .ceil();
    let h = 8.0
        + (lines.len().saturating_sub(1) as f32) * 10.0
        + if lines.len() > 1 { 2.0 } else { 0.0 };
    let slide = (1.0 - fade).powi(3) * 8.0;
    let x = (width / 2.0 - 20.0 - w - slide).floor().max(4.0);
    let y = (height / 2.0).min(height - h - 20.0).floor() - 12.0;

    let alpha = |argb: u32| -> u32 {
        let a = ((argb >> 24) as f32 * fade).round() as u32;
        (a << 24) | (argb & 0xFF_FFFF)
    };
    let bg = alpha(0xB410_0010);
    let border_top = alpha(0x5050_00FF);
    let border_bottom = alpha(0x5028_007F);
    draw.fill([x - 3.0, y - 4.0, w + 6.0, 1.0], bg);
    draw.fill([x - 3.0, y + h + 3.0, w + 6.0, 1.0], bg);
    draw.fill([x - 3.0, y - 3.0, w + 6.0, h + 6.0], bg);
    draw.fill([x - 4.0, y - 3.0, 1.0, h + 6.0], bg);
    draw.fill([x + w + 3.0, y - 3.0, 1.0, h + 6.0], bg);
    draw.fill([x - 3.0, y - 3.0, w + 6.0, 1.0], border_top);
    draw.fill([x - 3.0, y + h + 2.0, w + 6.0, 1.0], border_bottom);
    draw.fill([x - 3.0, y - 2.0, 1.0, h + 4.0], border_top);
    draw.fill([x + w + 2.0, y - 2.0, 1.0, h + 4.0], border_bottom);

    let text_alpha = ((fade * 255.0).round() as u32).max(5) << 24;
    let mut ty = y;
    for (idx, line) in lines.iter().enumerate() {
        let mut tx = x;
        for (text, rgb) in line {
            draw.text(text, [tx, ty], text_alpha | rgb, true);
            tx += draw.text_width(text);
        }
        ty += if idx == 0 { 12.0 } else { 10.0 };
    }
}

#[mod_api::sunrise_mod]
impl Hooks for CreateGoggles {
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
        for helmet_id in GOGGLE_HELMET_IDS {
            let ik = r.item_key(helmet_id);
            r.item_part(ik, GoggleArmorPart);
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

    fn armor_hurt(&self, host: &mut dyn ServerHost, event: &mut ArmorHurtEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        let Some(player_uuid) = event.player else {
            return Flow::Continue;
        };
        let Some(player) = host.player(player_uuid) else {
            return Flow::Continue;
        };
        for entry in event.entries.iter_mut() {
            let Some(item_id) = entry.stack.item().id(&*host) else {
                continue;
            };
            if !is_addon_backtank(item_id) && !is_addon_goggle_helmet(item_id) {
                continue;
            }
            let dmg = entry.new_damage.ceil() as i32;
            if dmg <= 0 {
                continue;
            }
            if consume_worn_backtank_air(host, player, dmg * 2, false, false) {
                entry.new_damage = 0.0;
            }
        }
        Flow::Continue
    }

    fn player_tick_pre(&self, host: HostSide, event: &mut PlayerTickPreEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        let entity = player.entity();
        let eid = entity.id();
        let mut grants_breath = false;

        if let Some(living) = host.living(entity)
            && let Some(head) = living
                .with_equipment(&*host, EquipmentSlot::Head, |s| s.project())
                .flatten()
            && let Some(head_id) = head.item().id(&*host)
            && let Some(fire_resistant_helmet) = diving_helmet_kind(head_id)
        {
            let eye_in_water = entity
                .eye_fluid(&*host)
                .flatten()
                .is_some_and(|f| f == "minecraft:water" || f == "minecraft:flowing_water");
            let water_breathing = host
                .effect_key("minecraft:water_breathing")
                .is_some_and(|e| living.effect(&*host, e).is_some());
            let invulnerable = matches!(
                player.game_mode(&*host),
                Some(GameMode::Creative | GameMode::Spectator)
            );
            let in_lava = entity.is_in_lava(&*host).unwrap_or(false);
            // If wearing Create's own diving helmet, only handle addon backtanks (Create handles its own).
            let allow_create = head_id.starts_with("creategoggles:");
            if eye_in_water && !water_breathing && !invulnerable && (!in_lava || fire_resistant_helmet) {
                let now = player.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0);
                let cost = if now % 20 == 0 { 1 } else { 0 };
                let has_air = if cost > 0 {
                    consume_worn_backtank_air(host, player, cost, allow_create, in_lava)
                } else {
                    // Check if any valid tank has air without consuming on non-20th ticks
                    let mut ok = false;
                    for slot in [EquipmentSlot::Chest, EquipmentSlot::Head, EquipmentSlot::Legs, EquipmentSlot::Feet] {
                        if let Some(st) = living
                            .with_equipment(&*host, slot, |s| s.project())
                            .flatten()
                            && let Some(id) = st.item().id(&*host)
                            && let Some(fr) = backtank_kind(id)
                            && (allow_create || is_addon_backtank(id))
                            && (!in_lava || fr)
                            && stack_air(&st) > 0
                        {
                            ok = true;
                            break;
                        }
                    }
                    ok
                };
                if has_air {
                    grants_breath = true;
                }
            }
        }

        BREATHING.with_borrow_mut(|b| {
            b.retain(|e| *e != eid);
            if grants_breath {
                b.push(eid);
            }
        });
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

    fn register_gui_layers(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        event.layers.register(
            "creategoggles:goggle_overlay".into(),
            GuiLayerPlacement::Above("minecraft:crosshair".into()),
            Box::new(draw_goggle_overlay),
        );
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main || click.stack.is_some() {
            return Flow::Continue;
        }
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let has_goggles = living
            .with_equipment(&*host, EquipmentSlot::Head, |s| s.project())
            .flatten()
            .is_some_and(|stack| {
                let id = stack.item().id(&*host).unwrap_or("");
                is_goggle_helmet(id) || has_goggle_trim(&stack)
            });
        if !has_goggles {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        if let Some(rpm) = create_kinetics::theoretical_speed(level, click.pos) {
            let msg = if let Some(s) = create_kinetics::stress(level, click.pos) {
                let status_key = if s.overstressed {
                    "creategoggles.sunrise.status_overstressed"
                } else {
                    "creategoggles.sunrise.status_ok"
                };
                Text::translate(
                    "creategoggles.sunrise.goggles_readout_stress",
                    vec![
                        Text::literal(format!("{rpm:.1}")),
                        Text::literal(format!("{:.0}", s.impact)),
                        Text::literal(format!("{:.0}", s.capacity)),
                        Text::translate(status_key, vec![]),
                    ],
                )
            } else {
                Text::translate(
                    "creategoggles.sunrise.goggles_readout",
                    vec![Text::literal(format!("{rpm:.1}"))],
                )
            };
            let _ = player.action_bar(host, msg);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn goggles_predicate_reads_both_trim_pattern_forms() {
        let components = |pattern| mod_api::Compound::from([(
            "minecraft:trim".into(),
            Tag::Compound(mod_api::Compound::from([("pattern".into(), pattern)])),
        )]);
        assert!(has_goggle_trim_component(&components(Tag::String("creategoggles:goggle".into()))));
        assert!(has_goggle_trim_component(&components(Tag::Compound(mod_api::Compound::from([(
            "asset_id".into(), Tag::String("creategoggles:goggle".into()),
        )])))));
        assert!(!has_goggle_trim_component(&components(Tag::String("minecraft:sentry".into()))));
        assert!(!has_goggle_trim_component(&mod_api::Compound::new()));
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

    #[test]
    fn lang_file_contains_all_sunrise_keys() {
        let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(
            &std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/creategoggles/lang/en_us.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let obj = v.as_object().unwrap();
        assert!(obj.keys().all(|k| k.starts_with("creategoggles.sunrise.")));
        assert!(obj.contains_key("creategoggles.sunrise.backtank_air"));
        assert!(obj.contains_key("creategoggles.sunrise.goggles_readout_stress"));
        assert!(obj.contains_key("creategoggles.sunrise.hud.stress"));
    }
}
