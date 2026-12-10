//! A player's movement keys as the server hears them.
//!
//! Upstream reads `LivingEntity.zza` / `xxa` (the living movement input) from the server
//! entity. Sunrise doesn't expose those, but the `player_input` hook carries the
//! `ServerboundPlayerInputPacket` bit field the client sends for its keys, the same buttons
//! vanilla derives `zza`/`xxa` from on a keyboard. Kept here, per player UUID.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The packet's flag bits (`ServerboundPlayerInputPacket`).
pub const FORWARD: i32 = 1;
pub const BACKWARD: i32 = 2;
pub const LEFT: i32 = 4;
pub const RIGHT: i32 = 8;
pub const JUMP: i32 = 16;
pub const SHIFT: i32 = 32;
pub const SPRINT: i32 = 64;

/// `zza` (forward) and `xxa` (left) from the packet's flags, as `KeyboardInput` sets
/// `forwardImpulse` and `leftImpulse`.
pub fn movement(flags: i32) -> (f64, f64) {
    let mut zza = 0.0;
    let mut xxa = 0.0;
    if flags & FORWARD != 0 {
        zza += 1.0;
    }
    if flags & BACKWARD != 0 {
        zza -= 1.0;
    }
    if flags & LEFT != 0 {
        xxa += 1.0;
    }
    if flags & RIGHT != 0 {
        xxa -= 1.0;
    }
    (zza, xxa)
}

fn table() -> &'static Mutex<HashMap<u128, i32>> {
    static MAP: OnceLock<Mutex<HashMap<u128, i32>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock() -> MutexGuard<'static, HashMap<u128, i32>> {
    table().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Keeps the last flags a player sent.
pub fn record(player: u128, flags: i32) {
    lock().insert(player, flags);
}

/// Drops a player's flags when they leave.
pub fn forget(player: u128) {
    lock().remove(&player);
}

/// The player's last movement input as `(zza, xxa)`, zero when they sent none.
pub fn movement_of(player: u128) -> (f64, f64) {
    match lock().get(&player) {
        Some(flags) => movement(*flags),
        None => (0.0, 0.0),
    }
}

/// Clears every player (server stopping).
pub fn clear() {
    lock().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_upstreams_input_values() {
        assert_eq!(movement(0), (0.0, 0.0));
        assert_eq!(movement(FORWARD), (1.0, 0.0));
        assert_eq!(movement(BACKWARD), (-1.0, 0.0));
        assert_eq!(movement(LEFT), (0.0, 1.0));
        assert_eq!(movement(RIGHT), (0.0, -1.0));
        // Opposite keys cancel, as they do in vanilla.
        assert_eq!(movement(FORWARD | BACKWARD), (0.0, 0.0));
        assert_eq!(movement(FORWARD | LEFT), (1.0, 1.0));
        // Jump, shift and sprint don't move.
        assert_eq!(movement(JUMP | SHIFT | SPRINT), (0.0, 0.0));
    }

    #[test]
    fn the_last_flags_win_and_leaving_forgets() {
        record(7, FORWARD);
        assert_eq!(movement_of(7), (1.0, 0.0));
        record(7, LEFT);
        assert_eq!(movement_of(7), (0.0, 1.0));
        forget(7);
        assert_eq!(movement_of(7), (0.0, 0.0));
    }
}
