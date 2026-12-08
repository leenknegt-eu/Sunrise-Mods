//! Pure Rust rules for Create Jetpack (1:1 with upstream Create Jetpack / FlightLib defaults).

use std::collections::HashMap;

/// Create's `BacktankUtil.maxAir(0)`: 900 air units (15 minutes of diving / 7.5 min thrust / 15 min hover).
pub const BASE_MAX_AIR: i32 = 900;
/// Additional air per level of Create's `Capacity` enchantment (`BacktankUtil.maxAir`).
pub const CAPACITY_AIR_BONUS: i32 = 300;
/// Upstream `ServerConfig` `speed.vertical` default.
pub const VERTICAL_SPEED: f64 = 0.4;
/// Upstream `ServerConfig` `speed.acceleration` default.
pub const VERTICAL_ACCEL: f64 = 0.6;
/// Upstream `ServerConfig` `speed.horizontal` default.
pub const HORIZONTAL_SPEED: f64 = 0.02;
/// Upstream `ServerConfig` `speed.hover_descend` default: the fall speed while hovering.
pub const HOVER_SINK: f64 = -0.03;
/// FlightLib `IJetpack.hoverVerticalSpeed` / `hoverHorizontalSpeed`: the speeds in hover mode are 0.8 of the others.
pub const HOVER_MODE_FACTOR: f64 = 0.8;
/// Upstream `ServerConfig` `features.elytra_boost` default.
pub const ELYTRA_BOOST: f64 = 1.25;
/// FlightLib boosts a gliding player once every this many game ticks.
pub const ELYTRA_BOOST_INTERVAL: u32 = 15;
/// Upstream `air.seconds_per_tank` default: seconds a full tank lasts under thrust.
pub const SECONDS_PER_TANK: u32 = 450;
/// Upstream `air.seconds_per_tank_hover` default.
pub const SECONDS_PER_TANK_HOVER: u32 = 900;

/// `BacktankUtil.maxAir(enchantLevel)`.
pub fn max_air(capacity_level: i32) -> i32 {
    BASE_MAX_AIR + CAPACITY_AIR_BONUS * capacity_level.max(0)
}

/// Air added per fill of a placed jetpack turning at `rpm` (`BacktankBlockEntity.tick`:
/// `Mth.clamp(((int) abs - 100) / 20, 1, 5)`).
pub fn fill_increment(rpm: f32) -> i32 {
    ((rpm.abs() as i32 - 100) / 20).clamp(1, 5)
}

/// Ticks waited after a fill (`Mth.clamp((int) (128f - abs / 5f) - 108, 0, 20)`).
pub fn fill_delay(rpm: f32) -> i32 {
    ((128.0f32 - rpm.abs() / 5.0) as i32 - 108).clamp(0, 20)
}

/// One tick of a placed jetpack's filling (`BacktankBlockEntity.tick`): nothing while still or
/// waterlogged; else the timer counts down, then air is added by the speed up to the maximum and
/// the timer set again. Returns the new `(air, timer)` when either changed.
pub fn fill_tick(
    air: i32,
    timer: i32,
    capacity_level: i32,
    rpm: f32,
    waterlogged: bool,
) -> Option<(i32, i32)> {
    if rpm == 0.0 || waterlogged {
        return None;
    }
    if timer > 0 {
        return Some((air, timer - 1));
    }
    let max = max_air(capacity_level);
    if air >= max {
        return None;
    }
    Some((max.min(air + fill_increment(rpm)), fill_delay(rpm)))
}

/// A backtank warning (`BacktankUtil.sendWarning`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// Down to a tenth of the maximum (`create.backtank.low`).
    Low,
    /// Ran out (`create.backtank.depleted`).
    Depleted,
}

impl Warning {
    pub fn key(self) -> &'static str {
        match self {
            Warning::Low => "create.backtank.low",
            Warning::Depleted => "create.backtank.depleted",
        }
    }
}

/// `BacktankUtil.consumeAir`: the warnings crossed when `before` air became `after`, a tenth of
/// the maximum first and then nothing left.
pub fn warnings(before: i32, after: i32, max: i32) -> Vec<Warning> {
    let mut out = Vec::new();
    for (threshold, warning) in [(max as f32 / 10.0, Warning::Low), (1.0, Warning::Depleted)] {
        if after as f32 > threshold || before as f32 <= threshold {
            continue;
        }
        out.push(warning);
    }
    out
}

/// Comparator signal (`0..=15`) for a placed jetpack block (`BacktankBlock.getAnalogOutputSignal`).
pub fn comparator_signal(air: i32, max_air: i32) -> i32 {
    if air <= 0 || max_air <= 0 {
        0
    } else {
        let ratio = f64::from(air as f32 / max_air as f32).clamp(0.0, 1.0);
        (ratio * 14.0 + 1.0).floor().clamp(0.0, 15.0) as i32
    }
}

/// Item durability bar width (`0..=13`) for a jetpack item stack (`BacktankItem.getBarWidth`).
pub fn item_bar_width(air: i32, max_air: i32) -> i32 {
    if max_air <= 0 {
        0
    } else {
        (13.0 * (air as f32 / max_air as f32).clamp(0.0, 1.0)).round() as i32
    }
}

/// Player toggle state + fractional air burn accumulator (synced per player, saved with world).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerJetpackControls {
    pub engine_on: bool,
    pub hover_on: bool,
    /// Fractional air burnt so far, in units of `max_air / (20 * 900 * 20)` air: see [`Self::consume_air`].
    pub burn_accum: u32,
    /// Ticks the gliding boost has run for, to space its pushes ([`ELYTRA_BOOST_INTERVAL`]).
    pub boost_ticks: u32,
    pub jump_held: bool,
    pub sneak_held: bool,
    pub sprint_held: bool,
    pub forward: i8,
    pub strafe: i8,
}

impl Default for PlayerJetpackControls {
    fn default() -> Self {
        Self {
            engine_on: true,
            hover_on: false,
            burn_accum: 0,
            boost_ticks: 0,
            jump_held: false,
            sneak_held: false,
            sprint_held: false,
            forward: 0,
            strafe: 0,
        }
    }
}

/// Clear transient held inputs when a player unequips their jetpack, preserving engine/hover toggles.
pub fn reset_inputs_on_unequip(controls: &mut PlayerJetpackControls) {
    controls.burn_accum = 0;
    controls.boost_ticks = 0;
    controls.jump_held = false;
    controls.sneak_held = false;
    controls.sprint_held = false;
    controls.forward = 0;
    controls.strafe = 0;
}

/// Result of one flight physics tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightStep {
    pub velocity: [f64; 3],
    pub air_cost: i32,
    pub active: bool,
}

/// What a worn jetpack is doing (FlightLib `FlightAction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Hover,
}

impl PlayerJetpackControls {
    /// FlightLib's action for the held keys: jumping thrusts; in hover mode, sneaking descends
    /// and doing neither hovers (not on the ground).
    pub fn action(&self, on_ground: bool) -> Option<Action> {
        if self.jump_held {
            Some(Action::Up)
        } else if self.hover_on && self.sneak_held {
            Some(Action::Down)
        } else if self.hover_on && !on_ground {
            Some(Action::Hover)
        } else {
            None
        }
    }

    /// Compute next velocity and air consumption (in Create Backtank `Air` units) for one tick
    /// (`JetpackLogic.uprightMovement`).
    pub fn step_flight(
        &mut self,
        vel: [f64; 3],
        yaw_deg: f32,
        on_ground: bool,
        air_available: i32,
        max_air: i32,
        creative: bool,
    ) -> FlightStep {
        let idle = FlightStep {
            velocity: vel,
            air_cost: 0,
            active: false,
        };
        if !self.engine_on || (air_available <= 0 && !creative) {
            return idle;
        }
        let Some(action) = self.action(on_ground) else {
            return idle;
        };
        // Hover mode slows both speeds to 0.8 (`IJetpack.hoverVerticalSpeed`).
        let mode = if self.hover_on {
            HOVER_MODE_FACTOR
        } else {
            1.0
        };
        let vertical = VERTICAL_SPEED * mode;
        let horizontal = HORIZONTAL_SPEED * mode;
        let target = match action {
            Action::Up => vertical,
            Action::Down => -vertical,
            Action::Hover => HOVER_SINK,
        };

        let mut next = vel;
        // Each held direction key pushes `horizontal` along the look (`moveRelative`).
        if self.forward != 0 || self.strafe != 0 {
            let yaw = f64::from(yaw_deg).to_radians();
            let (sin, cos) = (yaw.sin(), yaw.cos());
            for (fwd, strf) in [
                (f64::from(self.forward.max(0)), 0.0),
                (f64::from(self.forward.min(0)), 0.0),
                (0.0, f64::from(self.strafe.max(0))),
                (0.0, f64::from(self.strafe.min(0))),
            ] {
                if fwd == 0.0 && strf == 0.0 {
                    continue;
                }
                next[0] += (strf * cos - fwd * sin) * horizontal;
                next[2] += (fwd * cos + strf * sin) * horizontal;
            }
        }
        next[1] = if target <= 0.0 {
            next[1].max(target)
        } else {
            (next[1] + VERTICAL_ACCEL).min(target)
        };

        let seconds = match action {
            Action::Up => SECONDS_PER_TANK,
            Action::Down | Action::Hover => SECONDS_PER_TANK_HOVER,
        };
        let air_cost = self.consume_air(seconds, max_air, air_available, creative);
        FlightStep {
            velocity: next,
            air_cost,
            active: true,
        }
    }

    /// A gliding boost (`JetpackLogic.boost`): every [`ELYTRA_BOOST_INTERVAL`] ticks the look
    /// pushes the player by `0.1 * look + (boost - 1) * 0.5 * look`, like a firework.
    pub fn step_elytra_boost(
        &mut self,
        vel: [f64; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        air_available: i32,
        max_air: i32,
        creative: bool,
    ) -> FlightStep {
        if !self.engine_on || !self.jump_held || (air_available <= 0 && !creative) {
            return FlightStep {
                velocity: vel,
                air_cost: 0,
                active: false,
            };
        }
        let push = self.boost_ticks % ELYTRA_BOOST_INTERVAL == 0;
        self.boost_ticks = self.boost_ticks.wrapping_add(1);
        let mut next = vel;
        if push {
            let yaw = f64::from(yaw_deg).to_radians();
            let pitch = f64::from(pitch_deg).to_radians();
            let cos_p = pitch.cos();
            let look = [-yaw.sin() * cos_p, -pitch.sin(), yaw.cos() * cos_p];
            for (v, l) in next.iter_mut().zip(look) {
                *v += l * 0.1 + (l * ELYTRA_BOOST - l) * 0.5;
            }
        }
        let air_cost = self.consume_air(SECONDS_PER_TANK, max_air, air_available, creative);
        FlightStep {
            velocity: next,
            air_cost,
            active: true,
        }
    }

    /// `BacktankUtil.canAbsorbDamage(entity, secondsPerTank)` once a second: a tank spends
    /// `max_air / seconds_per_tank` air each second, so a full tank lasts that long whatever its
    /// Capacity. Spread over the ticks: `max_air * 900 / seconds` per tick, an air unit being
    /// `20 * 900`.
    fn consume_air(
        &mut self,
        seconds: u32,
        max_air: i32,
        air_available: i32,
        creative: bool,
    ) -> i32 {
        if creative {
            return 0;
        }
        let per_tick = (max_air.max(0) as u32).saturating_mul(SECONDS_PER_TANK_HOVER) / seconds;
        self.burn_accum = self.burn_accum.saturating_add(per_tick);
        let unit = 20 * SECONDS_PER_TANK_HOVER;
        let units = (self.burn_accum / unit) as i32;
        self.burn_accum %= unit;
        units.min(air_available)
    }
}

/// Format Create Backtank air seconds as `MM:SS` for the HUD.
pub fn format_air_time(air_seconds: i32) -> String {
    let secs = air_seconds.max(0);
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

#[derive(Debug, Default)]
pub struct JetpackRegistry {
    pub players: HashMap<u128, PlayerJetpackControls>,
}

impl JetpackRegistry {
    pub fn clear(&mut self) {
        self.players.clear();
    }
}

pub fn is_jetpack_item(id: &str) -> bool {
    matches!(
        id,
        "create_jetpack:jetpack" | "create_jetpack:netherite_jetpack"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_air_matches_create_backtank() {
        assert_eq!(max_air(0), 900);
        assert_eq!(max_air(1), 1200);
        assert_eq!(max_air(3), 1800);
    }

    #[test]
    fn fill_matches_create_backtank() {
        // Create's backtank: `clamp((|rpm| - 100) / 20, 1, 5)` air, then waits `clamp(20 - ..., 0, 20)`.
        assert_eq!(fill_increment(16.0), 1);
        assert_eq!(fill_increment(-64.0), 1);
        assert_eq!(fill_increment(200.0), 5);
        assert_eq!(fill_increment(256.0), 5);
        assert_eq!(fill_delay(16.0), 16);
        assert_eq!(fill_delay(256.0), 0);
        // Still or waterlogged: nothing.
        assert_eq!(fill_tick(0, 0, 0, 0.0, false), None);
        assert_eq!(fill_tick(0, 0, 0, 64.0, true), None);
        // 16 RPM: one air, then a wait of 16 ticks counted down one by one.
        assert_eq!(fill_tick(0, 0, 0, 16.0, false), Some((1, 16)));
        assert_eq!(fill_tick(1, 16, 0, 16.0, false), Some((1, 15)));
        // Full: nothing, and the cap follows Capacity.
        assert_eq!(fill_tick(900, 0, 0, 16.0, false), None);
        assert_eq!(fill_tick(899, 0, 0, 256.0, false), Some((900, 0)));
        assert_eq!(fill_tick(900, 0, 1, 256.0, false), Some((905, 0)));
    }

    #[test]
    fn warns_at_a_tenth_and_when_empty() {
        assert_eq!(warnings(100, 95, 900), Vec::<Warning>::new());
        assert_eq!(warnings(95, 90, 900), vec![Warning::Low]);
        assert_eq!(warnings(300, 200, 900), Vec::<Warning>::new());
        assert_eq!(warnings(2, 1, 900), vec![Warning::Depleted]);
        assert_eq!(warnings(0, 0, 900), Vec::<Warning>::new());
    }

    #[test]
    fn thrust_and_hover_burn_at_upstream_rates() {
        let mut ctrl = PlayerJetpackControls {
            jump_held: true,
            ..Default::default()
        };
        let mut air = 900;
        // 450 seconds per tank: 2 air a second.
        for _ in 0..20 {
            let step = ctrl.step_flight([0.0, 0.0, 0.0], 0.0, false, air, 900, false);
            assert!(step.active);
            assert!(step.velocity[1] > 0.0);
            air -= step.air_cost;
        }
        assert_eq!(air, 898);

        // 900 seconds per tank when hovering: 1 air a second.
        ctrl.jump_held = false;
        ctrl.hover_on = true;
        for _ in 0..20 {
            let step = ctrl.step_flight([0.0, -0.4, 0.0], 0.0, false, air, 900, false);
            assert!(step.active);
            air -= step.air_cost;
        }
        assert_eq!(air, 897);
    }

    #[test]
    fn a_capacity_tank_burns_in_proportion() {
        // Capacity III holds 1800: still 450 seconds under thrust, so 4 air a second.
        let mut ctrl = PlayerJetpackControls {
            jump_held: true,
            ..Default::default()
        };
        let mut air = 1800;
        for _ in 0..20 {
            air -= ctrl
                .step_flight([0.0; 3], 0.0, false, air, 1800, false)
                .air_cost;
        }
        assert_eq!(air, 1796);
    }

    #[test]
    fn flight_follows_flightlib() {
        // Thrust: up to 0.4 at once (acceleration 0.6), no more.
        let mut ctrl = PlayerJetpackControls {
            jump_held: true,
            ..Default::default()
        };
        let up = ctrl.step_flight([0.0; 3], 0.0, true, 900, 900, false);
        assert!((up.velocity[1] - 0.4).abs() < 1e-9);
        // Hover mode: 0.8 of the speed, and a fall slowed to 0.03, not stopped.
        let mut hover = PlayerJetpackControls {
            hover_on: true,
            ..Default::default()
        };
        let sink = hover.step_flight([0.0, -0.5, 0.0], 0.0, false, 900, 900, false);
        assert!((sink.velocity[1] + 0.03).abs() < 1e-9);
        let rise = hover.step_flight([0.0, 0.2, 0.0], 0.0, false, 900, 900, false);
        assert!((rise.velocity[1] - 0.2).abs() < 1e-9);
        hover.sneak_held = true;
        let down = hover.step_flight([0.0, -0.5, 0.0], 0.0, false, 900, 900, false);
        assert!((down.velocity[1] + 0.32).abs() < 1e-9);
        // Holding forward pushes 0.02 along the look (yaw 0 looks along +z).
        let mut walk = PlayerJetpackControls {
            jump_held: true,
            forward: 1,
            ..Default::default()
        };
        let step = walk.step_flight([0.0; 3], 0.0, false, 900, 900, false);
        assert!((step.velocity[2] - 0.02).abs() < 1e-9);
        // On the ground with nothing held: nothing happens, even hovering.
        let mut still = PlayerJetpackControls {
            hover_on: true,
            ..Default::default()
        };
        assert!(
            !still
                .step_flight([0.0; 3], 0.0, true, 900, 900, false)
                .active
        );
    }

    #[test]
    fn empty_tank_cannot_fly_in_survival() {
        let mut ctrl = PlayerJetpackControls {
            jump_held: true,
            ..Default::default()
        };
        let step = ctrl.step_flight([0.0, 0.0, 0.0], 0.0, false, 0, 900, false);
        assert!(!step.active);
        let creative = ctrl.step_flight([0.0, 0.0, 0.0], 0.0, false, 0, 900, true);
        assert!(creative.active);
        assert_eq!(creative.air_cost, 0);
    }

    #[test]
    fn comparator_signal_and_item_bar_scale_with_capacity() {
        assert_eq!(comparator_signal(0, 900), 0);
        assert_eq!(comparator_signal(1, 900), 1);
        assert_eq!(comparator_signal(450, 900), 8);
        assert_eq!(comparator_signal(900, 900), 15);
        assert_eq!(comparator_signal(900, 1200), 11);
        assert_eq!(item_bar_width(0, 900), 0);
        assert_eq!(item_bar_width(450, 900), 7);
        assert_eq!(item_bar_width(900, 900), 13);
    }

    #[test]
    fn elytra_boost_pushes_along_look_every_fifteen_ticks() {
        let mut ctrl = PlayerJetpackControls {
            jump_held: true,
            ..Default::default()
        };
        let first = ctrl.step_elytra_boost([0.0; 3], 0.0, 0.0, 100, 900, false);
        assert!(first.active);
        // 0.1 * look + (1.25 - 1) * 0.5 * look = 0.225 along +z.
        assert!((first.velocity[2] - 0.225).abs() < 1e-9);
        for _ in 1..ELYTRA_BOOST_INTERVAL {
            let s = ctrl.step_elytra_boost([0.0; 3], 0.0, 0.0, 100, 900, false);
            assert_eq!(s.velocity, [0.0; 3]);
        }
        let again = ctrl.step_elytra_boost([0.0; 3], 0.0, 0.0, 100, 900, false);
        assert!((again.velocity[2] - 0.225).abs() < 1e-9);

        ctrl.engine_on = false;
        assert!(
            !ctrl
                .step_elytra_boost([0.0; 3], 0.0, 0.0, 100, 900, false)
                .active
        );
    }

    #[test]
    fn unequip_reset_clears_held_inputs_but_keeps_toggles() {
        let mut ctrl = PlayerJetpackControls {
            engine_on: false,
            hover_on: true,
            burn_accum: 15,
            boost_ticks: 3,
            jump_held: true,
            sneak_held: true,
            sprint_held: true,
            forward: 1,
            strafe: -1,
        };
        reset_inputs_on_unequip(&mut ctrl);
        assert!(!ctrl.engine_on);
        assert!(ctrl.hover_on);
        assert_eq!(ctrl.burn_accum, 0);
        assert!(!ctrl.jump_held && !ctrl.sneak_held && !ctrl.sprint_held);
        assert_eq!((ctrl.forward, ctrl.strafe), (0, 0));
    }

    #[test]
    fn formats_air_mm_ss() {
        assert_eq!(format_air_time(900), "15:00");
        assert_eq!(format_air_time(65), "01:05");
    }
}
