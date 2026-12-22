//! Create Stuff 'N Additions native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Gameplay carried by this port:
//! - Fuelable Jetpacks (Andesite, Copper, Brass, Netherite, plus the Curios Jetpack) and
//!   Exoskeleton Chestplates: fuel is stored on `minecraft:custom_data.fuel` (a new item starts
//!   empty), shown by the item bar, and burned while thrusting (jetpacks, with the jump key held)
//!   or while the buffs run (exoskeletons). Copper gear runs on water, the rest on fuel.
//! - Fueling and Filling Tanks (small, medium, large, plus the Creative Filling Tank): charged from
//!   fuel or water and drained into worn or held gear by right-clicking with the other hand.
//! - Grapplin Whisk, Flamethrower, Portable Drill (3x3) and Block Picker, each fuel-gated.
//! - Copper Magnet and Slime Boots (fall protection and bounce).

mod drone;
mod engine;
mod jar_recipes;

use engine::{
    DRILL_FUEL_COST, FLAMETHROWER_FUEL_COST, FUEL_WRITE_PERIOD, LARGE_TANK_FUEL, PICKER_FUEL_COST,
    TankKind, WHISK_FUEL_COST, direct_fuel_value, direct_water_value, exoskeleton_buffs,
    exoskeleton_tier, is_block_picker_blacklisted, is_copper_water_consumer, is_fuelable_item,
    is_sa_jetpack, jetpack_lift_velocity, max_fuel_for, should_jetpack_fire, tank_kind,
};
use mod_api::{
    self, ActiveEffect, AttributeModifier, AttributeOperation, BlockDropsEvent, BreakBlockEvent, ClientHost, Compound, EquipmentSlot,
    Flow, Hand, Hooks, Host, HostSide, HurtEnemyEvent, Identifier, InteractionResult, ItemBarEvent,
    ItemKey, ItemPart, ItemStack, LevelHost, LivingRef, ModifierLifetime, PlayerInputEvent, PlayerRef,
    PlayerTickPostEvent, RegisterEntityRenderersEvent, Registrar, RegistrationContext, ReloadContext, RightClickBlockEvent,
    RightClickItemEvent, ServerHost, SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

thread_local! {
    /// Each player's downward vertical speed on the previous tick, for the Slime Boots bounce.
    static LAST_FALL_VY: RefCell<HashMap<u128, f64>> = RefCell::new(HashMap::new());
    /// The players whose jump key the server last saw held.
    static JUMP_HELD: RefCell<HashSet<u128>> = RefCell::new(HashSet::new());
    /// The players the Slime Helmet's attribute modifiers were last added for.
    static SLIME_HELMET: RefCell<HashSet<u128>> = RefCell::new(HashSet::new());
    /// Set while the drill breaks its neighbours, so their own break events don't drill again.
    static DRILLING: Cell<bool> = const { Cell::new(false) };
}

/// `PlayerInput`'s jump bit in the flags the server reports.
const JUMP_FLAG: i32 = 16;
const FUEL_KEY: &str = "fuel";

/// The items that carry a fuel bar.
const FUEL_BAR_ITEMS: &[&str] = &[
    "create_sa:andesite_jetpack_chestplate",
    "create_sa:copper_jetpack_chestplate",
    "create_sa:brass_jetpack_chestplate",
    "create_sa:netherite_jetpack_chestplate",
    "create_sa:curios_jetpack",
    "create_sa:andesite_exoskeleton_chestplate",
    "create_sa:copper_exoskeleton_chestplate",
    "create_sa:brass_exoskeleton_chestplate",
    "create_sa:netherite_exoskeleton_chestplate",
    "create_sa:portable_drill",
    "create_sa:flamethrower",
    "create_sa:block_picker",
    "create_sa:grapplin_whisk",
    "create_sa:small_fueling_tank",
    "create_sa:medium_fueling_tank",
    "create_sa:large_fueling_tank",
    "create_sa:small_filling_tank",
    "create_sa:medium_filling_tank",
    "create_sa:large_filling_tank",
    "create_sa:creative_filling_tank",
];

const SLIME_HELMET_MODIFIER_ID: &str = "create_sa:slime_helmet";
/// What the Slime Helmet changes: fall damage x0.5, knockback resistance +0.4.
const SLIME_HELMET_MODIFIERS: [(&str, f64, AttributeOperation); 2] = [
    ("minecraft:fall_damage_multiplier", -0.5, AttributeOperation::AddMultipliedTotal),
    ("minecraft:knockback_resistance", 0.4, AttributeOperation::AddValue),
];

/// The Blazing tools, which smelt what they mine and set what they hit alight.
const BLAZING_TOOLS: &[&str] = &[
    "create_sa:blazing_pickaxe",
    "create_sa:blazing_axe",
    "create_sa:blazing_shovel",
    "create_sa:blazing_cleaver",
];

static BLAZING_KEYS: RwLock<Vec<ItemKey>> = RwLock::new(Vec::new());
/// What a smelting recipe makes of each item, read when a world's data loads.
static SMELTED: RwLock<Option<HashMap<ItemKey, ItemStack>>> = RwLock::new(None);

fn is_blazing_key(key: ItemKey) -> bool {
    BLAZING_KEYS.read().is_ok_and(|keys| keys.contains(&key))
}

/// Reads every `minecraft:smelting` recipe into `SMELTED`: the first recipe for an item wins.
fn load_smelting(cx: &dyn ReloadContext) {
    let mut map: HashMap<ItemKey, ItemStack> = HashMap::new();
    for recipe in cx.recipes_of_type("minecraft:smelting").iter() {
        let Some(ingredient) = recipe.json.get("ingredient") else {
            continue;
        };
        let Some(result) = recipe.json.get("result") else {
            continue;
        };
        let Ok(Some(resolved)) = cx.recipe_ingredient(&ingredient.to_string()) else {
            continue;
        };
        let Ok(Some(out)) = cx.recipe_result(&result.to_string()) else {
            continue;
        };
        for id in &resolved.items {
            if let Ok(ident) = Identifier::parse(id)
                && let Some(key) = cx.item_key(&ident)
            {
                map.entry(key).or_insert_with(|| out.clone());
            }
        }
    }
    if let Ok(mut w) = SMELTED.write() {
        *w = Some(map);
    }
}

/// The fuel on `stack` (0 when it has never been fuelled), capped by the item's capacity. The
/// Creative Filling Tank is always full.
fn stack_fuel(stack: &ItemStack, item_id: &str) -> i32 {
    if matches!(tank_kind(item_id), Some(TankKind::Filling { creative: true, .. })) {
        return LARGE_TANK_FUEL;
    }
    let stored = match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => match c.get(&FUEL_KEY.into()) {
            Some(Tag::Int(v)) => (*v).max(0),
            _ => 0,
        },
        _ => 0,
    };
    stored.min(max_fuel_for(item_id).unwrap_or(engine::DEFAULT_MAX_FUEL))
}

fn set_stack_fuel(stack: &mut ItemStack, item_id: &str, fuel: i32) {
    let cap = max_fuel_for(item_id).unwrap_or(engine::DEFAULT_MAX_FUEL);
    let mut custom = match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert(FUEL_KEY.into(), Tag::Int(fuel.clamp(0, cap)));
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = stack.apply_components(&patch);
}

/// Whether the controller was last set to make the drones stay.
fn controller_staying(stack: &ItemStack) -> bool {
    matches!(
        stack
            .components()
            .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into())),
        Some(Tag::Compound(c)) if matches!(c.get(&"staying".into()), Some(Tag::Int(1)))
    )
}

fn set_controller_staying(stack: &mut ItemStack, staying: bool) {
    let mut custom = match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert("staying".into(), Tag::Int(i32::from(staying)));
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = stack.apply_components(&patch);
}

fn look_vec(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let yaw = f64::from(yaw_deg).to_radians();
    let pitch = f64::from(pitch_deg).to_radians();
    let cos_p = pitch.cos();
    [-yaw.sin() * cos_p, -pitch.sin(), yaw.cos() * cos_p]
}

fn tr(key: &str, args: &[String]) -> Text {
    Text::translate(key, args.iter().map(Text::literal).collect())
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, key: &str, args: &[String]) {
    let _ = player.action_bar(host, tr(key, args));
}

/// Where a stack lives on a living entity.
#[derive(Clone, Copy)]
enum Place {
    Hand(Hand),
    Equip(EquipmentSlot),
}

fn read_place(host: &dyn Host, living: LivingRef, place: Place) -> Option<ItemStack> {
    match place {
        Place::Hand(h) => living.with_hand_item(host, h, |s| s.project()).flatten(),
        Place::Equip(e) => living.with_equipment(host, e, |s| s.project()).flatten(),
    }
}

fn write_place(host: &mut dyn ServerHost, living: LivingRef, place: Place, stack: Option<ItemStack>) {
    let _ = match place {
        Place::Hand(h) => living.set_hand_item(host, h, stack),
        Place::Equip(e) => living.set_equipment(host, e, stack),
    };
}

fn other_hand(hand: Hand) -> Hand {
    match hand {
        Hand::Main => Hand::Off,
        Hand::Off => Hand::Main,
    }
}

fn item_id_of(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    stack.item().id(host).map(str::to_owned)
}

/// Whether `source_id` is something `target_id` takes: a tank of the right kind or a raw fuel
/// (or, for copper gear and filling tanks, water).
fn accepts_from(target_id: &str, source_id: &str) -> bool {
    match (tank_kind(target_id), tank_kind(source_id)) {
        (Some(_), Some(_)) => false,
        (Some(TankKind::Fueling { .. }), None) => direct_fuel_value(source_id).is_some(),
        (Some(TankKind::Filling { creative: false, .. }), None) => {
            direct_water_value(source_id).is_some()
        }
        (Some(TankKind::Filling { creative: true, .. }), None) => false,
        (None, Some(source)) => match source {
            TankKind::Filling { .. } => is_copper_water_consumer(target_id),
            TankKind::Fueling { .. } => !is_copper_water_consumer(target_id),
        },
        (None, None) => {
            if is_copper_water_consumer(target_id) {
                direct_water_value(source_id).is_some()
            } else {
                is_fuelable_item(target_id) && direct_fuel_value(source_id).is_some()
            }
        }
    }
}

/// The empty container a bucket of fuel or water leaves behind.
fn spent_container(host: &dyn Host, source_id: &str) -> Option<ItemStack> {
    if matches!(source_id, "minecraft:lava_bucket" | "minecraft:water_bucket") {
        let key = host.item_key(&Identifier::parse("minecraft:bucket").ok()?)?;
        return ItemStack::new(key, 1);
    }
    None
}

/// Moves fuel from `source` into `target`: raw fuel or water is consumed (a bucket leaves its
/// empty), a tank is drained. Returns the target's new fuel, or `None` if nothing moved.
fn transfer(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    living: LivingRef,
    (target_place, target_id, mut target): (Place, &str, ItemStack),
    (source_place, source_id, source): (Place, &str, ItemStack),
) -> Option<i32> {
    let cap = max_fuel_for(target_id)?;
    let cur = stack_fuel(&target, target_id);
    if cur >= cap {
        return None;
    }
    let creative = player.is_creative(&*host) == Some(true);
    let (moved, updated_source) = if let Some(kind) = tank_kind(source_id) {
        let creative_tank = matches!(kind, TankKind::Filling { creative: true, .. });
        let have = stack_fuel(&source, source_id);
        let moved = if creative_tank { cap - cur } else { have.min(cap - cur) };
        if moved <= 0 {
            return None;
        }
        let mut s = source;
        if !creative_tank {
            set_stack_fuel(&mut s, source_id, have - moved);
        }
        (moved, Some(s))
    } else {
        let value = if is_copper_water_consumer(target_id)
            || matches!(tank_kind(target_id), Some(TankKind::Filling { .. }))
        {
            direct_water_value(source_id)?
        } else {
            direct_fuel_value(source_id)?
        };
        let moved = value.min(cap - cur);
        if creative {
            (moved, Some(source))
        } else if let Some(empty) = spent_container(&*host, source_id) {
            (moved, Some(empty))
        } else {
            (moved, source.clone().shrink(1))
        }
    };
    set_stack_fuel(&mut target, target_id, cur + moved);
    write_place(host, living, target_place, Some(target));
    write_place(host, living, source_place, updated_source);
    Some(cur + moved)
}

/// Right-click with `hand` holding `held`: a tank charges from or drains into the other hand's
/// item or the worn chestplate, gear takes fuel or a tank from the other hand, and raw fuel
/// charges the worn chestplate.
fn try_refuel(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    held: ItemStack,
) -> Option<InteractionResult> {
    let living = host.living(player.entity())?;
    let held_id = item_id_of(&*host, &held)?;
    let other = other_hand(hand);
    let other_stack = read_place(&*host, living, Place::Hand(other));
    let other_id = other_stack.as_ref().and_then(|s| item_id_of(&*host, s));
    let chest = read_place(&*host, living, Place::Equip(EquipmentSlot::Chest));
    let chest_id = chest.as_ref().and_then(|s| item_id_of(&*host, s));

    // Pairs of (target, source) to try, in order.
    let mut attempts: Vec<((Place, String, ItemStack), (Place, String, ItemStack))> = Vec::new();
    let held_entry = (Place::Hand(hand), held_id.clone(), held.clone());
    if max_fuel_for(&held_id).is_some() {
        // The held item is a tank or gear: the other hand fills it.
        if let (Some(o), Some(oid)) = (&other_stack, &other_id)
            && accepts_from(&held_id, oid)
        {
            attempts.push((held_entry.clone(), (Place::Hand(other), oid.clone(), o.clone())));
        }
        // A held tank (not gear) also drains into the worn chestplate or the other hand's gear.
        if tank_kind(&held_id).is_some() {
            if let (Some(o), Some(oid)) = (&other_stack, &other_id)
                && accepts_from(oid, &held_id)
            {
                attempts.push(((Place::Hand(other), oid.clone(), o.clone()), held_entry.clone()));
            }
            if let (Some(c), Some(cid)) = (&chest, &chest_id)
                && accepts_from(cid, &held_id)
            {
                attempts.push((
                    (Place::Equip(EquipmentSlot::Chest), cid.clone(), c.clone()),
                    held_entry.clone(),
                ));
            }
        }
    } else if let (Some(c), Some(cid)) = (&chest, &chest_id)
        && accepts_from(cid, &held_id)
    {
        // Raw fuel or water in hand charges the worn chestplate.
        attempts.push((
            (Place::Equip(EquipmentSlot::Chest), cid.clone(), c.clone()),
            held_entry,
        ));
    }

    let mut refused_copper = false;
    for ((tp, tid, ts), (sp, sid, ss)) in attempts {
        if let Some(new_fuel) = transfer(host, player, living, (tp, &tid, ts), (sp, &sid, ss)) {
            let cap = max_fuel_for(&tid).unwrap_or(engine::DEFAULT_MAX_FUEL);
            let key = if tank_kind(&tid).is_some() {
                "create_sa.sunrise.tank_filled"
            } else if is_sa_jetpack(&tid) {
                "create_sa.sunrise.jetpack_refueled"
            } else {
                "create_sa.sunrise.tool_refueled"
            };
            say(host, player, key, &[new_fuel.to_string(), cap.to_string()]);
            player.play_sound(host, "minecraft:item.bucket.fill_lava", SoundSource::Players, 0.5, 1.2);
            return Some(InteractionResult::Success);
        }
    }
    // Fuel offered to copper gear, which only runs on water.
    if let (Some(cid), true) = (&chest_id, direct_fuel_value(&held_id).is_some()) {
        refused_copper = is_copper_water_consumer(cid);
    }
    if refused_copper {
        say(host, player, "create_sa.sunrise.copper_water_needed", &[]);
        return Some(InteractionResult::Fail);
    }
    None
}

/// Spends `cost` fuel from the stack in `place` (free in creative), after checking there is that
/// much. Returns `false`, with a message, if the item is out of fuel.
fn spend_fuel(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    living: LivingRef,
    place: Place,
    cost: i32,
    empty_key: &str,
) -> bool {
    if player.is_creative(&*host) == Some(true) {
        return true;
    }
    let Some(mut stack) = read_place(&*host, living, place) else {
        return false;
    };
    let Some(id) = item_id_of(&*host, &stack) else {
        return false;
    };
    let fuel = stack_fuel(&stack, &id);
    if fuel < cost {
        say(host, player, empty_key, &[]);
        return false;
    }
    set_stack_fuel(&mut stack, &id, fuel - cost);
    write_place(host, living, place, Some(stack));
    true
}

/// Wears `stack` down by `amount` (breaking it at the end) and burns `fuel_cost`, in one write.
fn wear_and_fuel(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    living: LivingRef,
    place: Place,
    amount: u32,
    fuel_cost: i32,
) {
    if player.is_creative(&*host) == Some(true) {
        return;
    }
    let Some(mut stack) = read_place(&*host, living, place) else {
        return;
    };
    let Some(id) = item_id_of(&*host, &stack) else {
        return;
    };
    let fuel = stack_fuel(&stack, &id);
    set_stack_fuel(&mut stack, &id, fuel - fuel_cost);
    let max_damage = host.max_damage(stack.item()).unwrap_or(0);
    let next = stack.damage().saturating_add(amount);
    if max_damage > 0 && next >= max_damage {
        write_place(host, living, place, None);
        player.play_sound(host, "minecraft:entity.item.break", SoundSource::Players, 0.8, 1.0);
    } else {
        if max_damage > 0 {
            stack.set_damage(next);
        }
        write_place(host, living, place, Some(stack));
    }
}

struct BlazingPart;

#[mod_api::sunrise_part]
impl ItemPart for BlazingPart {
    /// A Blazing tool sets what it hits alight.
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        if let Some(target) = host.entity(event.entity) {
            target.set_remaining_fire_ticks(host, 80);
        }
    }
}

struct FuelBarPart;

#[mod_api::sunrise_part]
impl ItemPart for FuelBarPart {
    fn item_bar(&self, host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let Some(item_id) = event.stack.item().id(host) else {
            return;
        };
        let Some(cap) = max_fuel_for(item_id) else {
            return;
        };
        if cap <= 0 {
            return;
        }
        let fuel = stack_fuel(event.stack, item_id);
        let filled = ((fuel as f32 / cap as f32) * 13.0).round().clamp(0.0, 13.0) as i32;
        let water = matches!(tank_kind(item_id), Some(TankKind::Filling { .. }))
            || is_copper_water_consumer(item_id);
        *event.bar = Some((filled, if water { 0x3FA9F5 } else { 0xE68A00 }));
    }
}

#[derive(Default)]
struct StuffNAdditions;

#[mod_api::sunrise_mod]
impl Hooks for StuffNAdditions {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        drone::register(r);
        for id in FUEL_BAR_ITEMS {
            let key = r.item_key(id);
            r.item_part(key, FuelBarPart);
        }
        let mut blazing = Vec::new();
        for id in BLAZING_TOOLS {
            let key = r.item_key(id);
            r.item_part(key, BlazingPart);
            blazing.push(key);
        }
        if let Ok(mut w) = BLAZING_KEYS.write() {
            *w = blazing;
        }
    }

    fn register_entity_renderers(
        &self,
        _context: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        event
            .renderers
            .register(drone::DRONE_TYPE.into(), std::sync::Arc::new(drone::DroneRenderer));
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            load_smelting(cx);
        }
    }

    /// A Blazing tool smelts the drops of what it breaks, as a furnace would.
    fn block_drops(&self, _level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if event.cancelled || !event.tool.as_ref().is_some_and(|t| is_blazing_key(t.item())) {
            return Flow::Continue;
        }
        let Ok(guard) = SMELTED.read() else {
            return Flow::Continue;
        };
        let Some(smelted) = guard.as_ref() else {
            return Flow::Continue;
        };
        let mut swaps = Vec::new();
        for i in 0..event.drops.len() {
            if let Some(stack) = event.drops.get(i).and_then(|d| d.stack())
                && let Some(out) = smelted.get(&stack.item())
            {
                let mut out = out.clone();
                if out.set_count(out.count().saturating_mul(stack.count())).is_ok() {
                    swaps.push((i, out));
                }
            }
        }
        for (i, out) in swaps {
            if let Some(mut drop) = event.drops.get_mut(i) {
                let _ = drop.set_stack(out);
            }
        }
        Flow::Continue
    }

    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("create_sa", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }

    /// The jump key as the server sees it, which drives the jetpacks.
    fn player_input(&self, _host: &mut dyn ServerHost, event: &mut PlayerInputEvent<'_>) {
        JUMP_HELD.with_borrow_mut(|held| {
            if event.flags & JUMP_FLAG != 0 {
                held.insert(event.player);
            } else {
                held.remove(&event.player);
            }
        });
    }

    /// Portable Drill: breaking a block with it also breaks the blocks around it, in the plane
    /// facing the player, if the drill has fuel and each block is breakable with the drill.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if event.cancelled || DRILLING.with(Cell::get) {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let Some(stack) = read_place(&*host, living, Place::Hand(Hand::Main)) else {
            return Flow::Continue;
        };
        if item_id_of(&*host, &stack).as_deref() != Some("create_sa:portable_drill")
            || player.entity().is_shift_key_down(&*host) == Some(true)
        {
            return Flow::Continue;
        }
        let Some(level) = player.entity().level(&*host) else {
            return Flow::Continue;
        };
        let creative = player.is_creative(&*host) == Some(true);
        let fuel = stack_fuel(&stack, "create_sa:portable_drill");
        let affordable = if creative { 26 } else { fuel / DRILL_FUEL_COST };
        if affordable <= 0 {
            say(host, player, "create_sa.sunrise.portable_drill_no_fuel", &[]);
            return Flow::Continue;
        }
        // The plane facing the player: perpendicular to the dominant look axis.
        let rot = player.entity().rotation(&*host).unwrap_or([0.0; 2]);
        let look = look_vec(rot[0], rot[1]);
        let axis = (0..3)
            .max_by(|&a, &b| look[a].abs().total_cmp(&look[b].abs()))
            .unwrap_or(1);
        let [bx, by, bz] = event.pos;
        let mut targets = Vec::new();
        for a in -1..=1 {
            for b in -1..=1 {
                if a == 0 && b == 0 {
                    continue;
                }
                let off = match axis {
                    0 => [0, a, b],
                    1 => [a, 0, b],
                    _ => [a, b, 0],
                };
                targets.push([bx + off[0], by + off[1], bz + off[2]]);
            }
        }
        let mut broken = 0u32;
        DRILLING.with(|d| d.set(true));
        for target in targets {
            if broken as i32 >= affordable {
                break;
            }
            let Some(state) = level.block_state(&*host, target) else {
                continue;
            };
            let Some(id) = state.block().id(&*host).map(str::to_owned) else {
                continue;
            };
            if is_block_picker_blacklisted(&id) {
                continue;
            }
            // Unbreakable here (bedrock, a protected block) or needing a better tool.
            if player.destroy_progress(host, level, target, state).unwrap_or(0.0) <= 0.0
                || player.has_correct_tool_for_drops(host, level, target, state) != Some(true)
            {
                continue;
            }
            if player.destroy_block(host, target, false) {
                broken += 1;
            }
        }
        DRILLING.with(|d| d.set(false));
        if broken > 0 {
            wear_and_fuel(
                host,
                player,
                living,
                Place::Hand(Hand::Main),
                broken,
                broken as i32 * DRILL_FUEL_COST,
            );
        }
        Flow::Continue
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held = click.stack.clone();
        let Some(held_id) = item_id_of(&*host, &held) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let ent = player.entity();
        let Some(living) = host.living(ent) else {
            return Flow::Continue;
        };

        // Grapplin Whisk: pulls the player along their look direction.
        if held_id == "create_sa:grapplin_whisk" {
            if !spend_fuel(
                host,
                player,
                living,
                Place::Hand(click.hand),
                WHISK_FUEL_COST,
                "create_sa.sunrise.whisk_no_fuel",
            ) {
                *event.cancellation_result = InteractionResult::Fail;
                return Flow::Cancel;
            }
            let rot = ent.rotation(&*host).unwrap_or([0.0; 2]);
            let dir = look_vec(rot[0], rot[1]);
            let v = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
            let _ = ent.set_delta_movement(
                host,
                [
                    (v[0] + dir[0] * 1.1).clamp(-1.8, 1.8),
                    (v[1] + dir[1] * 0.9 + 0.35).clamp(-0.5, 1.1),
                    (v[2] + dir[2] * 1.1).clamp(-1.8, 1.8),
                ],
            );
            let _ = ent.reset_fall_distance(host);
            let _ = ent.sync_velocity(host);
            player.play_sound(host, "minecraft:entity.fishing_bobber.throw", SoundSource::Players, 0.8, 1.2);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // Flamethrower: damages and ignites living entities in an 8-block cone it can see.
        if held_id == "create_sa:flamethrower" {
            if !spend_fuel(
                host,
                player,
                living,
                Place::Hand(click.hand),
                FLAMETHROWER_FUEL_COST,
                "create_sa.sunrise.flamethrower_no_fuel",
            ) {
                *event.cancellation_result = InteractionResult::Fail;
                return Flow::Cancel;
            }
            if let (Some(pos), Some(level)) = (ent.position(&*host), ent.level(&*host)) {
                let rot = ent.rotation(&*host).unwrap_or([0.0; 2]);
                let dir = look_vec(rot[0], rot[1]);
                let eye = [pos[0], pos[1] + 1.4, pos[2]];
                let min = [eye[0] - 8.5, eye[1] - 8.5, eye[2] - 8.5];
                let max = [eye[0] + 8.5, eye[1] + 8.5, eye[2] + 8.5];
                let mut targets = Vec::new();
                let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                    if e.id() != ent.id()
                        && host.living(e).is_some()
                        && let Some(ep) = e.position(&*host)
                    {
                        let aim = [ep[0], ep[1] + 0.8, ep[2]];
                        let rel = [aim[0] - eye[0], aim[1] - eye[1], aim[2] - eye[2]];
                        let dist = (rel[0] * rel[0] + rel[1] * rel[1] + rel[2] * rel[2]).sqrt();
                        if dist > 0.1
                            && dist <= 8.0
                            && (rel[0] * dir[0] + rel[1] * dir[1] + rel[2] * dir[2]) / dist > 0.82
                            && level.line_of_sight(&*host, eye, aim).unwrap_or(true)
                        {
                            targets.push(e);
                        }
                    }
                    std::ops::ControlFlow::Continue(())
                });
                for target in targets {
                    let _ = target.hurt(host, "minecraft:on_fire", 4.0, Some(ent), Some(ent));
                    target.set_remaining_fire_ticks(host, 80);
                }
            }
            player.play_sound(host, "minecraft:entity.blaze.shoot", SoundSource::Players, 0.7, 1.1);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // Brass Drone: releases a drone, owned by the player, in front of them.
        if held_id == drone::DRONE_ITEM {
            let rot = ent.rotation(&*host).unwrap_or([0.0; 2]);
            let dir = look_vec(rot[0], 0.0);
            if let (Some(pos), Some(level)) = (ent.position(&*host), ent.level(&*host))
                && drone::spawn(
                    host,
                    level,
                    player,
                    [pos[0] + dir[0] * 1.2, pos[1] + 1.6, pos[2] + dir[2] * 1.2],
                )
            {
                if player.is_creative(&*host) != Some(true) {
                    let rest = held.clone().shrink(1);
                    write_place(host, living, Place::Hand(click.hand), rest);
                }
                player.play_sound(host, "minecraft:entity.iron_golem.repair", SoundSource::Players, 0.7, 1.4);
                *event.cancellation_result = InteractionResult::Success;
            } else {
                *event.cancellation_result = InteractionResult::Fail;
            }
            return Flow::Cancel;
        }

        // Drone Controller: switches the player's drones between following and staying.
        if held_id == drone::CONTROLLER {
            let staying = controller_staying(&held);
            let order = if staying { drone::Order::Follow } else { drone::Order::Stay };
            let told = drone::command(host, player, order);
            let mut next = held.clone();
            set_controller_staying(&mut next, !staying);
            write_place(host, living, Place::Hand(click.hand), Some(next));
            let key = match (told, staying) {
                (0, _) => "create_sa.sunrise.drone_none",
                (_, true) => "create_sa.sunrise.drone_follow",
                (_, false) => "create_sa.sunrise.drone_stay",
            };
            say(host, player, key, &[told.to_string()]);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // Fuel, water, tanks and gear: charge or drain between the hands and the worn chestplate.
        if let Some(result) = try_refuel(host, player, click.hand, held) {
            *event.cancellation_result = result;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// Block Picker: right-clicking a block mines it straight into the inventory, using the
    /// picker as the tool, if the picker has fuel and the block can be broken with it.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let Some(held_stack) = click.stack else {
            return Flow::Continue;
        };
        let held_id = item_id_of(&*host, held_stack);
        if held_id.as_deref() == Some(drone::CONTROLLER) {
            let Some(player) = host.player(click.player) else {
                return Flow::Continue;
            };
            // Aims the drones at the clicked block.
            let told = drone::command(host, player, drone::Order::Go(click.pos));
            let key = if told == 0 { "create_sa.sunrise.drone_none" } else { "create_sa.sunrise.drone_go" };
            say(host, player, key, &[told.to_string()]);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        if held_id.as_deref() != Some("create_sa:block_picker") {
            return Flow::Continue;
        }
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let blocked = state
            .block()
            .id(&*host)
            .is_none_or(is_block_picker_blacklisted)
            || player.destroy_progress(host, level, click.pos, state).unwrap_or(0.0) <= 0.0
            || player.has_correct_tool_for_drops(host, level, click.pos, state) != Some(true);
        if blocked {
            say(host, player, "create_sa.sunrise.block_picker_blocked", &[]);
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        let creative = player.is_creative(&*host) == Some(true);
        let fuel = stack_fuel(held_stack, "create_sa:block_picker");
        if !creative && fuel < PICKER_FUEL_COST {
            say(host, player, "create_sa.sunrise.block_picker_no_fuel", &[]);
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        if player.destroy_block(host, click.pos, true) {
            wear_and_fuel(host, player, living, Place::Hand(Hand::Main), 1, PICKER_FUEL_COST);
            player.play_sound(host, "minecraft:entity.item.pickup", SoundSource::Players, 0.7, 1.2);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        let ent = player.entity();
        let Some(living) = host.living(ent) else {
            return;
        };
        let creative = player.is_creative(&*host) == Some(true);
        let game_time = ent
            .level(&*host)
            .and_then(|l| l.game_time(&*host))
            .unwrap_or(0);

        // 1. Copper Magnet in either hand pulls nearby item entities toward the player.
        let has_magnet = [Hand::Main, Hand::Off].into_iter().any(|h| {
            read_place(&*host, living, Place::Hand(h))
                .and_then(|s| item_id_of(&*host, &s))
                .as_deref()
                == Some("create_sa:copper_magnet")
        });
        if has_magnet
            && let (Some(ppos), Some(level)) = (ent.position(&*host), ent.level(&*host))
        {
            let min = [ppos[0] - 6.0, ppos[1] - 4.0, ppos[2] - 6.0];
            let max = [ppos[0] + 6.0, ppos[1] + 4.0, ppos[2] + 6.0];
            let mut items = Vec::new();
            let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
                if e.kind(&*host)
                    .and_then(|k| k.id(&*host))
                    .is_some_and(|n| n.as_str() == "minecraft:item")
                    && let Some(ep) = e.position(&*host)
                {
                    items.push((e, ep));
                }
                std::ops::ControlFlow::Continue(())
            });
            for (item, ep) in items {
                let dx = ppos[0] - ep[0];
                let dy = (ppos[1] + 0.5) - ep[1];
                let dz = ppos[2] - ep[2];
                let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.2);
                let _ = item.set_delta_movement(host, [dx / d * 0.35, dy / d * 0.35, dz / d * 0.35]);
            }
        }

        // 2. Slime Boots: negate fall damage and bounce upward on landing (unless sneaking).
        let wearing_slime_boots = read_place(&*host, living, Place::Equip(EquipmentSlot::Feet))
            .and_then(|s| item_id_of(&*host, &s))
            .as_deref()
            == Some("create_sa:slime_boots");
        if wearing_slime_boots {
            let on_ground = ent.on_ground(&*host) == Some(true);
            let vel = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
            let sneaking = ent.is_shift_key_down(&*host) == Some(true);
            let prev_vy = LAST_FALL_VY.with_borrow_mut(|m| {
                let prev = m.get(&player.uuid()).copied().unwrap_or(0.0);
                m.insert(player.uuid(), vel[1]);
                prev
            });
            if !on_ground && vel[1] < -0.2 {
                let _ = ent.reset_fall_distance(host);
            } else if on_ground && prev_vy < -0.45 && !sneaking {
                let _ = ent.reset_fall_distance(host);
                let bounce_y = (-prev_vy * 0.85).clamp(0.45, 1.35);
                let _ = ent.set_delta_movement(host, [vel[0] * 1.05, bounce_y, vel[2] * 1.05]);
                let _ = ent.set_on_ground(host, false);
                let _ = ent.sync_velocity(host);
                player.play_sound(host, "minecraft:block.slime_block.fall", SoundSource::Players, 0.8, 1.0);
            }
        }

        // 3. Slime Helmet: half the fall damage and some knockback resistance, as attribute
        // modifiers kept in step with the helmet (refreshed each second, so a relog restores them).
        let helmet_on = read_place(&*host, living, Place::Equip(EquipmentSlot::Head))
            .and_then(|s| item_id_of(&*host, &s))
            .as_deref()
            == Some("create_sa:slime_helmet");
        let had_helmet = SLIME_HELMET.with_borrow(|set| set.contains(&player.uuid()));
        if helmet_on && (!had_helmet || game_time % 20 == 0) {
            for (attribute, amount, operation) in SLIME_HELMET_MODIFIERS {
                if let Ok(id) = Identifier::parse(SLIME_HELMET_MODIFIER_ID) {
                    let _ = living.remove_attribute_modifier(host, attribute, &id);
                    let _ = living.add_attribute_modifier(
                        host,
                        attribute,
                        AttributeModifier::new(id, amount, operation),
                        ModifierLifetime::Transient,
                    );
                }
            }
            SLIME_HELMET.with_borrow_mut(|set| set.insert(player.uuid()));
        } else if !helmet_on && had_helmet {
            if let Ok(id) = Identifier::parse(SLIME_HELMET_MODIFIER_ID) {
                for (attribute, _, _) in SLIME_HELMET_MODIFIERS {
                    let _ = living.remove_attribute_modifier(host, attribute, &id);
                }
            }
            SLIME_HELMET.with_borrow_mut(|set| set.remove(&player.uuid()));
        }

        // 4. The worn chestplate: jetpack thrust or exoskeleton buffs.
        let Some(mut chest) = read_place(&*host, living, Place::Equip(EquipmentSlot::Chest)) else {
            return;
        };
        let Some(chest_id) = item_id_of(&*host, &chest) else {
            return;
        };
        let fuel = stack_fuel(&chest, &chest_id);
        if is_sa_jetpack(&chest_id) {
            if ent.on_ground(&*host) == Some(true) || (!creative && fuel <= 0) {
                return;
            }
            let jumping = JUMP_HELD.with_borrow(|h| h.contains(&player.uuid()));
            let sneaking = ent.is_shift_key_down(&*host) == Some(true);
            if !should_jetpack_fire(jumping, sneaking) {
                return;
            }
            let vel = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
            let high_tier = chest_id.contains("brass") || chest_id.contains("netherite");
            let vy = jetpack_lift_velocity(vel[1], high_tier);
            let _ = ent.set_delta_movement(host, [vel[0], vy, vel[2]]);
            let _ = ent.reset_fall_distance(host);
            let _ = ent.sync_velocity(host);
            if !creative && game_time % FUEL_WRITE_PERIOD == 0 {
                set_stack_fuel(&mut chest, &chest_id, fuel - FUEL_WRITE_PERIOD as i32);
                write_place(host, living, Place::Equip(EquipmentSlot::Chest), Some(chest));
            }
        } else if let Some(tier) = exoskeleton_tier(&chest_id) {
            if !creative && fuel <= 0 {
                return;
            }
            // Refresh the buffs every second; burn fuel twice a second only while it runs.
            if game_time % 20 == 0 {
                const EFFECTS: [&str; 3] = [
                    "minecraft:speed",
                    "minecraft:haste",
                    "minecraft:strength",
                ];
                for (id, amplifier) in EFFECTS.into_iter().zip(exoskeleton_buffs(tier)) {
                    if let (Some(amp), Some(key)) = (amplifier, host.effect_key(id)) {
                        let _ = living.add_effect(host, &ActiveEffect::new(key, 60, amp, true, false, true));
                    }
                }
            }
            if !creative && game_time % 40 == 0 {
                set_stack_fuel(&mut chest, &chest_id, fuel - 1);
                write_place(host, living, Place::Equip(EquipmentSlot::Chest), Some(chest));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn json(path: &str) -> mod_api::serde_json::Value {
        let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        mod_api::serde_json::from_str(&std::fs::read_to_string(full).unwrap()).unwrap()
    }

    #[test]
    fn every_message_key_in_the_code_is_in_the_lang_file() {
        let lang = json("assets/create_sa/lang/en_us.json");
        let lang = lang.as_object().unwrap();
        let source = include_str!("lib.rs");
        let source = &source[..source.find("#[cfg(test)]").unwrap()];
        let mut checked = 0;
        for (i, _) in source.match_indices("\"create_sa.sunrise.") {
            let rest = &source[i + 1..];
            let key = &rest[..rest.find('"').unwrap()];
            assert!(lang.contains_key(key), "{key} missing from the lang file");
            checked += 1;
        }
        assert!(checked >= 8);
        assert!(lang.keys().all(|k| k.starts_with("create_sa.sunrise.")));
    }

    #[test]
    fn fuel_items_are_single_items_in_the_creative_tab() {
        let tab = json("data/create_sa/sunrise/creative_tab/main.json");
        let items: Vec<&str> = tab["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        for id in super::FUEL_BAR_ITEMS.iter().chain(super::BLAZING_TOOLS) {
            assert!(items.contains(id), "{id} is not in the creative tab");
            let name = id.trim_start_matches("create_sa:");
            let item = json(&format!("data/create_sa/sunrise/item/{name}.json"));
            assert_eq!(item["max_stack_size"], 1, "{id} must not stack");
        }
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_sa", Box::new(StuffNAdditions))]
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
