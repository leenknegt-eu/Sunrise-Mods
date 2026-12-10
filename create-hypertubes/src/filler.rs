//! The `tube_path` filler blocks: the world half of upstream's `TubeFiller`.
//!
//! A Bezier connection occupies a tube-shaped volume between its ends. Every
//! block in that volume that can be replaced becomes a `tube_path` block whose
//! block entity stores the curve's owner and the collision boxes clipped to it,
//! so entities can stand on the tube while travellers pass through.

use crate::block_entities::path_payload;
use crate::blocks::{UPDATE, payload_at_host, property};
use crate::collision::{boxes, occupied_volume};
use crate::connection::BezierConnection;
use crate::state::{PathState, read_path};
use mod_api::{BlockEntityShapes, Direction, Host, HostBlockStates, LevelRef, ServerHost};

pub const TUBE_PATH: &str = "create_hypertube:tube_path";

/// Upstream `TubeFiller.place`.
pub fn place(host: &mut dyn ServerHost, level: LevelRef, bezier: &BezierConnection) {
    let owner = bezier.from.pos;
    let points = bezier.bezier_points(owner);
    if points.len() < 2 {
        return;
    }
    let Some(filler_state) = host.block_state_id(TUBE_PATH) else {
        return;
    };
    for pos in occupied_volume(&points) {
        let Some(state) = level.block_state(&*host, pos) else {
            continue;
        };
        let Some(block) = state.block().id(&*host) else {
            continue;
        };
        if block == TUBE_PATH {
            continue;
        }
        let is_air = block == "minecraft:air"
            || block == "minecraft:cave_air"
            || block == "minecraft:void_air";
        let replaceable = host.block_states().replaceable(state).unwrap_or(false);
        if !is_air && !replaceable {
            continue;
        }
        let waterlogged = is_water(&*host, level, pos, state);
        let facts = host.block_states();
        let new_state = filler_state
            .with(
                &facts,
                "waterlogged",
                if waterlogged { "true" } else { "false" },
            )
            .unwrap_or(filler_state);
        if level.set_block(host, pos, new_state, UPDATE).is_err() {
            continue;
        }
        bind(host, level, pos, owner, &points);
    }
}

fn bind(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    owner: [i32; 3],
    points: &[crate::math::Vec3d],
) {
    let boxes = boxes(points, pos);
    let path = PathState {
        owner: Some(owner),
        boxes: boxes.clone(),
    };
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.merge_data(host, path_payload(pos, &path));
        let _ = entity.set_shapes(
            host,
            Some(BlockEntityShapes {
                outline: boxes.clone(),
                collision: boxes,
                ..Default::default()
            }),
        );
    }
}

/// Upstream `TubeFiller.remove`: only the filler blocks this curve owns.
pub fn remove(host: &mut dyn ServerHost, level: LevelRef, bezier: &BezierConnection) {
    let owner = bezier.from.pos;
    let points = bezier.bezier_points(owner);
    if points.len() < 2 {
        return;
    }
    for pos in occupied_volume(&points) {
        let Some(state) = level.block_state(&*host, pos) else {
            continue;
        };
        if state.block().id(&*host) != Some(TUBE_PATH) {
            continue;
        }
        let Some(payload) = payload_at_host(&*host, level, pos) else {
            continue;
        };
        if read_path(&payload, pos).owner != Some(owner) {
            continue;
        }
        let waterlogged = property(state, &*host, "waterlogged").as_deref() == Some("true");
        let replacement = if waterlogged {
            host.block_state_id("minecraft:water")
        } else {
            host.block_state_id("minecraft:air")
        };
        if let Some(replacement) = replacement {
            let _ = level.set_block(host, pos, replacement, UPDATE);
        }
    }
}

fn is_water(host: &dyn Host, level: LevelRef, pos: [i32; 3], state: mod_api::BlockState) -> bool {
    if property(state, host, "waterlogged").as_deref() == Some("true") {
        return true;
    }
    if state.block().id(host) == Some("minecraft:water") {
        return true;
    }
    level
        .fluid_state(host, pos)
        .is_some_and(|fluid| !fluid.is_empty() && fluid.is_source())
}

/// Whether the tube path at `pos` is standing in water (used when breaking it).
pub fn path_waterlogged(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .map(|state| property(state, host, "waterlogged").as_deref() == Some("true"))
        .unwrap_or(false)
}

/// The direction a filler faces, for debugging.
pub fn _unused(_: Direction) {}
