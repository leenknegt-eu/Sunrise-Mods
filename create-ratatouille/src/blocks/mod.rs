//! Ratatouille's blocks, one module each.

pub mod declared;
pub mod demolder;
pub mod frozen;
pub mod irrigation;
pub mod thresher;

/// The horizontal direction a player with `yaw` faces (`Direction.fromYRot`): south at 0,
/// west at 90, north at 180, east at 270.
pub fn look_direction(yaw: f32) -> &'static str {
    match ((yaw as f64 / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    }
}

/// The opposite horizontal direction.
pub fn opposite(facing: &str) -> &str {
    match facing {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        "up" => "down",
        "down" => "up",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_turns_into_the_faced_direction() {
        assert_eq!(look_direction(0.0), "south");
        assert_eq!(look_direction(90.0), "west");
        assert_eq!(look_direction(180.0), "north");
        assert_eq!(look_direction(-90.0), "east");
        assert_eq!(look_direction(360.0), "south");
    }

    #[test]
    fn opposites_swap() {
        for (a, b) in [("north", "south"), ("east", "west")] {
            assert_eq!(opposite(a), b);
            assert_eq!(opposite(b), a);
        }
        assert_eq!(opposite("up"), "down");
        assert_eq!(opposite("down"), "up");
    }
}
