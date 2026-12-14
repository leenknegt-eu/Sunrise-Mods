//! Loot: assembling sandwiches out of loot entries (J/common/loot/*), and the chest
//! injections.
//!
//! The sandwich loot tables are data. Their entries are rolled by
//! [`SetSandwichContents`], which reads the nested tables from the snapshot the
//! `loot_table_load` hook keeps of every loaded table.

use mod_api::serde_json::{Map, Value};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

pub const SET_SANDWICH_CONTENTS: &str = "someassemblyrequired:set_sandwich_contents";
pub const SMELT_MATCHING_ITEM: &str = "someassemblyrequired:smelt_matching_item";
pub const SANDWICH_FROM_BLOCK: &str = "someassemblyrequired:sandwich_from_block";
pub const SANDWICH_LOOT_ENABLED: &str = "someassemblyrequired:sandwich_loot_enabled";

/// The deepest a sandwich may nest other tables.
const MAX_DEPTH: usize = 16;

static TABLES: LazyLock<RwLock<HashMap<String, Value>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Keep the table a load read, for the functions that roll nested tables: any table, as a
/// data pack may point a sandwich table at its own.
pub fn capture_table(id: &str, table: &Value) {
    if let Ok(mut tables) = TABLES.write() {
        tables.insert(id.to_owned(), table.clone());
    }
}

/// Register the loot types and the chest modifier.
pub fn register(registrar: &mut dyn Registrar) {
    if let Ok(id) = Identifier::parse(SET_SANDWICH_CONTENTS) {
        registrar.register_loot_function_type(&id, SetSandwichContentsCodec);
    }
    if let Ok(id) = Identifier::parse(SANDWICH_FROM_BLOCK) {
        registrar.register_loot_function_type(&id, SandwichFromBlockCodec);
    }
    if let Ok(id) = Identifier::parse(SANDWICH_LOOT_ENABLED) {
        registrar.register_loot_condition_type(&id, SandwichLootEnabledCodec);
    }
    registrar.register_global_loot_modifier_serializer("roll_loot_table", RollLootTableSerializer);
}

// ---------------------------------------------------------------- the sandwich function

pub struct SetSandwichContentsCodec;

impl ModLootFunctionCodec for SetSandwichContentsCodec {
    fn decode(&self, data: &Value) -> Result<std::sync::Arc<dyn ModLootFunction>, String> {
        let entries = data
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| "entries must be a list".to_owned())?;
        Ok(std::sync::Arc::new(SetSandwichContents { entries }))
    }
}

pub struct SetSandwichContents {
    entries: Vec<Value>,
}

impl SetSandwichContents {
    /// The layers the entries build: every entry expands (a list of bread, filling and
    /// bread is three layers), each stack of a count becoming that many layers.
    fn roll(&self, context: &mut dyn LootTypeContext) -> Result<Vec<Tag>, String> {
        let mut ingredients = Vec::new();
        expand_entries(&self.entries, context, &mut ingredients, 0)?;
        Ok(layers_of(&ingredients))
    }
}

impl ModLootFunction for SetSandwichContents {
    fn apply(
        &self,
        stack: &mut LootStackEditor<'_>,
        context: &mut dyn LootTypeContext,
    ) -> Result<(), String> {
        let layers = self.roll(context)?;
        stack
            .push_component(crate::ids::SANDWICH_CONTENTS, Tag::List(layers))
            .map_err(|error| error.to_string())
    }
}

/// One rolled ingredient, over a layer's item NBT.
#[derive(Clone, Debug, PartialEq)]
pub struct Ingredient {
    pub id: String,
    pub count: i32,
    pub components: Vec<(String, Option<Tag>)>,
    pub potion: Option<String>,
    pub stew: Vec<(String, i32)>,
}

impl Ingredient {
    fn of(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            count: 1,
            components: Vec::new(),
            potion: None,
            stew: Vec::new(),
        }
    }
}

/// A layer's saved item NBT: id, count 1 and its component patch.
pub fn layer_tag(ingredient: &Ingredient) -> Tag {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(ingredient.id.as_str().into()));
    nbt.insert("count".into(), Tag::Int(1));
    let mut components = Compound::new();
    for (id, value) in &ingredient.components {
        if let Some(value) = value {
            components.insert(id.as_str().into(), value.clone());
        }
    }
    if let Some(potion) = &ingredient.potion {
        components.insert(
            "minecraft:potion_contents".into(),
            Tag::Compound(Compound::from_iter([(
                "potion".into(),
                Tag::String(potion.as_str().into()),
            )])),
        );
    }
    if !ingredient.stew.is_empty() {
        components.insert(
            "minecraft:suspicious_stew_effects".into(),
            Tag::List(
                ingredient
                    .stew
                    .iter()
                    .map(|(id, duration)| {
                        Tag::Compound(Compound::from_iter([
                            ("id".into(), Tag::String(id.as_str().into())),
                            ("duration".into(), Tag::Int(*duration)),
                        ]))
                    })
                    .collect(),
            ),
        );
    }
    if !components.is_empty() {
        nbt.insert("components".into(), Tag::Compound(components));
    }
    Tag::Compound(nbt)
}

// ---------------------------------------------------------------- the entry evaluator

fn object(value: &Value) -> Option<&Map<String, Value>> {
    value.as_object()
}

fn string_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    object(value)?.get(key)?.as_str()
}

/// An entry's condition: 26.3's single `condition`, or pre-26.3 `conditions`.
fn entry_condition(entry: &Value) -> Option<&Value> {
    let object = object(entry)?;
    object.get("condition").or_else(|| object.get("conditions"))
}

/// An entry's modifier: 26.3's single `modifier`, or pre-26.3 `functions`.
fn entry_modifier(entry: &Value) -> Option<&Value> {
    let object = object(entry)?;
    object.get("modifier").or_else(|| object.get("functions"))
}

/// One number provider: a number, or `minecraft:uniform`/`constant`.
fn number(value: Option<&Value>, context: &mut dyn LootTypeContext) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        value => match string_field(value, "type") {
            Some("minecraft:uniform") | Some("uniform") => {
                let min = number(object(value)?.get("min"), context)?;
                let max = number(object(value)?.get("max"), context)?;
                if max <= min {
                    return Some(min);
                }
                Some(min + context.random().next_double() * (max - min))
            }
            Some("minecraft:constant") | Some("constant") => {
                number(object(value)?.get("value"), context)
            }
            _ => None,
        },
    }
}

fn int_provider(value: Option<&Value>, context: &mut dyn LootTypeContext) -> Option<i32> {
    match value? {
        Value::Number(number) => number
            .as_i64()
            .map(|value| value as i32)
            .or_else(|| number.as_f64().map(|value| value as i32)),
        value => match string_field(value, "type") {
            Some("minecraft:uniform") | Some("uniform") => {
                let min = number(object(value)?.get("min"), context)? as i32;
                let max = number(object(value)?.get("max"), context)? as i32;
                if max <= min {
                    return Some(min);
                }
                Some(context.random().next_int_range(min, max + 1))
            }
            _ => number(Some(value), context).map(|value| value as i32),
        },
    }
}

fn condition_holds(condition: &Value, context: &mut dyn LootTypeContext) -> bool {
    // 26.3 spells it `type`; pre-26.3 data used `condition`.
    let Some(kind) =
        string_field(condition, "type").or_else(|| string_field(condition, "condition"))
    else {
        return false;
    };
    match kind {
        "minecraft:random_chance" => {
            let chance = object(condition)
                .and_then(|object| object.get("chance"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32;
            context.random().next_float() < chance
        }
        "minecraft:survives_explosion" => true,
        "minecraft:inverted" => object(condition)
            .and_then(|object| object.get("term"))
            .is_none_or(|term| !condition_holds(term, context)),
        "minecraft:all_of" => object(condition)
            .and_then(|object| object.get("terms"))
            .and_then(Value::as_array)
            .is_none_or(|terms| terms.iter().all(|term| condition_holds(term, context))),
        "minecraft:any_of" => object(condition)
            .and_then(|object| object.get("terms"))
            .and_then(Value::as_array)
            .is_some_and(|terms| terms.iter().any(|term| condition_holds(term, context))),
        _ => {
            log::warn!("someassemblyrequired: unknown loot condition {kind}");
            false
        }
    }
}

fn conditions_hold(conditions: Option<&Value>, context: &mut dyn LootTypeContext) -> bool {
    match conditions {
        None => true,
        Some(Value::Array(list)) => list
            .iter()
            .all(|condition| condition_holds(condition, context)),
        Some(condition) => condition_holds(condition, context),
    }
}

fn entry_weight(entry: &Value, luck: f32) -> i32 {
    let weight = object(entry)
        .and_then(|object| object.get("weight"))
        .and_then(Value::as_i64)
        .unwrap_or(1) as i32;
    let quality = object(entry)
        .and_then(|object| object.get("quality"))
        .and_then(Value::as_i64)
        .unwrap_or(0) as f32;
    (weight as f32 + quality * luck).floor().max(0.0) as i32
}

/// Roll one entry list: conditions first, then a weighted choice.
fn roll_entries(
    entries: &[Value],
    context: &mut dyn LootTypeContext,
    out: &mut Vec<Ingredient>,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("loot tables nest too deep".to_owned());
    }
    let luck = context.params().luck();
    let mut candidates = Vec::new();
    let mut total = 0;
    for entry in entries {
        let conditions = object(entry).and_then(|object| object.get("conditions"));
        if !conditions_hold(conditions, context) {
            continue;
        }
        let weight = entry_weight(entry, luck);
        if weight > 0 {
            total += weight;
            candidates.push((weight, entry));
        }
    }
    if total <= 0 {
        return Ok(());
    }
    let mut choice = context.random().next_int_bound(total);
    for (weight, entry) in candidates {
        if choice < weight {
            return roll_entry(entry, context, out, depth);
        }
        choice -= weight;
    }
    Ok(())
}

/// Expand an entry list as `LootPoolEntryContainer.expand`: every entry runs, in order,
/// after its own conditions (the weights only choose an entry in a pool roll). This is
/// what `SetSandwichContentsFunction` does with its entries, so a list of bread, filling
/// and bread builds all three layers.
fn expand_entries(
    entries: &[Value],
    context: &mut dyn LootTypeContext,
    out: &mut Vec<Ingredient>,
    depth: usize,
) -> Result<(), String> {
    for entry in entries {
        let conditions = object(entry).and_then(|object| object.get("conditions"));
        if !conditions_hold(conditions, context) {
            continue;
        }
        if let Some(condition) = object(entry).and_then(|object| object.get("condition"))
            && !condition_holds(condition, context)
        {
            continue;
        }
        roll_entry(entry, context, out, depth)?;
    }
    Ok(())
}

/// A rolled ingredient list as sandwich layers: a stack of `count` becomes `count` layers.
fn layers_of(ingredients: &[Ingredient]) -> Vec<Tag> {
    let mut layers = Vec::new();
    for ingredient in ingredients {
        for _ in 0..ingredient.count.max(0) {
            layers.push(layer_tag(ingredient));
        }
    }
    layers
}

fn roll_entry(
    entry: &Value,
    context: &mut dyn LootTypeContext,
    out: &mut Vec<Ingredient>,
    depth: usize,
) -> Result<(), String> {
    let kind = string_field(entry, "type").unwrap_or("minecraft:empty");
    let mut rolled = Vec::new();
    match kind {
        "minecraft:item" => {
            let name = string_field(entry, "name").ok_or("item entry without a name")?;
            rolled.push(Ingredient::of(name));
        }
        "minecraft:loot_table" => {
            let id = string_field(entry, "value").ok_or("loot table entry without a value")?;
            roll_table(id, context, &mut rolled, depth + 1)?;
        }
        "minecraft:alternatives" => {
            let children = object(entry)
                .and_then(|object| object.get("children"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for child in &children {
                if conditions_hold(entry_condition(child), context) {
                    return roll_entry(child, context, out, depth);
                }
            }
        }
        "minecraft:empty" => {}
        "someassemblyrequired:optional_item" => {
            // Converted at build time; kept for a hand-written table.
            let loading = object(entry)
                .and_then(|object| object.get("loading_conditions"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let loaded = loading.iter().all(|condition| {
                string_field(condition, "type") == Some("neoforge:mod_loaded")
                    && string_field(condition, "modid").is_some_and(crate::ingredients::mod_loaded)
            });
            if loaded && let Some(item) = string_field(entry, "item") {
                rolled.push(Ingredient::of(item));
            }
        }
        other => {
            log::warn!("someassemblyrequired: unknown loot entry type {other}");
        }
    }
    if let Some(modifier) = entry_modifier(entry) {
        for ingredient in &mut rolled {
            apply_function(modifier, ingredient, context, depth)?;
        }
    }
    out.extend(rolled);
    Ok(())
}

fn roll_table(
    id: &str,
    context: &mut dyn LootTypeContext,
    out: &mut Vec<Ingredient>,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("loot tables nest too deep".to_owned());
    }
    let table = TABLES
        .read()
        .map_err(|_| "loot tables unavailable".to_owned())?
        .get(id)
        .cloned();
    // A missing table rolls nothing (vanilla's LootTable.EMPTY).
    let Some(table) = table else {
        return Ok(());
    };
    let Some(pools) = object(&table)
        .and_then(|object| object.get("pools"))
        .and_then(Value::as_array)
    else {
        return Ok(());
    };
    let pools = pools.clone();
    for pool in &pools {
        let conditions = object(pool)
            .and_then(|object| object.get("condition").or_else(|| object.get("conditions")));
        if !conditions_hold(conditions, context) {
            continue;
        }
        let rolls =
            int_provider(object(pool).and_then(|object| object.get("rolls")), context).unwrap_or(1);
        let bonus = int_provider(
            object(pool).and_then(|object| object.get("bonus_rolls")),
            context,
        )
        .unwrap_or(0);
        let entries = object(pool)
            .and_then(|object| object.get("entries"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let pool_modifier = object(pool)
            .and_then(|object| object.get("modifier").or_else(|| object.get("functions")));
        for _ in 0..(rolls + bonus).max(0) {
            let mut rolled = Vec::new();
            roll_entries(&entries, context, &mut rolled, depth + 1)?;
            if let Some(modifier) = pool_modifier {
                for ingredient in &mut rolled {
                    apply_function(modifier, ingredient, context, depth)?;
                }
            }
            out.extend(rolled);
        }
    }
    Ok(())
}

fn apply_function(
    function: &Value,
    ingredient: &mut Ingredient,
    context: &mut dyn LootTypeContext,
    depth: usize,
) -> Result<(), String> {
    let kind = string_field(function, "type")
        .or_else(|| string_field(function, "function"))
        .unwrap_or_default();
    match kind {
        "minecraft:sequence" => {
            if let Some(functions) = object(function)
                .and_then(|object| object.get("functions"))
                .and_then(Value::as_array)
            {
                for nested in functions.clone() {
                    apply_function(&nested, ingredient, context, depth)?;
                }
            }
        }
        "minecraft:set_count" => {
            let count = int_provider(
                object(function).and_then(|object| object.get("count")),
                context,
            )
            .unwrap_or(1);
            ingredient.count = count;
        }
        "minecraft:set_potion" => {
            if let Some(id) = string_field(function, "id") {
                ingredient.potion = Some(id.to_owned());
            }
        }
        "minecraft:set_stew_effect" => {
            // Vanilla picks one effect entry at random for the stew.
            if let Some(effects) = object(function)
                .and_then(|object| object.get("effects"))
                .and_then(Value::as_array)
                && !effects.is_empty()
            {
                let index = context.random().next_int_bound(effects.len() as i32) as usize;
                let effect = &effects[index];
                if let Some(id) = string_field(effect, "type") {
                    let duration = int_provider(
                        object(effect).and_then(|object| object.get("duration")),
                        context,
                    )
                    .unwrap_or(0);
                    ingredient
                        .stew
                        .push((id.to_owned(), stew_duration(id, duration)));
                }
            }
        }
        "minecraft:furnace_smelt" | SMELT_MATCHING_ITEM => {
            let required = object(function)
                .and_then(|object| object.get("item"))
                .and_then(Value::as_str);
            if required.is_none_or(|item| item == ingredient.id)
                && let Some((id, count)) = smelting_result(&ingredient.id)
            {
                ingredient.id = id;
                ingredient.count *= count;
            }
        }
        SET_SANDWICH_CONTENTS => {
            let entries = object(function)
                .and_then(|object| object.get("entries"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut inner = Vec::new();
            expand_entries(&entries, context, &mut inner, depth + 1)?;
            let layers = layers_of(&inner);
            ingredient.components.push((
                crate::ids::SANDWICH_CONTENTS.to_owned(),
                Some(Tag::List(layers)),
            ));
        }
        other => {
            log::warn!("someassemblyrequired: unknown loot function {other}");
        }
    }
    Ok(())
}

/// The effect ids that are instantaneous, so their stew duration is not in seconds.
pub const INSTANT_EFFECTS: &[&str] = &[
    "minecraft:instant_health",
    "minecraft:instant_damage",
    "minecraft:saturation",
];

/// `SetStewEffectFunction`: the duration is seconds × 20 ticks, except for an
/// instantaneous effect, whose duration is used as is.
pub fn stew_duration(effect: &str, duration: i32) -> i32 {
    if INSTANT_EFFECTS.contains(&effect) {
        duration
    } else {
        duration.saturating_mul(20)
    }
}

/// The smelting result of `item` from the mod's own smelting recipes.
fn smelting_result(item: &str) -> Option<(String, i32)> {
    static RESULTS: LazyLock<HashMap<String, (String, i32)>> = LazyLock::new(|| {
        let mut results = HashMap::new();
        for text in crate::recipe_files::SMELTING {
            let Ok(value) = mod_api::serde_json::from_str::<Value>(text) else {
                continue;
            };
            let input = object(&value)
                .and_then(|object| object.get("ingredient"))
                .and_then(|ingredient| {
                    ingredient
                        .get("item")
                        .and_then(Value::as_str)
                        .or_else(|| ingredient.as_str())
                });
            let result = object(&value).and_then(|object| object.get("result"));
            let output = result
                .and_then(|result| result.get("id"))
                .and_then(Value::as_str);
            let count = result
                .and_then(|result| result.get("count"))
                .and_then(Value::as_i64)
                .unwrap_or(1) as i32;
            if let (Some(input), Some(output)) = (input, output) {
                results.insert(input.to_owned(), (output.to_owned(), count));
            }
        }
        results
    });
    RESULTS.get(item).cloned()
}

// ---------------------------------------------------------------- the chest modifier

pub struct RollLootTableSerializer;

impl GlobalLootModifierSerializer for RollLootTableSerializer {
    fn decode(
        &self,
        data: &Value,
        _load: &dyn DataLoadContext,
    ) -> Result<std::sync::Arc<dyn GlobalLootModifier>, LootModifierError> {
        let target = string_field(data, "target")
            .ok_or_else(|| LootModifierError::new("target", "a loot table id is required"))?;
        let table = string_field(data, "loot_table")
            .ok_or_else(|| LootModifierError::new("loot_table", "a loot table id is required"))?;
        let target = Identifier::parse(target)
            .map_err(|error| LootModifierError::new("target", error.to_string()))?;
        let table = Identifier::parse(table)
            .map_err(|error| LootModifierError::new("loot_table", error.to_string()))?;
        Ok(std::sync::Arc::new(RollLootTable { target, table }))
    }
}

/// J's `RollLootTableModifier`: roll one table into the generated loot.
pub struct RollLootTable {
    pub target: Identifier,
    pub table: Identifier,
}

impl GlobalLootModifier for RollLootTable {
    fn apply(
        &self,
        context: &mut dyn LootModifierContext,
        generated: &mut LootList<'_>,
    ) -> Result<(), LootModifierError> {
        if context.params().queried_table_id() != self.target.as_str() {
            return Ok(());
        }
        if !crate::config::values().generate_chest_loot {
            return Ok(());
        }
        context.append_raw(&self.table, generated)
    }
}

// ---------------------------------------------------------------- the config condition

/// J's `SandwichLootEnabledCondition`: whether chest sandwiches are generated.
pub struct SandwichLootEnabledCodec;

impl ModLootConditionCodec for SandwichLootEnabledCodec {
    fn decode(&self, _data: &Value) -> Result<std::sync::Arc<dyn ModLootCondition>, String> {
        Ok(std::sync::Arc::new(SandwichLootEnabled))
    }
}

pub struct SandwichLootEnabled;

impl ModLootCondition for SandwichLootEnabled {
    fn test(&self, _context: &mut dyn LootTypeContext) -> Result<bool, String> {
        Ok(crate::config::values().generate_chest_loot)
    }
}

// ---------------------------------------------------------------- the block function

/// `SandwichBlock.getDrops`: the sandwich block drops its contents as one sandwich item,
/// read from the block entity in the loot parameters.
pub struct SandwichFromBlockCodec;

impl ModLootFunctionCodec for SandwichFromBlockCodec {
    fn decode(&self, _data: &Value) -> Result<std::sync::Arc<dyn ModLootFunction>, String> {
        Ok(std::sync::Arc::new(SandwichFromBlock))
    }
}

pub struct SandwichFromBlock;

impl ModLootFunction for SandwichFromBlock {
    fn referenced_context_params(&self) -> Vec<Identifier> {
        Identifier::parse("minecraft:block_entity")
            .into_iter()
            .collect()
    }

    fn apply(
        &self,
        stack: &mut LootStackEditor<'_>,
        context: &mut dyn LootTypeContext,
    ) -> Result<(), String> {
        let Some(block_entity) = context.params().block_entity() else {
            return Ok(());
        };
        let Tag::Compound(compound) = block_entity else {
            return Ok(());
        };
        let sandwich =
            compound
                .get(&"Sandwich".into())
                .or_else(|| match compound.get(&"data".into()) {
                    Some(Tag::Compound(data)) => data.get(&"Sandwich".into()),
                    _ => None,
                });
        let Some(sandwich @ Tag::List(_)) = sandwich else {
            return Ok(());
        };
        stack
            .push_component(crate::ids::SANDWICH_CONTENTS, sandwich.clone())
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoTags;

    impl Tags for NoTags {}

    /// A loot context with a seeded random and no tags or parameters.
    struct TestLootContext {
        random: LegacyRandomSource,
        tags: NoTags,
    }

    impl TestLootContext {
        fn new(seed: i64) -> Self {
            Self {
                random: LegacyRandomSource::new(seed),
                tags: NoTags,
            }
        }
    }

    impl LootTypeContext for TestLootContext {
        fn params(&self) -> LootParamsView<'_> {
            LootParamsView::new(mod_api::__private::LootParamsParts::default(), |_| {
                Err(TextFormError::Unavailable)
            })
        }

        fn tags(&self) -> &dyn Tags {
            &self.tags
        }

        fn random(&mut self) -> &mut dyn RandomSource {
            &mut self.random
        }
    }

    #[test]
    fn a_functions_entries_all_expand_while_a_pool_rolls_one() {
        let entries = [
            mod_api::serde_json::json!({"type": "minecraft:item", "name": "minecraft:bread"}),
            mod_api::serde_json::json!({"type": "minecraft:item", "name": "minecraft:apple"}),
            mod_api::serde_json::json!({"type": "minecraft:item", "name": "minecraft:bread"}),
        ];
        let mut context = TestLootContext::new(1);
        let mut expanded = Vec::new();
        expand_entries(&entries, &mut context, &mut expanded, 0).unwrap();
        assert_eq!(expanded.len(), 3);
        assert_eq!(expanded[1].id, "minecraft:apple");
        // A pool roll picks one weighted entry instead.
        let mut rolled = Vec::new();
        roll_entries(&entries, &mut context, &mut rolled, 0).unwrap();
        assert_eq!(rolled.len(), 1);
    }

    #[test]
    fn a_shipped_chest_sandwich_gets_all_three_layers() {
        let table: Value = mod_api::serde_json::from_str(include_str!(
            "../data/someassemblyrequired/loot_table/inject/chests/abandoned_mineshaft.json"
        ))
        .unwrap();
        let entries = table["pools"][0]["entries"][0]["modifier"]["entries"]
            .as_array()
            .expect("the shipped sandwich entries");
        let function = SetSandwichContents {
            entries: entries.clone(),
        };
        let mut context = TestLootContext::new(0);
        let layers = function.roll(&mut context).unwrap();
        assert_eq!(layers.len(), 3);
        assert_eq!(layer_id(&layers[0]), "someassemblyrequired:bread_slice");
        assert_eq!(layer_id(&layers[1]), "minecraft:potion");
        assert_eq!(layer_id(&layers[2]), "someassemblyrequired:bread_slice");
    }

    fn layer_id(layer: &Tag) -> String {
        match layer {
            Tag::Compound(nbt) => match nbt.get(&"id".into()) {
                Some(Tag::String(id)) => id.to_string_lossy(),
                _ => String::new(),
            },
            _ => String::new(),
        }
    }

    #[test]
    fn a_stew_function_sets_one_random_effect() {
        let function = mod_api::serde_json::json!({
            "type": "minecraft:set_stew_effect",
            "effects": [
                {"type": "minecraft:jump_boost", "duration": 9},
                {"type": "minecraft:weakness", "duration": 7},
                {"type": "minecraft:poison", "duration": 12}
            ]
        });
        let mut context = TestLootContext::new(0);
        let mut ingredient = Ingredient::of("minecraft:suspicious_stew");
        apply_function(&function, &mut ingredient, &mut context, 0).unwrap();
        // Vanilla picks one entry; the duration is seconds × 20 for these effects.
        assert_eq!(ingredient.stew.len(), 1);
        assert!([180, 140, 240].contains(&ingredient.stew[0].1));
    }

    #[test]
    fn a_layer_is_bread_shaped_item_nbt() {
        let layer = layer_tag(&Ingredient::of("minecraft:bread"));
        let Tag::Compound(nbt) = layer else {
            panic!("compound")
        };
        assert_eq!(
            nbt.get(&"id".into()),
            Some(&Tag::String("minecraft:bread".into()))
        );
        assert_eq!(nbt.get(&"count".into()), Some(&Tag::Int(1)));
    }

    #[test]
    fn a_potion_layer_carries_its_potion() {
        let mut ingredient = Ingredient::of("minecraft:potion");
        ingredient.potion = Some("minecraft:night_vision".into());
        let Tag::Compound(nbt) = layer_tag(&ingredient) else {
            panic!("compound")
        };
        let Some(Tag::Compound(components)) = nbt.get(&"components".into()) else {
            panic!("components")
        };
        assert!(components.contains_key(&"minecraft:potion_contents".into()));
    }

    #[test]
    fn smelting_reads_the_shipped_recipes() {
        assert_eq!(
            smelting_result("someassemblyrequired:bread_slice"),
            Some(("someassemblyrequired:toasted_bread_slice".to_owned(), 1))
        );
        assert_eq!(
            smelting_result("someassemblyrequired:raw_burger_bun"),
            Some(("someassemblyrequired:burger_bun".to_owned(), 1))
        );
        assert_eq!(smelting_result("minecraft:dirt"), None);
    }

    #[test]
    fn entries_read_the_modern_and_legacy_spellings() {
        let modern = mod_api::serde_json::json!({
            "type": "minecraft:item", "name": "minecraft:bread",
            "condition": {"type": "minecraft:random_chance", "chance": 0.5},
            "modifier": {"type": "minecraft:set_count", "count": 2}
        });
        assert_eq!(
            entry_condition(&modern)
                .and_then(|c| c.get("type"))
                .and_then(Value::as_str),
            Some("minecraft:random_chance")
        );
        assert_eq!(
            entry_modifier(&modern)
                .and_then(|m| m.get("type"))
                .and_then(Value::as_str),
            Some("minecraft:set_count")
        );
        let legacy = mod_api::serde_json::json!({
            "type": "minecraft:item", "name": "minecraft:bread",
            "conditions": [{"condition": "minecraft:random_chance"}],
            "functions": [{"function": "minecraft:set_count"}]
        });
        assert!(entry_condition(&legacy).is_some());
        assert!(entry_modifier(&legacy).is_some());
    }

    #[test]
    fn stew_durations_are_seconds_to_ticks() {
        assert_eq!(stew_duration("minecraft:night_vision", 7), 140);
        assert_eq!(stew_duration("minecraft:poison", 10), 200);
        // An instantaneous effect keeps its raw duration.
        assert_eq!(stew_duration("minecraft:saturation", 7), 7);
        assert_eq!(stew_duration("minecraft:instant_health", 1), 1);
    }

    #[test]
    fn weights_default_and_scale_with_luck() {
        let plain =
            mod_api::serde_json::json!({"type": "minecraft:item", "name": "minecraft:bread"});
        assert_eq!(entry_weight(&plain, 0.0), 1);
        let weighted = mod_api::serde_json::json!({"weight": 3, "quality": 2});
        assert_eq!(entry_weight(&weighted, 0.0), 3);
        assert_eq!(entry_weight(&weighted, 1.5), 6);
        // Never negative.
        let negative = mod_api::serde_json::json!({"weight": 1, "quality": -10});
        assert_eq!(entry_weight(&negative, 5.0), 0);
    }

    #[test]
    fn a_stew_layer_carries_its_effects() {
        let mut ingredient = Ingredient::of("minecraft:suspicious_stew");
        ingredient.stew.push(("minecraft:poison".into(), 100));
        let Tag::Compound(nbt) = layer_tag(&ingredient) else {
            panic!("compound")
        };
        let Some(Tag::Compound(components)) = nbt.get(&"components".into()) else {
            panic!("components")
        };
        assert!(components.contains_key(&"minecraft:suspicious_stew_effects".into()));
    }
}
