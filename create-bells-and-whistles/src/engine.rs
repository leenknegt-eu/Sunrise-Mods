//! Pure Rust rules for Create: Bells & Whistles (no game types, unit-tested directly).

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn cycle_face(face: &str) -> &'static str {
    match face {
        "wall" => "floor",
        "floor" => "ceiling",
        _ => "wall",
    }
}

/// Wrench property change for a Bells & Whistles block.
pub fn wrench_target<'a>(
    block_id: &str,
    sneaking: bool,
    get_prop: impl Fn(&str) -> Option<&'a str>,
) -> Option<(&'static str, &'static str)> {
    let path = block_id.strip_prefix("bellsandwhistles:")?;
    if path == "headlight" && sneaking {
        let f = get_prop("face").unwrap_or("wall");
        return Some(("face", cycle_face(f)));
    }
    if path.ends_with("_door") && sneaking {
        let v = get_prop("visible").unwrap_or("true");
        return Some(("visible", if v == "true" { "false" } else { "true" }));
    }
    if let Some(facing) = get_prop("facing") {
        if matches!(facing, "north" | "south" | "east" | "west") {
            return Some(("facing", rotate_horizontal(facing)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_pilots_and_toggles_headlight_and_doors() {
        assert_eq!(
            wrench_target("bellsandwhistles:brass_pilot", false, |p| (p == "facing")
                .then_some("north")),
            Some(("facing", "east"))
        );
        assert_eq!(
            wrench_target("bellsandwhistles:headlight", true, |p| (p == "face")
                .then_some("wall")),
            Some(("face", "floor"))
        );
        assert_eq!(
            wrench_target("bellsandwhistles:sliding_metro_door", true, |p| (p
                == "visible")
                .then_some("true")),
            Some(("visible", "false"))
        );
    }
}
