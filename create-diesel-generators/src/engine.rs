//! Pure Rust rules for Create: Diesel Generators (no game types, unit-tested directly).

use mod_api::serde_json::Value;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeatLevel {
    None,
    Heated,
    Superheated,
}

impl HeatLevel {
    pub fn from_recipe_str(s: Option<&str>) -> Self {
        match s {
            Some("superheated") => Self::Superheated,
            Some("heated") => Self::Heated,
            _ => Self::None,
        }
    }

    pub fn meets(self, required: Self) -> bool {
        self >= required
    }
}

/// Evaluate the heat level provided by a block directly below a distillation tank, fermenter, or basin.
/// Rejects unlit Blaze Burners (`blaze=none` or `smouldering`) and unlit Campfires (`lit=false`).
pub fn resolve_heat_level(block_id: &str, blaze: Option<&str>, lit: Option<&str>) -> HeatLevel {
    match block_id {
        "create:blaze_burner"
        | "createaddition:liquid_blaze_burner"
        | "create_new_age:heater" => match blaze {
            Some("seething") => HeatLevel::Superheated,
            Some("kindled") => HeatLevel::Heated,
            _ => HeatLevel::None,
        },
        "createdieselgenerators:burner" => {
            if matches!(blaze, Some("seething")) {
                HeatLevel::Superheated
            } else if lit == Some("true") || matches!(blaze, Some("kindled")) {
                HeatLevel::Heated
            } else {
                HeatLevel::None
            }
        }
        "minecraft:campfire" | "minecraft:soul_campfire" => {
            if lit == Some("true") {
                HeatLevel::Heated
            } else {
                HeatLevel::None
            }
        }
        "minecraft:fire" | "minecraft:soul_fire" | "minecraft:lava" => HeatLevel::Heated,
        _ => HeatLevel::None,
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

    /// Initial finite capacity in mB (`None` for infinite deposits).
    pub fn initial_capacity_mb(self) -> Option<u32> {
        match self {
            Self::None => Some(0),
            Self::Low(mb) | Self::Medium(mb) | Self::High(mb) => Some(mb),
            Self::Infinite => None,
        }
    }

    /// Remaining oil in mB after `extracted` mB have been pumped (`None` for infinite deposits).
    pub fn remaining_mb(self, extracted: u32) -> Option<u32> {
        self.initial_capacity_mb()
            .map(|cap| cap.saturating_sub(extracted))
    }

    /// Translation key and formatting arguments for Oil Scanner output.
    pub fn describe_parts(self, extracted: u32) -> (&'static str, Vec<String>) {
        match self {
            Self::None => ("createdieselgenerators.sunrise.oil_scanner.none", Vec::new()),
            Self::Low(_) => (
                "createdieselgenerators.sunrise.oil_scanner.low",
                vec![self.remaining_mb(extracted).unwrap_or(0).to_string()],
            ),
            Self::Medium(_) => (
                "createdieselgenerators.sunrise.oil_scanner.medium",
                vec![self.remaining_mb(extracted).unwrap_or(0).to_string()],
            ),
            Self::High(_) => (
                "createdieselgenerators.sunrise.oil_scanner.high",
                vec![self.remaining_mb(extracted).unwrap_or(0).to_string()],
            ),
            Self::Infinite => (
                "createdieselgenerators.sunrise.oil_scanner.infinite",
                Vec::new(),
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidSlotSpec {
    pub fluid_or_tag: String,
    pub is_tag: bool,
    pub amount: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistillationRule {
    pub input: FluidSlotSpec,
    pub heat: HeatLevel,
    pub processing_time: i32,
    pub outputs: Vec<(String, i32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FermentingItemOut {
    pub id: String,
    pub count: u32,
    pub chance: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FermentingRule {
    pub item_ingredients: Vec<Value>,
    pub fluid_inputs: Vec<FluidSlotSpec>,
    pub heat: HeatLevel,
    pub processing_time: i32,
    pub fluid_outputs: Vec<(String, i32)>,
    pub item_outputs: Vec<FermentingItemOut>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolTransformRule {
    pub ingredient: Value,
    pub result_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoldRecipeRule {
    pub mold: String,
    pub item_ingredients: Vec<Value>,
    pub fluid_inputs: Vec<FluidSlotSpec>,
    pub heat: HeatLevel,
    pub fluid_outputs: Vec<(String, i32)>,
    pub item_outputs: Vec<(String, u32)>,
}

fn parse_fluid_ingredient(val: &Value) -> Option<FluidSlotSpec> {
    let obj = val.as_object()?;
    let amount = obj.get("amount").and_then(Value::as_i64).unwrap_or(100) as i32;
    if let Some(tag) = obj.get("fluid_tag").and_then(Value::as_str) {
        return Some(FluidSlotSpec {
            fluid_or_tag: tag.to_owned(),
            is_tag: true,
            amount,
        });
    }
    if let Some(fluid) = obj.get("fluid").and_then(Value::as_str) {
        return Some(FluidSlotSpec {
            fluid_or_tag: fluid.to_owned(),
            is_tag: false,
            amount,
        });
    }
    None
}

pub fn parse_distillation_recipe(json: &Value) -> Option<DistillationRule> {
    let ings = json.get("ingredients")?.as_array()?;
    let input = ings.iter().find_map(parse_fluid_ingredient)?;
    let heat = HeatLevel::from_recipe_str(json.get("heat_requirement").and_then(Value::as_str));
    let processing_time = json
        .get("processing_time")
        .and_then(Value::as_i64)
        .unwrap_or(60)
        .max(1) as i32;
    let results = json.get("results")?.as_array()?;
    let outputs: Vec<(String, i32)> = results
        .iter()
        .filter_map(|r| {
            let id = r.get("id").and_then(Value::as_str)?.to_owned();
            let amt = r.get("amount").and_then(Value::as_i64)? as i32;
            Some((id, amt))
        })
        .collect();
    if outputs.is_empty() {
        return None;
    }
    Some(DistillationRule {
        input,
        heat,
        processing_time,
        outputs,
    })
}

pub fn parse_fermenting_recipe(json: &Value) -> Option<FermentingRule> {
    let ings = json.get("ingredients")?.as_array()?;
    let mut item_ingredients = Vec::new();
    let mut fluid_inputs = Vec::new();
    for ing in ings {
        if let Some(f) = parse_fluid_ingredient(ing) {
            fluid_inputs.push(f);
        } else {
            item_ingredients.push(ing.clone());
        }
    }
    let heat = HeatLevel::from_recipe_str(json.get("heat_requirement").and_then(Value::as_str));
    let processing_time = json
        .get("processing_time")
        .and_then(Value::as_i64)
        .unwrap_or(200)
        .max(1) as i32;
    let results = json.get("results")?.as_array()?;
    let mut fluid_outputs = Vec::new();
    let mut item_outputs = Vec::new();
    for r in results {
        let Some(id) = r.get("id").and_then(Value::as_str) else {
            continue;
        };
        if let Some(amt) = r.get("amount").and_then(Value::as_i64) {
            fluid_outputs.push((id.to_owned(), amt as i32));
        } else {
            let count = r.get("count").and_then(Value::as_u64).unwrap_or(1) as u32;
            let chance = r.get("chance").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            item_outputs.push(FermentingItemOut {
                id: id.to_owned(),
                count,
                chance,
            });
        }
    }
    if fluid_outputs.is_empty() && item_outputs.is_empty() {
        return None;
    }
    Some(FermentingRule {
        item_ingredients,
        fluid_inputs,
        heat,
        processing_time,
        fluid_outputs,
        item_outputs,
    })
}

pub fn parse_tool_transform_recipe(json: &Value) -> Option<ToolTransformRule> {
    let ing = json.get("ingredients")?.as_array()?.first()?.clone();
    let res = json.get("results")?.as_array()?.first()?.clone();
    Some(ToolTransformRule {
        ingredient: ing,
        result_json: res.to_string(),
    })
}

pub fn parse_mold_recipe(json: &Value) -> Option<MoldRecipeRule> {
    let mold = json.get("mold")?.as_str()?.to_owned();
    let ings = json.get("ingredients")?.as_array()?;
    let mut item_ingredients = Vec::new();
    let mut fluid_inputs = Vec::new();
    for ing in ings {
        if let Some(f) = parse_fluid_ingredient(ing) {
            fluid_inputs.push(f);
        } else {
            item_ingredients.push(ing.clone());
        }
    }
    let heat = HeatLevel::from_recipe_str(json.get("heat_requirement").and_then(Value::as_str));
    let results = json.get("results")?.as_array()?;
    let mut fluid_outputs = Vec::new();
    let mut item_outputs = Vec::new();
    for r in results {
        let Some(id) = r.get("id").and_then(Value::as_str) else {
            continue;
        };
        if let Some(amt) = r.get("amount").and_then(Value::as_i64) {
            fluid_outputs.push((id.to_owned(), amt as i32));
        } else {
            let count = r.get("count").and_then(Value::as_u64).unwrap_or(1) as u32;
            item_outputs.push((id.to_owned(), count));
        }
    }
    Some(MoldRecipeRule {
        mold,
        item_ingredients,
        fluid_inputs,
        heat,
        fluid_outputs,
        item_outputs,
    })
}

pub fn match_distillation<'a>(
    rules: &'a [DistillationRule],
    fluid_id: &str,
    heat: HeatLevel,
    fluid_in_tag: impl Fn(&str, &str) -> bool,
) -> Option<&'a DistillationRule> {
    // Prefer highest matching heat requirement first (e.g. superheated over heated).
    let mut best: Option<&DistillationRule> = None;
    for rule in rules {
        if !heat.meets(rule.heat) {
            continue;
        }
        let matches = if rule.input.is_tag {
            fluid_in_tag(fluid_id, &rule.input.fluid_or_tag)
        } else {
            fluid_id == rule.input.fluid_or_tag
        };
        if matches && best.is_none_or(|b| rule.heat > b.heat) {
            best = Some(rule);
        }
    }
    best
}

pub fn vanilla_dye_color(item_id: &str) -> Option<&'static str> {
    let color = item_id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    const COLORS: [&str; 16] = [
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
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
    use mod_api::serde_json::json;

    #[test]
    fn oil_scanner_is_deterministic_and_depletes() {
        let a = OilDeposit::sample_chunk(4, 8);
        let b = OilDeposit::sample_chunk(5, 9);
        assert_eq!(a, b);
        let dep = OilDeposit::Low(20_000);
        assert_eq!(dep.remaining_mb(5_000), Some(15_000));
        assert_eq!(dep.remaining_mb(25_000), Some(0));
        assert_eq!(OilDeposit::Infinite.remaining_mb(999_999), None);
    }

    #[test]
    fn unlit_burners_and_campfires_do_not_heat() {
        assert_eq!(
            resolve_heat_level("create:blaze_burner", Some("none"), None),
            HeatLevel::None
        );
        assert_eq!(
            resolve_heat_level("create:blaze_burner", Some("smouldering"), None),
            HeatLevel::None
        );
        assert_eq!(
            resolve_heat_level("create:blaze_burner", Some("kindled"), None),
            HeatLevel::Heated
        );
        assert_eq!(
            resolve_heat_level("create:blaze_burner", Some("seething"), None),
            HeatLevel::Superheated
        );
        assert_eq!(
            resolve_heat_level("minecraft:campfire", None, Some("false")),
            HeatLevel::None
        );
        assert_eq!(
            resolve_heat_level("minecraft:campfire", None, Some("true")),
            HeatLevel::Heated
        );
        assert_eq!(
            resolve_heat_level("createdieselgenerators:burner", Some("none"), Some("false")),
            HeatLevel::None
        );
        assert_eq!(
            resolve_heat_level("createdieselgenerators:burner", Some("kindled"), Some("true")),
            HeatLevel::Heated
        );
    }

    #[test]
    fn distillation_recipes_produce_both_diesel_and_gasoline() {
        let heated_json = json!({
            "type": "createdieselgenerators:distillation",
            "ingredients": [{ "type": "fluid_tag", "fluid_tag": "c:crude_oil", "amount": 100 }],
            "heat_requirement": "heated",
            "processing_time": 60,
            "results": [
                { "id": "createdieselgenerators:diesel", "amount": 50 },
                { "id": "createdieselgenerators:gasoline", "amount": 50 }
            ]
        });
        let super_json = json!({
            "type": "createdieselgenerators:distillation",
            "ingredients": [{ "type": "fluid_tag", "fluid_tag": "c:crude_oil", "amount": 100 }],
            "heat_requirement": "superheated",
            "processing_time": 40,
            "results": [
                { "id": "createdieselgenerators:diesel", "amount": 75 },
                { "id": "createdieselgenerators:gasoline", "amount": 75 }
            ]
        });
        let rules = vec![
            parse_distillation_recipe(&heated_json).unwrap(),
            parse_distillation_recipe(&super_json).unwrap(),
        ];
        let is_crude = |f: &str, t: &str| f == "createdieselgenerators:crude_oil" && t == "c:crude_oil";
        assert!(match_distillation(&rules, "createdieselgenerators:crude_oil", HeatLevel::None, is_crude).is_none());
        let h = match_distillation(&rules, "createdieselgenerators:crude_oil", HeatLevel::Heated, is_crude).unwrap();
        assert_eq!(h.outputs.len(), 2);
        assert_eq!(h.outputs[0], ("createdieselgenerators:diesel".into(), 50));
        assert_eq!(h.outputs[1], ("createdieselgenerators:gasoline".into(), 50));
        let s = match_distillation(&rules, "createdieselgenerators:crude_oil", HeatLevel::Superheated, is_crude).unwrap();
        assert_eq!(s.processing_time, 40);
        assert_eq!(s.outputs[1].1, 75);
    }

    #[test]
    fn parses_bulk_fermenting_hammering_wire_cutting_and_mold_recipes() {
        let ferm = json!({
            "type": "createdieselgenerators:bulk_fermenting",
            "ingredients": ["#createdieselgenerators:fermentable", "minecraft:bone_meal"],
            "processing_time": 400,
            "results": [{ "id": "createdieselgenerators:ethanol", "amount": 400 }]
        });
        let fr = parse_fermenting_recipe(&ferm).unwrap();
        assert_eq!(fr.item_ingredients.len(), 2);
        assert_eq!(fr.fluid_outputs, vec![("createdieselgenerators:ethanol".into(), 400)]);

        let hammer = json!({
            "type": "createdieselgenerators:hammering",
            "ingredients": ["#c:ingots/iron"],
            "results": [{ "id": "create:iron_sheet" }]
        });
        assert!(parse_tool_transform_recipe(&hammer).is_some());

        let mold = json!({
            "type": "createdieselgenerators:compression_molding",
            "ingredients": ["createdieselgenerators:wood_chip"],
            "mold": "createdieselgenerators:bowl",
            "results": [{ "id": "minecraft:bowl" }]
        });
        let mr = parse_mold_recipe(&mold).unwrap();
        assert_eq!(mr.mold, "createdieselgenerators:bowl");
        assert_eq!(mr.item_outputs, vec![("minecraft:bowl".into(), 1)]);
    }
}
