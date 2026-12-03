//! Pure Rust rules for Create Goggles (no game types, unit-tested directly).

/// Whether an equipped helmet item ID grants Engineer's Goggles kinetic readout.
pub fn is_goggle_helmet(item_id: &str) -> bool {
    item_id == "create:goggles"
        || (item_id.starts_with("creategoggles:") && item_id.contains("goggle"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_goggle_helmets() {
        assert!(is_goggle_helmet("creategoggles:goggle_diamond_helmet"));
        assert!(is_goggle_helmet("creategoggles:goggle_netherite_helmet"));
        assert!(is_goggle_helmet("create:goggles"));
        assert!(!is_goggle_helmet("minecraft:iron_helmet"));
    }
}
