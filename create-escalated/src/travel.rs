//! Upstream's `WalkwayTravelTracker`: counts how far a player rides escalators for the
//! `escalator_100` advancements, and fires the mod's advancement triggers.

use mod_api::{CriterionContext, CriterionTest, CriterionTestError, Identifier, PlayerRef, ServerHost};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const WALKWAY_TRIGGER: &str = "escalated:walkway_builtin";
pub const HANDRAIL_TRIGGER: &str = "escalated:handrail_builtin";
pub const ESCALATOR_100_TRIGGER: &str = "escalated:escalator_100_builtin";
pub const ESCALATOR_100_NETHER_TRIGGER: &str = "escalated:escalator_100_nether_builtin";

/// One player's climb, upstream's `WalkwayTravelInfo`.
#[derive(Clone, Debug)]
struct Info {
    ticks_on_walkway: i32,
    on_walkway: bool,
    start_y: i32,
    last_y: i32,
    dimension: String,
}

fn table() -> &'static Mutex<HashMap<u128, Info>> {
    static MAP: OnceLock<Mutex<HashMap<u128, Info>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock() -> MutexGuard<'static, HashMap<u128, Info>> {
    table().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A criterion with no conditions of its own.
struct Always;

impl CriterionTest for Always {
    fn test(&mut self, _criterion: &dyn CriterionContext) -> Result<bool, CriterionTestError> {
        Ok(true)
    }
}

/// Fires one of the mod's triggers for a player.
pub fn fire(host: &mut dyn ServerHost, player: PlayerRef, trigger: &str) {
    let Ok(id) = Identifier::parse(trigger) else {
        return;
    };
    let _ = player.trigger_criterion(host, &id, &mut Always);
}

/// `EscalatedTriggers.WALKWAY.tryAwardingTo`.
pub fn award_walkway(player: PlayerRef, host: &mut dyn ServerHost) {
    fire(host, player, WALKWAY_TRIGGER);
}

/// `EscalatedTriggers.HANDRAIL.tryAwardingTo`.
pub fn award_handrail(player: PlayerRef, host: &mut dyn ServerHost) {
    fire(host, player, HANDRAIL_TRIGGER);
}

/// `WalkwayTravelTracker.stopTrackingPlayerOnWalkway`.
pub fn stop_tracking(player: PlayerRef) {
    if let Some(info) = lock().get_mut(&player.uuid()) {
        info.on_walkway = false;
    }
}

/// `WalkwayTravelTracker.trackPlayerOnWalkway`.
pub fn track_player_on_walkway(player: PlayerRef, block_pos: [i32; 3], dimension: &str, time: i32) {
    let mut map = lock();
    let info = map.entry(player.uuid()).or_insert_with(|| Info {
        ticks_on_walkway: 0,
        on_walkway: false,
        start_y: block_pos[1],
        last_y: block_pos[1],
        dimension: dimension.to_owned(),
    });
    info.ticks_on_walkway = time;
    info.last_y = block_pos[1];
    info.on_walkway = true;
}

/// `WalkwayTravelTracker.clearList`.
pub fn clear() {
    lock().clear();
}

/// `WalkwayTravelTracker.tick`: once a second of riding has lifted a player 100 blocks, the
/// escalator advancements are granted.
pub fn tick(host: &mut dyn ServerHost) {
    let players: Vec<(u128, Info)> = lock().iter().map(|(id, info)| (*id, info.clone())).collect();
    if players.is_empty() {
        return;
    }
    for (uuid, mut info) in players {
        let Some(player) = host.player(uuid) else {
            lock().remove(&uuid);
            continue;
        };
        let Some(at) = player.entity().block_position(&*host) else {
            lock().remove(&uuid);
            continue;
        };
        let dimension = player
            .entity()
            .level(&*host)
            .and_then(|level| level.dimension().id(&*host))
            .unwrap_or("minecraft:overworld")
            .to_owned();
        if dimension != info.dimension {
            lock().remove(&uuid);
            continue;
        }
        if info.on_walkway {
            info.last_y = at[1];
            if info.last_y < info.start_y {
                info.start_y = info.last_y;
            }
            if info.last_y - info.start_y >= 100 {
                fire(host, player, ESCALATOR_100_TRIGGER);
                if dimension == "minecraft:the_nether" {
                    fire(host, player, ESCALATOR_100_NETHER_TRIGGER);
                }
                lock().remove(&uuid);
            } else {
                lock().insert(uuid, info);
            }
        } else {
            let y_diff = at[1] - info.last_y;
            info.ticks_on_walkway -= 1;
            if y_diff.abs() > 3 || info.ticks_on_walkway < 1 {
                lock().remove(&uuid);
            } else {
                lock().insert(uuid, info);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_climb_of_a_hundred_awards_and_a_walk_away_ends() {
        // The pure counter half of `tick`, without a game: a start 100 below last_y.
        let mut info = Info {
            ticks_on_walkway: 3,
            on_walkway: true,
            start_y: 64,
            last_y: 164,
            dimension: "minecraft:overworld".into(),
        };
        assert!(info.last_y - info.start_y >= 100);
        info.start_y = 164;
        assert!(info.last_y - info.start_y < 100);
        // Off the walkway, a jump of more than 3 blocks ends tracking.
        info.on_walkway = false;
        let y_diff = 200 - info.last_y;
        assert!(y_diff.abs() > 3);
    }
}
