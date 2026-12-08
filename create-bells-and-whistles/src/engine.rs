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

/// Computes `(face, facing)` for a placed headlight from the clicked face and player yaw.
pub fn headlight_placement(clicked_face: &str, player_yaw: f32) -> (&'static str, &'static str) {
    let look = horizontal_from_yaw(player_yaw);
    match clicked_face {
        "up" => ("floor", opposite_horizontal(look)),
        "down" => ("ceiling", opposite_horizontal(look)),
        "north" => ("wall", "north"),
        "south" => ("wall", "south"),
        "east" => ("wall", "east"),
        "west" => ("wall", "west"),
        _ => ("wall", opposite_horizontal(look)),
    }
}

fn horizontal_from_yaw(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize]
}

fn opposite_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "south",
        "south" => "north",
        "west" => "east",
        _ => "west",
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

    #[test]
    fn headlight_placement_sets_face_and_facing() {
        assert_eq!(headlight_placement("up", 0.0), ("floor", "north"));
        assert_eq!(headlight_placement("down", 180.0), ("ceiling", "south"));
        assert_eq!(headlight_placement("east", 0.0), ("wall", "east"));
        assert_eq!(headlight_placement("west", 90.0), ("wall", "west"));
    }

    #[test]
    fn block_definitions_have_expected_shapes_and_properties() {
        let dir = format!(
            "{}/data/bellsandwhistles/sunrise/block",
            env!("CARGO_MANIFEST_DIR")
        );
        for panel in ["metro_panel.json", "corrugated_metro_panel.json"] {
            let text = std::fs::read_to_string(format!("{dir}/{panel}")).unwrap();
            assert!(text.contains("\"up\""), "{panel} missing up shape");
            assert!(text.contains("\"down\""), "{panel} missing down shape");
        }
        let platform = std::fs::read_to_string(format!("{dir}/station_platform.json")).unwrap();
        assert!(platform.contains("\"occludes\": false"));
        for door in ["folding_metro_door.json", "sliding_metro_door.json"] {
            let text = std::fs::read_to_string(format!("{dir}/{door}")).unwrap();
            assert!(text.contains("\"minecraft:oak_door\""), "{door} should be hand-openable");
        }
        for trap in [
            "metro_trapdoor.json",
            "metro_window.json",
            "ornate_iron_trapdoor.json",
        ] {
            let text = std::fs::read_to_string(format!("{dir}/{trap}")).unwrap();
            assert!(
                text.contains("\"minecraft:oak_trapdoor\""),
                "{trap} should be hand-openable"
            );
        }
    }
}
