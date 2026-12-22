//! Ingredients (J/common/ingredient/*): the data-driven table of what an item adds to a
//! sandwich, the food it contributes, and what eating it does.
//!
//! The table is read from `data/<namespace>/someassemblyrequired/ingredients/**.json` on the
//! server (a reload listener) and from the copy embedded at build time everywhere else, so a
//! client without the server's data packs still names and draws its sandwiches.

use crate::ids;
use crate::json;
use mod_api::serde_json::Value;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

pub const ADD_ITEM: &str = "someassemblyrequired:block.sandwich.add_item.generic";

/// One possible food effect: the effect instance's NBT and its probability.
#[derive(Clone, Debug, PartialEq)]
pub struct PossibleEffect {
    pub effect: Compound,
    pub probability: f32,
}

/// The food an ingredient contributes (J's `FoodProperties`, in its 1.21 shape).
#[derive(Clone, Debug, PartialEq)]
pub struct FoodValue {
    pub nutrition: i32,
    /// `FoodProperties.saturationModifier`: the sandwich sums these.
    pub saturation_modifier: f32,
    pub can_always_eat: bool,
    pub eat_seconds: f32,
    /// The item stack left when this is eaten, as item NBT.
    pub using_converts_to: Option<Tag>,
    pub effects: Vec<PossibleEffect>,
}

/// One entry of the ingredient table (J's `IngredientProperties`).
#[derive(Clone, Debug, PartialEq)]
pub struct Ingredient {
    pub item: String,
    pub food: Option<FoodValue>,
    pub display_name: Option<Text>,
    pub full_name: Option<Text>,
    /// The display item as item NBT, when it differs from the ingredient.
    pub display_item: Option<Tag>,
    pub sound: Option<String>,
    pub height: i32,
    pub render_as_item: bool,
    pub hidden: bool,
}

impl Ingredient {
    /// The default entry: every field at its codec default.
    pub fn defaults(item: &str) -> Self {
        Self {
            item: item.to_owned(),
            food: None,
            display_name: None,
            full_name: None,
            display_item: None,
            sound: Some(ADD_ITEM.to_owned()),
            height: 1,
            render_as_item: true,
            hidden: false,
        }
    }

    pub fn height(&self) -> i32 {
        self.height.clamp(1, 32)
    }

    pub fn sound(&self) -> &str {
        self.sound.as_deref().unwrap_or(ADD_ITEM)
    }

    /// The short name: `display_name`, else `full_name`, else the stack's hover name.
    pub fn display_name(&self, hover_name: Text) -> Text {
        self.display_name
            .clone()
            .unwrap_or_else(|| self.full_name(hover_name))
    }

    /// The long name: `full_name`, else the stack's hover name.
    pub fn full_name(&self, hover_name: Text) -> Text {
        self.full_name.clone().unwrap_or(hover_name)
    }

    /// The item drawn for this ingredient: `display_item` when set, else the stack.
    pub fn display_item(&self, host: &dyn Host, stack: &ItemStack) -> ItemStack {
        match &self.display_item {
            Some(Tag::Compound(nbt)) => {
                ItemStack::from_nbt(host, nbt).unwrap_or_else(|| stack.clone())
            }
            _ => stack.clone(),
        }
    }
}

/// The whole ingredient table, by item id.
#[derive(Debug, Default)]
pub struct Table {
    entries: HashMap<String, Arc<Ingredient>>,
}

impl Table {
    /// The entry for an item id.
    pub fn entry(&self, item: &str) -> Option<Arc<Ingredient>> {
        self.entries.get(item).cloned()
    }

    /// The entry for a stack's item.
    pub fn of(&self, host: &dyn Host, stack: &ItemStack) -> Option<Arc<Ingredient>> {
        self.entry(stack.item().id(host)?)
    }

    /// The entry for a stack's item, or the default entry.
    pub fn of_or_default(&self, host: &dyn Host, stack: &ItemStack) -> Arc<Ingredient> {
        self.of(host, stack).unwrap_or_else(|| {
            Arc::new(Ingredient::defaults(
                stack.item().id(host).unwrap_or_default(),
            ))
        })
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

static STORE: LazyLock<RwLock<Option<Arc<Table>>>> = LazyLock::new(|| RwLock::new(None));

/// The current table: the one a data load published, or the mod's own files.
pub fn table() -> Arc<Table> {
    if let Some(table) = STORE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
    {
        return table;
    }
    let embedded = Arc::new(parse_table(
        crate::ingredient_files::FILES
            .iter()
            .map(|(path, text)| (*path, text.as_bytes())),
        &mod_loaded,
    ));
    let mut store = STORE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    store.get_or_insert(embedded).clone()
}

/// Replace the table.
pub fn publish(table: Table) {
    let mut store = STORE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *store = Some(Arc::new(table));
}

/// The mods present in this process, for data load conditions.
static LOADED_MODS: LazyLock<RwLock<std::collections::HashSet<String>>> =
    LazyLock::new(|| RwLock::new(std::collections::HashSet::new()));

/// Remember the installed packages, read in the registration context.
pub fn capture_loaded_mods(mods: &LoadedMods) {
    let mut loaded = LOADED_MODS
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    loaded.clear();
    loaded.extend(mods.ids().map(str::to_owned));
}

/// Whether a data file's `neoforge:mod_loaded` condition holds. The mods this
/// port is built around are required, so their upstream ids count as loaded:
/// `farmersdelight` is the Farmer's Delight port and `create` is Create.
pub fn mod_loaded(id: &str) -> bool {
    let loaded = LOADED_MODS
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match id {
        "minecraft" | "someassemblyrequired" => true,
        "farmersdelight" => {
            loaded.contains("farmersdelight") || loaded.contains("ported_farmersdelight")
        }
        other => loaded.contains(other),
    }
}

/// The item's entry, or the default one.
pub fn get(host: &dyn Host, stack: &ItemStack) -> Arc<Ingredient> {
    table().of_or_default(host, stack)
}

/// The sound adding or removing `stack` makes: the ingredient's, and the moist one for a
/// potion (`PotionProperties`).
pub fn sound_of(host: &dyn Host, stack: &ItemStack) -> String {
    if stack.item().id(host).is_some_and(is_potion) {
        return "someassemblyrequired:block.sandwich.add_item.moist".to_owned();
    }
    get(host, stack).sound().to_owned()
}

/// One component of `stack`'s own patch, by id, with no host.
pub fn component_of_id(stack: &ItemStack, id: &str) -> Option<Tag> {
    stack.components()?.as_nbt().get(&id.into()).cloned()
}

/// The display name of the item `id`, falling back to `hover_name`.
pub fn name_of(id: &str, hover_name: Text) -> Text {
    match table().entry(id) {
        Some(ingredient) => ingredient.display_name(hover_name),
        None => hover_name,
    }
}

/// The full name of the item `id`, falling back to `hover_name`.
pub fn full_name_of(id: &str, hover_name: Text) -> Text {
    match table().entry(id) {
        Some(ingredient) => ingredient.full_name(hover_name),
        None => hover_name,
    }
}

// ---------------------------------------------------------------- reading stacks

/// A component of `stack`: its patch value, an explicit removal, or the item's default.
pub fn component_of(host: &dyn Host, stack: &ItemStack, id: &str) -> Option<Tag> {
    if let Some(patch) = stack.components().map(|components| components.as_nbt()) {
        if let Some(value) = patch.get(&id.into()) {
            return Some(value.clone());
        }
        let removed = format!("!{id}");
        if patch.contains_key(&removed.as_str().into()) {
            return None;
        }
    }
    host.item_default_component(stack.item(), id)
}

/// An NBT number as an int, as `NbtOps.getNumberValue` + `Number.intValue` reads it.
fn numeric_int(tag: &Tag) -> Option<i32> {
    Some(match tag {
        Tag::Byte(n) => i32::from(*n),
        Tag::Short(n) => i32::from(*n),
        Tag::Int(n) => *n,
        Tag::Long(n) => *n as i32,
        Tag::Float(n) => f32::from_bits(*n) as i32,
        Tag::Double(n) => f64::from_bits(*n) as i32,
        _ => return None,
    })
}

fn tag_int(tag: Option<Tag>) -> i32 {
    match tag {
        Some(tag) => numeric_int(&tag).unwrap_or(0),
        None => 0,
    }
}

fn tag_float(tag: Option<Tag>) -> f32 {
    match tag {
        Some(Tag::Float(bits)) => f32::from_bits(bits),
        Some(Tag::Double(bits)) => f64::from_bits(bits) as f32,
        Some(tag) => numeric_int(&tag).unwrap_or(0) as f32,
        None => 0.0,
    }
}

fn tag_bool(tag: Option<Tag>) -> bool {
    match tag {
        Some(Tag::Byte(value)) => value != 0,
        Some(Tag::Int(value)) => value != 0,
        Some(Tag::String(text)) => text.to_string_lossy() == "true",
        _ => false,
    }
}

/// The `apply_effects` entries of a stack's `minecraft:consumable`, in order.
pub fn consume_effects(host: &dyn Host, stack: &ItemStack) -> Vec<PossibleEffect> {
    let Some(Tag::Compound(consumable)) = component_of(host, stack, "minecraft:consumable") else {
        return Vec::new();
    };
    let Some(Tag::List(list)) = consumable.get(&"on_consume_effects".into()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in list {
        let Tag::Compound(entry) = entry else {
            continue;
        };
        let kind = match entry.get(&"type".into()) {
            Some(Tag::String(text)) => text.to_string_lossy(),
            _ => continue,
        };
        if kind != "minecraft:apply_effects" && kind != "apply_effects" {
            continue;
        }
        // Absent means certain; an explicit 0 stays never.
        let probability = match entry.get(&"probability".into()) {
            Some(tag) => tag_float(Some(tag.clone())),
            None => 1.0,
        };
        let Some(Tag::List(effects)) = entry.get(&"effects".into()) else {
            continue;
        };
        for effect in effects {
            if let Tag::Compound(effect) = effect {
                out.push(PossibleEffect {
                    effect: effect.clone(),
                    probability,
                });
            }
        }
    }
    out
}

/// `IngredientPropertiesBase.getFood`: the ingredient's own food, else the stack's, else empty.
pub fn food_of(host: &dyn Host, stack: &ItemStack) -> FoodValue {
    if let Some(food) = get(host, stack).food.clone() {
        return food;
    }
    if stack.item().id(host).is_some_and(is_potion) {
        // `PotionProperties.getFood`: no nutrition, all the potion's effects for certain, and
        // a glass bottle comes back.
        return FoodValue {
            nutrition: 0,
            saturation_modifier: 0.0,
            can_always_eat: false,
            eat_seconds: 1.6,
            using_converts_to: Some(Tag::Compound(Compound::from_iter([
                ("id".into(), Tag::String("minecraft:glass_bottle".into())),
                ("count".into(), Tag::Int(1)),
            ]))),
            effects: component_of(host, stack, "minecraft:potion_contents")
                .map(|contents| crate::potions::effects_of(&contents))
                .unwrap_or_default()
                .into_iter()
                .map(|effect| PossibleEffect {
                    effect,
                    probability: 1.0,
                })
                .collect(),
        };
    }
    let nutrition = tag_int(component_of(host, stack, "minecraft:food").and_then(
        |food| match food {
            Tag::Compound(compound) => compound.get(&"nutrition".into()).cloned(),
            _ => None,
        },
    ));
    let saturation = tag_float(
        component_of(host, stack, "minecraft:food").and_then(|food| match food {
            Tag::Compound(compound) => compound.get(&"saturation".into()).cloned(),
            _ => None,
        }),
    );
    let food_tag = component_of(host, stack, "minecraft:food");
    let can_always_eat = match &food_tag {
        Some(Tag::Compound(compound)) => tag_bool(compound.get(&"can_always_eat".into()).cloned()),
        _ => false,
    };
    let eat_seconds = match &food_tag {
        Some(Tag::Compound(compound)) => {
            let seconds = tag_float(compound.get(&"eat_seconds".into()).cloned());
            if seconds == 0.0 { 1.6 } else { seconds }
        }
        _ => 1.6,
    };
    let using_converts_to = match component_of(host, stack, "minecraft:use_remainder") {
        Some(tag) => Some(tag),
        None => host
            .item_crafting_remainder(stack)
            .and_then(|remainder| remainder.to_nbt(host))
            .map(Tag::Compound),
    };
    FoodValue {
        nutrition,
        // The 26.3 food component stores the saturation granted; the 1.21 modifier is half
        // of it per nutrition point.
        saturation_modifier: if nutrition > 0 {
            saturation / (2.0 * nutrition as f32)
        } else {
            0.0
        },
        can_always_eat,
        eat_seconds,
        using_converts_to,
        effects: consume_effects(host, stack),
    }
}

/// Whether `id` is a potion: the one item the table always holds, through J's
/// `PotionProperties` (inserted by `ModIngredients.refresh`).
pub fn is_potion(id: &str) -> bool {
    id == "minecraft:potion"
}

/// `Ingredients.canAddToSandwich`: an edible item, or a non-hidden ingredient.
pub fn can_add_to_sandwich(host: &dyn Host, stack: &ItemStack) -> bool {
    let has_food = component_of(host, stack, "minecraft:food").is_some();
    if stack.item().id(host).is_some_and(is_potion) {
        return true;
    }
    let ingredient = table().of(host, stack);
    has_food || ingredient.is_some_and(|i| !i.hidden)
}

// ---------------------------------------------------------------- the sandwich's food

/// The merged food of a sandwich (`SandwichContents.createFoodProperties`).
#[derive(Clone, Debug, PartialEq)]
pub struct SandwichFood {
    pub nutrition: i32,
    /// `FoodProperties.saturation()`: the saturation eating grants (the sum, over the
    /// layers, of nutrition × modifier × 2).
    pub saturation: f32,
    /// Merged effects, in application order (the bonus effect first).
    pub effects: Vec<PossibleEffect>,
    /// Custom consume-effect entries, in layer order, run after the effects.
    pub custom_effects: Vec<Tag>,
    /// Layers with food value, no effects of their own, and not bread.
    pub unique_ingredients: usize,
}

/// A key for one effect instance, so equal instances merge.
fn effect_identity(effect: &Compound) -> (String, i32, i32, bool, bool, bool) {
    let id = match effect.get(&"id".into()) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        _ => String::new(),
    };
    let duration = tag_int(effect.get(&"duration".into()).cloned());
    let amplifier = tag_int(effect.get(&"amplifier".into()).cloned());
    let ambient = tag_bool(effect.get(&"ambient".into()).cloned());
    let visible = tag_bool(effect.get(&"show_particles".into()).cloned());
    let icon = tag_bool(effect.get(&"show_icon".into()).cloned());
    (id, duration, amplifier, ambient, visible, icon)
}

fn merge_effect(effects: &mut Vec<PossibleEffect>, effect: PossibleEffect) {
    let identity = effect_identity(&effect.effect);
    if let Some(existing) = effects
        .iter_mut()
        .find(|e| effect_identity(&e.effect) == identity)
    {
        existing.probability = 1.0 - (1.0 - existing.probability) * (1.0 - effect.probability);
    } else {
        effects.push(effect);
    }
}

/// The food of a sandwich, with the config-driven bonus effect first, as upstream's
/// `LinkedHashMap` holds it.
pub fn sandwich_food(
    host: &dyn Host,
    items: &[ItemStack],
    is_in_tag: &dyn Fn(ItemKey, &str) -> bool,
) -> SandwichFood {
    let mut nutrition = 0;
    let mut saturation = 0.0;
    let mut unique: Vec<ItemKey> = Vec::new();
    for item in items {
        let food = food_of(host, item);
        nutrition += food.nutrition;
        saturation += 2.0 * food.nutrition as f32 * food.saturation_modifier;
        if food.nutrition > 0
            && food.effects.is_empty()
            && !is_in_tag(item.item(), ids::SANDWICH_BREAD)
            && !unique.contains(&item.item())
        {
            unique.push(item.item());
        }
    }
    let mut effects = Vec::new();
    if let Some(bonus) = bonus_effect(unique.len(), crate::contents::is_burger(is_in_tag, items)) {
        effects.push(bonus);
    }
    for item in items {
        for effect in food_of(host, item).effects {
            merge_effect(&mut effects, effect);
        }
    }
    let mut custom_effects = Vec::new();
    for item in items {
        custom_effects.extend(custom_consume_effects(host, item));
    }
    SandwichFood {
        nutrition,
        saturation,
        effects,
        custom_effects,
        unique_ingredients: unique.len(),
    }
}

/// The consume-effect entries of a stack that are not `apply_effects`: a mod's own
/// kinds, which run through their registered callbacks as they do when the item is eaten
/// (FD's ConsumableItem effects).
pub fn custom_consume_effects(host: &dyn Host, stack: &ItemStack) -> Vec<Tag> {
    let Some(Tag::Compound(consumable)) = component_of(host, stack, "minecraft:consumable") else {
        return Vec::new();
    };
    let Some(Tag::List(entries)) = consumable.get(&"on_consume_effects".into()) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter(|entry| match entry {
            Tag::Compound(entry) => match entry.get(&"type".into()) {
                Some(Tag::String(kind)) => {
                    let kind = kind.to_string_lossy();
                    kind != "minecraft:apply_effects" && kind != "apply_effects"
                }
                _ => false,
            },
            _ => false,
        })
        .cloned()
        .collect()
}

/// `SandwichContents.addBonusEffect`: the configured effect for the unique-ingredient count.
pub fn bonus_effect(unique_ingredients: usize, burger: bool) -> Option<PossibleEffect> {
    let config = crate::config::values();
    let (effect_name, durations) = if burger {
        (&config.burger_effect, &config.burger_effect_durations)
    } else {
        (&config.sandwich_effect, &config.sandwich_effect_durations)
    };
    if durations.is_empty() {
        return None;
    }
    let index = unique_ingredients.min(durations.len() - 1);
    let seconds = durations[index];
    if seconds <= 0 {
        return None;
    }
    Identifier::parse(effect_name).ok()?;
    let effect = Compound::from_iter([
        ("id".into(), Tag::String(effect_name.as_str().into())),
        ("duration".into(), Tag::Int(seconds.saturating_mul(20))),
        ("amplifier".into(), Tag::Int(0)),
    ]);
    Some(PossibleEffect {
        effect,
        probability: 1.0,
    })
}

// ---------------------------------------------------------------- loading

/// Whether a `neoforge:conditions` entry holds here. Unknown condition types are false, as a
/// data file with a condition the game cannot evaluate is not loaded.
fn conditions_hold(value: &Value, loaded: &dyn Fn(&str) -> bool) -> bool {
    match value {
        Value::Array(list) => list.iter().all(|v| conditions_hold(v, loaded)),
        Value::Object(object) => {
            let kind = object
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match kind {
                "neoforge:mod_loaded" => object
                    .get("modid")
                    .and_then(Value::as_str)
                    .is_some_and(loaded),
                "neoforge:not" => object
                    .get("value")
                    .map(|v| !conditions_hold(v, loaded))
                    .unwrap_or(false),
                "neoforge:and" => match object.get("values") {
                    Some(Value::Array(list)) => list.iter().all(|v| conditions_hold(v, loaded)),
                    _ => false,
                },
                "neoforge:or" => match object.get("values") {
                    Some(Value::Array(list)) => list.iter().any(|v| conditions_hold(v, loaded)),
                    _ => false,
                },
                "neoforge:true" => true,
                "neoforge:false" => false,
                _ => false,
            }
        }
        _ => false,
    }
}

/// One entry from its JSON, or the reason it is invalid.
pub fn parse_ingredient(
    value: &Value,
    loaded: &dyn Fn(&str) -> bool,
) -> Result<Option<Ingredient>, String> {
    let object = value.as_object().ok_or("an ingredient is a JSON object")?;
    if let Some(conditions) = object.get("neoforge:conditions")
        && !conditions_hold(conditions, loaded)
    {
        return Ok(None);
    }
    let item = object
        .get("item")
        .and_then(Value::as_str)
        .ok_or("ingredient has no item")?;
    Identifier::parse(item).map_err(|e| format!("invalid item {item}: {e}"))?;
    let mut ingredient = Ingredient::defaults(item);
    if let Some(food) = object.get("food") {
        let food = food.as_object().ok_or("food is an object")?;
        let nutrition = food.get("nutrition").and_then(Value::as_i64).unwrap_or(0) as i32;
        let saturation = food
            .get("saturation")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32;
        let can_always_eat = food
            .get("can_always_eat")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let eat_seconds = food
            .get("eat_seconds")
            .and_then(Value::as_f64)
            .unwrap_or(1.6) as f32;
        let using_converts_to = food.get("using_converts_to").map(json::tag_from_json);
        let mut effects = Vec::new();
        if let Some(Value::Array(list)) = food.get("effects") {
            for entry in list {
                let Some(entry) = entry.as_object() else {
                    continue;
                };
                let effect = entry
                    .get("effect")
                    .map(json::compound_from_json)
                    .unwrap_or_default();
                let probability = entry
                    .get("probability")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0) as f32;
                effects.push(PossibleEffect {
                    effect,
                    probability,
                });
            }
        }
        ingredient.food = Some(FoodValue {
            nutrition,
            saturation_modifier: saturation,
            can_always_eat,
            eat_seconds,
            using_converts_to,
            effects,
        });
    }
    ingredient.display_name = object.get("display_name").map(json::text_from_json);
    ingredient.full_name = object.get("full_name").map(json::text_from_json);
    ingredient.display_item = object.get("display_item").map(json::tag_from_json);
    if let Some(sound) = object.get("sound").and_then(Value::as_str) {
        ingredient.sound = Some(sound.to_owned());
    }
    ingredient.height = object
        .get("height")
        .and_then(Value::as_i64)
        .map(|h| (h as i32).clamp(1, 32))
        .unwrap_or(1);
    ingredient.render_as_item = object
        .get("render_as_item")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    ingredient.hidden = object
        .get("hidden")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(Some(ingredient))
}

/// Register the ingredient reload listener: `data/<namespace>/someassemblyrequired/ingredients/`.
pub fn register_reload_listener(listeners: &mut dyn ServerReloadListeners) {
    let Ok(converter) = FileToIdConverter::json("someassemblyrequired/ingredients") else {
        return;
    };
    let Ok(id) = Identifier::parse("someassemblyrequired:ingredients") else {
        return;
    };
    let _ = listeners.add_listener(id, converter, std::sync::Arc::new(IngredientListener));
}

struct IngredientListener;

impl ServerReloadListener for IngredientListener {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let files: Vec<(String, Vec<u8>)> = context
            .list()
            .filter_map(|id| {
                context
                    .read(id)
                    .map(|bytes| (id.to_string(), bytes.to_vec()))
            })
            .collect();
        let table = parse_table(
            files
                .iter()
                .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
            &mod_loaded,
        );
        Ok(Box::new(move || publish(table)))
    }
}

/// A whole table from `(path, json text)` files. A file that does not parse is skipped, as
/// vanilla's `SimpleJsonResourceReloadListener` logs and skips it.
pub fn parse_table<'a>(
    files: impl Iterator<Item = (&'a str, &'a [u8])>,
    loaded: &dyn Fn(&str) -> bool,
) -> Table {
    let mut table = Table::default();
    for (path, bytes) in files {
        let value: Value = match mod_api::serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(error) => {
                log::warn!("someassemblyrequired: skipping ingredient {path}: {error}");
                continue;
            }
        };
        match parse_ingredient(&value, loaded) {
            Ok(Some(ingredient)) => {
                if table.entries.contains_key(&ingredient.item) {
                    log::error!(
                        "someassemblyrequired: multiple ingredients for item {}",
                        ingredient.item
                    );
                }
                table
                    .entries
                    .insert(ingredient.item.clone(), Arc::new(ingredient));
            }
            Ok(None) => {}
            Err(error) => log::warn!("someassemblyrequired: skipping ingredient {path}: {error}"),
        }
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn loaded_all(_: &str) -> bool {
        true
    }

    #[test]
    fn the_codec_defaults_are_one_height_and_generic_sound() {
        let value = json!({"item": "minecraft:apple"});
        let ingredient = parse_ingredient(&value, &loaded_all).unwrap().unwrap();
        assert_eq!(ingredient.height(), 1);
        assert!(ingredient.render_as_item);
        assert!(!ingredient.hidden);
        assert_eq!(ingredient.sound(), ADD_ITEM);
        assert_eq!(ingredient.food, None);
    }

    #[test]
    fn height_is_clamped_and_flags_read() {
        let value = json!({
            "item": "minecraft:gold_block",
            "height": 99,
            "render_as_item": false,
            "hidden": true
        });
        let ingredient = parse_ingredient(&value, &loaded_all).unwrap().unwrap();
        // intRange(1, 32): an out-of-range value fails the codec upstream; here it clamps.
        assert_eq!(ingredient.height(), 32);
        assert!(!ingredient.render_as_item);
        assert!(ingredient.hidden);
        let low = json!({"item": "minecraft:gold_block", "height": 0});
        assert_eq!(
            parse_ingredient(&low, &loaded_all)
                .unwrap()
                .unwrap()
                .height(),
            1
        );
    }

    #[test]
    fn a_condition_that_does_not_hold_skips_the_entry() {
        let value = json!({
            "neoforge:conditions": [{"type": "neoforge:mod_loaded", "modid": "create"}],
            "item": "create:builders_tea"
        });
        assert!(
            parse_ingredient(&value, &|id| id == "create")
                .unwrap()
                .is_some()
        );
        assert!(parse_ingredient(&value, &|_| false).unwrap().is_none());
        let negated = json!({
            "neoforge:conditions": [
                {"type": "neoforge:not", "value": {"type": "neoforge:mod_loaded", "modid": "farmersdelight"}}
            ],
            "item": "minecraft:cooked_beef"
        });
        assert!(
            parse_ingredient(&negated, &|id| id == "farmersdelight")
                .unwrap()
                .is_none()
        );
        assert!(parse_ingredient(&negated, &|_| false).unwrap().is_some());
    }

    #[test]
    fn food_reads_nutrition_and_effects() {
        let value = json!({
            "item": "minecraft:milk_bucket",
            "food": {"nutrition": 0, "saturation": 0.0,
                     "using_converts_to": {"id": "minecraft:bucket"}}
        });
        let ingredient = parse_ingredient(&value, &loaded_all).unwrap().unwrap();
        let food = ingredient.food.unwrap();
        assert_eq!(food.nutrition, 0);
        assert_eq!(food.saturation_modifier, 0.0);
        assert_eq!(
            food.using_converts_to,
            Some(Tag::Compound(Compound::from_iter([(
                "id".into(),
                Tag::String("minecraft:bucket".into())
            )])))
        );
    }

    #[test]
    fn a_potion_is_replaced_by_a_glass_bottle() {
        let mut fake = mod_api::testing::FakeHost::new();
        let potion = Identifier::parse("minecraft:potion").unwrap();
        fake.registries.resolve_items(vec![potion.clone()]).unwrap();
        let host: &dyn Host = &fake;
        let stack = ItemStack::new(host.item_key(&potion).unwrap(), 1).unwrap();
        let food = food_of(host, &stack);
        assert_eq!(food.nutrition, 0);
        let Tag::Compound(nbt) = food.using_converts_to.expect("glass bottle") else {
            panic!("compound")
        };
        assert_eq!(
            nbt.get(&"id".into()),
            Some(&Tag::String("minecraft:glass_bottle".into()))
        );
    }

    #[test]
    fn a_malformed_item_is_refused() {
        assert!(parse_ingredient(&json!({"item": "Not An Id"}), &loaded_all).is_err());
        assert!(parse_ingredient(&json!({}), &loaded_all).is_err());
    }

    #[test]
    fn a_duplicate_item_keeps_the_later_entry() {
        let a = br#"{"item": "minecraft:apple", "height": 2}"#;
        let b = br#"{"item": "minecraft:apple", "height": 3}"#;
        let table = parse_table([("a", &a[..]), ("b", &b[..])].into_iter(), &loaded_all);
        assert_eq!(table.entry("minecraft:apple").unwrap().height(), 3);
    }

    #[test]
    fn an_unparsable_file_is_skipped() {
        let good = br#"{"item": "minecraft:apple"}"#;
        let bad = b"{ not json";
        let table = parse_table(
            [("bad", &bad[..]), ("good", &good[..])].into_iter(),
            &loaded_all,
        );
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn effects_merge_probabilities() {
        let mut effects = Vec::new();
        merge_effect(
            &mut effects,
            PossibleEffect {
                effect: Compound::from_iter([("id".into(), Tag::String("minecraft:speed".into()))]),
                probability: 0.5,
            },
        );
        merge_effect(
            &mut effects,
            PossibleEffect {
                effect: Compound::from_iter([("id".into(), Tag::String("minecraft:speed".into()))]),
                probability: 0.5,
            },
        );
        assert_eq!(effects.len(), 1);
        assert!((effects[0].probability - 0.75).abs() < 1e-6);
        // A different instance stays separate.
        merge_effect(
            &mut effects,
            PossibleEffect {
                effect: Compound::from_iter([
                    ("id".into(), Tag::String("minecraft:speed".into())),
                    ("duration".into(), Tag::Int(100)),
                ]),
                probability: 0.5,
            },
        );
        assert_eq!(effects.len(), 2);
    }

    #[test]
    fn the_sandwich_saturation_weighs_each_layer_by_its_nutrition() {
        // (nutrition 4, saturation 8 -> modifier 1) and (nutrition 1, saturation 2 ->
        // modifier 1): the sandwich grants 2 * (4*1 + 1*1) = 10 saturation, not
        // 2 * nutrition * (1 + 1) = 20.
        let mut host = mod_api::testing::FakeHost::new();
        let a = Identifier::parse("test:a").unwrap();
        let b = Identifier::parse("test:b").unwrap();
        host.registries
            .resolve_items(vec![a.clone(), b.clone()])
            .unwrap();
        for (id, nutrition, saturation) in [(&a, 4, 8.0f32), (&b, 1, 2.0f32)] {
            host.registries.item_component(
                id.as_str(),
                "minecraft:use_remainder",
                Tag::Compound(Compound::from_iter([(
                    "id".into(),
                    Tag::String("minecraft:bowl".into()),
                )])),
            );
            host.registries.item_component(
                id.as_str(),
                "minecraft:food",
                Tag::Compound(Compound::from_iter([
                    ("nutrition".into(), Tag::Int(nutrition)),
                    ("saturation".into(), Tag::Float(saturation.to_bits())),
                ])),
            );
        }
        let host: &dyn Host = &host;
        let items = [
            ItemStack::new(host.item_key(&a).unwrap(), 1).unwrap(),
            ItemStack::new(host.item_key(&b).unwrap(), 1).unwrap(),
        ];
        let food = sandwich_food(host, &items, &|_, _| false);
        assert_eq!(food.nutrition, 5);
        assert!((food.saturation - 10.0).abs() < 1e-5, "{}", food.saturation);
    }

    #[test]
    fn the_bonus_effect_comes_first() {
        let mut host = mod_api::testing::FakeHost::new();
        let a = Identifier::parse("test:a").unwrap();
        host.registries.resolve_items(vec![a.clone()]).unwrap();
        host.registries.item_component(
            a.as_str(),
            "minecraft:use_remainder",
            Tag::Compound(Compound::from_iter([(
                "id".into(),
                Tag::String("minecraft:bowl".into()),
            )])),
        );
        host.registries.item_component(
            a.as_str(),
            "minecraft:food",
            Tag::Compound(Compound::from_iter([
                ("nutrition".into(), Tag::Int(2)),
                ("saturation".into(), Tag::Float(2.0f32.to_bits())),
            ])),
        );
        host.registries.item_component(
            a.as_str(),
            "minecraft:consumable",
            Tag::Compound(Compound::from_iter([(
                "on_consume_effects".into(),
                Tag::List(vec![Tag::Compound(Compound::from_iter([
                    ("type".into(), Tag::String("minecraft:apply_effects".into())),
                    (
                        "effects".into(),
                        Tag::List(vec![Tag::Compound(Compound::from_iter([
                            ("id".into(), Tag::String("minecraft:speed".into())),
                            ("duration".into(), Tag::Int(100)),
                        ]))]),
                    ),
                ]))]),
            )])),
        );
        let host: &dyn Host = &host;
        let items = [ItemStack::new(host.item_key(&a).unwrap(), 1).unwrap()];
        let food = sandwich_food(host, &items, &|_, _| false);
        // Unique count 1: the default durations are 0 at index 1, so only the item's
        // own effect remains.
        assert_eq!(food.effects.len(), 1);
        assert_eq!(
            food.effects[0].effect.get(&"id".into()),
            Some(&Tag::String("minecraft:speed".into()))
        );
    }

    #[test]
    fn bonus_effect_reads_the_duration_by_unique_count() {
        // Durations are seconds, indexed by unique count: [0, 0, 60, 120, ...].
        let effect = bonus_effect(3, false).expect("configured");
        assert!(matches!(
            effect.effect.get(&"duration".into()),
            Some(Tag::Int(2400))
        ));
        // Past the list's end, the last duration is used.
        let effect = bonus_effect(100, false).expect("configured");
        assert!(matches!(
            effect.effect.get(&"duration".into()),
            Some(Tag::Int(6000))
        ));
        // Below the first nonzero entry, nothing applies.
        assert_eq!(bonus_effect(1, false), None);
    }
}
