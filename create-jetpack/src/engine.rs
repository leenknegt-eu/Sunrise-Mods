//! Pure Rust rules for Create Jetpack (1:1 with upstream Create Jetpack / FlightLib defaults).

use std::collections::HashMap;

/// Create's `BacktankUtil.maxAir(0)`: 900 air units (15 minutes of diving / 7.5 min thrust / 15 min hover).
pub const BASE_MAX_AIR: i32 = 900;
/// Additional air per level of Create's `Capacity` enchantment (`BacktankUtil.maxAir`).
pub const CAPACITY_AIR_BONUS: i32 = 300;
/// Upstream `ServerConfig.verticalSpeedValue` default.
pub const VERTICAL_SPEED: f64 = 0.4;
/// Upstream `ServerConfig.accelerationValue` default (scaled per tick).
pub const VERTICAL_ACCEL: f64 = 0.12;
/// Upstream `ServerConfig.horizontalSpeedValue` default.
pub const HORIZONTAL_SPEED: f64 = 0.02;
/// Upstream `ServerConfig.hoverSpeedValue` default descent while hovering.
pub const HOVER_SINK: f64 = -0.05;
/// Descent speed when hovering and sneaking.
pub const HOVER_DESCEND: f64 = -0.22;

/// `BacktankUtil.maxAir(enchantLevel)`.
pub fn max_air(capacity_level: i32) -> i32 {
    BASE_MAX_AIR + CAPACITY_AIR_BONUS * capacity_level.max(0)
}

/// Refill increment per tick for a placed jetpack block next to a turning Create shaft (`BacktankBlockEntity.tick`).
pub fn refill_step(rpm: f32) -> i32 {
    let abs = rpm.abs();
    if abs < 0.01 {
        0
    } else {
        ((abs / 16.0) as i32).max(1)
    }
}

/// Player toggle state + fractional air burn accumulator (synced per player, saved with world).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerJetpackControls {
    pub engine_on: bool,
    pub hover_on: bool,
    /// Counts ticks toward consuming 1 unit of backtank `Air`:
    /// thrust adds 2/tick (burns 1 Air every 10 ticks = 2 Air/sec -> 450s per 900 Air tank);
    /// hover adds 1/tick (burns 1 Air every 20 ticks = 1 Air/sec -> 900s per 900 Air tank).
    pub burn_accum: u8,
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
            jump_held: false,
            sneak_held: false,
            sprint_held: false,
            forward: 0,
            strafe: 0,
        }
    }
}

/// Result of one flight physics tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightStep {
    pub velocity: [f64; 3],
    pub air_cost: i32,
    pub active: bool,
}

impl PlayerJetpackControls {
    /// Compute next velocity and air consumption (in Create Backtank `Air` units) for one tick.
    pub fn step_flight(
        &mut self,
        vel: [f64; 3],
        yaw_deg: f32,
        on_ground: bool,
        air_available: i32,
        creative: bool,
    ) -> FlightStep {
        if !self.engine_on || (air_available <= 0 && !creative) {
            return FlightStep {
                velocity: vel,
                air_cost: 0,
                active: false,
            };
        }
        let thrusting = self.jump_held;
        let hovering = self.hover_on && !on_ground;
        if !thrusting && !hovering {
            return FlightStep {
                velocity: vel,
                air_cost: 0,
                active: false,
            };
        }

        let mut next = vel;
        let burn_rate = if thrusting {
            next[1] = (next[1] + VERTICAL_ACCEL).min(VERTICAL_SPEED);
            2u8
        } else {
            let target = if self.sneak_held {
                HOVER_DESCEND
            } else {
                HOVER_SINK
            };
            next[1] = (next[1] + 0.1).min(target).max(target.min(next[1] + 0.12));
            1u8
        };

        // Horizontal flight acceleration along player yaw (FlightLib `addHorizontalVelocity`).
        if self.forward != 0 || self.strafe != 0 {
            let yaw = f64::from(yaw_deg).to_radians();
            let sin = yaw.sin();
            let cos = yaw.cos();
            let fwd = f64::from(self.forward);
            let strf = f64::from(self.strafe);
            let len = fwd.hypot(strf).max(1.0);
            let mult = HORIZONTAL_SPEED * if self.sprint_held { 1.5 } else { 1.0 };
            let dx = (-sin * fwd + cos * strf) / len * mult;
            let dz = (cos * fwd + sin * strf) / len * mult;
            next[0] += dx;
            next[2] += dz;
        }

        let air_cost = if creative {
            0
        } else {
            self.burn_accum = self.burn_accum.saturating_add(burn_rate);
            let units = i32::from(self.burn_accum / 20);
            self.burn_accum %= 20;
            units.min(air_available)
        };

        FlightStep {
            velocity: next,
            air_cost,
            active: true,
        }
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
    fn refill_rate_scales_with_rpm() {
        assert_eq!(refill_step(0.0), 0);
        assert_eq!(refill_step(8.0), 1);
        assert_eq!(refill_step(-64.0), 4);
        assert_eq!(refill_step(256.0), 16);
    }

    #[test]
    fn thrust_and_hover_burn_at_upstream_rates() {
        let mut ctrl = PlayerJetpackControls {
            jump_held: true,
            ..Default::default()
        };
        let mut air = 900;
        for _ in 0..20 {
            let step = ctrl.step_flight([0.0, 0.0, 0.0], 0.0, false, air, false);
            assert!(step.active);
            assert!(step.velocity[1] > 0.0);
            air -= step.air_cost;
        }
        // 20 ticks of thrust = 2 air units (450 seconds per 900 air tank).
        assert_eq!(air, 898);

        ctrl.jump_held = false;
        ctrl.hover_on = true;
        for _ in 0..20 {
            let step = ctrl.step_flight([0.0, -0.4, 0.0], 0.0, false, air, false);
            assert!(step.active);
            air -= step.air_cost;
        }
        // 20 ticks of hover = 1 air unit (900 seconds per 900 air tank).
        assert_eq!(air, 897);
    }

    #[test]
    fn empty_tank_cannot_fly_in_survival() {
        let mut ctrl = PlayerJetpackControls {
            jump_held: true,
            ..Default::default()
        };
        let step = ctrl.step_flight([0.0, 0.0, 0.0], 0.0, false, 0, false);
        assert!(!step.active);
        let creative = ctrl.step_flight([0.0, 0.0, 0.0], 0.0, false, 0, true);
        assert!(creative.active);
        assert_eq!(creative.air_cost, 0);
    }

    #[test]
    fn formats_air_mm_ss() {
        assert_eq!(format_air_time(900), "15:00");
        assert_eq!(format_air_time(65), "01:05");
    }
}
