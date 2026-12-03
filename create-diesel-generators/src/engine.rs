//! Pure Rust rules for Create: Diesel Generators (no game types, unit-tested directly).

use std::collections::HashMap;

/// All 7 custom recipe types declared by Create: Diesel Generators.
pub const CDG_RECIPE_TYPES: [&str; 7] = [
    "createdieselgenerators:distillation",
    "createdieselgenerators:basin_fermenting",
    "createdieselgenerators:bulk_fermenting",
    "createdieselgenerators:compression_molding",
    "createdieselgenerators:casting",
    "createdieselgenerators:hammering",
    "createdieselgenerators:wire_cutting",
];

/// Rated output of a diesel fuel bucket burned in a Diesel Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FuelSpec {
    pub name: &'static str,
    pub rpm: u32,
    pub stress_units: u32,
    pub burn_ticks_per_bucket: u32,
}

impl FuelSpec {
    pub fn from_bucket_item(item_id: &str) -> Option<Self> {
        match item_id {
            "createdieselgenerators:diesel_bucket" => Some(Self {
                name: "Diesel",
                rpm: 96,
                stress_units: 2048,
                burn_ticks_per_bucket: 1200,
            }),
            "createdieselgenerators:biodiesel_bucket" => Some(Self {
                name: "Biodiesel",
                rpm: 96,
                stress_units: 2048,
                burn_ticks_per_bucket: 1000,
            }),
            "createdieselgenerators:gasoline_bucket" => Some(Self {
                name: "Gasoline",
                rpm: 128,
                stress_units: 2048,
                burn_ticks_per_bucket: 900,
            }),
            "createdieselgenerators:ethanol_bucket" => Some(Self {
                name: "Ethanol",
                rpm: 96,
                stress_units: 1024,
                burn_ticks_per_bucket: 800,
            }),
            "createdieselgenerators:plant_oil_bucket" => Some(Self {
                name: "Plant Oil",
                rpm: 64,
                stress_units: 1024,
                burn_ticks_per_bucket: 600,
            }),
            _ => None,
        }
    }
}

/// Deterministic oil deposit rating for a chunk `(cx, cz)`, mirroring CDG's OilChunkManager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OilDeposit {
    None,
    Low(u32),
    Medium(u32),
    High(u32),
    Infinite,
}

impl OilDeposit {
    pub fn sample_chunk(cx: i32, cz: i32) -> Self {
        // Group chunks into 4x4 oil pockets and hash deterministically with SplitMix64.
        let px = cx.div_euclid(4) as i64;
        let pz = cz.div_euclid(4) as i64;
        let mut z = (px.wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as i64)
            ^ pz.wrapping_mul(0xBF58_476D_1CE4_E5B9_u64 as i64)) as u64;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;

        match z % 100 {
            0..=44 => Self::None,
            45..=74 => Self::Low(15_000 + ((z >> 8) % 25_000) as u32),
            75..=91 => Self::Medium(60_000 + ((z >> 8) % 60_000) as u32),
            92..=98 => Self::High(150_000 + ((z >> 8) % 150_000) as u32),
            _ => Self::Infinite,
        }
    }

    pub fn describe(self) -> String {
        match self {
            Self::None => "Oil Scanner: No crude oil deposit detected in this chunk".to_owned(),
            Self::Low(mb) => format!("Oil Scanner: Low crude oil deposit (~{mb} mB)"),
            Self::Medium(mb) => format!("Oil Scanner: Medium crude oil deposit (~{mb} mB)"),
            Self::High(mb) => format!("Oil Scanner: High crude oil deposit (~{mb} mB)"),
            Self::Infinite => "Oil Scanner: Infinite crude oil deposit!".to_owned(),
        }
    }
}

/// Live fuel & upgrade state of a Diesel Engine block.
#[derive(Debug, Clone, Default)]
pub struct EngineState {
    pub fuel_ticks: u32,
    pub silenced: bool,
    pub turbocharged: bool,
    pub current_rpm: u32,
    pub current_su: u32,
}

impl EngineState {
    pub fn refuel(&mut self, spec: FuelSpec) {
        self.fuel_ticks = self.fuel_ticks.saturating_add(spec.burn_ticks_per_bucket);
        let mult = if self.turbocharged { 2 } else { 1 };
        self.current_rpm = (spec.rpm * mult).min(256);
        self.current_su = spec.stress_units * mult;
    }

    pub fn tick(&mut self) -> bool {
        if self.fuel_ticks > 0 {
            self.fuel_ticks -= 1;
            true
        } else {
            self.current_rpm = 0;
            self.current_su = 0;
            false
        }
    }
}

#[derive(Debug, Default)]
pub struct DieselWorld {
    pub engines: HashMap<(String, [i32; 3]), EngineState>,
}

impl DieselWorld {
    pub fn clear(&mut self) {
        self.engines.clear();
    }
}

pub fn vanilla_dye_color(item_id: &str) -> Option<&'static str> {
    let color = item_id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    const COLORS: [&str; 16] = [
        "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
        "cyan", "purple", "blue", "brown", "green", "red", "black",
    ];
    COLORS.iter().copied().find(|&c| c == color)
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
    fn engine_refuels_turbocharges_and_burns_down() {
        let mut eng = EngineState::default();
        eng.turbocharged = true;
        let diesel = FuelSpec::from_bucket_item("createdieselgenerators:diesel_bucket").unwrap();
        eng.refuel(diesel);
        assert_eq!(eng.current_rpm, 192);
        assert_eq!(eng.current_su, 4096);
        assert!(eng.tick());
        assert_eq!(eng.fuel_ticks, 1199);
    }

    #[test]
    fn oil_scanner_is_deterministic_per_pocket() {
        let a = OilDeposit::sample_chunk(4, 8);
        let b = OilDeposit::sample_chunk(5, 9);
        assert_eq!(a, b);
        assert!(!a.describe().is_empty());
    }
}
