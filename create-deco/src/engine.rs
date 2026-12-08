//! Pure Rust rules for Create Deco (no game types, unit-tested directly).

/// Return the next layer string (`"1"`..=`"8"`) when stacking a coin/coinstack onto a coinstack block.
pub fn next_coinstack_layer(
    block_id: &str,
    held_item_id: &str,
    current_layer: &str,
) -> Option<&'static str> {
    let metal = block_id
        .strip_prefix("createdeco:")?
        .strip_suffix("_coinstack")?;
    let expected_stack = format!("createdeco:{metal}_coinstack");
    // A layer drops a stack's four coins: one coin adds none.
    if held_item_id != expected_stack {
        return None;
    }
    match current_layer {
        "1" => Some("2"),
        "2" => Some("3"),
        "3" => Some("4"),
        "4" => Some("5"),
        "5" => Some("6"),
        "6" => Some("7"),
        "7" => Some("8"),
        _ => None,
    }
}

/// All 24 Create Deco cage lamp block IDs.
pub const CAGE_LAMP_BLOCKS: [&str; 24] = [
    "createdeco:blue_andesite_lamp",
    "createdeco:blue_brass_lamp",
    "createdeco:blue_copper_lamp",
    "createdeco:blue_industrial_iron_lamp",
    "createdeco:blue_iron_lamp",
    "createdeco:blue_zinc_lamp",
    "createdeco:green_andesite_lamp",
    "createdeco:green_brass_lamp",
    "createdeco:green_copper_lamp",
    "createdeco:green_industrial_iron_lamp",
    "createdeco:green_iron_lamp",
    "createdeco:green_zinc_lamp",
    "createdeco:red_andesite_lamp",
    "createdeco:red_brass_lamp",
    "createdeco:red_copper_lamp",
    "createdeco:red_industrial_iron_lamp",
    "createdeco:red_iron_lamp",
    "createdeco:red_zinc_lamp",
    "createdeco:yellow_andesite_lamp",
    "createdeco:yellow_brass_lamp",
    "createdeco:yellow_copper_lamp",
    "createdeco:yellow_industrial_iron_lamp",
    "createdeco:yellow_iron_lamp",
    "createdeco:yellow_zinc_lamp",
];

/// Unlocked metal doors (openable by hand; `locked_*_door` remain redstone-only).
pub const UNLOCKED_DOOR_BLOCKS: [&str; 4] = [
    "createdeco:andesite_door",
    "createdeco:brass_door",
    "createdeco:industrial_iron_door",
    "createdeco:zinc_door",
];

/// Metal trapdoors (openable by hand and redstone).
pub const TRAPDOOR_BLOCKS: [&str; 4] = [
    "createdeco:andesite_trapdoor",
    "createdeco:brass_trapdoor",
    "createdeco:industrial_iron_trapdoor",
    "createdeco:zinc_trapdoor",
];

/// Compute a cage lamp's `lit` state from redstone signal and `inverted` state.
pub fn lamp_lit_for_power(powered: bool, inverted: bool) -> &'static str {
    if powered ^ inverted { "true" } else { "false" }
}

/// Decide whether a neighbor change represents a redstone edge that should update lamp `lit`.
pub fn should_apply_lamp_redstone(prev_powered: Option<bool>, now_powered: bool) -> bool {
    match prev_powered {
        Some(prev) => prev != now_powered,
        None => now_powered,
    }
}

/// Property update proposed for a Create Deco block interaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecoMutation {
    pub property: &'static str,
    pub value: &'static str,
    pub feedback: Option<&'static str>,
}

/// Rotate horizontal facing clockwise (`north -> east -> south -> west -> north`).
pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

/// Cycle support wedge orientation (`1 -> 2 -> 3 -> 4 -> 1`).
pub fn next_wedge_orientation(current: &str) -> &'static str {
    match current {
        "1" => "2",
        "2" => "3",
        "3" => "4",
        _ => "1",
    }
}

/// Compute the wrench action on any Create Deco block.
pub fn wrench_deco<'a>(
    block_id: &str,
    sneaking: bool,
    get_prop: impl Fn(&str) -> Option<&'a str>,
) -> Option<DecoMutation> {
    let path = block_id.strip_prefix("createdeco:")?;

    if path.ends_with("_lamp") {
        if sneaking {
            let inv = get_prop("inverted").unwrap_or("false");
            let next = if inv == "true" { "false" } else { "true" };
            return Some(DecoMutation {
                property: "inverted",
                value: next,
                feedback: Some(if next == "true" {
                    "createdeco.sunrise.lamp_inverted"
                } else {
                    "createdeco.sunrise.lamp_normal"
                }),
            });
        }
        let lit = get_prop("lit").unwrap_or("true");
        let next = if lit == "true" { "false" } else { "true" };
        return Some(DecoMutation {
            property: "lit",
            value: next,
            feedback: None,
        });
    }

    if path.ends_with("_support_wedge") {
        if sneaking {
            if let Some(ori) = get_prop("orientation") {
                return Some(DecoMutation {
                    property: "orientation",
                    value: next_wedge_orientation(ori),
                    feedback: None,
                });
            }
        }
        if let Some(facing) = get_prop("facing") {
            return Some(DecoMutation {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback: None,
            });
        }
    }

    if path.ends_with("_catwalk") {
        let bot = get_prop("bottom").unwrap_or("false");
        return Some(DecoMutation {
            property: "bottom",
            value: if bot == "true" { "false" } else { "true" },
            feedback: None,
        });
    }

    if path.ends_with("_catwalk_stairs") {
        if sneaking {
            let left = get_prop("railing_left") == Some("true");
            let right = get_prop("railing_right") == Some("true");
            // 2-bit Gray code visits all four (left, right) railing pairs one toggle at a time.
            let (prop, value) = match (left, right) {
                (false, false) => ("railing_left", "true"),
                (true, false) => ("railing_right", "true"),
                (true, true) => ("railing_left", "false"),
                (false, true) => ("railing_right", "false"),
            };
            return Some(DecoMutation {
                property: prop,
                value,
                feedback: None,
            });
        }
        if let Some(facing) = get_prop("facing") {
            return Some(DecoMutation {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback: None,
            });
        }
    }

    if path.ends_with("_shipping_container") {
        if sneaking {
            let cur = get_prop("large").unwrap_or("false");
            return Some(DecoMutation {
                property: "large",
                value: if cur == "true" { "false" } else { "true" },
                feedback: None,
            });
        }
        if let Some(axis) = get_prop("axis") {
            return Some(DecoMutation {
                property: "axis",
                value: if axis == "x" { "z" } else { "x" },
                feedback: None,
            });
        }
    }

    if let Some(facing) = get_prop("facing") {
        if matches!(facing, "north" | "south" | "east" | "west") {
            return Some(DecoMutation {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback: None,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacks_matching_coins_up_to_8() {
        assert_eq!(
            next_coinstack_layer(
                "createdeco:brass_coinstack",
                "createdeco:brass_coinstack",
                "1"
            ),
            Some("2")
        );
        assert_eq!(
            next_coinstack_layer(
                "createdeco:brass_coinstack",
                "createdeco:brass_coinstack",
                "7"
            ),
            Some("8")
        );
        assert_eq!(
            next_coinstack_layer(
                "createdeco:brass_coinstack",
                "createdeco:brass_coinstack",
                "8"
            ),
            None
        );
        assert_eq!(
            next_coinstack_layer("createdeco:brass_coinstack", "createdeco:gold_coin", "1"),
            None
        );
    }

    #[test]
    fn wrenches_lamps_catwalks_wedges_and_containers() {
        let lamp = wrench_deco("createdeco:blue_brass_lamp", true, |p| {
            (p == "inverted").then_some("false")
        })
        .unwrap();
        assert_eq!(lamp.property, "inverted");
        assert_eq!(lamp.value, "true");

        let wedge = wrench_deco("createdeco:brass_support_wedge", true, |p| {
            (p == "orientation").then_some("3")
        })
        .unwrap();
        assert_eq!(wedge.property, "orientation");
        assert_eq!(wedge.value, "4");

        let container = wrench_deco("createdeco:red_shipping_container", false, |p| {
            (p == "axis").then_some("x")
        })
        .unwrap();
        assert_eq!(container.property, "axis");
        assert_eq!(container.value, "z");
    }

    #[test]
    fn catwalk_stairs_wrench_cycles_all_four_railing_states() {
        let mut left = false;
        let mut right = false;
        let mut seen = Vec::new();
        for _ in 0..4 {
            let m = wrench_deco("createdeco:andesite_catwalk_stairs", true, |p| match p {
                "railing_left" => Some(if left { "true" } else { "false" }),
                "railing_right" => Some(if right { "true" } else { "false" }),
                _ => None,
            })
            .unwrap();
            match m.property {
                "railing_left" => left = m.value == "true",
                "railing_right" => right = m.value == "true",
                other => panic!("unexpected property {other}"),
            }
            seen.push((left, right));
        }
        assert_eq!(
            seen,
            vec![(true, false), (true, true), (false, true), (false, false)]
        );
    }

    #[test]
    fn cage_lamp_redstone_and_manual_toggle_rules() {
        assert_eq!(lamp_lit_for_power(true, false), "true");
        assert_eq!(lamp_lit_for_power(false, false), "false");
        assert_eq!(lamp_lit_for_power(true, true), "false");
        assert_eq!(lamp_lit_for_power(false, true), "true");

        assert!(should_apply_lamp_redstone(None, true));
        assert!(!should_apply_lamp_redstone(None, false));
        assert!(should_apply_lamp_redstone(Some(false), true));
        assert!(should_apply_lamp_redstone(Some(true), false));
        assert!(!should_apply_lamp_redstone(Some(false), false));
        assert!(!should_apply_lamp_redstone(Some(true), true));
    }
}
