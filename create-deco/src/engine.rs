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
                    "Cage Lamp: Inverted"
                } else {
                    "Cage Lamp: Normal"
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
            let prop = if get_prop("railing_left") == Some("true") {
                "railing_left"
            } else {
                "railing_right"
            };
            let cur = get_prop(prop).unwrap_or("false");
            return Some(DecoMutation {
                property: prop,
                value: if cur == "true" { "false" } else { "true" },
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
}
