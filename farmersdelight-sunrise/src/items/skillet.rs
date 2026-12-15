//! Skillet item (J/common/item/SkilletItem.java) — M2-06: combat wear, attack sounds, sneak placement.
use mod_api::*;

pub const ITEM: &str = "farmersdelight:skillet";
pub const BLOCK: &str = "farmersdelight:skillet";
const SOUND_WEAK: &str = "farmersdelight:item.skillet.attack.weak";
const SOUND_STRONG: &str = "farmersdelight:item.skillet.attack.strong";
const TRAY_HEAT_SOURCES: &str = "farmersdelight:tray_heat_sources";

/// `SkilletEvents#playSkilletAttackSound`'s choice: a player's blow at or below 0.8 charge is weak.
pub fn attack_sound(attacker_is_player: bool, charge: f32) -> (&'static str, f32, Option<f32>) {
    if attacker_is_player && charge <= 0.8 {
        (SOUND_WEAK, 0.8, Some(0.9))
    } else {
        // pitch 0.9 + random * 0.2
        (SOUND_STRONG, 1.0, None)
    }
}

pub struct SkilletItem;

// ---------------------------------------------------------------- held cooking (M2-07)

pub const INGREDIENT: &str = "farmersdelight:skillet_ingredient";
pub const COOKING_TIME: &str = "farmersdelight:cooking_time_length";
static SIZZLE_TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub const FLIP_TIMESTAMP: &str = "farmersdelight:skillet_flip_timestamp";
pub const FLIPPED: &str = "farmersdelight:skillet_flipped";
/// The four FD data components the skillet carries (registered in `component_types`).
pub const COMPONENT_TYPES: [&str; 4] = [INGREDIENT, COOKING_TIME, FLIP_TIMESTAMP, FLIPPED];
const HEAT_SOURCES: &str = "farmersdelight:heat_sources";
/// `SkilletBlock.MINIMUM_COOKING_TIME`.
pub const MINIMUM_COOKING_TIME: i32 = 60;

/// `SkilletBlock#getSkilletCookingTime`: the recipe time (600 when absent) as whole seconds × 0.2,
/// less 0.05 per Fire Aspect level, back in ticks, clamped to `[60, original]`.
pub fn skillet_cooking_time(original: i32, fire_aspect: i32) -> i32 {
    let time = if original > 0 { original } else { 600 };
    let seconds = time / 20;
    let mut reduction = 0.2f32;
    if fire_aspect > 0 {
        reduction -= fire_aspect as f32 * 0.05;
    }
    let result = (seconds as f32 * reduction) as i32 * 20;
    // Mth.clamp(value, min, max) = value < min ? min : min(value, max)
    if result < MINIMUM_COOKING_TIME {
        MINIMUM_COOKING_TIME
    } else {
        result.min(original)
    }
}

pub(crate) fn patch_of(stack: &ItemStack) -> Compound {
    stack
        .components()
        .map(|c| c.as_nbt().clone())
        .unwrap_or_default()
}

fn ingredient_of(host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    match patch_of(stack).get(&INGREDIENT.into()) {
        Some(Tag::Compound(c)) => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

fn cooking_time_of(stack: &ItemStack) -> Option<i32> {
    match patch_of(stack).get(&COOKING_TIME.into()) {
        Some(Tag::Int(t)) => Some(*t),
        _ => None,
    }
}

/// The skillet with FD's cooking components set (`Some`) or all four removed (`None`).
fn with_cooking(
    host: &dyn Host,
    skillet: &ItemStack,
    cooking: Option<(&ItemStack, i32)>,
) -> ItemStack {
    let mut patch = patch_of(skillet);
    for key in COMPONENT_TYPES {
        patch.remove(&key.into());
    }
    if let Some((unit, time)) = cooking
        && let Some(nbt) = unit.to_nbt(host)
    {
        patch.insert(INGREDIENT.into(), Tag::Compound(nbt));
        patch.insert(COOKING_TIME.into(), Tag::Int(time));
    }
    let mut out = skillet.clone();
    let _ = out.set_components(patch);
    out
}

fn fire_aspect(stack: &ItemStack) -> i32 {
    match patch_of(stack).get(&"minecraft:enchantments".into()) {
        Some(Tag::Compound(levels)) => match levels.get(&"minecraft:fire_aspect".into()) {
            Some(Tag::Int(l)) => *l,
            _ => 0,
        },
        _ => 0,
    }
}

/// `SkilletItem#isPlayerNearHeatSource`: on fire, or any heat source (lit or not, as the reference
/// reads only the tag) in the 3×3×3 around the player's block.
fn near_heat(host: &dyn Host, player: PlayerRef) -> bool {
    let e = player.entity();
    if e.fire_ticks(host).is_some_and(|t| t > 0) {
        return true;
    }
    let (Some(level), Some(pos)) = (player.level(host), e.block_position(host)) else {
        return false;
    };
    (-1..=1).any(|dx| {
        (-1..=1).any(|dy| {
            (-1..=1).any(|dz| {
                level
                    .block_state(host, [pos[0] + dx, pos[1] + dy, pos[2] + dz])
                    .is_some_and(|s| crate::tags::block_in_tag(host.tags(), s.block(), HEAT_SOURCES) == Some(true))
            })
        })
    })
}

fn under_water(host: &dyn Host, player: PlayerRef) -> bool {
    let e = player.entity();
    let (Some(level), Some(eye)) = (player.level(host), e.eye_position(host)) else {
        return false;
    };
    let at = [
        eye[0].floor() as i32,
        eye[1].floor() as i32,
        eye[2].floor() as i32,
    ];
    let water = host
        .block_state_id("minecraft:water")
        .and_then(|w| w.fluid_state(&host.block_states()));
    level
        .fluid_state(host, at)
        .zip(water)
        .is_some_and(|(f, w)| f.fluid == w.fluid)
}

fn campfire_result(host: &dyn Host, level: LevelRef, stack: &ItemStack) -> Option<RecipeMatch> {
    let kind = Identifier::parse("minecraft:campfire_cooking").ok()?;
    level
        .recipe_for(host, &kind, &RecipeInput::Single(stack.clone()))
        .ok()
        .flatten()
}

fn other(hand: Hand) -> Hand {
    match hand {
        Hand::Main => Hand::Off,
        Hand::Off => Hand::Main,
    }
}

/// The duration a bare skillet answers so a click starts a use; `on_use_start` replaces it.
const USE_PROBE: i32 = 72_000;

/// `SkilletItem#use`, at the use's start on both sides (`LivingEntity.startUsingItem`): near a heat
/// source, with an ingredient already in the skillet or a campfire-cookable stack in the other hand
/// (not under water), the use runs for `getSkilletCookingTime`; otherwise it is cancelled. The
/// server stores one unit in the skillet and leaves the rest in the other hand.
pub fn on_use_start(host: HostSide<'_>, event: &mut LivingEntityUseItemStartEvent<'_>) -> Flow {
    if event.entity.is_some() {
        return Flow::Continue;
    }
    let (read, player): (&dyn Host, Option<PlayerRef>) = match &host {
        HostSide::Server(h) => (&**h, h.players().acting_player()),
        HostSide::Client(h) => (&**h, h.local_player()),
    };
    if event.stack.item().id(read) != Some(ITEM) {
        return Flow::Continue;
    }
    let Some(player) = player else {
        return Flow::Continue;
    };
    let fa = fire_aspect(event.stack);
    if !near_heat(read, player) {
        event.cancelled = true;
        return Flow::Continue;
    }
    if ingredient_of(read, event.stack).is_some()
        && let Some(time) = cooking_time_of(event.stack)
    {
        event.duration = skillet_cooking_time(time, fa);
        return Flow::Continue;
    }
    let hand = event.hand;
    let cooking = read
        .living(player.entity())
        .and_then(|l| l.with_hand_item(read, other(hand), |v| v.project()))
        .flatten();
    let recipe = player
        .level(read)
        .zip(cooking.as_ref())
        .and_then(|(level, c)| campfire_result(read, level, c));
    let underwater = under_water(read, player);
    let (Some(cooking), Some(recipe)) = (cooking, recipe) else {
        event.cancelled = true;
        if let HostSide::Server(h) = host {
            let _ = player.action_bar(
                h,
                Text::translate("item.farmersdelight.skillet.how_to_cook", vec![]),
            );
        }
        return Flow::Continue;
    };
    if underwater {
        event.cancelled = true;
        if let HostSide::Server(h) = host {
            let _ = player.action_bar(
                h,
                Text::translate("item.farmersdelight.skillet.underwater", vec![]),
            );
        }
        return Flow::Continue;
    }
    let time = recipe.processing_time as i32;
    event.duration = skillet_cooking_time(time, fa);
    if let HostSide::Server(h) = host
        && let Some(living) = h.living(player.entity())
    {
        let split = cooking.split(1);
        if let Some(unit) = split.taken {
            let next = with_cooking(&*h, event.stack, Some((&unit, time)));
            let _ = living.set_hand_item(h, hand, Some(next));
            // The reference sets the other hand to the copy the unit was split from (count − 1).
            let _ = living.set_hand_item(h, other(hand), split.remainder);
        }
    }
    Flow::Continue
}

#[crate::engine::part]
impl ItemPart for SkilletItem {
    /// `SkilletItem#getUseDuration`. Always above 0 so a right click starts a use on both sides
    /// (the engine then treats the skillet as used over time); `on_use_start` sets the real
    /// time or cancels.
    fn use_duration(&self, _: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = match cooking_time_of(event.stack) {
            Some(time) => skillet_cooking_time(time, fire_aspect(event.stack)),
            None => USE_PROBE,
        };
    }

    /// `SkilletItem#onUseTick` (client, no flip in progress): a sizzle 1 tick in 50 while cooking held food.
    fn on_use_tick(&self, host: HostSide<'_>, event: &mut OnUseTickEvent<'_>) {
        let HostSide::Client(host) = host else {
            return;
        };
        if !is_cooking(event.stack) {
            return;
        }
        let tick = SIZZLE_TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut rng = crate::blocks::stove::ClientRng::new([event.remaining, 0, 0], tick as i64);
        if rng.next() >= 0.02 {
            return;
        }
        let Some(at) = host
            .local_player()
            .and_then(|p| p.entity().position(&*host))
        else {
            return;
        };
        crate::blocks::skillet::sizzle(&*host, at, SoundSource::Players, rng.next());
    }

    /// `SkilletItem#releaseUsing`: an early release gives the ingredient back.
    fn release_using(&self, host: HostSide<'_>, event: &mut ReleaseUsingEvent<'_>) {
        let HostSide::Server(host) = host else { return };
        let Some(ingredient) = ingredient_of(&*host, event.stack) else {
            return;
        };
        let Some(player) = host.players().acting_player() else {
            return;
        };
        let Some(living) = host.living(player.entity()) else {
            return;
        };
        let hand = living.used_item_hand(&*host).unwrap_or(Hand::Main);
        let cleared = with_cooking(&*host, event.stack, None);
        let _ = living.set_hand_item(host, hand, Some(cleared));
        let _ = host.transaction(|host, tx| {
            crate::inventory::give_or_drop(host, tx, player, ingredient.clone());
            Ok::<_, ()>(())
        });
    }

    /// The bar shows cooking progress in `0xFF8B4F` (`getBarWidth`/`getBarColor`).
    fn item_bar(&self, host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let Some(time) = cooking_time_of(event.stack) else {
            return;
        };
        let total = skillet_cooking_time(time, fire_aspect(event.stack)).max(1);
        let remaining = host
            .local_player()
            .and_then(|p| host.living(p.entity()))
            .and_then(|l| l.item_use_remaining(host))
            .unwrap_or(total);
        let width = (13.0 - (total + remaining) as f32 * 13.0 / total as f32 + 13.0)
            .round()
            .clamp(0.0, 13.0) as i32;
        *event.bar = Some((width, 0xFF8B4F));
    }

    /// `SkilletItem#postHurtEnemy`: 1 more wear per hit, on top of `Weapon(1)` (reference: 2 per hit, Q17).
    fn hurt_enemy(&self, host: &mut dyn ServerHost, _: &mut HurtEnemyEvent<'_>) {
        if let Some(living) = host
            .players()
            .acting_player()
            .and_then(|p| host.living(p.entity()))
        {
            let _ = living.hurt_and_break(host, EquipmentSlot::MainHand, 1);
        }
    }

    /// `SkilletItem#place`: the skillet goes down as a block only while sneaking. Otherwise the
    /// click is left alone so the item's own `use` (held cooking) runs.
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        // Server only, as at Horizon; the client predicts vanilla.
        let HostSide::Server(host) = host else {
            return None;
        };
        crate::compat::claimed((|| -> Flow {
            let Some(player) = host.players().acting_player() else {
                return Flow::Continue;
            };
            if player.entity().is_shift_key_down(&*host) != Some(true) {
                return Flow::Continue;
            }
            place(host, player, event);
            Flow::Cancel
        })())
    }
}

fn place(host: &mut dyn ServerHost, player: PlayerRef, event: &UseOnEvent<'_>) {
    let Some(level) = player.level(&*host) else {
        return;
    };
    let clicked = event.pos;
    let replaceable = |host: &dyn Host, pos: [i32; 3]| {
        // BlockState#canBeReplaced for placement: air or #minecraft:replaceable (water included).
        level.block_state(host, pos).is_some_and(|s| {
            host.block_state_string(s).is_some_and(|n| {
                n.starts_with("minecraft:air") || n.starts_with("minecraft:cave_air")
            }) || crate::tags::block_in_tag(host.tags(), s.block(), "minecraft:replaceable") == Some(true)
        })
    };
    let pos = if replaceable(&*host, clicked) {
        clicked
    } else {
        [
            clicked[0] + event.face[0],
            clicked[1] + event.face[1],
            clicked[2] + event.face[2],
        ]
    };
    if !replaceable(&*host, pos) {
        return;
    }
    let Some(state) = placement_state(host, level, player, pos) else {
        return;
    };
    if level.set_block(
        host,
        pos,
        state,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    ) != Ok(true)
    {
        return;
    }
    // SkilletBlockEntity keeps the placed stack (enchantments, damage) for the drop (M2-09).
    if let Some(be) = host.block_entity(level, pos)
        && let Some(nbt) = event.stack.to_nbt(&*host)
    {
        let mut data = Compound::new();
        data.insert("Skillet".into(), Tag::Compound(nbt));
        let _ = be.merge_data(host, data);
    }
    let at = [
        pos[0] as f64 + 0.5,
        pos[1] as f64 + 0.5,
        pos[2] as f64 + 0.5,
    ];
    // BlockItem#place: the block's place sound at (volume + 1) / 2, pitch × 0.8 (lantern: 1.0, 1.0).
    level.play_sound(
        host,
        "minecraft:block.lantern.place",
        at,
        SoundSource::Blocks,
        1.0,
        0.8,
        None,
    );
    // BlockItem#place fires `minecraft:placed_block`; a mod cannot fire a `minecraft:` trigger
    // (E-33), so FD's own criterion for it is granted directly (A44).
    grant_criterion(host, player, "farmersdelight:main/place_skillet", "skillet");
    if player.is_creative(&*host) != Some(true)
        && let Some(living) = host.living(player.entity())
    {
        let _ = living.set_hand_item(host, event.hand, event.stack.clone().shrink(1));
    }
}

/// Grants one criterion of one of FD's advancements to `player` (the console's
/// `advancement grant … only`), for the vanilla trigger a mod cannot fire (E-33; A44).
pub fn grant_criterion(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    advancement: &str,
    criterion: &str,
) {
    if let Some(name) = player.name(&*host).map(str::to_owned) {
        let _ = host.commands().run_command(&format!(
            "advancement grant {name} only {advancement} {criterion}"
        ));
    }
}

/// `SkilletBlock#getStateForPlacement`: facing the way the player looks, waterlogged in water,
/// `support` over a tray heat source.
fn placement_state(
    host: &dyn Host,
    level: LevelRef,
    player: PlayerRef,
    pos: [i32; 3],
) -> Option<BlockState> {
    let base = host.block_state_id(BLOCK)?;
    let facing = player.entity().direction(host).unwrap_or("north");
    let water = level.fluid_state(host, pos).is_some_and(|f| {
        f.source
            && host
                .block_state_id("minecraft:water")
                .and_then(|w| w.fluid_state(&host.block_states()))
                .is_some_and(|w| w.fluid == f.fluid)
    });
    let below = level.block_state(host, [pos[0], pos[1] - 1, pos[2]]);
    let support =
        below.is_some_and(|s| crate::tags::block_in_tag(host.tags(), s.block(), TRAY_HEAT_SOURCES) == Some(true));
    let with = |s: BlockState, k: &str, v: &str| {
        host.block_state_id(&set_prop(&host.block_state_string(s)?, k, v))
    };
    let s = with(base, "facing", facing)?;
    let s = with(s, "waterlogged", if water { "true" } else { "false" })?;
    with(s, "support", if support { "true" } else { "false" })
}

/// Replace one property in a state string `ns:block[a=b,c=d]`.
pub fn set_prop(state: &str, key: &str, value: &str) -> String {
    let Some((name, rest)) = state.split_once('[') else {
        return format!("{state}[{key}={value}]");
    };
    let props: Vec<String> = rest
        .trim_end_matches(']')
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) if k == key => format!("{k}={value}"),
            _ => kv.to_owned(),
        })
        .collect();
    format!("{name}[{}]", props.join(","))
}

/// `PlayerMixin` → `playSkilletAttackSound`: only when the *victim* is a player (Q2), the
/// attacker holds a skillet in the main hand; weak at ≤ 0.8 charge, else strong.
pub fn on_attack(host: &mut dyn ServerHost, event: &AttackEntityEvent<'_>) {
    if event.kind != "minecraft:player" {
        return;
    }
    let Some(attacker) = host.players().acting_player() else {
        return;
    };
    let Some(living) = host.living(attacker.entity()) else {
        return;
    };
    let Some(held) = living
        .with_hand_item(&*host, Hand::Main, |v| v.project())
        .flatten()
    else {
        return;
    };
    if held.item().id(&*host) != Some(ITEM) {
        return;
    }
    let charge = attacker.attack_strength_scale(&*host, 0.5).unwrap_or(1.0);
    let Some(level) = attacker.level(&*host) else {
        return;
    };
    let (sound, volume, pitch) = attack_sound(true, charge);
    let pitch = pitch.unwrap_or_else(|| {
        0.9 + level.with_random(&mut *host, |r| r.next_float()).unwrap_or(0.5) * 0.2
    });
    let at = attacker.entity().position(&*host).unwrap_or(event.pos);
    level.play_sound(host, sound, at, SoundSource::Players, volume, pitch, None);
}

/// `SkilletItem#finishUsingItem`: the cooked result to the inventory (or dropped), one more of the
/// other hand used up, the components cleared.
pub fn on_finish(host: HostSide<'_>, event: &mut LivingEntityUseItemFinishEvent<'_>) {
    let HostSide::Server(host) = host else { return };
    if event.stack.item().id(&*host) != Some(ITEM) {
        return;
    }
    let Some(player) = host.players().acting_player() else {
        return;
    };
    // ServerPlayer#completeUsingItem fires `minecraft:consume_item` for any finished use; the
    // engine fires it for consumables only, so the skillet fires it itself (Sunrise 9425651's
    // `trigger_consume_item`: E-34 closed, A44's use half retired).
    let _ = player.trigger_consume_item(host, event.stack);
    let Some(ingredient) = ingredient_of(&*host, event.stack) else {
        return;
    };
    let Some(level) = player.level(&*host) else {
        return;
    };
    if let Some(recipe) = campfire_result(&*host, level, &ingredient) {
        let result = recipe.output;
        let _ = host.transaction(|host, tx| {
            crate::inventory::give_or_drop(host, tx, player, result.clone());
            Ok::<_, ()>(())
        });
    }
    if let Some(living) = host.living(player.entity()) {
        let other_hand = other(event.hand);
        let rest = living
            .with_hand_item(&*host, other_hand, |v| v.project())
            .flatten()
            .and_then(|s| s.shrink(1));
        let _ = living.set_hand_item(host, other_hand, rest);
    }
    *event.result = Some(with_cooking(&*host, event.stack, None));
}

// ---------------------------------------------------------------- flip renderer (E-16)

/// The registered special model type of the flip node (`minecraft:special` in the override).
pub const FLIP_SPECIAL: &str = "ported_farmersdelight:skillet_flip";
/// The pan model the flip node draws (FD's `farmersdelight:item/skillet_cooking`).
const FLIP_PAN_MODEL: &str = "farmersdelight:item/skillet_cooking";
/// `SkilletFlipItemRenderer.SpecialRenderer`'s vertical hop.
const FLIP_MAX_H: f32 = 0.4;

/// Register the flip node as a special item model renderer.
pub fn register_renderer(renderers: &mut dyn SpecialModelRenderers) {
    let Ok(kind) = Identifier::parse(FLIP_SPECIAL) else {
        return;
    };
    renderers.register(
        kind,
        SpecialModelFactory::new(
            |_: SpecialModelConfig<'_>| Ok(()),
            |(), context: &dyn SpecialModelBakeContext| {
                let geometry = context.bake_model(FLIP_PAN_MODEL)?;
                Ok(SkilletFlip { geometry })
            },
        ),
    );
}

/// A component descriptor for one of FD's raw skillet components.
struct RawComponent(&'static str);
impl Component for RawComponent {
    type Value = Tag;
    fn id(&self) -> &str {
        self.0
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// The baked flip renderer: the pan geometry, drawn with the flip pose.
pub struct SkilletFlip {
    geometry: SpecialModelGeometry,
}

/// What one draw of the flip node reads from its stack.
pub struct FlipArgument {
    timestamp: i64,
    flipped: bool,
    ingredient: Option<ItemStack>,
}

impl SpecialModelRenderer for SkilletFlip {
    type Argument = FlipArgument;

    fn extract_argument(
        &self,
        host: &dyn ClientHost,
        stack: &SpecialModelStack<'_>,
        _: &SpecialModelContext,
    ) -> FlipArgument {
        let timestamp = match stack.get(&RawComponent(FLIP_TIMESTAMP)) {
            Some(Tag::Long(t)) => t,
            _ => -1,
        };
        let flipped = matches!(stack.get(&RawComponent(FLIPPED)), Some(Tag::Byte(b)) if b != 0);
        let ingredient = match stack.get(&RawComponent(INGREDIENT)) {
            Some(Tag::Compound(c)) => ItemStack::from_nbt(host, &c),
            _ => None,
        };
        FlipArgument {
            timestamp,
            flipped,
            ingredient,
        }
    }

    fn submit(
        &self,
        argument: &FlipArgument,
        context: &SpecialModelContext,
        collector: &mut SpecialModelCollector<'_>,
    ) -> Result<(), String> {
        // FD computes `animation` inside the ingredient block; with no ingredient it stays 0.
        let mut animation = 0.0f32;
        if let Some(ingredient) = &argument.ingredient {
            if argument.timestamp != -1 && context.display != ItemDisplayContext::Gui {
                let now = context.game_time.unwrap_or(0);
                let progress = (now - argument.timestamp) as f32 + context.partial_tick;
                animation = (progress / FLIP_TIME as f32).clamp(0.0, 1.0);
            }
            let mut m = translate(0.5, 1.0 / 16.0, 0.5);
            if argument.timestamp != -1 && context.display != ItemDisplayContext::Gui {
                m = compose(&m, &translate(0.0, FLIP_MAX_H * (animation * std::f32::consts::PI).sin(), 0.0));
                let rotation = if argument.flipped { animation + 1.0 } else { animation };
                m = compose(&m, &rotate_x(180.0 * rotation));
            } else {
                m = compose(&m, &rotate_x(if argument.flipped { 180.0 } else { 0.0 }));
            }
            m = compose(&m, &rotate_x(90.0));
            m = compose(&m, &scale(0.5));
            collector.with_pose(m, |c| {
                c.submit_stack(ingredient, ItemDisplayContext::Fixed)
            })?;
        }
        let mut m = translate(0.5, 0.5, 0.5);
        if animation != 0.0 && first_person(context.display) {
            m = compose(&m, &translate(0.0, 0.0, 1.0));
            m = compose(&m, &rotate_x(-(animation * std::f32::consts::TAU).sin() * 15.0));
            m = compose(&m, &translate(0.0, 0.0, -1.0));
            m = compose(&m, &translate(0.0, 0.0, -(animation * std::f32::consts::PI).sin() * 0.2));
        }
        collector.with_pose(m, |c| {
            c.submit_model(
                &self.geometry,
                SpecialModelTints::default(),
                SpecialModelSubmitOptions::default(),
            )
        })
    }
}

fn first_person(display: ItemDisplayContext) -> bool {
    matches!(
        display,
        ItemDisplayContext::FirstPersonLeftHand | ItemDisplayContext::FirstPersonRightHand
    )
}

/// A row-major 3×4 affine: `[m00 m01 m02 tx, m10 m11 m12 ty, m20 m21 m22 tz]`.
type Affine = [f32; 12];

fn translate(x: f32, y: f32, z: f32) -> Affine {
    [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, z]
}

fn scale(s: f32) -> Affine {
    [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0]
}

fn rotate_x(degrees: f32) -> Affine {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [1.0, 0.0, 0.0, 0.0, 0.0, cos, -sin, 0.0, 0.0, sin, cos, 0.0]
}

/// `a` then `b`, as a matrix product `a · b` (the later transform applies first to the point).
fn compose(a: &Affine, b: &Affine) -> Affine {
    let mut out = [0.0; 12];
    for row in 0..3 {
        for col in 0..3 {
            out[row * 4 + col] = (0..3).map(|k| a[row * 4 + k] * b[k * 4 + col]).sum();
        }
        out[row * 4 + 3] = a[row * 4 + 3]
            + (0..3)
                .map(|k| a[row * 4 + k] * b[k * 4 + 3])
                .sum::<f32>();
    }
    out
}

pub const IS_COOKING: &str = "farmersdelight:skillet/is_cooking";

/// `SkilletItem.FLIP_TIME`: ticks one flip animation runs.
pub const FLIP_TIME: i64 = 12;
const SOUND_ADD_FOOD: &str = "farmersdelight:block.skillet.add_food";
const SOUND_SIZZLE: &str = "farmersdelight:block.skillet.sizzle";

/// The flip timestamp component, if set.
pub fn flip_timestamp_of(stack: &ItemStack) -> Option<i64> {
    match patch_of(stack).get(&FLIP_TIMESTAMP.into()) {
        Some(Tag::Long(t)) => Some(*t),
        _ => None,
    }
}

/// The flipped component (`SkilletItem` toggles it when a flip ends).
pub fn flipped_of(stack: &ItemStack) -> bool {
    matches!(patch_of(stack).get(&FLIPPED.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// `skillet` with the flip timestamp and flipped component set, kept or removed.
fn with_flip(skillet: &ItemStack, timestamp: Option<i64>, flipped: Option<bool>) -> ItemStack {
    let mut patch = patch_of(skillet);
    match timestamp {
        Some(t) => {
            patch.insert(FLIP_TIMESTAMP.into(), Tag::Long(t));
        }
        None => {
            patch.remove(&FLIP_TIMESTAMP.into());
        }
    }
    match flipped {
        Some(f) => {
            patch.insert(FLIPPED.into(), Tag::Byte(f as i8));
        }
        None => {
            patch.remove(&FLIPPED.into());
        }
    }
    let mut out = skillet.clone();
    let _ = out.set_components(patch);
    out
}

/// `SkilletItem#onUseTick`, both sides: the flip state machine and its sizzle sounds. The
/// sounds are the client's, as FD's (`level.isClientSide`).
pub fn on_use_tick(host: HostSide<'_>, event: &mut LivingEntityUseItemTickEvent<'_>) -> Flow {
    let read: &dyn Host = match &host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    if event.stack.item().id(read) != Some(ITEM) {
        return Flow::Continue;
    }
    let player = match &host {
        HostSide::Server(h) => h.players().acting_player(),
        HostSide::Client(h) => h.local_player(),
    };
    let Some(player) = player else {
        return Flow::Continue;
    };
    let Some(level) = player.level(read) else {
        return Flow::Continue;
    };
    let Some(game_time) = level.game_time(read) else {
        return Flow::Continue;
    };
    let position = player.entity().position(read).unwrap_or([0.0; 3]);
    match flip_timestamp_of(event.stack) {
        Some(timestamp) => {
            let elapsed = game_time - timestamp;
            if elapsed > FLIP_TIME {
                let next = with_flip(event.stack, None, Some(!flipped_of(event.stack)));
                if let HostSide::Server(h) = host
                    && let Some(living) = h.living(player.entity())
                {
                    let _ = living.set_hand_item(h, event.hand, Some(next));
                }
            } else if let HostSide::Client(h) = host {
                if elapsed == FLIP_TIME - 8 {
                    play_at(h, level, SOUND_ADD_FOOD, position);
                } else {
                    let roll = level
                        .with_random(h, |r| r.next_int_bound(50))
                        .unwrap_or(1);
                    if (roll == 0 && elapsed < FLIP_TIME - 8) || elapsed > FLIP_TIME - 3 {
                        play_at(h, level, SOUND_SIZZLE, position);
                    }
                }
            }
        }
        None => {
            if let HostSide::Client(h) = host {
                let roll = level
                    .with_random(h, |r| r.next_int_bound(50))
                    .unwrap_or(1);
                if roll == 0 {
                    play_at(h, level, SOUND_SIZZLE, position);
                }
            }
        }
    }
    Flow::Continue
}

/// `level.playSound(player, entity, sound, PLAYERS, 0.4, random * 0.2 + 0.9)`.
fn play_at(host: &mut dyn ClientHost, level: LevelRef, sound: &str, at: [f64; 3]) {
    let pitch = level
        .with_random(host, |r| r.next_float())
        .unwrap_or(0.5)
        * 0.2
        + 0.9;
    let mut play = SoundPlay::ui(sound);
    play.source = SoundSource::Players;
    play.position = at;
    play.relative = false;
    play.attenuation = SoundAttenuation::Linear;
    play.volume = 0.4;
    play.pitch = pitch;
    let _ = host.play_local_sound(&play, 0);
}

/// The registered serverbound flip payload, kept for the client's send.
pub static FLIP_PAYLOAD: std::sync::OnceLock<ToServer<()>> = std::sync::OnceLock::new();

/// `FarmersDelightClient`'s pre-attack callback: a left click while using the skillet asks the
/// server to start a flip. FD also tests `clickCount != 0`; the engine's event has no click
/// count, so a press acts on the first click too.
pub fn on_interaction_key(
    host: &mut dyn ClientHost,
    event: &InteractionKeyMappingTriggeredEvent,
) {
    if event.key != InteractionKey::Attack || event.attempt != InteractionAttempt::Press {
        return;
    }
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    if living.item_use_remaining(host).is_none() {
        return;
    }
    let using_skillet = [Hand::Main, Hand::Off].into_iter().any(|hand| {
        living
            .with_hand_item(host, hand, |v| v.project())
            .flatten()
            .is_some_and(|s| {
                s.item().id(host) == Some(ITEM)
                    && is_cooking(&s)
                    && flip_timestamp_of(&s).is_none()
            })
    });
    if using_skillet
        && let Some(token) = FLIP_PAYLOAD.get()
    {
        let _ = token.send(host, &());
    }
}

/// The server's answer to the flip payload: `stack.set(FLIP_TIMESTAMP, gameTime)` on the
/// in-use skillet (`FlipSkilletPayload#handle`). The engine lends no "use item" read, so the
/// hand using the skillet is found by holding one with an ingredient.
pub fn on_flip_request(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    if living.item_use_remaining(&*host).is_none() {
        return;
    }
    let Some(game_time) = player
        .level(&*host)
        .and_then(|level| level.game_time(&*host))
    else {
        return;
    };
    for hand in [Hand::Main, Hand::Off] {
        let Some(stack) = living
            .with_hand_item(&*host, hand, |v| v.project())
            .flatten()
        else {
            continue;
        };
        if stack.item().id(&*host) != Some(ITEM) || !is_cooking(&stack) {
            continue;
        }
        let next = with_flip(&stack, Some(game_time), None);
        let _ = living.set_hand_item(host, hand, Some(next));
        return;
    }
}

/// `SkilletCookingConditionalItemModelProperty`: the stack holds an ingredient.
pub fn is_cooking(stack: &ItemStack) -> bool {
    patch_of(stack).contains_key(&INGREDIENT.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooking_time_formula() {
        assert_eq!(skillet_cooking_time(600, 0), 120); // 30 s × 0.2
        assert_eq!(skillet_cooking_time(600, 1), 80); // × 0.15 → 4.5 s → 4 s
        assert_eq!(skillet_cooking_time(600, 2), 60); // × 0.10 → 3 s
        assert_eq!(skillet_cooking_time(600, 3), 60); // clamped to the minimum
        assert_eq!(skillet_cooking_time(0, 0), 0); // the max is the *original* time (0): no use
        assert_eq!(skillet_cooking_time(100, 0), 60);
        assert_eq!(skillet_cooking_time(200, 0), 60); // 10 s × 0.2 = 2 s = 40 → min 60
    }

    #[test]
    fn flip_affine_composes_like_a_pose_stack() {
        fn apply(m: &Affine, p: [f32; 3]) -> [f32; 3] {
            [
                m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
                m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
                m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
            ]
        }
        // The later transform applies first: translate up one, then rotate +90 about X
        // (y -> z, z -> -y).
        let m = compose(&rotate_x(90.0), &translate(0.0, 1.0, 0.0));
        let p = apply(&m, [0.0, 0.0, 0.0]);
        assert!(p[0].abs() < 1e-6 && p[1].abs() < 1e-6 && (p[2] - 1.0).abs() < 1e-6, "{p:?}");
        // A point on +Y goes to +Z after a +90 rotation about X (right-handed).
        let q = apply(&rotate_x(90.0), [0.0, 1.0, 0.0]);
        assert!(q[1].abs() < 1e-6 && (q[2] - 1.0).abs() < 1e-6, "{q:?}");
    }

    #[test]
    fn attack_sound_choice() {
        assert_eq!(attack_sound(true, 0.5).0, SOUND_WEAK);
        assert_eq!(attack_sound(true, 0.8).0, SOUND_WEAK);
        assert_eq!(attack_sound(true, 0.81).0, SOUND_STRONG);
        assert_eq!(attack_sound(false, 0.1).0, SOUND_STRONG);
    }

    #[test]
    fn state_strings() {
        assert_eq!(
            set_prop(
                "farmersdelight:skillet[facing=north,half=bottom,support=false]",
                "facing",
                "east"
            ),
            "farmersdelight:skillet[facing=east,half=bottom,support=false]"
        );
    }
}
