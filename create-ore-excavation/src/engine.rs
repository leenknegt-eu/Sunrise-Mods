//! Pure Rust rules for Create Ore Excavation (1:1 datapack vein placement, stress, fluid & drilling math).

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
    pub amount_min: f64,
    pub amount_max: f64,
    pub finite: bool,
}

/// One output entry from a `createoreexcavation:drilling` recipe.
#[derive(Debug, Clone)]
pub struct DrillingOutput {
    pub id: String,
    pub count: u32,
    pub chance: f64,
}

/// A loaded `createoreexcavation:drilling` recipe from the datapack.
#[derive(Debug, Clone)]
pub struct DrillingSpec {
    pub vein_id: String,
    pub drills: HashSet<String>,
    pub outputs: Vec<DrillingOutput>,
    pub fluid_id: Option<String>,
    pub fluid_tag: Option<String>,
    pub fluid_amount: i32,
    pub ticks: i32,
    pub stress: i32,
    pub priority: i32,
}

/// SplitMix64 mixing helper for deterministic world-seeded placement, capacities, and chance rolls.
pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

impl VeinSpec {
    /// Whether this vein's `biomeWhitelist` matches dimension `dim` when biome lookup isn't available.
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

    /// Deterministic `RandomSpreadStructurePlacement` check seeded by world `seed`:
    /// whether chunk `(cx, cz)` holds the vein's pocket (3x3 chunk pocket radius matching COE).
    pub fn present_in_chunk(&self, seed: i64, cx: i32, cz: i32) -> bool {
        let spacing = self.spacing.max(2);
        let spread = (spacing - self.separation.clamp(0, spacing - 1)).max(1);
        let cell_spacing = if spacing >= 32 { (spacing / 16).max(3) } else { spacing };
        let cell_spread = if spacing >= 32 { (spread / 16).max(2) } else { spread };
        let gx = cx.div_euclid(cell_spacing);
        let gz = cz.div_euclid(cell_spacing);
        let raw = (i64::from(gx).wrapping_mul(341_873_128_712_i64))
            .wrapping_add(i64::from(gz).wrapping_mul(132_897_987_541_i64))
            .wrapping_add(self.salt)
            .wrapping_add(seed) as u64;
        let h = splitmix64(raw);
        let ox = (h % (cell_spread as u64)) as i32;
        let oz = ((h >> 16) % (cell_spread as u64)) as i32;
        let vx = gx * cell_spacing + ox;
        let vz = gz * cell_spacing + oz;
        (cx - vx).abs() <= 1 && (cz - vz).abs() <= 1
    }

    /// Deterministic finite cycle capacity for `(seed, cx, cz)`, or `None` when infinite.
    pub fn chunk_capacity(&self, seed: i64, cx: i32, cz: i32) -> Option<u32> {
        if !self.finite {
            return None;
        }
        let min = self.amount_min.max(0.1);
        let max = self.amount_max.max(min);
        let raw = (i64::from(cx).wrapping_mul(73_856_093_i64))
            ^ (i64::from(cz).wrapping_mul(19_349_663_i64))
            ^ self.salt
            ^ seed;
        let h = splitmix64(raw as u64);
        let t = (h & 0xFFFF_FFFF) as f64 / f64::from(u32::MAX);
        let mult = min + (max - min) * t;
        Some(((mult * 64.0).round() as u32).max(16))
    }
}

/// Find the highest-priority vein in chunk `(cx, cz)` for dimension `dim` and world `seed`,
/// optionally validating the chunk's biome against `biomeWhitelist`.
pub fn vein_at_with_biome<'a>(
    veins: &'a [VeinSpec],
    seed: i64,
    dim: &str,
    cx: i32,
    cz: i32,
    mut biome_ok: Option<&mut dyn FnMut(&str) -> bool>,
) -> Option<&'a VeinSpec> {
    veins
        .iter()
        .filter(|v| {
            if !v.present_in_chunk(seed, cx, cz) {
                return false;
            }
            if let Some(ref mut check) = biome_ok
                && !v.biome_whitelist.is_empty()
            {
                return check(&v.biome_whitelist);
            }
            v.matches_dimension(dim)
        })
        .max_by_key(|v| (v.priority, &v.id))
}

/// Convenience wrapper without live biome lookup (uses dimension whitelist).
pub fn vein_at<'a>(
    veins: &'a [VeinSpec],
    seed: i64,
    dim: &str,
    cx: i32,
    cz: i32,
) -> Option<&'a VeinSpec> {
    vein_at_with_biome(veins, seed, dim, cx, cz, None)
}

/// Find the nearest non-depleted vein within `radius` chunks (excluding `(cx, cz)`),
/// returning `(vein, dx, dz)`.
pub fn nearest_vein<'a>(
    veins: &'a [VeinSpec],
    seed: i64,
    dim: &str,
    cx: i32,
    cz: i32,
    radius: i32,
    mut is_depleted: impl FnMut(&VeinSpec, i32, i32) -> bool,
    mut biome_ok: impl FnMut(&VeinSpec, i32, i32) -> bool,
) -> Option<(&'a VeinSpec, i32, i32)> {
    let mut best: Option<(&VeinSpec, i32, i32, i32)> = None;
    for r in 1..=radius {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs() != r && dz.abs() != r {
                    continue;
                }
                let vx = cx + dx;
                let vz = cz + dz;
                if let Some(v) = vein_at(veins, seed, dim, vx, vz)
                    && biome_ok(v, vx, vz)
                    && !is_depleted(v, vx, vz)
                {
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

/// Compass translation key suffix from chunk offset `(dx, dz)`.
pub fn compass_key(dx: i32, dz: i32) -> &'static str {
    match (dx.signum(), dz.signum()) {
        (0, -1) => "createoreexcavation.sunrise.compass.north",
        (1, -1) => "createoreexcavation.sunrise.compass.north_east",
        (1, 0) => "createoreexcavation.sunrise.compass.east",
        (1, 1) => "createoreexcavation.sunrise.compass.south_east",
        (0, 1) => "createoreexcavation.sunrise.compass.south",
        (-1, 1) => "createoreexcavation.sunrise.compass.south_west",
        (-1, 0) => "createoreexcavation.sunrise.compass.west",
        (-1, -1) => "createoreexcavation.sunrise.compass.north_west",
        _ => "createoreexcavation.sunrise.compass.here",
    }
}

/// Speed multiplier for a drill bit tier.
pub fn drill_tier_multiplier(drill_id: &str) -> f32 {
    match drill_id {
        "createoreexcavation:netherite_drill" => 2.0,
        "createoreexcavation:diamond_drill" => 1.5,
        _ => 1.0,
    }
}

/// Drilling progress step per tick from shaft RPM and drill tier.
pub fn drill_step(rpm: f32, drill_id: &str) -> i32 {
    let abs = rpm.abs();
    if abs < 1.0 {
        0
    } else {
        ((abs / 32.0) * drill_tier_multiplier(drill_id))
            .round()
            .max(1.0) as i32
    }
}

/// Convert a recipe's `"stress"` field into Create SU/RPM stress impact.
pub fn stress_impact_per_rpm(recipe_stress: i32) -> f32 {
    (recipe_stress.max(16) as f32 / 16.0).max(1.0)
}

/// Roll drilling recipe outputs respecting each entry's `chance`.
pub fn roll_outputs(outputs: &[DrillingOutput], seed: u64) -> Vec<(String, u32)> {
    let mut rolled = Vec::new();
    for (idx, out) in outputs.iter().enumerate() {
        if out.chance >= 1.0 {
            rolled.push((out.id.clone(), out.count));
        } else if out.chance > 0.0 {
            let h = splitmix64(seed.wrapping_add(idx as u64));
            let unit = (h & 0xFFFF_FFFF) as f64 / f64::from(u32::MAX);
            if unit <= out.chance {
                rolled.push((out.id.clone(), out.count));
            }
        }
    }
    rolled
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

    fn sample_vein() -> VeinSpec {
        VeinSpec {
            id: "createoreexcavation:ore_vein_type/iron".into(),
            label: "Raw Iron".into(),
            biome_whitelist: "minecraft:is_overworld".into(),
            spacing: 128,
            separation: 8,
            salt: 12345,
            priority: 0,
            amount_min: 10.0,
            amount_max: 30.0,
            finite: true,
        }
    }

    #[test]
    fn deterministic_world_seeded_vein_placement_and_capacity() {
        let veins = vec![sample_vein()];
        let mut hits_a = Vec::new();
        let mut hits_b = Vec::new();
        for cx in -16..16 {
            for cz in -16..16 {
                if vein_at(&veins, 111, "minecraft:overworld", cx, cz).is_some() {
                    hits_a.push((cx, cz));
                }
                if vein_at(&veins, 222, "minecraft:overworld", cx, cz).is_some() {
                    hits_b.push((cx, cz));
                }
            }
        }
        assert!(!hits_a.is_empty());
        assert_ne!(hits_a, hits_b);
        assert!(vein_at(&veins, 111, "minecraft:the_nether", 0, 0).is_none());

        let cap = veins[0].chunk_capacity(111, hits_a[0].0, hits_a[0].1).unwrap();
        assert!((640..=1920).contains(&cap));
    }

    #[test]
    fn drill_tiers_stress_and_chance_outputs_work() {
        assert_eq!(drill_step(0.0, "createoreexcavation:drill"), 0);
        assert_eq!(drill_step(64.0, "createoreexcavation:drill"), 2);
        assert_eq!(drill_step(64.0, "createoreexcavation:diamond_drill"), 3);
        assert_eq!(drill_step(64.0, "createoreexcavation:netherite_drill"), 4);

        assert_eq!(stress_impact_per_rpm(256), 16.0);
        assert_eq!(stress_impact_per_rpm(2048), 128.0);

        let outs = vec![
            DrillingOutput {
                id: "minecraft:ancient_debris".into(),
                count: 1,
                chance: 0.2,
            },
            DrillingOutput {
                id: "minecraft:cobblestone".into(),
                count: 1,
                chance: 1.0,
            },
        ];
        let mut debris_hits = 0;
        for s in 0..200u64 {
            let r = roll_outputs(&outs, s);
            assert!(r.iter().any(|(id, _)| id == "minecraft:cobblestone"));
            if r.iter().any(|(id, _)| id == "minecraft:ancient_debris") {
                debris_hits += 1;
            }
        }
        assert!(debris_hits > 10 && debris_hits < 90);
        assert_eq!(compass_key(2, -3), "createoreexcavation.sunrise.compass.north_east");
        assert_eq!(
            parse_vein_label(
                Some("{\"translate\":\"item.minecraft.raw_copper\"}"),
                "createoreexcavation:ore_vein_type/copper"
            ),
            "Raw Copper"
        );
    }
}
