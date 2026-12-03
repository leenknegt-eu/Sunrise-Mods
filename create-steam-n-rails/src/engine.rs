//! Pure Rust rules for Create: Steam 'n' Rails (no game types, unit-tested directly).

/// All 16 vanilla dye colors supported by Steam 'n' Rails conductor caps, whistles, and base palettes.
pub const VANILLA_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// All 32 Steam 'n' Rails locometal palette colors (16 vanilla + 16 extended palette dyes).
pub const PALETTE_COLORS: [&str; 32] = [
    "black",
    "blue",
    "brown",
    "chartreuse",
    "cyan",
    "diorite",
    "dripstone",
    "granite",
    "gray",
    "green",
    "light_blue",
    "light_gray",
    "lime",
    "limestone",
    "magenta",
    "maroon",
    "ochrum",
    "olive_green",
    "orange",
    "pine_green",
    "pink",
    "purple",
    "red",
    "royal_blue",
    "sandy",
    "scorchia",
    "sea_green",
    "tuff",
    "turquoise",
    "vermilion",
    "white",
    "yellow",
];

/// All 10 smokestack finish/cap styles in Steam 'n' Rails.
pub const SMOKESTACK_STYLES: [&str; 10] = [
    "steel",
    "brass",
    "copper",
    "brass_cap_copper",
    "brass_cap_steel",
    "copper_cap_brass",
    "copper_cap_steel",
    "iron_cap_brass",
    "iron_cap_copper",
    "iron_cap_steel",
];

pub const HEADSTOCK_STYLES: [&str; 7] = [
    "plain",
    "buffer",
    "knuckle",
    "knuckle_split",
    "link",
    "linkless",
    "screwlink",
];

pub const LINK_AND_PIN_STYLES: [&str; 5] =
    ["link", "linkless", "knuckle", "knuckle_split", "screwlink"];

pub const COUPLER_MODES: [&str; 3] = ["both", "coupling", "decoupling"];

pub const SMOKESTACK_BLOCKS: [&str; 12] = [
    "railways:smokestack_caboosestyle",
    "railways:smokestack_coalburner",
    "railways:smokestack_coalburner_extension",
    "railways:smokestack_diesel",
    "railways:smokestack_long",
    "railways:smokestack_long_extension",
    "railways:smokestack_oilburner",
    "railways:smokestack_oilburner_extension",
    "railways:smokestack_streamlined",
    "railways:smokestack_streamlined_extension",
    "railways:smokestack_woodburner",
    "railways:smokestack_woodburner_extension",
];

/// Split a `railways:<color>_<suffix>` locometal or hazard block ID into `(color, suffix)`.
/// Matches longest color prefix first so `light_blue` doesn't collide with anything shorter.
pub fn split_palette_block(block_id: &str) -> Option<(&'static str, &str)> {
    let path = block_id.strip_prefix("railways:")?;
    let mut best: Option<(&'static str, &str)> = None;
    for &color in &PALETTE_COLORS {
        if let Some(rest) = path.strip_prefix(color).and_then(|r| r.strip_prefix('_')) {
            if is_palette_suffix(rest) && best.is_none_or(|(b, _)| color.len() > b.len()) {
                best = Some((color, rest));
            }
        }
    }
    best
}

fn is_palette_suffix(suffix: &str) -> bool {
    suffix.contains("locometal") || suffix.starts_with("hazard_stripes_")
}

/// Extract palette color from a paint pitcher item ID (`railways:<color>_paint_pitcher`).
pub fn pitcher_color(item_id: &str) -> Option<&'static str> {
    let path = item_id.strip_prefix("railways:")?;
    let color = path.strip_suffix("_paint_pitcher")?;
    PALETTE_COLORS.iter().copied().find(|&c| c == color)
}

/// Compute the repainted block ID when applying `pitcher_item_id` to `target_block_id`.
/// Returns `None` if either is incompatible or the block is already that color.
pub fn repaint_locometal(target_block_id: &str, pitcher_item_id: &str) -> Option<String> {
    let new_color = pitcher_color(pitcher_item_id)?;
    let (old_color, suffix) = split_palette_block(target_block_id)?;
    if old_color == new_color {
        return None;
    }
    Some(format!("railways:{new_color}_{suffix}"))
}

/// Map a vanilla dye item ID (`minecraft:<color>_dye`) to its dye color name.
pub fn vanilla_dye_color(item_id: &str) -> Option<&'static str> {
    let color = item_id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    VANILLA_COLORS.iter().copied().find(|&c| c == color)
}

/// Target block and initial property overrides for Steam 'n' Rails variant items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantPlacement {
    pub block_id: String,
    pub style: Option<&'static str>,
}

/// Resolve a non-block variant item (styled smokestack, headstock, coupler) to the block & style it places.
pub fn resolve_variant_item(item_id: &str) -> Option<VariantPlacement> {
    let path = item_id.strip_prefix("railways:")?;

    // Styled smokestacks: smokestack_<kind>_<style>
    for kind in [
        "coalburner",
        "long",
        "oilburner",
        "streamlined",
        "woodburner",
    ] {
        let prefix = format!("smokestack_{kind}_");
        if let Some(style_str) = path.strip_prefix(&prefix) {
            if let Some(&style) = SMOKESTACK_STYLES.iter().find(|&&s| s == style_str) {
                return Some(VariantPlacement {
                    block_id: format!("railways:smokestack_{kind}"),
                    style: Some(style),
                });
            }
        }
    }

    // Wooden headstock & copycat headstock variants
    let headstock_cases: &[(&str, &str, &str)] = &[
        ("wooden_headstock", "railways:headstock", "plain"),
        ("wooden_headstock_buffer", "railways:headstock", "buffer"),
        (
            "wooden_headstock_knuckle_coupler",
            "railways:headstock",
            "knuckle",
        ),
        (
            "wooden_headstock_split_knuckle_coupler",
            "railways:headstock",
            "knuckle_split",
        ),
        (
            "wooden_headstock_link_and_pin",
            "railways:headstock",
            "link",
        ),
        (
            "wooden_headstock_link_and_pin_linkless",
            "railways:headstock",
            "linkless",
        ),
        (
            "wooden_headstock_screwlink_coupler",
            "railways:headstock",
            "screwlink",
        ),
        (
            "copycat_headstock_buffer",
            "railways:copycat_headstock",
            "buffer",
        ),
        (
            "copycat_headstock_knuckle_coupler",
            "railways:copycat_headstock",
            "knuckle",
        ),
        (
            "copycat_headstock_split_knuckle_coupler",
            "railways:copycat_headstock",
            "knuckle_split",
        ),
        (
            "copycat_headstock_link_and_pin",
            "railways:copycat_headstock",
            "link",
        ),
        (
            "copycat_headstock_link_and_pin_linkless",
            "railways:copycat_headstock",
            "linkless",
        ),
        (
            "copycat_headstock_screwlink_coupler",
            "railways:copycat_headstock",
            "screwlink",
        ),
        ("knuckle_coupler", "railways:link_and_pin", "knuckle"),
        (
            "split_knuckle_coupler",
            "railways:link_and_pin",
            "knuckle_split",
        ),
        ("link_and_pin_linkless", "railways:link_and_pin", "linkless"),
        ("screwlink_coupler", "railways:link_and_pin", "screwlink"),
    ];
    for &(item_name, block_id, style) in headstock_cases {
        if path == item_name {
            return Some(VariantPlacement {
                block_id: block_id.to_owned(),
                style: Some(style),
            });
        }
    }

    None
}

/// Cycle to the next value in an ordered slice, wrapping around.
pub fn cycle_next<'a>(values: &[&'a str], current: &str) -> &'a str {
    let idx = values.iter().position(|&v| v == current).unwrap_or(0);
    values[(idx + 1) % values.len()]
}

/// Rotate a horizontal facing clockwise (`north -> east -> south -> west -> north`).
pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

/// Rotate a horizontal axis (`x <-> z`).
pub fn toggle_horizontal_axis(axis: &str) -> &'static str {
    match axis {
        "x" => "z",
        _ => "x",
    }
}

/// Cycle a 3D axis (`y -> x -> z -> y`).
pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

/// A property mutation proposed by wrenching or clicking a Steam 'n' Rails block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateChange {
    pub property: &'static str,
    pub value: &'static str,
    pub feedback: Option<&'static str>,
}

/// Compute the state change when wrenching a Steam 'n' Rails block.
/// `get_prop` reads the current string value of a blockstate property.
pub fn wrench_action<'a>(
    block_id: &str,
    sneaking: bool,
    get_prop: impl Fn(&str) -> Option<&'a str>,
) -> Option<StateChange> {
    let path = block_id.strip_prefix("railways:")?;

    if path == "track_coupler" {
        let cur = get_prop("mode").unwrap_or("both");
        let next = cycle_next(&COUPLER_MODES, cur);
        let msg = match next {
            "coupling" => "Track Coupler: Coupling Only",
            "decoupling" => "Track Coupler: Decoupling Only",
            _ => "Track Coupler: Coupling & Decoupling",
        };
        return Some(StateChange {
            property: "mode",
            value: next,
            feedback: Some(msg),
        });
    }

    if path == "smokestack_diesel" {
        if sneaking {
            let cur = get_prop("enabled").unwrap_or("true");
            let next = if cur == "true" { "false" } else { "true" };
            return Some(StateChange {
                property: "enabled",
                value: next,
                feedback: Some(if next == "true" {
                    "Diesel Smokestack: Enabled"
                } else {
                    "Diesel Smokestack: Disabled"
                }),
            });
        }
        if let Some(facing) = get_prop("facing") {
            return Some(StateChange {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback: None,
            });
        }
    }

    if path.starts_with("smokestack_") {
        if sneaking {
            if let Some(part) = get_prop("part") {
                let parts: &[&str] = if path.contains("woodburner") {
                    &["double", "segment"]
                } else {
                    &["single", "segment", "double"]
                };
                return Some(StateChange {
                    property: "part",
                    value: cycle_next(parts, part),
                    feedback: None,
                });
            }
        }
        if let Some(style) = get_prop("style") {
            return Some(StateChange {
                property: "style",
                value: cycle_next(&SMOKESTACK_STYLES, style),
                feedback: None,
            });
        }
    }

    if path == "semaphore" {
        if sneaking {
            let cur = get_prop("flipped").unwrap_or("false");
            return Some(StateChange {
                property: "flipped",
                value: if cur == "true" { "false" } else { "true" },
                feedback: None,
            });
        }
        if let Some(facing) = get_prop("facing") {
            return Some(StateChange {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback: None,
            });
        }
    }

    if matches!(path, "headstock" | "copycat_headstock") {
        if sneaking {
            let cur = get_prop("upside_down").unwrap_or("false");
            return Some(StateChange {
                property: "upside_down",
                value: if cur == "true" { "false" } else { "true" },
                feedback: None,
            });
        }
        if let Some(style) = get_prop("style") {
            return Some(StateChange {
                property: "style",
                value: cycle_next(&HEADSTOCK_STYLES, style),
                feedback: None,
            });
        }
    }

    if path == "link_and_pin" {
        if let Some(style) = get_prop("style") {
            return Some(StateChange {
                property: "style",
                value: cycle_next(&LINK_AND_PIN_STYLES, style),
                feedback: None,
            });
        }
    }

    if path.ends_with("_locometal_door") || path.ends_with("_locometal_trapdoor") {
        if let Some(w) = get_prop("windowed") {
            return Some(StateChange {
                property: "windowed",
                value: if w == "true" { "false" } else { "true" },
                feedback: None,
            });
        }
    }

    if path.ends_with("_locometal_boiler") {
        if sneaking {
            let cur = get_prop("raised").unwrap_or("false");
            return Some(StateChange {
                property: "raised",
                value: if cur == "true" { "false" } else { "true" },
                feedback: None,
            });
        }
        if let Some(style) = get_prop("style") {
            return Some(StateChange {
                property: "style",
                value: if style == "gullet" {
                    "smokebox"
                } else {
                    "gullet"
                },
                feedback: None,
            });
        }
    }

    if path.starts_with("buffer") {
        if sneaking {
            if let Some(diag) = get_prop("diagonal") {
                return Some(StateChange {
                    property: "diagonal",
                    value: if diag == "true" { "false" } else { "true" },
                    feedback: None,
                });
            }
        }
        if let Some(facing) = get_prop("facing") {
            return Some(StateChange {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback: None,
            });
        }
    }

    // Generic facing/axis rotation for switches, smokeboxes, pillars, bogeys, hazard stripes
    if let Some(facing) = get_prop("facing") {
        if matches!(facing, "north" | "south" | "east" | "west") {
            return Some(StateChange {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback: None,
            });
        }
    }
    if let Some(axis) = get_prop("axis") {
        let next = if path.contains("bogey") || path.contains("boiler") || path == "handcar" {
            toggle_horizontal_axis(axis)
        } else {
            cycle_axis(axis)
        };
        return Some(StateChange {
            property: "axis",
            value: next,
            feedback: None,
        });
    }

    None
}

/// Smoke emission parameters for a smokestack block at `[x, y, z]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmokeSpec {
    pub origin: [f64; 3],
    pub velocity: [f64; 3],
    pub soul: bool,
}

/// Compute smoke emission origin & velocity for a smokestack block, or `None` if disabled.
pub fn smokestack_smoke(
    block_id: &str,
    pos: [i32; 3],
    enabled: bool,
    powered: bool,
) -> Option<SmokeSpec> {
    if !enabled || powered {
        return None;
    }
    let path = block_id.strip_prefix("railways:")?;
    if !path.starts_with("smokestack_") {
        return None;
    }
    let (x, y, z) = (f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2]));
    let y_off = match path {
        p if p.contains("diesel") => 0.45,
        p if p.contains("caboosestyle") => 0.95,
        p if p.contains("long") => 0.75,
        _ => 1.05,
    };
    let vy = if path.contains("diesel") { 0.04 } else { 0.07 };
    Some(SmokeSpec {
        origin: [x + 0.5, y + y_off, z + 0.5],
        velocity: [0.0, vy, 0.0],
        soul: false,
    })
}

/// Track switch direction cycle (straight -> left -> right -> straight).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchDirection {
    Straight,
    Left,
    Right,
}

impl SwitchDirection {
    #[allow(dead_code)]
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Left,
            2 => Self::Right,
            _ => Self::Straight,
        }
    }

    pub fn as_i32(self) -> i32 {
        match self {
            Self::Straight => 0,
            Self::Left => 1,
            Self::Right => 2,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Straight => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Straight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Straight => "Track Switch: Straight",
            Self::Left => "Track Switch: Left",
            Self::Right => "Track Switch: Right",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repaints_locometal_preserving_suffix() {
        assert_eq!(
            repaint_locometal(
                "railways:red_riveted_locometal",
                "railways:light_blue_paint_pitcher"
            ),
            Some("railways:light_blue_riveted_locometal".to_owned())
        );
        assert_eq!(
            repaint_locometal(
                "railways:light_blue_folding_locometal_door",
                "railways:pine_green_paint_pitcher"
            ),
            Some("railways:pine_green_folding_locometal_door".to_owned())
        );
        // Same color returns None
        assert_eq!(
            repaint_locometal(
                "railways:red_riveted_locometal",
                "railways:red_paint_pitcher"
            ),
            None
        );
        // Non-locometal returns None
        assert_eq!(
            repaint_locometal("railways:track_oak", "railways:red_paint_pitcher"),
            None
        );
    }

    #[test]
    fn resolves_smokestack_and_headstock_variant_items() {
        assert_eq!(
            resolve_variant_item("railways:smokestack_coalburner_brass_cap_copper"),
            Some(VariantPlacement {
                block_id: "railways:smokestack_coalburner".to_owned(),
                style: Some("brass_cap_copper"),
            })
        );
        assert_eq!(
            resolve_variant_item("railways:wooden_headstock_knuckle_coupler"),
            Some(VariantPlacement {
                block_id: "railways:headstock".to_owned(),
                style: Some("knuckle"),
            })
        );
        assert_eq!(
            resolve_variant_item("railways:screwlink_coupler"),
            Some(VariantPlacement {
                block_id: "railways:link_and_pin".to_owned(),
                style: Some("screwlink"),
            })
        );
    }

    #[test]
    fn cycles_coupler_modes_and_wrench_properties() {
        let change = wrench_action("railways:track_coupler", false, |p| {
            (p == "mode").then_some("both")
        })
        .unwrap();
        assert_eq!(change.property, "mode");
        assert_eq!(change.value, "coupling");

        let door_win = wrench_action("railways:black_folding_locometal_door", false, |p| {
            (p == "windowed").then_some("false")
        })
        .unwrap();
        assert_eq!(door_win.property, "windowed");
        assert_eq!(door_win.value, "true");

        let boiler = wrench_action("railways:red_locometal_boiler", true, |p| {
            (p == "raised").then_some("false")
        })
        .unwrap();
        assert_eq!(boiler.property, "raised");
        assert_eq!(boiler.value, "true");
    }

    #[test]
    fn computes_smokestack_particles_and_switch_cycle() {
        let spec = smokestack_smoke("railways:smokestack_coalburner", [10, 64, -4], true, false)
            .expect("active smokestack emits smoke");
        assert_eq!(spec.origin, [10.5, 65.05, -3.5]);
        assert!(smokestack_smoke("railways:smokestack_diesel", [0, 64, 0], false, false).is_none());
        assert!(smokestack_smoke("railways:smokestack_diesel", [0, 64, 0], true, true).is_none());

        let d = SwitchDirection::Straight;
        assert_eq!(d.next(), SwitchDirection::Left);
        assert_eq!(d.next().next(), SwitchDirection::Right);
        assert_eq!(d.next().next().next(), SwitchDirection::Straight);
    }
}
