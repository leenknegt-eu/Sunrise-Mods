//! Create: Steam 'n' Rails native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Pure game logic lives in [`engine`] (unit-tested with `cargo test`); this crate root wires
//! Sunrise's `mod_api` hooks for locometal painting, variant smokestack/headstock/coupler placement,
//! wrench state cycling, track coupler mode switching, track switches, conductor whistles,
//! and smokestack particle animation.

mod engine;
mod held;
mod placement;
mod saved;

use engine::{
    SMOKESTACK_BLOCKS, SwitchDirection, repaint_locometal, resolve_variant_item, smokestack_smoke,
    vanilla_dye_color, wrench_action,
};
use mod_api::{
    self, AnimateTickEvent, BlockPart, BlockState, BlockUpdateFlags, ClientHost, Flow, Hand, Hooks,
    HostBlockStates, HostSide, InteractionResult, LevelRef, ParticleKey, ParticleOptions,
    PlayerRef, Registrar, RegistrationContext, RightClickBlockEvent, ServerHost, SoundSource, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

static SMOKE_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

thread_local! {
    /// Per-dimension switch direction state for Andesite & Brass track switches.
    static SWITCH_STATES: RefCell<HashMap<(String, [i32; 3]), SwitchDirection>> =
        RefCell::new(HashMap::new());
}

#[derive(Default)]
struct SteamNRails;

#[mod_api::sunrise_mod]
impl Hooks for SteamNRails {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        saved::register(r, "railways:switches");
        let _ = SMOKE_PARTICLE.set(r.particle_key("minecraft:campfire_cosy_smoke"));
        for block_id in SMOKESTACK_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, SmokestackPart);
        }
    }

    fn level_load(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, |data| {
            SWITCH_STATES.with_borrow_mut(|map| {
                for c in saved::entries(data, "Switches") {
                    if let Some(place) = saved::place(c) {
                        map.insert(place, SwitchDirection::from_i32(saved::int(c, "Dir")));
                    }
                }
            });
        });
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut mod_api::WorldSavedEvent) {
        saved::save(host, || {
            let list = SWITCH_STATES.with_borrow(|map| {
                saved::list(map.iter().map(|((dim, pos), dir)| {
                    let mut c = saved::at(dim, *pos);
                    saved::put(&mut c, "Dir", mod_api::Tag::Int(dir.as_i32()));
                    c
                }))
            });
            mod_api::Compound::from([("Switches".into(), list)])
        });
    }

    fn server_stopped(
        &self,
        _host: &mut dyn ServerHost,
        _event: &mut mod_api::ServerStoppedEvent,
    ) {
        saved::forget();
        SWITCH_STATES.with_borrow_mut(HashMap::clear);
    }

    fn block_changed(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::BlockChangedEvent,
    ) {
        let old = level.state_block(event.old);
        if old.is_some_and(|b| b.starts_with("railways:track_switch_"))
            && old != level.state_block(event.new)
        {
            let dim = event.dimension.key().id().to_owned();
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            SWITCH_STATES.with_borrow_mut(|map| {
                map.remove(&(dim, pos));
            });
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        // 1. Paint pitcher repainting any Steam 'n' Rails locometal / hazard block in-place.
        if let Some(ref item_id) = held_id {
            if let Some(new_block_id) = repaint_locometal(&block_id, item_id) {
                if apply_repainted_block(host, level, click.pos, state, &new_block_id) {
                    let at = center(click.pos);
                    level.play_sound(
                        host,
                        "minecraft:item.bucket.empty",
                        at,
                        SoundSource::Blocks,
                        0.6,
                        1.15,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 2. Variant smokestack / headstock / coupler placement onto the clicked face.
        if let Some(ref item_id) = held_id {
            if let Some(placement) = resolve_variant_item(item_id) {
                let target_pos = offset_pos(click.pos, click.hit.face);
                if place_variant(host, level, player, target_pos, &placement) {
                    let _ = held::use_one(host, player, click.hand);
                    let at = center(target_pos);
                    level.play_sound(
                        host,
                        "minecraft:block.iron.place",
                        at,
                        SoundSource::Blocks,
                        0.8,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 3. Create wrench interactions on Steam 'n' Rails blocks.
        if held_id.as_deref() == Some("create:wrench") && block_id.starts_with("railways:") {
            let facts = host.block_states();
            let change = wrench_action(&block_id, sneaking, |prop| {
                state.property(&facts, prop).ok().flatten()
            });
            if let Some(change) = change {
                if let Ok(next_state) = state.with(&facts, change.property, change.value) {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    let at = center(click.pos);
                    level.play_sound(
                        host,
                        "minecraft:block.lever.click",
                        at,
                        SoundSource::Blocks,
                        0.7,
                        1.2,
                        None,
                    );
                    if let Some(msg) = change.feedback {
                        let _ = player.tell(host, Text::literal(msg));
                    }
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 4. Dyeing or blowing a Conductor Whistle.
        if block_id == "railways:conductor_whistle" {
            if let Some(ref item_id) = held_id {
                if let Some(color) = vanilla_dye_color(item_id) {
                    let facts = host.block_states();
                    if let Ok(next_state) = state.with(&facts, "color", color) {
                        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else {
                let at = center(click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.note_block.flute",
                    at,
                    SoundSource::Blocks,
                    1.0,
                    1.4,
                    None,
                );
                let _ = player.tell(host, Text::literal("Conductor Whistle sounded!"));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 5. Bare-hand right-click on Track Coupler or Track Switches.
        if held_id.is_none() {
            if block_id == "railways:track_coupler" {
                let facts = host.block_states();
                if let Some(change) = wrench_action(&block_id, false, |prop| {
                    state.property(&facts, prop).ok().flatten()
                }) {
                    if let Ok(next_state) = state.with(&facts, change.property, change.value) {
                        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        if let Some(msg) = change.feedback {
                            let _ = player.tell(host, Text::literal(msg));
                        }
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else if matches!(
                block_id.as_str(),
                "railways:track_switch_andesite" | "railways:track_switch_brass"
            ) {
                let next = SWITCH_STATES.with_borrow_mut(|map| {
                    let entry = map
                        .entry((dim.clone(), click.pos))
                        .or_insert(SwitchDirection::Straight);
                    *entry = entry.next();
                    *entry
                });
                let at = center(click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    at,
                    SoundSource::Blocks,
                    0.8,
                    0.9 + (next.as_i32() as f32) * 0.15,
                    None,
                );
                let _ = player.tell(host, Text::literal(next.label()));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

struct SmokestackPart;

#[mod_api::sunrise_part]
impl BlockPart for SmokestackPart {
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        let Some(&particle_key) = SMOKE_PARTICLE.get() else {
            return;
        };
        let block_id = event
            .state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        let facts = host.block_states();
        let enabled = event
            .state
            .property(&facts, "enabled")
            .ok()
            .flatten()
            .is_none_or(|v| v == "true");
        let powered = event
            .state
            .property(&facts, "powered")
            .ok()
            .flatten()
            .is_some_and(|v| v == "true");
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(spec) = smokestack_smoke(&block_id, pos, enabled, powered) {
            let options = ParticleOptions::simple(particle_key);
            let _ = host.add_particle(&options, spec.origin, spec.velocity);
        }
    }
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

fn offset_pos(pos: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]]
}

fn apply_repainted_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    old_state: BlockState,
    new_block_id: &str,
) -> bool {
    let Some(new_key) = host.block_key(new_block_id) else {
        return false;
    };
    let facts = host.block_states();
    let Some(mut next) = facts.states_of(new_key).and_then(|r| r.iter().next()) else {
        return false;
    };
    // Carry over common locometal properties when present on both old and new states.
    for prop in [
        "axis",
        "facing",
        "half",
        "hinge",
        "open",
        "powered",
        "raised",
        "style",
        "visible",
        "waterlogged",
        "windowed",
    ] {
        if let Ok(Some(val)) = old_state.property(&facts, prop) {
            if let Ok(updated) = next.with(&facts, prop, val) {
                next = updated;
            }
        }
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level.set_block(host, pos, next, flags).unwrap_or(false)
}

fn place_variant(
    host: &mut dyn ServerHost,
    level: LevelRef,
    _player: PlayerRef,
    target_pos: [i32; 3],
    placement: &engine::VariantPlacement,
) -> bool {
    let Some(existing) = level.block_state(&*host, target_pos) else {
        return false;
    };
    let is_air = matches!(
        existing.block().id(&*host),
        Some("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
    );
    if !is_air {
        return false;
    }
    let Some(block_key) = host.block_key(&placement.block_id) else {
        return false;
    };
    let facts = host.block_states();
    let Some(mut state) = facts.states_of(block_key).and_then(|r| r.iter().next()) else {
        return false;
    };
    if let Some(style) = placement.style {
        if let Ok(updated) = state.with(&facts, "style", style) {
            state = updated;
        }
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level
        .set_block(host, target_pos, state, flags)
        .unwrap_or(false)
}
