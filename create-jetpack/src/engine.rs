//! Pure Rust rules for Create Jetpack (no game types, unit-tested directly).

use std::collections::HashMap;

pub const MAX_AIR_TICKS: u32 = 18_000; // 900 seconds of pressurized air

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JetpackState {
    pub air_ticks: u32,
    pub engine_on: bool,
    pub hover_on: bool,
}

impl Default for JetpackState {
    fn default() -> Self {
        Self {
            air_ticks: MAX_AIR_TICKS,
            engine_on: true,
            hover_on: false,
        }
    }
}

impl JetpackState {
    /// Compute vertical thrust velocity delta when airborne, consuming pressurized air.
    pub fn tick_flight(
        &mut self,
        thrusting: bool,
        descending: bool,
        current_vy: f64,
    ) -> Option<f64> {
        if !self.engine_on || self.air_ticks == 0 {
            return None;
        }
        if thrusting {
            self.air_ticks = self.air_ticks.saturating_sub(2);
            Some((current_vy + 0.14).min(0.45))
        } else if self.hover_on {
            self.air_ticks = self.air_ticks.saturating_sub(1);
            let target = if descending { -0.18 } else { 0.0 };
            Some(current_vy * 0.6 + target * 0.4)
        } else {
            None
        }
    }

    pub fn recharge(&mut self, amount: u32) {
        self.air_ticks = self.air_ticks.saturating_add(amount).min(MAX_AIR_TICKS);
    }
}

#[derive(Debug, Default)]
pub struct JetpackRegistry {
    pub players: HashMap<u128, JetpackState>,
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
    fn jetpack_thrusts_hovers_and_consumes_air() {
        let mut jp = JetpackState::default();
        let vy = jp.tick_flight(true, false, 0.0).unwrap();
        assert!(vy > 0.1);
        assert_eq!(jp.air_ticks, MAX_AIR_TICKS - 2);

        jp.hover_on = true;
        let hover_vy = jp.tick_flight(false, false, -0.5).unwrap();
        assert!(hover_vy > -0.5);
        assert_eq!(jp.air_ticks, MAX_AIR_TICKS - 3);

        jp.air_ticks = 0;
        assert!(jp.tick_flight(true, false, 0.0).is_none());
    }
}
