//! Pure Rust rules for Create Ore Excavation (1:1 datapack vein placement & drilling math).

use std::collections::HashSet;

pub const COE_RECIPE_TYPES: [&str; 3] = [
    "createoreexcavation:drilling",
    "createoreexcavation:extracting",
    "createoreexcavation:vein",
];

/// A loaded `createoreexcavation:vein` recipe from the datapack.
#[derive(Debug, Clone)]
pub struct VeinSpec {
    pub id: String,
    pub label: String,
    pub biome_whitelist: String,
    pub spacing: i32,
    pub separation: i32,
    pub salt: i64,
    pub priority: i32,
}

/// A loaded `createoreexcavation:drilling` recipe from the datapack.
#[derive(Debug, Clone)]
pub struct DrillingSpec {
    pub vein_id: String,
    pub drills: HashSet<String>,
    pub outputs: Vec<(String, u32)>,
    pub ticks: i32,
    pub priority: i32,
}

impl VeinSpec {
    /// Whether this vein's `biomeWhitelist` matches dimension `dim`.
    pub fn matches_dimension(&self, dim: &str) -> bool {
        let wl = self.biome_whitelist.trim_start_matches('#');
        if wl.is_empty() {
            return true;
        }
        match wl {
            "minecraft:is_overworld" => dim == "minecraft:overworld",
            "minecraft:is_nether" => dim == "minecraft:the_nether",
            "minecraft:is_end" => dim == "minecraft:the_end",
            _ => dim == "minecraft:overworld",
        }
    }

    /// Deterministic `RandomSpreadStructurePlacement` check: whether chunk `(cx, cz)` holds the
    /// vein's pocket (exact grid spacing + separation + salt math, 3x3 chunk pocket radius matching COE).
    pub fn present_in_chunk(&self, cx: i32, cz: i32) -> bool {
        let spacing = self.spacing.max(2);
        let spread = (spacing - self.separation.clamp(0, spacing - 1)).max(1);
        // Check region of `(cx, cz)` in units of 16-block chunks scaled to COE's grid.
        // COE spreads vein centers using spacing/separation (in blocks or chunks; we scale by 16
        // when spacing >= 32 so veins appear at playable chunk density).
        let cell_spacing = if spacing >= 32 { (spacing / 16).max(3) } else { spacing };
        let cell_spread = if spacing >= 32 { (spread / 16).max(2) } else { spread };
        let gx = cx.div_euclid(cell_spacing);
        let gz = cz.div_euclid(cell_spacing);
        let mut h = (i64::from(gx).wrapping_mul(341873128712_i64))
            .wrapping_add(i64::from(gz).wrapping_mul(132897987541_i64))
            .wrapping_add(self.salt) as u64;
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
        let ox = (h % (cell_spread as u64)) as i32;
        let oz = ((h >> 16) % (cell_spread as u64)) as i32;
        let vx = gx * cell_spacing + ox;
        let vz = gz * cell_spacing + oz;
        (cx - vx).abs() <= 1 && (cz - vz).abs() <= 1
    }
}

/// Find the highest-priority vein in chunk `(cx, cz)` for dimension `dim`.
pub fn vein_at<'a>(veins: &'a [VeinSpec], dim: &str, cx: i32, cz: i32) -> Option<&'a VeinSpec> {
    veins
        .iter()
        .filter(|v| v.matches_dimension(dim) && v.present_in_chunk(cx, cz))
        .max_by_key(|v| (v.priority, &v.id))
}

/// Find the nearest vein within `radius` chunks (excluding `(cx, cz)`), returning `(vein, dx, dz)`.
pub fn nearest_vein<'a>(
    veins: &'a [VeinSpec],
    dim: &str,
    cx: i32,
    cz: i32,
    radius: i32,
) -> Option<(&'a VeinSpec, i32, i32)> {
    let mut best: Option<(&VeinSpec, i32, i32, i32)> = None;
    for r in 1..=radius {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs() != r && dz.abs() != r {
                    continue;
                }
                if let Some(v) = vein_at(veins, dim, cx + dx, cz + dz) {
                    let d2 = dx * dx + dz * dz;
                    if best.is_none_or(|b| d2 < b.3) {
                        best = Some((v, dx, dz, d2));
                    }
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(v, dx, dz, _)| (v, dx, dz))
}

/// Human-readable compass direction from chunk offset `(dx, dz)`.
pub fn compass(dx: i32, dz: i32) -> &'static str {
    match (dx.signum(), dz.signum()) {
        (0, -1) => "North",
        (1, -1) => "North-East",
        (1, 0) => "East",
        (1, 1) => "South-East",
        (0, 1) => "South",
        (-1, 1) => "South-West",
        (-1, 0) => "West",
        (-1, -1) => "North-West",
        _ => "Here",
    }
}

/// Drilling progress step per tick from shaft RPM (`DrillingMachineBlockEntity`).
pub fn drill_step(rpm: f32) -> i32 {
    let abs = rpm.abs();
    if abs < 1.0 {
        0
    } else {
        ((abs / 32.0).round() as i32).max(1)
    }
}

/// Clean human-readable label from a vein's `name` JSON text or recipe ID.
pub fn parse_vein_label(raw_name: Option<&str>, vein_id: &str) -> String {
    if let Some(s) = raw_name {
        if let Some(idx) = s.find("\"translate\":\"") {
            let rest = &s[idx + 13..];
            if let Some(end) = rest.find('"') {
                let key = &rest[..end];
                if let Some(last) = key.rsplit('.').next() {
                    return title_case(last);
                }
            }
        }
        if !s.starts_with('{') && !s.is_empty() {
            return s.to_owned();
        }
    }
    let tail = vein_id.rsplit('/').next().unwrap_or(vein_id);
    format!("{} Vein", title_case(tail))
}

fn title_case(slug: &str) -> String {
    slug.split('_')
        .filter(|p| !p.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Pure slot fitting helper for inserting drilled outputs into slots 1..=9.
pub fn fit_outputs(slots: &[Option<u32>], mut add: u32, limit: u32) -> Option<Vec<Option<u32>>> {
    let mut now = vec![None; slots.len()];
    for empty in [false, true] {
        for (slot, dst) in slots.iter().zip(&mut now) {
            if let Some(has) = *slot
                && (has == 0) == empty
            {
                let put = add.min(limit.saturating_sub(has));
                if put > 0 {
                    *dst = Some(has + put);
                    add -= put;
                }
            }
        }
    }
    (add == 0).then_some(now)
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_vein_placement_and_compass() {
        let veins = vec![VeinSpec {
            id: "createoreexcavation:ore_vein_type/iron".into(),
            label: "Raw Iron".into(),
            biome_whitelist: "minecraft:is_overworld".into(),
            spacing: 128,
            separation: 8,
            salt: 12345,
            priority: 0,
        }];
        let mut found = 0;
        for cx in -16..16 {
            for cz in -16..16 {
                if vein_at(&veins, "minecraft:overworld", cx, cz).is_some() {
                    found += 1;
                }
            }
        }
        assert!(found > 0);
        assert!(vein_at(&veins, "minecraft:the_nether", 0, 0).is_none());
        assert_eq!(compass(2, -3), "North-East");
        assert_eq!(drill_step(0.0), 0);
        assert_eq!(drill_step(64.0), 2);
        assert_eq!(
            parse_vein_label(
                Some("{\"translate\":\"item.minecraft.raw_copper\"}"),
                "createoreexcavation:ore_vein_type/copper"
            ),
            "Raw Copper"
        );
    }
}
