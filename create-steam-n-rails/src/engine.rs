//! Pure Rust rules for Create: Steam 'n' Rails (unit-tested directly).

use mod_api::{Compound, Tag};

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

/// All 32 Steam 'n' Rails paint pitcher palette colors (31 colored + `sandy` for uncolored locometal).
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

/// The 31 colored locometal palette prefixes (`PALETTE_COLORS` excluding `"sandy"`, which uses unprefixed blocks).
pub const COLORED_PALETTE_COLORS: [&str; 31] = [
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
    "scorchia",
    "sea_green",
    "tuff",
    "turquoise",
    "vermilion",
    "white",
    "yellow",
];

/// All 33 palette block suffixes shared by uncolored (`sandy`) and all 31 colored palettes.
pub const PALETTE_SUFFIXES: [&str; 33] = [
    "brass_wrapped_locometal",
    "brass_wrapped_locometal_boiler",
    "copper_wrapped_locometal",
    "copper_wrapped_locometal_boiler",
    "copper_wrapped_locometal_smokebox",
    "flat_riveted_locometal",
    "flat_slashed_locometal",
    "folding_locometal_door",
    "four_pane_locometal_window",
    "hazard_stripes_chevron_on_black",
    "hazard_stripes_chevron_on_white",
    "hazard_stripes_diagonal_on_black",
    "hazard_stripes_diagonal_on_white",
    "hinged_locometal_door",
    "iron_wrapped_locometal",
    "iron_wrapped_locometal_boiler",
    "iron_wrapped_locometal_smokebox",
    "locometal_boiler",
    "locometal_end_ladder",
    "locometal_flywheel",
    "locometal_pillar",
    "locometal_rung_ladder",
    "locometal_smokebox",
    "locometal_trapdoor",
    "locometal_vent",
    "plated_locometal",
    "riveted_locometal",
    "round_pane_locometal_window",
    "single_pane_locometal_window",
    "slashed_locometal",
    "sliding_locometal_door",
    "two_pane_locometal_window",
    "wrapped_locometal_smokebox",
];

/// All 32 locometal flywheel block IDs (`locometal_flywheel` + 31 colored variants).
pub const FLYWHEEL_BLOCKS: [&str; 32] = [
    "railways:locometal_flywheel",
    "railways:black_locometal_flywheel",
    "railways:blue_locometal_flywheel",
    "railways:brown_locometal_flywheel",
    "railways:chartreuse_locometal_flywheel",
    "railways:cyan_locometal_flywheel",
    "railways:diorite_locometal_flywheel",
    "railways:dripstone_locometal_flywheel",
    "railways:granite_locometal_flywheel",
    "railways:gray_locometal_flywheel",
    "railways:green_locometal_flywheel",
    "railways:light_blue_locometal_flywheel",
    "railways:light_gray_locometal_flywheel",
    "railways:lime_locometal_flywheel",
    "railways:limestone_locometal_flywheel",
    "railways:magenta_locometal_flywheel",
    "railways:maroon_locometal_flywheel",
    "railways:ochrum_locometal_flywheel",
    "railways:olive_green_locometal_flywheel",
    "railways:orange_locometal_flywheel",
    "railways:pine_green_locometal_flywheel",
    "railways:pink_locometal_flywheel",
    "railways:purple_locometal_flywheel",
    "railways:red_locometal_flywheel",
    "railways:royal_blue_locometal_flywheel",
    "railways:scorchia_locometal_flywheel",
    "railways:sea_green_locometal_flywheel",
    "railways:tuff_locometal_flywheel",
    "railways:turquoise_locometal_flywheel",
    "railways:vermilion_locometal_flywheel",
    "railways:white_locometal_flywheel",
    "railways:yellow_locometal_flywheel",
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

/// All 96 locometal door block IDs (3 door kinds x 32 palettes).
pub fn all_locometal_door_ids() -> Vec<String> {
    let mut out = Vec::with_capacity(96);
    for kind in [
        "folding_locometal_door",
        "hinged_locometal_door",
        "sliding_locometal_door",
    ] {
        out.push(format!("railways:{kind}"));
        for &color in &COLORED_PALETTE_COLORS {
            out.push(format!("railways:{color}_{kind}"));
        }
    }
    out
}

/// All 32 locometal trapdoor block IDs.
pub fn all_locometal_trapdoor_ids() -> Vec<String> {
    let mut out = Vec::with_capacity(32);
    out.push("railways:locometal_trapdoor".to_owned());
    for &color in &COLORED_PALETTE_COLORS {
        out.push(format!("railways:{color}_locometal_trapdoor"));
    }
    out
}

/// Split a `railways:[<color>_]<suffix>` locometal or hazard block ID into `(color, suffix)`.
/// Uncolored base locometal/hazard blocks report `"sandy"` as their palette color.
pub fn split_palette_block(block_id: &str) -> Option<(&'static str, &str)> {
    let path = block_id.strip_prefix("railways:")?;
    let mut best: Option<(&'static str, &str)> = None;
    for &color in &COLORED_PALETTE_COLORS {
        if let Some(rest) = path.strip_prefix(color).and_then(|r| r.strip_prefix('_'))
            && PALETTE_SUFFIXES.contains(&rest)
            && best.is_none_or(|(b, _)| color.len() > b.len())
        {
            best = Some((color, rest));
        }
    }
    if best.is_some() {
        return best;
    }
    PALETTE_SUFFIXES.contains(&path).then_some(("sandy", path))
}

/// Format the block ID for `(color, suffix)` (`"sandy"` maps to unprefixed `railways:<suffix>`).
pub fn palette_block_id(color: &str, suffix: &str) -> String {
    if color == "sandy" {
        format!("railways:{suffix}")
    } else {
        format!("railways:{color}_{suffix}")
    }
}

/// Extract palette color from a paint pitcher item ID (`railways:<color>_paint_pitcher`).
pub fn pitcher_color(item_id: &str) -> Option<&'static str> {
    let path = item_id.strip_prefix("railways:")?;
    let color = path.strip_suffix("_paint_pitcher")?;
    PALETTE_COLORS.iter().copied().find(|&c| c == color)
}

/// Return the paint pitcher item ID for a valid palette color.
pub fn pitcher_item_for_color(color: &str) -> Option<String> {
    PALETTE_COLORS
        .iter()
        .copied()
        .find(|&c| c == color)
        .map(|c| format!("railways:{c}_paint_pitcher"))
}

/// Compute the repainted block ID when applying `pitcher_item_id` (or color) to `target_block_id`.
/// Returns `None` if either is incompatible or the block is already that color.
pub fn repaint_locometal(target_block_id: &str, pitcher_item_id: &str) -> Option<String> {
    let new_color = pitcher_color(pitcher_item_id)?;
    repaint_locometal_color(target_block_id, new_color)
}

/// Compute the repainted block ID when applying `new_color` to `target_block_id`.
pub fn repaint_locometal_color(target_block_id: &str, new_color: &str) -> Option<String> {
    let &new_color = PALETTE_COLORS.iter().find(|&&c| c == new_color)?;
    let (old_color, suffix) = split_palette_block(target_block_id)?;
    if old_color == new_color {
        return None;
    }
    Some(palette_block_id(new_color, suffix))
}

/// Resolve the paint color for `paint_brush`: prefers stored brush color, else offhand pitcher color.
pub fn brush_paint_color(nbt_color: Option<&str>, offhand_item: Option<&str>) -> Option<&'static str> {
    if let Some(c) = nbt_color
        && let Some(&valid) = PALETTE_COLORS.iter().find(|&&p| p == c)
    {
        return Some(valid);
    }
    offhand_item.and_then(pitcher_color)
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
        if let Some(style_str) = path.strip_prefix(&prefix)
            && let Some(&style) = SMOKESTACK_STYLES.iter().find(|&&s| s == style_str)
        {
            return Some(VariantPlacement {
                block_id: format!("railways:smokestack_{kind}"),
                style: Some(style),
            });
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

/// Rotate an axis 90 degrees about the clicked block face's axis (`IWrenchable.getRotatedBlockState`
/// for `RotatedPillarKineticBlock`), or `None` if clicked along the shaft's own axis.
pub fn rotate_axis_around_face(axis: &str, face_normal: [i32; 3]) -> Option<&'static str> {
    let clicked_axis = match face_normal {
        [1, 0, 0] | [-1, 0, 0] => "x",
        [0, 1, 0] | [0, -1, 0] => "y",
        [0, 0, 1] | [0, 0, -1] => "z",
        _ => return None,
    };
    if axis == clicked_axis {
        return None;
    }
    Some(match (axis, clicked_axis) {
        ("y", "x") | ("x", "y") => "z",
        ("z", "x") | ("x", "z") => "y",
        _ => "x",
    })
}

/// A property mutation proposed by wrenching or clicking a Steam 'n' Rails block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateChange {
    pub property: &'static str,
    pub value: &'static str,
    /// Optional translation key under `railways.sunrise.*`.
    pub feedback_key: Option<&'static str>,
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
        let key = match next {
            "coupling" => "railways.sunrise.coupler.mode.coupling",
            "decoupling" => "railways.sunrise.coupler.mode.decoupling",
            _ => "railways.sunrise.coupler.mode.both",
        };
        return Some(StateChange {
            property: "mode",
            value: next,
            feedback_key: Some(key),
        });
    }

    if path == "smokestack_diesel" {
        if sneaking {
            let cur = get_prop("enabled").unwrap_or("true");
            let next = if cur == "true" { "false" } else { "true" };
            return Some(StateChange {
                property: "enabled",
                value: next,
                feedback_key: Some(if next == "true" {
                    "railways.sunrise.smokestack.enabled"
                } else {
                    "railways.sunrise.smokestack.disabled"
                }),
            });
        }
        if let Some(facing) = get_prop("facing") {
            return Some(StateChange {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback_key: None,
            });
        }
    }

    if path.starts_with("smokestack_") {
        if sneaking
            && let Some(part) = get_prop("part")
        {
            let parts: &[&str] = if path.contains("woodburner") {
                &["double", "segment"]
            } else {
                &["single", "segment", "double"]
            };
            return Some(StateChange {
                property: "part",
                value: cycle_next(parts, part),
                feedback_key: None,
            });
        }
        if let Some(style) = get_prop("style") {
            return Some(StateChange {
                property: "style",
                value: cycle_next(&SMOKESTACK_STYLES, style),
                feedback_key: None,
            });
        }
    }

    if path == "semaphore" {
        if sneaking {
            let cur = get_prop("flipped").unwrap_or("false");
            return Some(StateChange {
                property: "flipped",
                value: if cur == "true" { "false" } else { "true" },
                feedback_key: None,
            });
        }
        if let Some(facing) = get_prop("facing") {
            return Some(StateChange {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback_key: None,
            });
        }
    }

    if matches!(path, "headstock" | "copycat_headstock") {
        if sneaking {
            let cur = get_prop("upside_down").unwrap_or("false");
            return Some(StateChange {
                property: "upside_down",
                value: if cur == "true" { "false" } else { "true" },
                feedback_key: None,
            });
        }
        if let Some(style) = get_prop("style") {
            return Some(StateChange {
                property: "style",
                value: cycle_next(&HEADSTOCK_STYLES, style),
                feedback_key: None,
            });
        }
    }

    if path == "link_and_pin"
        && let Some(style) = get_prop("style")
    {
        return Some(StateChange {
            property: "style",
            value: cycle_next(&LINK_AND_PIN_STYLES, style),
            feedback_key: None,
        });
    }

    if (path.ends_with("_locometal_door") || path.ends_with("_locometal_trapdoor"))
        && let Some(w) = get_prop("windowed")
    {
        return Some(StateChange {
            property: "windowed",
            value: if w == "true" { "false" } else { "true" },
            feedback_key: None,
        });
    }

    if path.ends_with("_locometal_boiler") {
        if sneaking {
            let cur = get_prop("raised").unwrap_or("false");
            return Some(StateChange {
                property: "raised",
                value: if cur == "true" { "false" } else { "true" },
                feedback_key: None,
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
                feedback_key: None,
            });
        }
    }

    if path.starts_with("buffer") {
        if sneaking
            && let Some(diag) = get_prop("diagonal")
        {
            return Some(StateChange {
                property: "diagonal",
                value: if diag == "true" { "false" } else { "true" },
                feedback_key: None,
            });
        }
        if let Some(facing) = get_prop("facing") {
            return Some(StateChange {
                property: "facing",
                value: rotate_horizontal(facing),
                feedback_key: None,
            });
        }
    }

    // Generic facing/axis rotation for switches, smokeboxes, pillars, bogeys, flywheels, hazard stripes
    if let Some(facing) = get_prop("facing")
        && matches!(facing, "north" | "south" | "east" | "west")
    {
        return Some(StateChange {
            property: "facing",
            value: rotate_horizontal(facing),
            feedback_key: None,
        });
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
            feedback_key: None,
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

/// The most puffs a moving smokestack gives off in a tick.
const MAX_PUFFS: i32 = 8;

/// How many puffs a smokestack on a contraption gives off this tick at `speed` blocks a tick:
/// more the faster it goes, as `SmokeStackMovementBehaviour`. `roll` is a draw from 0 to 1 that
/// settles the fraction. A diesel smokestack gives off none while it moves.
#[cfg_attr(test, allow(dead_code))]
pub fn moving_puffs(block_id: &str, enabled: bool, speed: f64, roll: f32) -> i32 {
    if !enabled || block_id == "railways:smokestack_diesel" || !speed.is_finite() {
        return 0;
    }
    // `MovementContext.getAnimationSpeed`: in hundreds, none below 1/512 of a block.
    let animation = match speed {
        speed if speed < 1.0 / 512.0 => 0.0,
        speed => ((speed.min(100.0) * 1000.0 + 100.0) / 100.0).floor() * 100.0,
    };
    let chance = ((animation + 100.0) / 800.0).powi(2);
    let puffs = chance.floor() + f64::from(u8::from(f64::from(roll) < chance.fract()));
    (puffs as i32).min(MAX_PUFFS)
}

/// Track switch direction cycle (straight -> left -> right -> straight).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchDirection {
    Straight,
    Left,
    Right,
}

impl SwitchDirection {
    const ALL: [Self; 3] = [Self::Straight, Self::Left, Self::Right];
    /// Its key in a switch's block entity.
    const KEY: &str = "SwitchState";

    /// Upstream's name for it (`SwitchState.getSerializedName`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Straight => "normal",
            Self::Left => "reverse_left",
            Self::Right => "reverse_right",
        }
    }

    /// What a display link shows of it, in English: a display takes plain text.
    #[cfg_attr(test, allow(dead_code))]
    pub fn label(self) -> &'static str {
        match self {
            Self::Straight => "Straight",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }

    /// The one an earlier version's file holds as a number.
    pub fn from_old(number: i32) -> Self {
        match number {
            1 => Self::Left,
            2 => Self::Right,
            _ => Self::Straight,
        }
    }

    /// Its number in an earlier version's file.
    pub fn as_old(self) -> i32 {
        self as i32
    }

    /// The one a block entity's data holds.
    pub fn read(data: &Compound) -> Option<Self> {
        let Some(Tag::String(name)) = data.get(&Self::KEY.into()) else {
            return None;
        };
        let name = name.to_string_lossy();
        Self::ALL.into_iter().find(|direction| direction.name() == name)
    }

    pub fn write(self, data: &mut Compound) {
        data.insert(Self::KEY.into(), Tag::String(self.name().into()));
    }

    pub fn next(self) -> Self {
        match self {
            Self::Straight => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Straight,
        }
    }

    pub fn translation_key(self) -> &'static str {
        match self {
            Self::Straight => "railways.sunrise.switch.straight",
            Self::Left => "railways.sunrise.switch.left",
            Self::Right => "railways.sunrise.switch.right",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repaints_colored_and_uncolored_locometal() {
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
        // Uncolored locometal & hazard blocks can be painted to any color
        assert_eq!(
            repaint_locometal(
                "railways:slashed_locometal",
                "railways:red_paint_pitcher"
            ),
            Some("railways:red_slashed_locometal".to_owned())
        );
        assert_eq!(
            repaint_locometal(
                "railways:locometal_flywheel",
                "railways:ochrum_paint_pitcher"
            ),
            Some("railways:ochrum_locometal_flywheel".to_owned())
        );
        assert_eq!(
            repaint_locometal(
                "railways:hazard_stripes_chevron_on_black",
                "railways:blue_paint_pitcher"
            ),
            Some("railways:blue_hazard_stripes_chevron_on_black".to_owned())
        );
        // Sandy pitcher maps colored locometal back to unprefixed base blocks (never `sandy_*`)
        assert_eq!(
            repaint_locometal(
                "railways:red_slashed_locometal",
                "railways:sandy_paint_pitcher"
            ),
            Some("railways:slashed_locometal".to_owned())
        );
        assert_eq!(
            repaint_locometal(
                "railways:ochrum_locometal_flywheel",
                "railways:sandy_paint_pitcher"
            ),
            Some("railways:locometal_flywheel".to_owned())
        );
        // Uncolored block with sandy pitcher is already sandy -> None
        assert_eq!(
            repaint_locometal(
                "railways:slashed_locometal",
                "railways:sandy_paint_pitcher"
            ),
            None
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
    fn pitcher_and_brush_helpers_work() {
        assert_eq!(
            pitcher_item_for_color("sandy"),
            Some("railways:sandy_paint_pitcher".to_owned())
        );
        assert_eq!(pitcher_item_for_color("bogus"), None);
        assert_eq!(
            brush_paint_color(Some("ochrum"), Some("railways:red_paint_pitcher")),
            Some("ochrum")
        );
        assert_eq!(
            brush_paint_color(None, Some("railways:sandy_paint_pitcher")),
            Some("sandy")
        );
        assert_eq!(brush_paint_color(Some("invalid"), None), None);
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

        let flywheel = wrench_action("railways:locometal_flywheel", false, |p| {
            (p == "axis").then_some("y")
        })
        .unwrap();
        assert_eq!(flywheel.property, "axis");
        assert_eq!(flywheel.value, "x");
    }

    #[test]
    fn computes_smokestack_particles_and_switch_cycle() {
        let spec = smokestack_smoke("railways:smokestack_coalburner", [10, 64, -4], true, false)
            .expect("active smokestack emits smoke");
        assert_eq!(spec.origin, [10.5, 65.05, -3.5]);
        assert!(smokestack_smoke("railways:smokestack_diesel", [0, 64, 0], false, false).is_none());
        assert!(smokestack_smoke("railways:smokestack_diesel", [0, 64, 0], true, true).is_none());

        assert_eq!(moving_puffs("railways:smokestack_coalburner", true, 0.0, 0.5), 0);
        assert_eq!(moving_puffs("railways:smokestack_coalburner", true, 0.0, 0.01), 1);
        assert_eq!(moving_puffs("railways:smokestack_coalburner", true, 1.0, 0.9), 2);
        assert_eq!(moving_puffs("railways:smokestack_coalburner", true, 40.0, 0.0), MAX_PUFFS);
        assert_eq!(moving_puffs("railways:smokestack_coalburner", false, 1.0, 0.0), 0);
        assert_eq!(moving_puffs("railways:smokestack_diesel", true, 1.0, 0.0), 0);

        let d = SwitchDirection::Straight;
        assert_eq!(d.next(), SwitchDirection::Left);
        assert_eq!(d.next().next(), SwitchDirection::Right);
        assert_eq!(d.next().next().next(), SwitchDirection::Straight);
        for direction in SwitchDirection::ALL {
            let mut data = Compound::new();
            direction.write(&mut data);
            assert_eq!(SwitchDirection::read(&data), Some(direction));
        }
        assert_eq!(SwitchDirection::read(&Compound::new()), None);
    }

    #[test]
    fn all_flywheel_door_and_trapdoor_files_exist() {
        let dir = format!(
            "{}/data/railways/sunrise/block",
            env!("CARGO_MANIFEST_DIR")
        );
        for id in FLYWHEEL_BLOCKS {
            let path = id.strip_prefix("railways:").unwrap();
            assert!(
                std::path::Path::new(&format!("{dir}/{path}.json")).exists(),
                "missing flywheel json: {id}"
            );
        }
        for id in all_locometal_door_ids() {
            let path = id.strip_prefix("railways:").unwrap();
            assert!(
                std::path::Path::new(&format!("{dir}/{path}.json")).exists(),
                "missing door json: {id}"
            );
        }
        for id in all_locometal_trapdoor_ids() {
            let path = id.strip_prefix("railways:").unwrap();
            assert!(
                std::path::Path::new(&format!("{dir}/{path}.json")).exists(),
                "missing trapdoor json: {id}"
            );
        }
    }

    #[test]
    fn flywheels_cover_all_32_palettes_and_rotate_around_clicked_face() {
        assert_eq!(FLYWHEEL_BLOCKS.len(), 32);
        let placed = include_str!("placed_blocks.txt");
        for id in FLYWHEEL_BLOCKS {
            assert!(
                placed.lines().any(|line| line == id),
                "missing flywheel in placed_blocks.txt: {id}"
            );
        }
        assert_eq!(rotate_axis_around_face("y", [0, 1, 0]), None);
        assert_eq!(rotate_axis_around_face("y", [1, 0, 0]), Some("z"));
        assert_eq!(rotate_axis_around_face("z", [1, 0, 0]), Some("y"));
        assert_eq!(rotate_axis_around_face("x", [0, 1, 0]), Some("z"));
    }
}
