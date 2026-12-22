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

/// Every how many ticks a loader looks at its speed again (`chunkUpdateInterval`).
pub const UPDATE_TICKS: i32 = 10;
/// How long a loader that lost its rotation keeps its chunks (`unloadGracePeriod`).
pub const GRACE_TICKS: i32 = 20;

/// `isSpeedRequirementFulfilled`: Create's medium speed (30 RPM), doubled for each step of the
/// loading range, which starts at 1.
fn required_rpm(radius: i32) -> f32 {
    30.0 * 2.0_f32.powi(radius + 1)
}

/// The slowest speed a loader works at.
pub fn slowest_rpm() -> f32 {
    required_rpm(0)
}

/// Chunk loading radius (0 = 1x1, 1 = 3x3, 2 = 5x5) of a loader turning at `rpm`. A brass one
/// takes the largest its speed allows, as its range can't be set here.
pub fn chunk_load_radius(block_id: &str, rpm: f32) -> Option<i32> {
    let largest = match block_id {
        "create_power_loader:andesite_chunk_loader" => 0,
        "create_power_loader:brass_chunk_loader" => 2,
        _ => return None,
    };
    (0..=largest).rev().find(|radius| rpm.abs() >= required_rpm(*radius))
}

/// What a loader does with its chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Keeps the chunks within this radius loaded.
    Load(i32),
    /// Lets go of its chunks once [`GRACE_TICKS`] have passed.
    Stop,
    /// Lets go of its chunks now.
    Release,
    /// Stays as it is: what it goes by can't be read yet.
    Wait,
}

/// What a loader with rotation `rpm` does. `train` is only given for one at a station: whether a
/// train stands there, or `None` while the railway can't be read.
pub fn plan(block_id: &str, rpm: f32, train: Option<Option<bool>>) -> Plan {
    match train {
        None => chunk_load_radius(block_id, rpm).map_or(Plan::Stop, Plan::Load),
        Some(_) if block_id != "create_power_loader:brass_chunk_loader" => Plan::Release,
        Some(Some(true)) => Plan::Load(1),
        Some(Some(false)) => Plan::Release,
        Some(None) => Plan::Wait,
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
        let andesite = |rpm| chunk_load_radius("create_power_loader:andesite_chunk_loader", rpm);
        assert_eq!((andesite(59.0), andesite(60.0), andesite(-256.0)), (None, Some(0), Some(0)));
        let brass = |rpm| chunk_load_radius("create_power_loader:brass_chunk_loader", rpm);
        assert_eq!((brass(32.0), brass(60.0), brass(119.0)), (None, Some(0), Some(0)));
        assert_eq!((brass(-120.0), brass(239.0), brass(240.0)), (Some(1), Some(1), Some(2)));
        assert_eq!(chunk_load_radius("create_power_loader:empty_brass_chunk_loader", 256.0), None);
        assert_eq!(loaded_chunks([0, 64, 0], 1).len(), 9);
        assert_eq!(loaded_chunks([0, 64, 0], 2).len(), 25);
    }

    #[test]
    fn at_a_station_only_a_train_makes_a_brass_loader_load() {
        let brass = "create_power_loader:brass_chunk_loader";
        let andesite = "create_power_loader:andesite_chunk_loader";
        assert_eq!(plan(brass, 0.0, Some(Some(true))), Plan::Load(1));
        assert_eq!(plan(brass, 256.0, Some(Some(false))), Plan::Release);
        assert_eq!(plan(brass, 0.0, Some(None)), Plan::Wait);
        assert_eq!(plan(andesite, 256.0, Some(Some(true))), Plan::Release);
        assert_eq!(plan(andesite, 64.0, None), Plan::Load(0));
        assert_eq!(plan(brass, 0.0, None), Plan::Stop);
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
