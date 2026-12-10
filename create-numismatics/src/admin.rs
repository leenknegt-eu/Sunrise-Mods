//! Admin mode, ported from upstream's `IAdminModePlayer` / `MixinServerPlayer`
//! and `ToggleAdminModeCommand`.
//!
//! An operator toggles it with `/numismatics toggle_admin_mode`; while it is on,
//! every block's trust check passes, as upstream's `Trusted.isForceTrusted`.
//! The server keeps the flag; the client copy upstream syncs for its screens is
//! not ported (no screen draws it yet).

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, OnceLock};

fn players() -> &'static Mutex<HashSet<u128>> {
    static PLAYERS: OnceLock<Mutex<HashSet<u128>>> = OnceLock::new();
    PLAYERS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn lock() -> MutexGuard<'static, HashSet<u128>> {
    players().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether `player` has admin mode on.
pub fn is_admin(player: u128) -> bool {
    lock().contains(&player)
}

/// Turn admin mode on or off, returning the new value.
pub fn toggle(player: u128) -> bool {
    let mut set = lock();
    if set.remove(&player) {
        false
    } else {
        set.insert(player);
        true
    }
}

/// Forget every player's mode, on server stop.
pub fn clear() {
    lock().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_flips_one_players_flag() {
        clear();
        assert!(!is_admin(1));
        assert!(toggle(1));
        assert!(is_admin(1));
        assert!(!is_admin(2));
        assert!(!toggle(1));
        assert!(!is_admin(1));
        clear();
    }
}
