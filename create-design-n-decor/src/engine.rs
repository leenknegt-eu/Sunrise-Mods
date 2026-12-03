//! Pure Rust rules for Create: Design n' Decor (no game types, unit-tested directly).

pub const BOLT_ROTATIONS: [&str; 8] = ["0", "45", "90", "135", "180", "225", "270", "315"];
pub const BOILER_SIZES: [&str; 4] = ["small", "normal", "medium", "large"];

pub fn cycle_next<'a>(values: &[&'a str], cur: &str) -> &'a str {
    let i = values.iter().position(|&v| v == cur).unwrap_or(0);
    values[(i + 1) % values.len()]
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

/// Compute wrench property update on any Design n' Decor block.
pub fn wrench_dndecor<'a>(
    block_id: &str,
    sneaking: bool,
    get_prop: impl Fn(&str) -> Option<&'a str>,
) -> Option<(&'static str, &'static str)> {
    let path = block_id.strip_prefix("dndecor:")?;
    if path.ends_with("_bolt") {
        let cur = get_prop("rotation").unwrap_or("0");
        return Some(("rotation", cycle_next(&BOLT_ROTATIONS, cur)));
    }
    if path.ends_with("_boiler") {
        if sneaking {
            let cur = get_prop("size").unwrap_or("normal");
            return Some(("size", cycle_next(&BOILER_SIZES, cur)));
        }
        if let Some(axis) = get_prop("axis") {
            return Some(("axis", cycle_axis(axis)));
        }
    }
    if path.ends_with("_lamp") || path.ends_with("_frontlight") {
        let lit = get_prop("lit").unwrap_or("true");
        return Some(("lit", if lit == "true" { "false" } else { "true" }));
    }
    if path.ends_with("_catwalk") {
        let layer = get_prop("layer").unwrap_or("1");
        let next = match layer {
            "1" => "2",
            "2" => "3",
            "3" => "4",
            "4" => "5",
            "5" => "6",
            "6" => "7",
            "7" => "8",
            _ => "1",
        };
        return Some(("layer", next));
    }
    if path.ends_with("_container") {
        if sneaking {
            let l = get_prop("large").unwrap_or("false");
            return Some(("large", if l == "true" { "false" } else { "true" }));
        }
        if let Some(axis) = get_prop("axis") {
            return Some(("axis", if axis == "x" { "z" } else { "x" }));
        }
    }
    if let Some(facing) = get_prop("facing") {
        if matches!(facing, "north" | "south" | "east" | "west") {
            return Some(("facing", rotate_horizontal(facing)));
        }
    }
    if let Some(axis) = get_prop("axis") {
        if matches!(axis, "x" | "y" | "z") {
            return Some(("axis", cycle_axis(axis)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrenches_bolts_boilers_lamps_and_catwalks() {
        assert_eq!(
            wrench_dndecor("dndecor:andesite_cross_bolt", false, |p| (p == "rotation")
                .then_some("45")),
            Some(("rotation", "90"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:brass_boiler", true, |p| (p == "size")
                .then_some("normal")),
            Some(("size", "medium"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:copper_frontlight", false, |p| (p == "lit")
                .then_some("true")),
            Some(("lit", "false"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:brass_catwalk", false, |p| (p == "layer")
                .then_some("7")),
            Some(("layer", "8"))
        );
    }
}
