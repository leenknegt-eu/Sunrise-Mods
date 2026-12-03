//! Pure Rust rules for Create: Interiors (no game types, unit-tested directly).

pub const ARMREST_MODES: [&str; 4] = ["none", "left", "right", "both"];

pub const DYE_COLORS: [&str; 16] = [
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

pub fn next_armrest(cur: &str) -> &'static str {
    let i = ARMREST_MODES.iter().position(|&v| v == cur).unwrap_or(0);
    ARMREST_MODES[(i + 1) % ARMREST_MODES.len()]
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

/// Recolor any `interiors:<color>_{chair,floor_chair,cushion}` block with a vanilla dye item.
pub fn recolor_furniture(block_id: &str, dye_item_id: &str) -> Option<String> {
    let new_color = dye_item_id
        .strip_prefix("minecraft:")?
        .strip_suffix("_dye")?;
    if !DYE_COLORS.contains(&new_color) {
        return None;
    }
    let path = block_id.strip_prefix("interiors:")?;
    let mut best: Option<(&str, &str)> = None;
    for &c in &DYE_COLORS {
        if let Some(rest) = path.strip_prefix(c).and_then(|r| r.strip_prefix('_')) {
            if matches!(rest, "chair" | "floor_chair" | "cushion")
                && best.is_none_or(|(b, _)| c.len() > b.len())
            {
                best = Some((c, rest));
            }
        }
    }
    let (old_color, suffix) = best?;
    if old_color == new_color {
        return None;
    }
    Some(format!("interiors:{new_color}_{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recolors_chairs_and_cycles_armrests() {
        assert_eq!(
            recolor_furniture("interiors:light_blue_floor_chair", "minecraft:red_dye"),
            Some("interiors:red_floor_chair".to_owned())
        );
        assert_eq!(
            recolor_furniture("interiors:red_chair", "minecraft:red_dye"),
            None
        );
        assert_eq!(next_armrest("none"), "left");
        assert_eq!(next_armrest("both"), "none");
    }
}
