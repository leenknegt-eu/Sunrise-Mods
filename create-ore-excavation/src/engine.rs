//! Pure Rust rules for Create Ore Excavation (no game types, unit-tested directly).

pub const COE_RECIPE_TYPES: [&str; 3] = [
    "createoreexcavation:drilling",
    "createoreexcavation:extracting",
    "createoreexcavation:vein",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OreVein {
    None,
    Iron,
    Copper,
    Zinc,
    Coal,
    Gold,
    Redstone,
    Diamond,
    Emerald,
    WaterWell,
}

impl OreVein {
    /// Deterministic chunk-pocket ore vein generator matching COE's vein distribution.
    pub fn sample_chunk(cx: i32, cz: i32) -> Self {
        let px = cx.div_euclid(3) as i64;
        let pz = cz.div_euclid(3) as i64;
        let mut z = (px.wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as i64)
            ^ pz.wrapping_mul(0x94D0_49BB_1331_11EB_u64 as i64)) as u64;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        match z % 100 {
            0..=39 => Self::None,
            40..=54 => Self::Iron,
            55..=66 => Self::Copper,
            67..=76 => Self::Zinc,
            77..=83 => Self::Coal,
            84..=88 => Self::Redstone,
            89..=92 => Self::Gold,
            93..=95 => Self::WaterWell,
            96..=98 => Self::Diamond,
            _ => Self::Emerald,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No ore vein detected in this chunk",
            Self::Iron => "Iron Ore Vein",
            Self::Copper => "Copper Ore Vein",
            Self::Zinc => "Zinc Ore Vein",
            Self::Coal => "Coal Vein",
            Self::Gold => "Gold Ore Vein",
            Self::Redstone => "Redstone Vein",
            Self::Diamond => "Diamond Ore Vein",
            Self::Emerald => "Emerald Ore Vein",
            Self::WaterWell => "Underground Water Well",
        }
    }

    pub fn drop_item(self) -> Option<&'static str> {
        match self {
            Self::Iron => Some("minecraft:raw_iron"),
            Self::Copper => Some("minecraft:raw_copper"),
            Self::Zinc => Some("create:raw_zinc"),
            Self::Coal => Some("minecraft:coal"),
            Self::Gold => Some("minecraft:raw_gold"),
            Self::Redstone => Some("createoreexcavation:raw_redstone"),
            Self::Diamond => Some("createoreexcavation:raw_diamond"),
            Self::Emerald => Some("createoreexcavation:raw_emerald"),
            _ => None,
        }
    }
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
    fn samples_deterministic_veins_and_drops() {
        assert_eq!(OreVein::sample_chunk(3, 6), OreVein::sample_chunk(4, 7));
        assert_eq!(OreVein::Diamond.drop_item(), Some("createoreexcavation:raw_diamond"));
        assert_eq!(OreVein::Zinc.drop_item(), Some("create:raw_zinc"));
        assert_eq!(OreVein::None.drop_item(), None);
    }
}
