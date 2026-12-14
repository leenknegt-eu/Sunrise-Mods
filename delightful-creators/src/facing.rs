//! A placed block's horizontal facing from its placement context: vanilla's
//! `BlockPlaceContext.getHorizontalDirection` and `Direction.fromYRot`, which
//! `HorizontalKineticBlock.getStateForPlacement` reads.

use mod_api::{Direction, PlacementSource};

/// `Direction.fromYRot`: the horizontal direction a yaw faces, in vanilla's 2D-data order
/// (south, west, north, east).
pub fn from_y_rot(yaw: f32) -> Direction {
    const BY_2D_DATA: [Direction; 4] = [
        Direction::South,
        Direction::West,
        Direction::North,
        Direction::East,
    ];
    let index = ((yaw as f64 / 90.0 + 0.5).floor() as i64 & 3) as usize;
    BY_2D_DATA[index]
}

/// `UseOnContext.getHorizontalDirection` / `DirectionalPlaceContext.getHorizontalDirection`:
/// a player's yaw, or a directional placer's direction (north when it points up or down).
pub fn horizontal_direction(source: &PlacementSource) -> Direction {
    match source {
        PlacementSource::Player { yaw, .. } => from_y_rot(*yaw),
        PlacementSource::Directional { direction } => match direction {
            Direction::Up | Direction::Down => Direction::North,
            other => *other,
        },
        // A source this API does not know yet faces as a dispenser does.
        _ => Direction::North,
    }
}

/// The facing a horizontal block takes when placed: `getHorizontalDirection().getOpposite()`,
/// as `HorizontalKineticBlock.getStateForPlacement` does.
pub fn placement_facing(source: &PlacementSource) -> Direction {
    horizontal_direction(source).opposite()
}

/// The block-state value of a horizontal direction (`"north"`).
pub fn facing_name(direction: Direction) -> Option<&'static str> {
    Some(match direction {
        Direction::North => "north",
        Direction::South => "south",
        Direction::East => "east",
        Direction::West => "west",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yaw_faces_one_of_four_ways() {
        assert_eq!(from_y_rot(0.0), Direction::South);
        assert_eq!(from_y_rot(45.0), Direction::West);
        assert_eq!(from_y_rot(90.0), Direction::West);
        assert_eq!(from_y_rot(180.0), Direction::North);
        assert_eq!(from_y_rot(-90.0), Direction::East);
        assert_eq!(from_y_rot(270.0), Direction::East);
        assert_eq!(from_y_rot(360.0), Direction::South);
    }

    #[test]
    fn the_block_faces_the_player() {
        let player = |yaw| PlacementSource::Player {
            yaw,
            pitch: 0.0,
            sneaking: false,
        };
        assert_eq!(placement_facing(&player(0.0)), Direction::North);
        assert_eq!(placement_facing(&player(90.0)), Direction::East);
        assert_eq!(placement_facing(&player(180.0)), Direction::South);
        assert_eq!(facing_name(placement_facing(&player(180.0))), Some("south"));
    }

    #[test]
    fn a_directional_placer_keeps_its_direction() {
        let directional = |direction| PlacementSource::Directional { direction };
        assert_eq!(
            horizontal_direction(&directional(Direction::East)),
            Direction::East
        );
        assert_eq!(
            horizontal_direction(&directional(Direction::Up)),
            Direction::North
        );
        assert_eq!(
            horizontal_direction(&directional(Direction::Down)),
            Direction::North
        );
        assert_eq!(facing_name(Direction::Up), None);
    }
}
