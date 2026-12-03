//! Pure Rust rules for Create Stuff 'N Additions (no game types, unit-tested directly).

pub fn is_sa_jetpack(item_id: &str) -> bool {
    item_id.starts_with("create_sa:") && item_id.contains("jetpack")
}

pub fn is_sa_gadget(item_id: &str) -> bool {
    matches!(
        item_id,
        "create_sa:grapplin_whisk"
            | "create_sa:flamethrower"
            | "create_sa:block_picker"
            | "create_sa:portable_drill"
            | "create_sa:drone_controller"
    )
}

pub fn jetpack_lift_velocity(current_vy: f64, is_brass_or_netherite: bool) -> f64 {
    let thrust = if is_brass_or_netherite { 0.16 } else { 0.12 };
    let cap = if is_brass_or_netherite { 0.48 } else { 0.36 };
    (current_vy + thrust).min(cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_sa_jetpacks_and_gadgets() {
        assert!(is_sa_jetpack("create_sa:brass_jetpack_chestplate"));
        assert!(is_sa_jetpack("create_sa:andesite_jetpack_chestplate"));
        assert!(is_sa_gadget("create_sa:grapplin_whisk"));
        assert!(jetpack_lift_velocity(0.0, true) > jetpack_lift_velocity(0.0, false));
    }
}
