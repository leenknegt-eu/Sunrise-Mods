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

/// Build the Create-style goggle tooltip lines for a kinetic block entity's `Theory` RPM and
/// `Over` (overstressed) flag. Each line is a sequence of `(text, 0xRRGGBB)` runs.
pub fn kinetic_tooltip_lines(block_label: &str, rpm: f32, overstressed: bool) -> Vec<Vec<(String, u32)>> {
    let mut lines = Vec::new();
    lines.push(vec![(format!("    {block_label}"), 0xFFFFFF)]);
    if overstressed {
        lines.push(vec![("    Network Overstressed!".into(), 0xFF5555)]);
        lines.push(vec![
            ("     Add more stress capacity or reduce speed.".into(), 0xAAAAAA),
        ]);
    } else {
        let speed = format_number(rpm.abs());
        let dir = if rpm.abs() < 0.01 {
            "Idle"
        } else if rpm > 0.0 {
            "Clockwise"
        } else {
            "Counter-Clockwise"
        };
        lines.push(vec![("    Speed:".into(), 0xAAAAAA)]);
        lines.push(vec![
            (format!("     {speed} RPM "), 0x55FFFF),
            (format!("({dir})"), 0x555555),
        ]);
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
    fn formats_kinetic_tooltip() {
        assert_eq!(format_number(128.0), "128");
        assert_eq!(format_number(1024.5), "1,024.5");
        let ok = kinetic_tooltip_lines("Shaft", 64.0, false);
        assert_eq!(ok.len(), 3);
        assert!(ok[2][0].0.contains("64 RPM"));
        let over = kinetic_tooltip_lines("Shaft", 64.0, true);
        assert!(over[1][0].0.contains("Overstressed"));
    }
}
