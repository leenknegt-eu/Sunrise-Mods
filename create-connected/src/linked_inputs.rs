use mod_api::{Direction, Registrar};

#[cfg(not(test))]
pub fn register(r: &mut dyn Registrar) {
    use crate::kinetics::LINKED_INPUT_BLOCKS;
    use create::api::links::{FrequencySlot, LinkParticipant, LinkSlots, register_link};

    let kind = r
        .block_entity_type("linked_transmitter")
        .blocks(&LINKED_INPUT_BLOCKS)
        .build();
    for id in LINKED_INPUT_BLOCKS {
        let participant: create::api::links::LinkFn = if surface_depth(id) < 0.25 {
            |query| transmitter(query, 0.125)
        } else {
            |query| transmitter(query, 0.375)
        };
        if let Err(error) = register_link(r, id, &kind, participant) {
            log::error!("could not register {id} as a link transmitter: {error}");
        }
    }

    fn transmitter(
        query: &create::api::links::LinkQuery<'_>,
        depth: f64,
    ) -> Option<LinkParticipant> {
        let slots = if query.property("locked") == Some("true") {
            LinkSlots::none()
        } else {
            let (facing, offsets) =
                slot_positions(query.property("face"), query.property("facing"), depth);
            let [first, last] =
                offsets.map(|offset| FrequencySlot::new(offset, facing).with_scale(SLOT_SCALE));
            LinkSlots::new(first, last)
        };
        Some(LinkParticipant::transmitter(slots, |signal| {
            powered_signal(signal.property("powered"))
        }))
    }
}

#[cfg(test)]
pub fn register(_r: &mut dyn Registrar) {}

/// The value box scale of the two frequency slots on a linked lever or button.
const SLOT_SCALE: f32 = 0.35;

/// How deep the exposed control surface sits from the wall the block is attached to.
pub fn surface_depth(block_id: &str) -> f64 {
    if crate::engine::is_linked_button(block_id) {
        0.125
    } else {
        0.375
    }
}

/// Whether a click at `local` (block-local `[0, 1]` coordinates) lands on one of the frequency
/// slots Create tunes (`ValueBoxTransform.Dual.testHit`: within `scale / 3.5` of the slot), so the
/// lever or button must leave that click to Create's Redstone Link handling.
pub fn hits_frequency_slot(
    face: Option<&str>,
    facing: Option<&str>,
    locked: bool,
    depth: f64,
    local: [f64; 3],
) -> bool {
    if locked {
        return false;
    }
    let (_, offsets) = slot_positions(face, facing, depth);
    let radius = f64::from(SLOT_SCALE) / 3.5;
    offsets.iter().any(|offset| {
        (0..3)
            .map(|i| (local[i] - offset[i]).powi(2))
            .sum::<f64>()
            .sqrt()
            < radius
    })
}

fn powered_signal(powered: Option<&str>) -> i32 {
    if powered == Some("true") { 15 } else { 0 }
}

fn slot_positions(
    face: Option<&str>,
    facing: Option<&str>,
    depth: f64,
) -> (Direction, [[f64; 3]; 2]) {
    let facing = match facing {
        Some("east") => Direction::East,
        Some("south") => Direction::South,
        Some("west") => Direction::West,
        _ => Direction::North,
    };
    match face {
        Some("floor" | "ceiling") => {
            let floor = face == Some("floor");
            let height = if floor { depth } else { 1.0 - depth };
            let offsets = [0.39, 0.61].map(|along| match facing {
                Direction::East => [along, height, 0.5],
                Direction::South => [0.5, height, along],
                Direction::West => [1.0 - along, height, 0.5],
                _ => [0.5, height, 1.0 - along],
            });
            (
                if floor {
                    Direction::Up
                } else {
                    Direction::Down
                },
                offsets,
            )
        }
        _ => (
            facing,
            [0.61, 0.39].map(|height| match facing {
                Direction::East => [depth, height, 0.5],
                Direction::South => [0.5, height, depth],
                Direction::West => [1.0 - depth, height, 0.5],
                _ => [0.5, height, 1.0 - depth],
            }),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transmitter_uses_the_same_power_as_the_wired_input() {
        assert_eq!(powered_signal(Some("true")), 15);
        assert_eq!(powered_signal(Some("false")), 0);
        assert_eq!(powered_signal(None), 0);
    }

    #[test]
    fn tuning_slots_follow_the_exposed_control_surface() {
        assert_eq!(
            slot_positions(Some("wall"), Some("north"), 0.125),
            (Direction::North, [[0.5, 0.61, 0.875], [0.5, 0.39, 0.875]])
        );
        assert_eq!(
            slot_positions(Some("ceiling"), Some("east"), 0.375),
            (Direction::Down, [[0.39, 0.625, 0.5], [0.61, 0.625, 0.5]])
        );
    }

    #[test]
    fn clicks_on_a_slot_are_left_to_the_link_but_others_still_toggle() {
        let depth = surface_depth("create_connected:linked_lever");
        assert_eq!(depth, 0.375);
        assert_eq!(surface_depth("create_connected:linked_oak_button"), 0.125);
        let slot = [0.5, 0.61, 0.625];
        assert!(hits_frequency_slot(Some("wall"), Some("north"), false, depth, slot));
        // A locked lever has no slots, so every click toggles it.
        assert!(!hits_frequency_slot(Some("wall"), Some("north"), true, depth, slot));
        // The lever's corner, away from both slots, still toggles it.
        assert!(!hits_frequency_slot(
            Some("wall"),
            Some("north"),
            false,
            depth,
            [0.27, 0.27, 0.625]
        ));
    }
}
