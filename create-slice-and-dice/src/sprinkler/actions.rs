//! The Sprinkler's action types: what a definition does for its fluid.
//!
//! Upstream registers `sliceanddice:damage`, `fertilizer`, `potion`, `weather` and
//! `experience` action types. This port runs the ones the game can express: damage (hurt
//! living entities), fertilizer (bone meal blocks), potion (mob effects from the fluid's
//! `minecraft:potion_contents` component) and experience; weather is inert because the
//! Atmosphere mod is not ported.

use super::context::{self, Ground, GroundVisitor, SprinklerType};
use super::data::{Action, SprinklerEntry};
use mod_api::{
    ActiveEffect, BlockClass, BlockShapeKind, EffectKey, EntityRef, FluidStack, Host,
    HostBlockStates, LevelRef, ServerHost, Tag,
};
use std::ops::ControlFlow;

/// When in a definition's life an action runs, upstream's `SprinkleActionType` methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The fluid started matching the definition.
    Start,
    /// It stopped matching.
    Stop,
    /// A use was consumed.
    Consume,
    /// Every tick while it matches.
    Tick,
}

/// `ComparatorUtil.fractionToRedstoneLevel`: `floor(clamp(frac * 14 + (frac > 0 ? 1 : 0), 0, 15))`.
pub fn comparator_level(amount: u32, capacity: u32) -> i32 {
    if capacity == 0 {
        return 0;
    }
    let frac = f64::from(amount) / f64::from(capacity);
    (frac * 14.0 + if frac > 0.0 { 1.0 } else { 0.0 })
        .clamp(0.0, 15.0)
        .floor() as i32
}

/// Runs the actions of `ids` in `definitions` for `phase`, `fluid` being the stack the
/// actions act with (none for a stop).
#[allow(clippy::too_many_arguments)]
pub fn run_all(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    kind: SprinklerType,
    definitions: &[SprinklerEntry],
    ids: &[String],
    fluid: Option<&FluidStack>,
    phase: Phase,
) {
    let radius = crate::config::sprinkler_range();
    for id in ids {
        let Some(entry) = definitions.iter().find(|entry| &entry.id == id) else {
            continue;
        };
        let range = radius + entry.range_bonus.max(0);
        let area = context::Area {
            pos: [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
            ],
            size: [range, super::HEIGHT, range],
            kind,
        }
        .aabb();
        match (&entry.action, phase) {
            (
                Action::Damage {
                    damage_type,
                    amount,
                },
                Phase::Tick,
            ) => {
                damage(host, level, area, damage_type, *amount);
            }
            (Action::Fertilizer, Phase::Consume) => fertilize(host, level, area),
            (Action::Potion, Phase::Tick) => {
                if let Some(fluid) = fluid {
                    potion(host, level, area, fluid);
                }
            }
            (Action::Weather { .. }, Phase::Start | Phase::Stop) => {
                pending_once("weather", "the Atmosphere mod is not ported");
            }
            (Action::Experience { factor }, Phase::Consume) => {
                if let Some(fluid) = fluid {
                    experience(host, level, area, fluid, *factor);
                }
            }
            _ => {}
        }
    }
}

/// Logs the unported weather action once per process.
fn pending_once(kind: &str, why: &str) {
    use std::sync::Once;
    static WEATHER: Once = Once::new();
    WEATHER
        .call_once(|| log::info!("sliceanddice: the {kind} sprinkler action does nothing: {why}"));
}

/// Visits the entities of `area` the predicate keeps, as `getEntities(type, area, predicate)`
/// does, then hands each to `act` with mutable host access.
fn entities_in(
    host: &mut dyn ServerHost,
    level: LevelRef,
    area: [f64; 6],
    mut keep: impl FnMut(&dyn Host, EntityRef) -> bool,
    mut act: impl FnMut(&mut dyn ServerHost, EntityRef),
) {
    let mut targets = Vec::new();
    {
        let read: &dyn ServerHost = host;
        let _ = level.visit_entities_in(
            read,
            [area[0], area[1], area[2]],
            [area[3], area[4], area[5]],
            &mut |entity| {
                if keep(read, entity) {
                    targets.push(entity);
                }
                ControlFlow::Continue(())
            },
        );
    }
    for entity in targets {
        act(host, entity);
    }
}

/// `DamageAction.Type.tick`: hurt each living, non-fire-immune entity in the area.
pub fn damage(
    host: &mut dyn ServerHost,
    level: LevelRef,
    area: [f64; 6],
    damage_type: &str,
    amount: f32,
) {
    let damage_type = damage_type.to_owned();
    entities_in(
        host,
        level,
        area,
        |host, entity| host.living(entity).is_some() && entity.fire_immune(host) == Some(false),
        |host, entity| {
            let _ = entity.hurt(host, &damage_type, amount, None, None);
        },
    );
}

/// The collision answer shared by the ground scan and the block scan.
fn ground_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Ground> {
    let state = level.block_state(&*host, pos)?;
    let states = host.block_states();
    if states.is_air(state) == Some(true) {
        return Some(Ground::Air);
    }
    let mut boxes = 0usize;
    let mut full = false;
    let _ = level.visit_block_shape(
        &*host,
        state,
        pos,
        BlockShapeKind::Collision,
        &mut |shape| {
            boxes += 1;
            if shape == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0] {
                full = true;
            }
            ControlFlow::Continue(())
        },
    );
    Some(match (boxes, full) {
        (0, _) => Ground::Empty,
        (_, true) => Ground::Full,
        _ => Ground::Partial,
    })
}

/// One block's bone meal, upstream's `FertilizerAction.Type.consume`: the blacklist tag, a
/// bonemealable block, a 4 in 30 chance, then the bone meal.
struct Fertilize<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    blacklist: Option<mod_api::TagKey<mod_api::BlockKey>>,
}

impl Fertilize<'_> {
    fn act(&mut self, pos: [i32; 3]) {
        let Some(state) = self.level.block_state(&*self.host, pos) else {
            return;
        };
        if let Some(tag) = self.blacklist
            && state.is_in_tag(self.host.tags(), tag) == Some(true)
        {
            return;
        }
        let bonemealable = {
            let states = self.host.block_states();
            states
                .block_class(state, BlockClass::Bonemealable)
                .ok()
                .flatten()
                == Some(true)
        };
        if !bonemealable {
            return;
        }
        // `random.nextInt(30) < 26`: four in thirty succeed.
        let draw = self
            .level
            .with_random(self.host, |random| random.next_int_bound(30));
        if draw.is_none_or(|draw| draw < 26) {
            return;
        }
        let _ = self.level.bone_meal(&mut *self.host, pos);
    }
}

/// `FertilizerAction.Type.consume`: bone meal every block in the area.
pub fn fertilize(host: &mut dyn ServerHost, level: LevelRef, area: [f64; 6]) {
    let blacklist = mod_api::Identifier::parse(super::super::ids::FERTILIZER_BLACKLIST)
        .ok()
        .and_then(|id| host.tags().key(&id))
        .map(|key| key.typed());
    let mut visitor = Fertilize {
        host,
        level,
        blacklist,
    };
    context::for_each_block(area, |pos| visitor.act(pos));
}

/// The effects of a fluid's potion contents, as upstream reads `getAllEffects`: the
/// `custom_effects` list of the `minecraft:potion_contents` component. A potion named only
/// by its registry id has no effects read here: the SDK exposes no potion-to-effects table.
fn potion_effects(
    host: &dyn Host,
    fluid: &FluidStack,
) -> Vec<(EffectKey, i32, i32, bool, bool, bool)> {
    let Some(components) = fluid.components.as_deref() else {
        return Vec::new();
    };
    let nbt = components.as_nbt();
    let Some(Tag::Compound(potion)) = nbt.get(&"minecraft:potion_contents".into()) else {
        return Vec::new();
    };
    let Some(Tag::List(entries)) = potion.get(&"custom_effects".into()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        let Tag::Compound(entry) = entry else {
            continue;
        };
        let text = |key: &str| match entry.get(&key.into()) {
            Some(Tag::String(value)) => Some(value.to_string_lossy()),
            _ => None,
        };
        let int = |key: &str| match entry.get(&key.into()) {
            Some(Tag::Int(value)) => Some(*value),
            _ => None,
        };
        let boolean = |key: &str| match entry.get(&key.into()) {
            Some(Tag::Byte(value)) => Some(*value != 0),
            _ => None,
        };
        let Some(id) = text("id").and_then(|id| host.effect_key(&id)) else {
            continue;
        };
        out.push((
            id,
            int("duration").unwrap_or(0),
            int("amplifier").unwrap_or(0),
            boolean("ambient").unwrap_or(false),
            boolean("show_particles").unwrap_or(true),
            boolean("show_icon").unwrap_or(true),
        ));
    }
    out
}

/// `PotionAction.Type.tick`: apply the fluid's effects to each living entity in the area,
/// each for `max(240, duration / 25)` ticks.
pub fn potion(host: &mut dyn ServerHost, level: LevelRef, area: [f64; 6], fluid: &FluidStack) {
    let effects = potion_effects(host, fluid);
    if effects.is_empty() {
        return;
    }
    entities_in(
        host,
        level,
        area,
        |host, entity| host.living(entity).is_some(),
        |host, entity| {
            let Some(living) = host.living(entity) else {
                return;
            };
            for (id, duration, amplifier, ambient, visible, show_icon) in &effects {
                let effect = ActiveEffect::new(
                    *id,
                    240i32.max(duration / 25),
                    *amplifier,
                    *ambient,
                    *visible,
                    *show_icon,
                );
                let _ = living.add_effect(host, &effect);
            }
        },
    );
}

/// `ExperienceAction.Type.consume`: split `amount * factor` experience between the players
/// in the area, or drop it as orbs on the area's ground blocks.
pub fn experience(
    host: &mut dyn ServerHost,
    level: LevelRef,
    area: [f64; 6],
    fluid: &FluidStack,
    factor: f32,
) {
    let total = fluid.amount as f32 * factor;
    let mut players = Vec::new();
    {
        let read: &dyn ServerHost = host;
        let _ = level.visit_entities_in(
            read,
            [area[0], area[1], area[2]],
            [area[3], area[4], area[5]],
            &mut |entity| {
                if is_player(read, entity) {
                    players.push(entity);
                }
                ControlFlow::Continue(())
            },
        );
    }
    if players.is_empty() {
        drop_on_floor(host, level, area, total);
    } else {
        let each = (total / players.len() as f32) as i32;
        if each <= 0 {
            return;
        }
        for entity in players {
            let Some(at) = entity.position(&*host) else {
                continue;
            };
            let _ = level.award_experience(host, at[0], at[1], at[2], each as u32);
        }
    }
}

/// Whether an entity is a player.
fn is_player(host: &dyn Host, entity: EntityRef) -> bool {
    host.living(entity)
        .and_then(|living| living.player(host))
        .is_some()
}

/// `ExperienceAction.Type.dropOnFloor`: a quarter of the ground blocks, each with an orb
/// of an equal share.
fn drop_on_floor(host: &mut dyn ServerHost, level: LevelRef, area: [f64; 6], total: f32) {
    let blocks = {
        let mut blocks = Vec::new();
        let mut visitor = CollectGround {
            host: &mut *host,
            level,
            blocks: &mut blocks,
        };
        context::for_each_ground_block(area, &mut visitor);
        blocks
    };
    if blocks.is_empty() {
        return;
    }
    let each = (total / blocks.len() as f32) as i32;
    if each <= 0 {
        return;
    }
    for pos in blocks {
        let _ = level.award_experience(
            host,
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
            each as u32,
        );
    }
}

/// Collects a quarter of the ground blocks, as upstream draws `nextFloat() <= 0.25`.
struct CollectGround<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    blocks: &'a mut Vec<[i32; 3]>,
}

impl GroundVisitor for CollectGround<'_> {
    fn read(&mut self, pos: [i32; 3]) -> Ground {
        ground_at(self.host, self.level, pos).unwrap_or(Ground::Air)
    }

    fn consume(&mut self, pos: [i32; 3]) {
        let keep = self
            .level
            .with_random(self.host, |random| random.next_float() <= 0.25)
            .unwrap_or(false);
        if keep {
            self.blocks.push(pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_comparator_level_follows_the_fill_fraction() {
        assert_eq!(comparator_level(0, 300), 0);
        assert_eq!(comparator_level(300, 300), 15);
        assert_eq!(comparator_level(1, 300), 1);
        assert_eq!(comparator_level(150, 300), 8);
        assert_eq!(comparator_level(100, 300), 5);
        // A zero capacity has no fraction.
        assert_eq!(comparator_level(10, 0), 0);
        // Amounts above the capacity clamp.
        assert_eq!(comparator_level(600, 300), 15);
    }
}
