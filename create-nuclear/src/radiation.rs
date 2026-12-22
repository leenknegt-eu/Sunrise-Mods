//! Radiation: the data a living entity carries, and the per-tick dose
//! calculation, ported from `RadiationCapability`.
//!
//! Upstream stores `{radiation, hash, lastBiome, contagionDose, contagionTicks}`
//! in the `createnuclear:radiation` attachment, synced to clients. The item
//! dose comes from items implementing `IRadiationSource` plus the
//! `RadiationRegistry` values; the biome dose from the irradiated wasteland;
//! and a contagion dose is spread by the radiation effect and leaking pipes.

use crate::content::IRRADIATED_RESISTANCE;
use mod_api::{Compound, Tag};
use std::sync::RwLock;

/// The item doses registered by `CNRadiationValues` plus each radiation item:
/// `(item id, dose per item)`. Uranium ore block items also carry a dose.
pub const ITEM_RADIATION: &[(&str, f64)] = &[
    // `RadiationItem`s.
    ("createnuclear:yellowcake", 4.0),
    ("createnuclear:enriched_yellowcake", 2.0),
    ("createnuclear:raw_uranium", 3.0),
    ("createnuclear:uranium_powder", 2.0),
    ("createnuclear:uranium_rod", 100.0),
    // `RadiationBucketItem`s: 20 for uranium; the others have none.
    ("createnuclear:uranium_bucket", 20.0),
    // `UraniumOreItem`s (the ore blocks' items): 3 each.
    ("createnuclear:uranium_ore", 3.0),
    ("createnuclear:deepslate_uranium_ore", 3.0),
    ("createnuclear:raw_uranium_block", 27.0),
    // `RadiationRegistry`: Create's crushed uranium.
    ("create:crushed_raw_uranium", 0.5),
];

/// The biome dose: the irradiated wasteland is 25.
pub const IRRADIATED_LAND_RADIATION: f64 = 25.0;
/// The mod's irradiated biome id.
pub const IRRADIATED_LAND: &str = "createnuclear:irradiated_land";

/// The radiation a stack of `item` emits: the item's own dose times its count,
/// as `IRadiationSource.getRadiation` and `RadiationRegistry.getRadiation` do.
pub fn stack_radiation(item: &str, count: u32) -> f64 {
    let dose = ITEM_RADIATION
        .iter()
        .find(|(id, _)| *id == item)
        .map_or(0.0, |(_, dose)| *dose);
    dose * f64::from(count)
}

/// The biome's raw radiation (`RadiationRegistry` biome values).
pub fn biome_radiation(biome: &str) -> f64 {
    if biome == IRRADIATED_LAND {
        IRRADIATED_LAND_RADIATION
    } else {
        0.0
    }
}

/// The dose thresholds and amplifiers (`CRadiation` defaults).
pub const LEVEL_1: f64 = 10.0;
pub const LEVEL_2: f64 = 25.0;
pub const LEVEL_3: f64 = 50.0;
pub const AMPLIFIER_0: i32 = 0;
pub const AMPLIFIER_1: i32 = 1;
pub const AMPLIFIER_2: i32 = 2;
pub const AMPLIFIER_3: i32 = 3;

/// `RadiationCapability.applyEffects`' amplifier for a total dose.
pub fn amplifier_for(radiation: f64) -> i32 {
    if radiation < LEVEL_1 {
        AMPLIFIER_0
    } else if radiation < LEVEL_2 {
        AMPLIFIER_1
    } else if radiation < LEVEL_3 {
        AMPLIFIER_2
    } else {
        AMPLIFIER_3
    }
}

/// The damage one effect tick deals: `(1 << amplifier) * (1 - resistance)`.
pub fn effect_damage(amplifier: i32, resistance: f64) -> f32 {
    ((1i32 << amplifier) as f64 * (1.0 - resistance)) as f32
}

/// Clamp a resistance to 0..1, as `Mth.clamp` does.
pub fn clamp_resistance(resistance: f64) -> f64 {
    if resistance.is_nan() {
        return 0.0;
    }
    resistance.clamp(0.0, 1.0)
}

/// The radiation attachment's value (`RadiationCapability`'s fields).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RadiationData {
    pub radiation: f64,
    pub inventory_hash: i64,
    pub last_biome: Option<String>,
    pub contagion_dose: f64,
    pub contagion_ticks: i32,
}

impl RadiationData {
    /// `tickRadiation`'s contagion countdown, then the dose it still has.
    pub fn tick_contagion(&mut self) {
        if self.contagion_ticks > 0 {
            self.contagion_ticks -= 1;
        }
    }

    /// The contagion dose while its timer runs.
    pub fn active_contagion(&self) -> f64 {
        if self.contagion_ticks > 0 {
            self.contagion_dose
        } else {
            0.0
        }
    }

    /// The total dose: items + biome + contagion, scaled by resistance.
    pub fn total(&self, biome: Option<&str>, resistance: f64) -> f64 {
        let raw = self.radiation + biome.map_or(0.0, biome_radiation) + self.active_contagion();
        raw * (1.0 - clamp_resistance(resistance))
    }

    /// `RadiationCapability.applyContagion`.
    pub fn apply_contagion(&mut self, dose: f64, ticks: i32) {
        self.contagion_dose = dose;
        self.contagion_ticks = ticks;
    }

    /// The saved form: upstream's field names, with the optional biome.
    pub fn encode(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("radiation".into(), Tag::Double(self.radiation.to_bits()));
        c.insert("hash".into(), Tag::Long(self.inventory_hash));
        if let Some(biome) = &self.last_biome {
            c.insert("lastBiome".into(), Tag::String(biome.as_str().into()));
        }
        c.insert(
            "contagionDose".into(),
            Tag::Double(self.contagion_dose.to_bits()),
        );
        c.insert("contagionTicks".into(), Tag::Int(self.contagion_ticks));
        c
    }

    /// Read the saved form; missing fields are the defaults, as upstream's
    /// `optionalFieldOf`s.
    pub fn decode(c: &Compound) -> Self {
        let double = |key: &str| match c.get(&key.into()) {
            Some(Tag::Double(v)) => f64::from_bits(*v),
            Some(Tag::Float(v)) => f64::from(*v),
            Some(Tag::Int(v)) => f64::from(*v),
            _ => 0.0,
        };
        let int = |key: &str| match c.get(&key.into()) {
            Some(Tag::Int(v)) => *v,
            Some(Tag::Long(v)) => *v as i32,
            _ => 0,
        };
        Self {
            radiation: double("radiation"),
            inventory_hash: match c.get(&"hash".into()) {
                Some(Tag::Long(v)) => *v,
                Some(Tag::Int(v)) => i64::from(*v),
                _ => 0,
            },
            last_biome: match c.get(&"lastBiome".into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            },
            contagion_dose: double("contagionDose"),
            contagion_ticks: int("contagionTicks"),
        }
    }
}

/// The installed attachment key.
static KEY: RwLock<Option<mod_api::AttachmentKey<RadiationData>>> = RwLock::new(None);

/// Keep the key the registrar issued.
pub fn install_key(key: mod_api::AttachmentKey<RadiationData>) {
    if let Ok(mut current) = KEY.write() {
        *current = Some(key);
    }
}

/// The installed key, if registration succeeded.
pub fn key() -> Option<mod_api::AttachmentKey<RadiationData>> {
    KEY.read().ok().and_then(|k| k.clone())
}

/// The attachment's persistence codec.
pub const RADIATION_CODEC: mod_api::AttachmentCodec<RadiationData> = mod_api::AttachmentCodec::new(
    |data, _ctx| Ok(Some(data.encode())),
    |saved, _ctx| Ok(RadiationData::decode(saved)),
);

/// The attachment's client-sync codec.
pub const RADIATION_SYNC_CODEC: mod_api::AttachmentSyncCodec<RadiationData> =
    mod_api::AttachmentSyncCodec::new(
        |data, _ctx, _initial| Ok(Some(data.encode())),
        |saved, _ctx| Ok(RadiationData::decode(saved)),
    );

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_doses_scale_with_the_stack() {
        assert_eq!(stack_radiation("createnuclear:uranium_rod", 1), 100.0);
        assert_eq!(stack_radiation("createnuclear:uranium_rod", 3), 300.0);
        assert_eq!(stack_radiation("createnuclear:yellowcake", 2), 8.0);
        assert_eq!(stack_radiation("minecraft:dirt", 64), 0.0);
    }

    #[test]
    fn the_irradiated_biome_is_25() {
        assert_eq!(biome_radiation(IRRADIATED_LAND), 25.0);
        assert_eq!(biome_radiation("minecraft:plains"), 0.0);
    }

    #[test]
    fn doses_map_to_amplifiers_at_the_thresholds() {
        assert_eq!(amplifier_for(0.0), 0);
        assert_eq!(amplifier_for(9.99), 0);
        assert_eq!(amplifier_for(10.0), 1);
        assert_eq!(amplifier_for(24.99), 1);
        assert_eq!(amplifier_for(25.0), 2);
        assert_eq!(amplifier_for(49.99), 2);
        assert_eq!(amplifier_for(50.0), 3);
        assert_eq!(amplifier_for(1000.0), 3);
    }

    #[test]
    fn resistance_scales_the_damage_and_is_clamped() {
        assert_eq!(effect_damage(0, 0.0), 1.0);
        assert_eq!(effect_damage(2, 0.0), 4.0);
        assert_eq!(effect_damage(2, 0.5), 2.0);
        assert_eq!(effect_damage(2, 1.0), 0.0);
        assert_eq!(clamp_resistance(1.5), 1.0);
        assert_eq!(clamp_resistance(-2.0), 0.0);
        assert_eq!(clamp_resistance(f64::NAN), 0.0);
    }

    #[test]
    fn the_total_is_items_plus_biome_plus_contagion_times_resistance() {
        let mut data = RadiationData {
            radiation: 4.0,
            ..RadiationData::default()
        };
        assert_eq!(data.total(None, 0.0), 4.0);
        assert_eq!(data.total(Some(IRRADIATED_LAND), 0.0), 29.0);
        assert_eq!(data.total(Some(IRRADIATED_LAND), 0.5), 14.5);
        data.apply_contagion(10.0, 2);
        assert_eq!(data.active_contagion(), 10.0);
        assert_eq!(data.total(None, 0.0), 14.0);
        data.tick_contagion();
        data.tick_contagion();
        assert_eq!(data.active_contagion(), 0.0);
        data.tick_contagion();
        assert_eq!(data.contagion_ticks, 0);
    }

    #[test]
    fn the_attachment_round_trips() {
        let data = RadiationData {
            radiation: 2.5,
            inventory_hash: -9,
            last_biome: Some("createnuclear:irradiated_land".into()),
            contagion_dose: 15.0,
            contagion_ticks: 300,
        };
        assert_eq!(RadiationData::decode(&data.encode()), data);
        // Missing fields are defaults.
        assert_eq!(
            RadiationData::decode(&Compound::new()),
            RadiationData::default()
        );
        // A malformed field is ignored, not panicked on.
        let mut c = Compound::new();
        c.insert("radiation".into(), Tag::String("x".into()));
        assert_eq!(RadiationData::decode(&c).radiation, 0.0);
    }
}

// ---------------------------------------------------------------------------
// The per-tick dose, ported from RadiationCapability's entity tick
// ---------------------------------------------------------------------------

/// The 100-tick per-target cooldown of `VicinityEffect`, shared by the effect's
/// instances as upstream's singleton field is.
#[derive(Default)]
struct Vicinity {
    cooldowns: std::collections::HashMap<u128, i64>,
    last_cleanup: i64,
}

static VICINITY: std::sync::Mutex<Option<Vicinity>> = std::sync::Mutex::new(None);

/// How far the radiation effect reaches (`areaSize` of amplifier `n` is 10).
const VICINITY_RANGE: f64 = 10.0;
/// `RadiationEffect.CONTAGION_DURATION_TICKS`.
const CONTAGION_DURATION_TICKS: i32 = 300;
/// The dose one contaminated neighbour gets (`onContaminate`).
const CONTAGION_DOSE: f64 = 15.0;

fn vicinity() -> std::sync::MutexGuard<'static, Option<Vicinity>> {
    VICINITY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The per-entity countdown that stands in for the radiation effect's own
/// duration: 100 ticks, refreshed below 40, damaging on multiples of five.
static EFFECT_TIMERS: std::sync::Mutex<Option<std::collections::HashMap<u128, i32>>> =
    std::sync::Mutex::new(None);

fn effect_timer(uuid: u128) -> i32 {
    let mut guard = EFFECT_TIMERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let map = guard.get_or_insert_with(std::collections::HashMap::new);
    let duration = map.entry(uuid).or_insert(100);
    let now = *duration;
    *duration -= 1;
    if *duration <= 40 {
        *duration = 100;
    }
    now
}

/// Forget the simulated effect timers and vicinity cooldowns when a world
/// closes: they are per-session caches like upstream's.
pub fn forget_world_state() {
    *effect_timer_map() = None;
    *vicinity() = None;
}

fn effect_timer_map() -> std::sync::MutexGuard<'static, Option<std::collections::HashMap<u128, i32>>>
{
    EFFECT_TIMERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The `createnuclear:irradiated_immune` tag's key, resolved once: a key is
/// kept across reloads, and this runs for every living entity every tick.
fn irradiated_immune_tag(host: &dyn mod_api::Host) -> Option<mod_api::TagKey> {
    static KEY: std::sync::OnceLock<Option<mod_api::TagKey>> = std::sync::OnceLock::new();
    *KEY.get_or_init(|| {
        let id = mod_api::Identifier::parse("createnuclear:irradiated_immune").ok()?;
        host.tags().key(&id)
    })
}

/// The radiation resistance from the entity's attribute (0 when it has none).
pub fn resistance(host: &dyn mod_api::Host, living: mod_api::LivingRef) -> f64 {
    clamp_resistance(
        living
            .attribute_value(host, IRRADIATED_RESISTANCE)
            .unwrap_or(0.0),
    )
}

/// Whether the entity may accumulate radiation, as `canBeIrradiated`:
/// not a spectator, not in the immune tag, no blacklisted type, and not
/// fully resistant.
pub fn can_be_irradiated(host: &dyn mod_api::Host, entity: mod_api::EntityRef, kind: &str) -> bool {
    if entity.spectator(host) == Some(true) {
        return false;
    }
    if matches!(
        kind,
        "minecraft:armor_stand" | "minecraft:item_frame" | "minecraft:glow_item_frame"
    ) {
        return false;
    }
    if let Some(tag) = irradiated_immune_tag(host)
        && let Some(kind_key) = entity.kind(host)
        && matches!(host.tags().entity_types(tag.typed()),
            mod_api::TagMembers::Members(members) if members.contains(&kind_key))
    {
        return false;
    }
    let Some(living) = host.living(entity) else {
        return false;
    };
    resistance(host, living) < 1.0
}

/// The item dose carried by a player: every inventory slot and the offhand,
/// as `computeItemRadiation(Player)` reads `items` and `offhand`.
pub fn player_item_radiation(host: &dyn mod_api::Host, player: mod_api::PlayerRef) -> f64 {
    let Some(menu) = player.container_menu(host) else {
        return 0.0;
    };
    let Some(slots) = menu.slot_count(host) else {
        return 0.0;
    };
    let mut total = 0.0;
    // The player's inventory menu: 9..45 are the main inventory and hotbar,
    // 45 the offhand; the armour slots (5..9) are not read by upstream either.
    for slot in 9..slots.min(46) {
        let Some(Some(stack)) = menu.slot(host, slot) else {
            continue;
        };
        if let Some(id) = stack.item().id(host) {
            total += stack_radiation(id, stack.count());
        }
    }
    total
}

/// One entity's radiation tick, from `RadiationCapability.tickRadiation`
/// and the radiation effect's tick.
pub fn tick(
    host: &mut dyn mod_api::ServerHost,
    entity: mod_api::EntityRef,
    kind: &str,
    dimension: &str,
) {
    if !can_be_irradiated(&*host, entity, kind) {
        return;
    }
    let Some(living) = host.living(entity) else {
        return;
    };
    let Some(key) = key() else {
        return;
    };
    let player = living.player(&*host);
    let holder = match player {
        Some(player) => mod_api::Holder::Player(player.uuid()),
        None => mod_api::Holder::Entity(entity.id()),
    };
    let Ok(mut data) = key.get(host, holder, |data| data.clone()) else {
        return;
    };

    // Item dose: the player's inventory and offhand. Mobs' equipment has no
    // API read, so their item dose stays zero.
    if let Some(player) = player {
        data.radiation = player_item_radiation(&*host, player).max(0.0);
    }

    // Biome dose, tracked for the display as upstream tracks lastBiome.
    let pos = entity
        .position(&*host)
        .map(|p| {
            [
                p[0].floor() as i32,
                p[1].floor() as i32,
                p[2].floor() as i32,
            ]
        })
        .unwrap_or([0, 0, 0]);
    let biome = host
        .level(dimension)
        .and_then(|level| level.biome_at(&*host, pos));
    data.last_biome = biome.clone();

    data.tick_contagion();
    let resistance = resistance(&*host, living);
    let raw =
        data.radiation + biome.as_deref().map_or(0.0, biome_radiation) + data.active_contagion();
    let total = raw * (1.0 - resistance);

    let _ = key.set(host, holder, data.clone());
    if player.is_some() {
        let _ = key.sync_data(host, holder);
    }

    if total <= 0.0 {
        return;
    }

    // The effect's own tick: every 5 ticks while present.
    let uuid = player.map_or_else(|| u128::from(entity.id()), |player| player.uuid());
    let duration = effect_timer(uuid);
    if duration % 5 != 0 {
        return;
    }
    let amplifier = amplifier_for(total);
    let damage = effect_damage(amplifier, resistance);
    if damage > 0.0 {
        let _ = entity.hurt(host, "createnuclear:radiation", damage, None, None);
    }

    contaminate_nearby(host, entity, pos);
}

/// `VicinityEffect.applyEffectTick`: nearby irradiatable living entities get a
/// contagion dose once per 100 ticks each.
fn contaminate_nearby(
    host: &mut dyn mod_api::ServerHost,
    source: mod_api::EntityRef,
    pos: [i32; 3],
) {
    let Some(source_level) = source.level(&*host) else {
        return;
    };
    let level = source_level;
    let Some(game_time) = level.game_time(&*host) else {
        return;
    };
    let min = [
        pos[0] as f64 + 0.5 - VICINITY_RANGE,
        pos[1] as f64 + 0.5 - VICINITY_RANGE,
        pos[2] as f64 + 0.5 - VICINITY_RANGE,
    ];
    let max = [
        pos[0] as f64 + 0.5 + VICINITY_RANGE,
        pos[1] as f64 + 0.5 + VICINITY_RANGE,
        pos[2] as f64 + 0.5 + VICINITY_RANGE,
    ];

    let mut candidates: Vec<(mod_api::Holder, u128)> = Vec::new();
    {
        let read: &dyn mod_api::ServerHost = &*host;
        let _ = level.visit_entities_in(read, min, max, &mut |entity| {
            if entity.id() == source.id() {
                return std::ops::ControlFlow::Continue(());
            }
            let Some(kind) = entity.kind(read) else {
                return std::ops::ControlFlow::Continue(());
            };
            let kind_id = kind.id(read).map(|id| id.to_string()).unwrap_or_default();
            if !can_be_irradiated(read, entity, &kind_id) {
                return std::ops::ControlFlow::Continue(());
            }
            let (holder, key) = match read.living(entity).and_then(|l| l.player(read)) {
                Some(player) => (mod_api::Holder::Player(player.uuid()), player.uuid()),
                None => (
                    mod_api::Holder::Entity(entity.id()),
                    u128::from(entity.id()),
                ),
            };
            candidates.push((holder, key));
            std::ops::ControlFlow::Continue(())
        });
    }

    let mut vicinity = vicinity();
    let vicinity = vicinity.get_or_insert_with(Vicinity::default);
    if game_time - vicinity.last_cleanup > 1200 {
        let now = game_time;
        vicinity.cooldowns.retain(|_, expiry| *expiry >= now);
        vicinity.last_cleanup = game_time;
    }
    let Some(key) = key() else {
        return;
    };
    for (holder, uuid) in candidates {
        if game_time < vicinity.cooldowns.get(&uuid).copied().unwrap_or(0) {
            continue;
        }
        vicinity.cooldowns.insert(uuid, game_time + 100);
        if let Ok(mut data) = key.get(host, holder, |data| data.clone()) {
            data.apply_contagion(CONTAGION_DOSE, CONTAGION_DURATION_TICKS);
            let _ = key.set(host, holder, data);
        }
    }
}

// ---------------------------------------------------------------------------
// `/cn radiationinfo <targets>`, ported from RadiationInfoCommand. Upstream writes
// `radiationInfo`; Sunrise takes only lowercase command words
// ---------------------------------------------------------------------------

/// Register the command; it needs operator level 2 as upstream's.
pub fn register_commands(event: &mut mod_api::RegisterCommandsEvent<'_>) {
    let registration = mod_api::Command::op("cn radiationinfo <targets:entities>", 2).executes(
        |host, _source, invocation| {
            let Some(mod_api::CommandArgumentValue::Entities(targets)) =
                invocation.argument("targets")
            else {
                return Err(Box::new(mod_api::Text::literal("argument.targets")));
            };
            let Some(key) = key() else {
                return Err(Box::new(mod_api::Text::literal("radiation: no attachment")));
            };
            let mut lines = 0;
            for target in targets {
                let holder = match host
                    .living(*target)
                    .and_then(|living| living.player(&*host))
                {
                    Some(player) => mod_api::Holder::Player(player.uuid()),
                    None => mod_api::Holder::Entity(target.id()),
                };
                let data = key
                    .get(host, holder, |data| data.clone())
                    .unwrap_or_default();
                let name = target.name(&*host).unwrap_or_default();
                let mut text = mod_api::Text::literal("=".repeat(40));
                text = text.append(mod_api::Text::translate(
                    "command.radiation.info.entity",
                    vec![mod_api::Text::literal(name)],
                ));
                text = text.append(mod_api::Text::translate(
                    "command.radiation.info.radiation",
                    vec![mod_api::Text::literal(format!("{}", data.radiation))],
                ));
                let biome = match &data.last_biome {
                    Some(biome) => match biome.split_once(':') {
                        Some((namespace, path)) => mod_api::Text::translate(
                            format!("biome.{namespace}.{path}"),
                            Vec::new(),
                        ),
                        None => mod_api::Text::literal(biome.clone()),
                    },
                    None => mod_api::Text::translate(
                        "command.radiation.info.last.biome.unknown",
                        Vec::new(),
                    ),
                };
                text = text.append(mod_api::Text::translate(
                    "command.radiation.info.last.biome",
                    vec![biome],
                ));
                text = text.append(mod_api::Text::translate(
                    "command.radiation.info.contagion.dose",
                    vec![mod_api::Text::literal(format!("{}", data.contagion_dose))],
                ));
                text = text.append(mod_api::Text::translate(
                    "command.radiation.info.contagion.ticks",
                    vec![mod_api::Text::literal(format!("{}", data.contagion_ticks))],
                ));
                text = text.append(mod_api::Text::literal("=".repeat(40)));
                if let Some(player) = invocation.player() {
                    let _ = player.tell(host, text);
                }
                lines += 1;
            }
            Ok(lines)
        },
    );
    event.commands.push(registration);
}
