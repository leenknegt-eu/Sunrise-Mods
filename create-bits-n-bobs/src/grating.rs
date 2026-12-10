//! Industrial grating and its panel (`GratingBlock`, `GratingPanelBlock`): a waterlogged metal
//! grating, and a 3-pixel panel that extends a line of panels when one is clicked with another
//! (`IGratingPanel.PlacementHelper`).

use mod_api::{
    BlockPart, BlockUpdateFlags, Direction, Hand, Host, HostBlockStates, HostSide,
    InteractionResult, Registrar, UseItemOnEvent,
};

pub const INDUSTRIAL_GRATING: &str = "bits_n_bobs:industrial_grating";
pub const INDUSTRIAL_GRATING_PANEL: &str = "bits_n_bobs:industrial_grating_panel";

const FACING_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

fn direction_of(name: &str) -> Option<Direction> {
    FACING_NAMES
        .iter()
        .position(|n| *n == name)
        .map(|i| Direction::ALL[i])
}

fn direction_name(direction: Direction) -> &'static str {
    FACING_NAMES[Direction::ALL.iter().position(|d| *d == direction).unwrap_or(2)]
}

/// `Vec3.atLowerCornerOf(direction.getNormal()).distanceToSqr(offset)`, the order
/// `IPlacementHelper.orderedByDistanceExceptAxis` sorts by.
fn distance_sqr(direction: Direction, offset: [f64; 3]) -> f64 {
    let n = direction.normal();
    let d = [
        f64::from(n[0]) - offset[0],
        f64::from(n[1]) - offset[1],
        f64::from(n[2]) - offset[2],
    ];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// `IGratingPanel.PlacementHelper.getOffset`: the nearest direction off `facing`'s axis whose
/// neighbour can be replaced, or none.
pub fn placement_direction(
    facing: Direction,
    hit_offset: [f64; 3],
    replaceable: impl Fn(Direction) -> bool,
) -> Option<Direction> {
    let axis = crate::display::axis_of(facing);
    let mut directions: Vec<Direction> = Direction::ALL
        .into_iter()
        .filter(|d| crate::display::axis_of(*d) != axis && replaceable(*d))
        .collect();
    directions.sort_by(|a, b| {
        distance_sqr(*a, hit_offset).total_cmp(&distance_sqr(*b, hit_offset))
    });
    directions.first().copied()
}

/// The position one block from `pos` along `direction`.
pub fn offset_pos(pos: [i32; 3], direction: Direction) -> [i32; 3] {
    let n = direction.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

/// The click offset from the block's centre, as `getClickLocation().subtract(pos.getCenter())`.
pub fn hit_offset(pos: [i32; 3], hit: [f64; 3]) -> [f64; 3] {
    [
        hit[0] - (f64::from(pos[0]) + 0.5),
        hit[1] - (f64::from(pos[1]) + 0.5),
        hit[2] - (f64::from(pos[2]) + 0.5),
    ]
}

struct GratingPanelPart;

#[mod_api::sunrise_part]
impl BlockPart for GratingPanelPart {
    /// `GratingPanelBlock.useItemOn`: clicking a panel with another extends its line.
    fn use_item_on(&self, host: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let host_ref: &dyn Host = match &host {
            HostSide::Server(server) => *server,
            HostSide::Client(client) => *client,
        };
        if stack.item().id(host_ref) != Some(INDUSTRIAL_GRATING_PANEL) {
            return None;
        }
        let level = host_ref.level(click.dimension.key().id())?;
        let state = level.block_state(host_ref, click.pos)?;
        let facts = host_ref.block_states();
        if state.block().id(host_ref) != Some(INDUSTRIAL_GRATING_PANEL) {
            return None;
        }
        let facing = state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .and_then(direction_of)?;
        let offset = hit_offset(click.pos, click.hit.point);
        let replaceable = |direction: Direction| {
            let at = offset_pos(click.pos, direction);
            level
                .block_state(host_ref, at)
                .and_then(|s| facts.replaceable(s))
                .unwrap_or(false)
        };
        let direction = placement_direction(facing, offset, replaceable)?;
        let target = offset_pos(click.pos, direction);

        let HostSide::Server(host) = host else {
            // The client does not predict the extended placement; the server does it.
            return Some(InteractionResult::Success);
        };
        let key = host.block_key(INDUSTRIAL_GRATING_PANEL)?;
        let facts = host.block_states();
        let default = host.block_state_default(key)?;
        let next = default.with(&facts, "facing", direction_name(facing)).ok()?;
        level
            .set_block(
                host,
                target,
                next,
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            )
            .ok()?;
        // The item is spent, unless the player is creative.
        let player = host.player(click.player)?;
        if player.is_creative(&*host) != Some(true) {
            let slot = match click.hand {
                Hand::Main => player.selected_slot(&*host).map(|s| s as u32),
                Hand::Off => Some(40),
            };
            if let Some(slot) = slot {
                let _ = player.set_inventory_slot(host, slot, stack.clone().shrink(1));
            }
        }
        Some(InteractionResult::Success)
    }
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(INDUSTRIAL_GRATING_PANEL);
    r.block_part(key, GratingPanelPart);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_on_the_face_picks_that_side() {
        // Facing up: only the four horizontal directions are candidates; the click near the
        // east edge picks east.
        let dir = placement_direction(Direction::Up, [0.49, 0.0, 0.0], |_| true);
        assert_eq!(dir, Some(Direction::East));
        let dir = placement_direction(Direction::Up, [0.0, 0.0, -0.49], |_| true);
        assert_eq!(dir, Some(Direction::North));
    }

    #[test]
    fn the_facing_axis_is_never_chosen() {
        for facing in Direction::ALL {
            let axis = crate::display::axis_of(facing);
            if let Some(dir) = placement_direction(facing, [0.3, -0.2, 0.1], |_| true) {
                assert_ne!(crate::display::axis_of(dir), axis);
            }
        }
    }

    #[test]
    fn only_replaceable_neighbours_count() {
        let dir = placement_direction(Direction::Up, [0.49, 0.0, 0.0], |d| d != Direction::East);
        assert_ne!(dir, Some(Direction::East));
        assert_eq!(placement_direction(Direction::Up, [0.49, 0.0, 0.0], |_| false), None);
    }

    #[test]
    fn offsets_and_hit_offsets_are_block_relative() {
        assert_eq!(offset_pos([10, 64, -3], Direction::West), [9, 64, -3]);
        assert_eq!(offset_pos([10, 64, -3], Direction::Up), [10, 65, -3]);
        assert_eq!(hit_offset([0, 0, 0], [0.5, 0.25, 1.0]), [0.0, -0.25, 0.5]);
    }

    #[test]
    fn direction_names_round_trip() {
        for d in Direction::ALL {
            assert_eq!(direction_of(direction_name(d)), Some(d));
        }
        assert_eq!(direction_of("sideways"), None);
    }
}
