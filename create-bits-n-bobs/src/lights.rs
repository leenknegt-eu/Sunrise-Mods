//! The lights: `LightBlock` (`lightbulb`, `brass_lamp`, `headlamp`) with its redstone power
//! state, the empty-hand toggle of `forced_on`, and the lightbulb's cage.
//!
//! Upstream's `neighborChanged`/`tick`: a rising signal is applied at once, a falling one after
//! a 4-tick delay. The light level itself is a state light in the block declaration
//! (`forced_on` 15, else `power`), which the game recomputes when the state changes.

use mod_api::{
    BlockPart, BlockUpdateFlags, Flow, HostBlockStates, HostSide, LevelWriteHost, Registrar,
    SoundSource, TickBlockEvent, UseItemOnEvent, UseWithoutItemEvent,
};

pub const LIGHTBULB: &str = "bits_n_bobs:lightbulb";
pub const BRASS_LAMP: &str = "bits_n_bobs:brass_lamp";
pub const HEADLAMP: &str = "bits_n_bobs:headlamp";

pub fn is_light(id: &str) -> bool {
    matches!(id, LIGHTBULB | BRASS_LAMP | HEADLAMP)
}

/// The 4-tick delay `LightBlock.neighborChanged` schedules before dropping the power.
pub const POWER_DELAY: i32 = 4;

/// What a neighbour change does to the power state: `(set_now, schedule)`.
/// Upstream: the signal differs; a powered block ticks in 4, an unpowered one changes at once.
pub fn power_change(current: i32, signal: i32) -> (Option<i32>, bool) {
    if current == signal {
        return (None, false);
    }
    if current > 0 {
        (None, true)
    } else {
        (Some(signal), false)
    }
}

/// The light a state emits: `LightBlock.getLightLevel` (`forced_on` overrides `power`).
pub fn light_level(power: i32, forced_on: bool) -> u8 {
    if forced_on { 15 } else { power.clamp(0, 15) as u8 }
}

struct LightPart;

#[mod_api::sunrise_part]
impl BlockPart for LightPart {
    /// `LightBlock.getStateForPlacement`: the power starts at the best neighbour signal.
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut mod_api::OnPlaceEvent) {
        let Some(id) = level.state_block(event.state) else { return };
        if !is_light(id) {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let signal = level.best_neighbor_signal(pos).unwrap_or(0);
        let current = event
            .state
            .property(&level.block_states(), "power")
            .ok()
            .flatten()
            .and_then(|p| p.parse().ok())
            .unwrap_or(0);
        if current != signal {
            let _ = level.set_block_property(pos, "power", &signal.to_string(), BlockUpdateFlags::NONE);
        }
    }

    /// `LightBlock.neighborChanged`: apply a rising signal, schedule a falling one.
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut mod_api::NeighborChangedEvent) {
        let Some(id) = level.state_block(event.state) else { return };
        if !is_light(id) {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let current = event
            .state
            .property(&level.block_states(), "power")
            .ok()
            .flatten()
            .and_then(|p| p.parse().ok())
            .unwrap_or(0);
        let signal = level.best_neighbor_signal(pos).unwrap_or(0);
        let (set, schedule) = power_change(current, signal);
        if let Some(power) = set {
            // `LightBlock.neighborChanged`: `setBlock(..., 2)`, clients only.
            let _ = level.set_block_property(
                pos,
                "power",
                &power.to_string(),
                BlockUpdateFlags::CLIENTS,
            );
        }
        if schedule {
            let _ = level.schedule_block_tick(pos, event.state.block(), POWER_DELAY);
        }
    }

    /// `LightBlock.tick`: the delayed power drop reads the signal again.
    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let Some(id) = level.state_block(event.state) else { return Flow::Continue };
        if !is_light(id) {
            return Flow::Continue;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let signal = level.best_neighbor_signal(pos).unwrap_or(0);
        let current = event
            .state
            .property(&level.block_states(), "power")
            .ok()
            .flatten()
            .and_then(|p| p.parse().ok())
            .unwrap_or(0);
        if current != signal {
            // `LightBlock.tick`: `setBlock(..., 2)`, clients only.
            let _ = level.set_block_property(
                pos,
                "power",
                &signal.to_string(),
                BlockUpdateFlags::CLIENTS,
            );
        }
        Flow::Cancel
    }

    /// `LightBlock.useWithoutItem`: an empty hand toggles `forced_on`, with a lever click.
    fn use_without_item(&self, host: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<mod_api::InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(mod_api::InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        let id = state.block().id(&*host)?;
        if !is_light(id) {
            return None;
        }
        let forced = state
            .property(&host.block_states(), "forced_on")
            .ok()
            .flatten()
            == Some("true");
        let next = if forced { "false" } else { "true" };
        let _ = level.set_block_property(host, click.pos, "forced_on", next, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        level.play_sound(
            host,
            "minecraft:block.lever.click",
            [f64::from(click.pos[0]) + 0.5, f64::from(click.pos[1]) + 0.5, f64::from(click.pos[2]) + 0.5],
            SoundSource::Blocks,
            0.3,
            if forced { 0.5 } else { 0.6 },
            None,
        );
        Some(mod_api::InteractionResult::Success)
    }

    /// `LightbulbBlock.onWrenched`: a wrench toggles the cage.
    fn use_item_on(&self, host: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<mod_api::InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let held = click.stack.and_then(|s| s.item().id(&*host));
        if held != Some("create:wrench") {
            return None;
        }
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        if state.block().id(&*host) != Some(LIGHTBULB) {
            return None;
        }
        let cage = state.property(&host.block_states(), "cage").ok().flatten() == Some("true");
        let _ = level.set_block_property(host, click.pos, "cage", if cage { "false" } else { "true" }, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        Some(mod_api::InteractionResult::Success)
    }
}

pub fn register(r: &mut dyn Registrar) {
    for id in [LIGHTBULB, BRASS_LAMP, HEADLAMP] {
        let key = r.block_key(id);
        r.block_part(key, LightPart);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_light_blocks_are_lights() {
        assert!(is_light(LIGHTBULB));
        assert!(is_light(BRASS_LAMP));
        assert!(is_light(HEADLAMP));
        assert!(!is_light("bits_n_bobs:red_chair"));
    }

    #[test]
    fn every_light_declares_the_power_and_forced_on_states() {
        // `LightBlock.createBlockStateDefinition` adds POWER and FORCED_ON for every light,
        // the headlamp included; without them the redstone and toggle behaviour is inert.
        for id in [LIGHTBULB, BRASS_LAMP, HEADLAMP] {
            let name = id.strip_prefix("bits_n_bobs:").unwrap();
            let path = format!(
                "{}/data/bits_n_bobs/sunrise/block/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let text = std::fs::read_to_string(&path).expect(&path);
            let value: mod_api::serde_json::Value = mod_api::serde_json::from_str(&text).unwrap();
            assert!(value["state_properties"]["power"].is_object(), "{id}");
            assert!(value["state_properties"]["forced_on"].is_object(), "{id}");
            assert!(value["state_light"].is_object(), "{id}");
        }
    }

    #[test]
    fn the_light_is_forced_on_or_the_power() {
        assert_eq!(light_level(0, false), 0);
        assert_eq!(light_level(7, false), 7);
        assert_eq!(light_level(15, false), 15);
        assert_eq!(light_level(0, true), 15);
        assert_eq!(light_level(3, true), 15);
    }

    #[test]
    fn a_rising_signal_applies_at_once() {
        assert_eq!(power_change(0, 9), (Some(9), false));
    }

    #[test]
    fn a_falling_signal_waits_for_the_tick() {
        assert_eq!(power_change(9, 0), (None, true));
    }

    #[test]
    fn an_unchanged_signal_does_nothing() {
        assert_eq!(power_change(5, 5), (None, false));
        assert_eq!(power_change(0, 0), (None, false));
    }

    #[test]
    fn a_rising_signal_over_an_old_one_still_waits_as_upstream() {
        // current > 0 schedules, even when the new signal is higher: upstream's exact branch.
        assert_eq!(power_change(3, 7), (None, true));
    }
}
