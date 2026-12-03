//! Pure Rust rules for Create: Power Loader (no game types, unit-tested directly).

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
}
