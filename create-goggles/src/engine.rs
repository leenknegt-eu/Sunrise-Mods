//! Pure Rust rules for Create Goggles (no game types, unit-tested directly).

/// Whether an equipped helmet item ID is one of Create Goggles' own helmets
/// (distinct from `create:goggles`, which Create itself handles).
pub fn is_addon_goggle_helmet(item_id: &str) -> bool {
    item_id.starts_with("creategoggles:") && item_id.contains("goggle") && item_id.ends_with("_helmet")
}

/// Whether an equipped helmet item ID grants Engineer's Goggles kinetic readout.
pub fn is_goggle_helmet(item_id: &str) -> bool {
    item_id == "create:goggles" || is_addon_goggle_helmet(item_id)
}

/// Whether a trim pattern ID is the Create Goggles armor trim.
pub fn is_goggle_trim(pattern_id: &str) -> bool {
    pattern_id == "creategoggles:goggle"
}

/// Whether an equipped helmet provides diving breathing (`Some(fire_resistant)`).
pub fn diving_helmet_kind(item_id: &str) -> Option<bool> {
    match item_id {
        "creategoggles:goggle_diving_helmet" | "create:diving_helmet" => Some(false),
        "creategoggles:goggle_netherite_diving_helmet" | "create:netherite_diving_helmet" => {
            Some(true)
        }
        _ => None,
    }
}

/// Whether an item ID is one of Create Goggles' five wearable/placeable backtanks.
pub fn is_addon_backtank(item_id: &str) -> bool {
    matches!(
        item_id,
        "creategoggles:chainmail_backtank"
            | "creategoggles:diamond_backtank"
            | "creategoggles:golden_backtank"
            | "creategoggles:iron_backtank"
            | "creategoggles:leather_backtank"
    )
}

/// Whether an item ID is any backtank (`Some(fire_resistant)`).
pub fn backtank_kind(item_id: &str) -> Option<bool> {
    if is_addon_backtank(item_id) || item_id == "create:copper_backtank" {
        Some(false)
    } else if item_id == "create:netherite_backtank" {
        Some(true)
    } else {
        None
    }
}

/// Map a legacy `*_backtank_placeable` ID to its canonical `*_backtank` block/item ID.
pub fn canonical_backtank_id(item_id: &str) -> Option<&'static str> {
    match item_id {
        "creategoggles:chainmail_backtank" | "creategoggles:chainmail_backtank_placeable" => {
            Some("creategoggles:chainmail_backtank")
        }
        "creategoggles:diamond_backtank" | "creategoggles:diamond_backtank_placeable" => {
            Some("creategoggles:diamond_backtank")
        }
        "creategoggles:golden_backtank" | "creategoggles:golden_backtank_placeable" => {
            Some("creategoggles:golden_backtank")
        }
        "creategoggles:iron_backtank" | "creategoggles:iron_backtank_placeable" => {
            Some("creategoggles:iron_backtank")
        }
        "creategoggles:leather_backtank" | "creategoggles:leather_backtank_placeable" => {
            Some("creategoggles:leather_backtank")
        }
        _ => None,
    }
}

/// Base helmet item ID for `creategoggles:modifier_remover` anvil stripping.
pub fn goggle_helmet_base(item_id: &str) -> Option<&'static str> {
    match item_id {
        "creategoggles:goggle_cardboard_helmet" => Some("create:cardboard_helmet"),
        "creategoggles:goggle_chainmail_helmet" => Some("minecraft:chainmail_helmet"),
        "creategoggles:goggle_diamond_helmet" => Some("minecraft:diamond_helmet"),
        "creategoggles:goggle_diving_helmet" => Some("create:diving_helmet"),
        "creategoggles:goggle_golden_helmet" => Some("minecraft:golden_helmet"),
        "creategoggles:goggle_iron_helmet" => Some("minecraft:iron_helmet"),
        "creategoggles:goggle_leather_helmet" => Some("minecraft:leather_helmet"),
        "creategoggles:goggle_netherite_diving_helmet" => Some("create:netherite_diving_helmet"),
        "creategoggles:goggle_netherite_helmet" => Some("minecraft:netherite_helmet"),
        "creategoggles:goggle_turtle_helmet" => Some("minecraft:turtle_helmet"),
        _ => None,
    }
}

/// Maximum air capacity for a backtank with the given `create:capacity` level.
pub fn max_air(cap_level: i32) -> i32 {
    900 + cap_level.max(0) * 300
}

/// Compute the next air value for a placed backtank tick, respecting `waterlogged`.
pub fn next_backtank_air(air: i32, cap_level: i32, rpm: f32, waterlogged: bool) -> Option<i32> {
    if waterlogged {
        return None;
    }
    let cap_max = max_air(cap_level);
    if air >= cap_max {
        return None;
    }
    let step = ((rpm.abs() / 16.0).ceil() as i32).max(0);
    if step <= 0 {
        return None;
    }
    Some((air + step).min(cap_max))
}

/// Format a speed/stress number the way Create's `LangNumberFormat` does.
pub fn format_number(v: f32) -> String {
    let text = format!("{v:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    let negative = int.starts_with('-');
    let digits = int.strip_prefix('-').unwrap_or(int);
    let mut grouped = String::new();
    if negative {
        grouped.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    if frac.is_empty() {
        grouped
    } else {
        format!("{grouped}.{frac}")
    }
}

/// Localized labels for the goggle HUD tooltip.
pub struct HudLabels<'a> {
    pub overstressed: &'a str,
    pub overstressed_hint: &'a str,
    pub speed: &'a str,
    pub idle: &'a str,
    pub clockwise: &'a str,
    pub counter_clockwise: &'a str,
    pub stress: &'a str,
}

impl Default for HudLabels<'static> {
    fn default() -> Self {
        Self {
            overstressed: "Network Overstressed!",
            overstressed_hint: "Add more stress capacity or reduce speed.",
            speed: "Speed:",
            idle: "Idle",
            clockwise: "Clockwise",
            counter_clockwise: "Counter-Clockwise",
            stress: "Network Stress:",
        }
    }
}

/// Build the Create-style goggle tooltip lines for a kinetic block entity's `Theory` RPM,
/// `Over` (overstressed) flag, and optional `(impact, capacity)` stress readout.
/// Each line is a sequence of `(text, 0xRRGGBB)` runs.
pub fn kinetic_tooltip_lines(
    block_label: &str,
    rpm: f32,
    overstressed: bool,
    stress: Option<(f32, f32)>,
    labels: &HudLabels<'_>,
) -> Vec<Vec<(String, u32)>> {
    let mut lines = Vec::new();
    lines.push(vec![(format!("    {block_label}"), 0xFFFFFF)]);
    if overstressed {
        lines.push(vec![(format!("    {}", labels.overstressed), 0xFF5555)]);
        lines.push(vec![(format!("     {}", labels.overstressed_hint), 0xAAAAAA)]);
    } else {
        let speed = format_number(rpm.abs());
        let dir = if rpm.abs() < 0.01 {
            labels.idle
        } else if rpm > 0.0 {
            labels.clockwise
        } else {
            labels.counter_clockwise
        };
        lines.push(vec![(format!("    {}", labels.speed), 0xAAAAAA)]);
        lines.push(vec![
            (format!("     {speed} RPM "), 0x55FFFF),
            (format!("({dir})"), 0x555555),
        ]);
    }
    if let Some((impact, capacity)) = stress {
        let imp = format_number(impact);
        let cap = format_number(capacity);
        let color = if overstressed { 0xFF5555 } else { 0x55FFFF };
        lines.push(vec![(format!("    {}", labels.stress), 0xAAAAAA)]);
        lines.push(vec![(format!("     {imp} / {cap} SU"), color)]);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_goggle_helmets_and_trim() {
        assert!(is_goggle_helmet("creategoggles:goggle_diamond_helmet"));
        assert!(is_goggle_helmet("creategoggles:goggle_netherite_helmet"));
        assert!(is_addon_goggle_helmet("creategoggles:goggle_turtle_helmet"));
        assert!(!is_addon_goggle_helmet("create:goggles"));
        assert!(is_goggle_helmet("create:goggles"));
        assert!(!is_goggle_helmet("minecraft:iron_helmet"));
        assert!(is_goggle_trim("creategoggles:goggle"));
        assert!(!is_goggle_trim("minecraft:coast"));
    }

    #[test]
    fn waterlogged_backtank_does_not_refill() {
        assert_eq!(next_backtank_air(100, 0, 64.0, true), None);
        assert_eq!(next_backtank_air(100, 0, 64.0, false), Some(104));
        assert_eq!(next_backtank_air(900, 0, 64.0, false), None);
        assert_eq!(next_backtank_air(900, 1, 64.0, false), Some(904));
    }

    #[test]
    fn diving_and_backtank_helpers_match_tiers() {
        assert_eq!(diving_helmet_kind("creategoggles:goggle_diving_helmet"), Some(false));
        assert_eq!(diving_helmet_kind("creategoggles:goggle_netherite_diving_helmet"), Some(true));
        assert_eq!(diving_helmet_kind("create:diving_helmet"), Some(false));
        assert_eq!(diving_helmet_kind("creategoggles:goggle_iron_helmet"), None);

        assert!(is_addon_backtank("creategoggles:iron_backtank"));
        assert!(!is_addon_backtank("creategoggles:iron_backtank_placeable"));
        assert_eq!(
            canonical_backtank_id("creategoggles:diamond_backtank_placeable"),
            Some("creategoggles:diamond_backtank")
        );
        assert_eq!(
            goggle_helmet_base("creategoggles:goggle_diamond_helmet"),
            Some("minecraft:diamond_helmet")
        );
        assert_eq!(
            goggle_helmet_base("creategoggles:goggle_diving_helmet"),
            Some("create:diving_helmet")
        );
    }

    #[test]
    fn formats_kinetic_tooltip_with_optional_stress() {
        assert_eq!(format_number(128.0), "128");
        assert_eq!(format_number(1024.5), "1,024.5");
        let labels = HudLabels::default();
        let ok = kinetic_tooltip_lines("Shaft", 64.0, false, Some((256.0, 1024.0)), &labels);
        assert_eq!(ok.len(), 5);
        assert!(ok[2][0].0.contains("64 RPM"));
        assert!(ok[4][0].0.contains("256 / 1,024 SU"));
        let over = kinetic_tooltip_lines("Shaft", 64.0, true, None, &labels);
        assert_eq!(over.len(), 3);
        assert!(over[1][0].0.contains("Overstressed"));
    }
}
