//! Pure Rust rules for Create: Power Loader (no game types, unit-tested directly).

/// Whether `block_id` is an active (Ghast-filled) chunk loader block that can acquire tickets.
pub fn is_active_loader_block(block_id: &str) -> bool {
    matches!(
        block_id,
        "create_power_loader:andesite_chunk_loader" | "create_power_loader:brass_chunk_loader"
    )
}

/// Maps an empty chunk loader item ID to its Ghast-filled counterpart.
pub fn filled_loader_for_empty(item_id: &str) -> Option<&'static str> {
    match item_id {
        "create_power_loader:empty_andesite_chunk_loader" => {
            Some("create_power_loader:andesite_chunk_loader")
        }
        "create_power_loader:empty_brass_chunk_loader" => {
            Some("create_power_loader:brass_chunk_loader")
        }
        _ => None,
    }
}

/// Cycles `facing` across the 6 block directions when wrenched.
pub fn cycle_facing(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        "west" => "up",
        "up" => "down",
        _ => "north",
    }
}

/// Computes `(added, removed)` chunk deltas between `current` and `desired`, forcing re-acquisition
/// of all `desired` chunks when `needs_resync` is true (e.g. immediately after world reload).
pub fn ticket_delta(
    current: &[[i32; 2]],
    desired: &[[i32; 2]],
    needs_resync: bool,
) -> (Vec<[i32; 2]>, Vec<[i32; 2]>) {
    let added = if needs_resync {
        desired.to_vec()
    } else {
        desired
            .iter()
            .filter(|c| !current.contains(c))
            .copied()
            .collect()
    };
    let removed = current
        .iter()
        .filter(|c| !desired.contains(c))
        .copied()
        .collect();
    (added, removed)
}

/// Chunk loading radius (0 = 1x1, 1 = 3x3, 2 = 5x5) based on loader type and rotational RPM.
pub fn chunk_load_radius(block_id: &str, rpm: f32) -> Option<i32> {
    let abs_rpm = rpm.abs();
    match block_id {
        "create_power_loader:andesite_chunk_loader" => (abs_rpm >= 16.0).then_some(0),
        "create_power_loader:brass_chunk_loader" => {
            if abs_rpm >= 128.0 {
                Some(2)
            } else if abs_rpm >= 64.0 {
                Some(1)
            } else if abs_rpm >= 16.0 {
                Some(0)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Enumerate all `(chunk_x, chunk_z)` pairs covered by a loader at block `pos` with `radius`.
pub fn loaded_chunks(pos: [i32; 3], radius: i32) -> Vec<[i32; 2]> {
    let cx = pos[0].div_euclid(16);
    let cz = pos[2].div_euclid(16);
    let mut out = Vec::new();
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            out.push([cx + dx, cz + dz]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_chunk_loader_radii_and_chunks() {
        assert_eq!(
            chunk_load_radius("create_power_loader:andesite_chunk_loader", 8.0),
            None
        );
        assert_eq!(
            chunk_load_radius("create_power_loader:andesite_chunk_loader", 32.0),
            Some(0)
        );
        assert_eq!(
            chunk_load_radius("create_power_loader:brass_chunk_loader", 64.0),
            Some(1)
        );
        assert_eq!(
            chunk_load_radius("create_power_loader:brass_chunk_loader", 128.0),
            Some(2)
        );
        assert_eq!(loaded_chunks([0, 64, 0], 1).len(), 9);
        assert_eq!(loaded_chunks([0, 64, 0], 2).len(), 25);
    }

    #[test]
    fn excludes_empty_frames_from_active_loaders_and_maps_ghast_capture() {
        assert!(is_active_loader_block(
            "create_power_loader:andesite_chunk_loader"
        ));
        assert!(is_active_loader_block(
            "create_power_loader:brass_chunk_loader"
        ));
        assert!(!is_active_loader_block(
            "create_power_loader:empty_andesite_chunk_loader"
        ));
        assert!(!is_active_loader_block(
            "create_power_loader:empty_brass_chunk_loader"
        ));
        assert_eq!(
            filled_loader_for_empty("create_power_loader:empty_andesite_chunk_loader"),
            Some("create_power_loader:andesite_chunk_loader")
        );
        assert_eq!(
            filled_loader_for_empty("create_power_loader:empty_brass_chunk_loader"),
            Some("create_power_loader:brass_chunk_loader")
        );
        assert_eq!(
            filled_loader_for_empty("create_power_loader:andesite_chunk_loader"),
            None
        );
    }

    #[test]
    fn reacquires_tickets_when_resync_needed_even_if_chunk_list_matches() {
        let chunks = loaded_chunks([0, 64, 0], 1);
        let (added_steady, removed_steady) = ticket_delta(&chunks, &chunks, false);
        assert!(added_steady.is_empty());
        assert!(removed_steady.is_empty());

        let (added_resync, removed_resync) = ticket_delta(&chunks, &chunks, true);
        assert_eq!(added_resync, chunks);
        assert!(removed_resync.is_empty());
    }

    #[test]
    fn cycles_all_six_facings() {
        let mut f = "north";
        let mut visited = Vec::new();
        for _ in 0..6 {
            visited.push(f);
            f = cycle_facing(f);
        }
        assert_eq!(visited, ["north", "east", "south", "west", "up", "down"]);
        assert_eq!(f, "north");
    }
}
