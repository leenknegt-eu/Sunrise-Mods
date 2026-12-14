//! Ratatouille's six processing recipe types, parsed from the JSON in the player's own copy of
//! the upstream jar.
//!
//! The upstream recipes are Create `ProcessingRecipe`s: a list of item ingredients (each with
//! alternatives), optional fluid ingredients, item and fluid results (some with a chance), a
//! processing time and, for some types, a heat requirement. 1.21.1 writes an item ingredient as
//! `{"item": id}` or `{"tag": tag}` and 26.3 as `"id"` or `"#tag"`; both are read.

use mod_api::serde_json::Value;
use mod_api::{Host, Identifier, ItemStack};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub const BAKING: &str = "ratatouille:baking";
pub const THRESHING: &str = "ratatouille:threshing";
pub const SQUEEZING: &str = "ratatouille:squeezing";
pub const COMPOSTING: &str = "ratatouille:composting";
pub const DEMOLDING: &str = "ratatouille:demolding";
pub const FREEZING: &str = "ratatouille:freezing";

/// The six recipe types, in enum order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Baking,
    Threshing,
    Squeezing,
    Composting,
    Demolding,
    Freezing,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Baking,
        Kind::Threshing,
        Kind::Squeezing,
        Kind::Composting,
        Kind::Demolding,
        Kind::Freezing,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Baking => BAKING,
            Kind::Threshing => THRESHING,
            Kind::Squeezing => SQUEEZING,
            Kind::Composting => COMPOSTING,
            Kind::Demolding => DEMOLDING,
            Kind::Freezing => FREEZING,
        }
    }

    /// The kind a recipe type id names.
    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// One item an ingredient accepts: an item id or a tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemRef {
    Item(String),
    Tag(Identifier),
}

impl ItemRef {
    /// `Ingredient.test` for one alternative. Tag keys resolve through the host's tag table;
    /// an unknown tag accepts nothing.
    pub fn test(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        match self {
            ItemRef::Item(id) => stack.item().id(host).is_some_and(|have| have == id),
            ItemRef::Tag(tag) => {
                let Some(key) = host.tags().key(tag) else {
                    return false;
                };
                host.tags()
                    .is_in_tag(stack.item(), key.typed())
                    .unwrap_or(false)
            }
        }
    }
}

/// One item ingredient with its alternatives: any one of them accepts the stack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ingredient(pub Vec<ItemRef>);

impl Ingredient {
    pub fn test(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        self.0.iter().any(|r| r.test(host, stack))
    }

    /// Whether the ingredient names `id` directly or through a flag the caller resolves.
    #[allow(dead_code)] // read by the sequenced-assembly port once it is ported
    pub fn mentions(&self, id: &str) -> bool {
        self.0
            .iter()
            .any(|r| matches!(r, ItemRef::Item(id2) if id2 == id))
    }
}

/// One fluid ingredient: a fluid or a fluid tag, and the amount needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FluidIngredient {
    pub fluid: Option<String>,
    pub tag: Option<Identifier>,
    pub amount: i32,
}

impl FluidIngredient {
    /// Whether `amount` mB of `fluid` satisfies it.
    #[allow(dead_code)] // read by the fluid machines once they are ported
    pub fn test(&self, host: &dyn Host, fluid: &str, amount: i32) -> bool {
        if amount < self.amount {
            return false;
        }
        match (&self.fluid, &self.tag) {
            (Some(id), _) => id == fluid,
            (None, Some(tag)) => {
                let Some(key) = host.tags().key(tag) else {
                    return false;
                };
                let Some(fluid_key) = host.fluid_key(fluid) else {
                    return false;
                };
                fluid_key
                    .is_in_tag(host.tags(), key.typed())
                    .unwrap_or(false)
            }
            _ => true,
        }
    }
}

/// One item result: `chance` 1 is certain.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemResult {
    pub id: String,
    pub count: u32,
    pub chance: f32,
}

/// One fluid result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FluidResult {
    pub id: String,
    pub amount: i32,
}

/// A parsed recipe of one of the six types.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub id: String,
    pub kind: Kind,
    pub ingredients: Vec<Ingredient>,
    pub fluid_ingredients: Vec<FluidIngredient>,
    pub results: Vec<ItemResult>,
    pub fluid_results: Vec<FluidResult>,
    pub processing_time: i32,
}

impl Recipe {
    /// Whether a single-item machine's input matches: exactly one ingredient, accepting it
    /// (`StandardProcessingRecipe.matches` over a one-slot input). No allocation.
    pub fn matches_one(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        self.ingredients.len() == 1 && self.ingredients[0].test(host, stack)
    }

    /// Whether the item slots match every item ingredient, one distinct slot per ingredient
    /// (`RecipeWrapper` + `Ingredient.test`).
    #[allow(dead_code)] // read by the multi-slot machines once they are ported
    pub fn matches_items(&self, host: &dyn Host, slots: &[Option<ItemStack>]) -> bool {
        let filled: Vec<&ItemStack> = slots.iter().flatten().collect();
        Self::matching(self.ingredients.len(), filled.len(), |i, s| {
            self.ingredients[i].test(host, filled[s])
        })
    }

    /// Every ingredient gets its own slot and every slot is used (Kuhn's algorithm).
    pub fn matching(
        ingredients: usize,
        slots: usize,
        mut edge: impl FnMut(usize, usize) -> bool,
    ) -> bool {
        if ingredients != slots {
            return false;
        }
        let adj: Vec<Vec<usize>> = (0..ingredients)
            .map(|i| (0..slots).filter(|&s| edge(i, s)).collect())
            .collect();
        let mut owner: Vec<Option<usize>> = vec![None; slots];
        fn augment(
            i: usize,
            adj: &[Vec<usize>],
            seen: &mut [bool],
            owner: &mut [Option<usize>],
        ) -> bool {
            for &s in &adj[i] {
                if seen[s] {
                    continue;
                }
                seen[s] = true;
                if owner[s].is_none_or(|j| augment(j, adj, seen, owner)) {
                    owner[s] = Some(i);
                    return true;
                }
            }
            false
        }
        (0..ingredients).all(|i| {
            let mut seen = vec![false; slots];
            augment(i, &adj, &mut seen, &mut owner)
        })
    }

    /// The first recipe in data order whose item ingredients match.
    #[allow(dead_code)] // read by the multi-slot machines once they are ported
    pub fn find<'a>(
        recipes: &'a [Recipe],
        host: &dyn Host,
        slots: &[Option<ItemStack>],
    ) -> Option<&'a Recipe> {
        recipes.iter().find(|r| r.matches_items(host, slots))
    }
}

/// The recipes of each type, replaced as one snapshot on reload.
#[derive(Default)]
pub struct RecipeTables {
    by_kind: RwLock<HashMap<Kind, Arc<[Recipe]>>>,
}

impl RecipeTables {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace every table with `recipes` (already grouped or not; each goes by its kind).
    pub fn publish(&self, recipes: Vec<Recipe>) {
        let mut by_kind: HashMap<Kind, Vec<Recipe>> = HashMap::new();
        for recipe in recipes {
            by_kind.entry(recipe.kind).or_default().push(recipe);
        }
        let by_kind = by_kind
            .into_iter()
            .map(|(kind, recipes)| (kind, Arc::from(recipes)))
            .collect();
        *self.by_kind.write().unwrap_or_else(|e| e.into_inner()) = by_kind;
    }

    /// Read one kind's recipes under the lock: a snapshot is never handed out, so a caller
    /// never clones a table it does not use.
    pub fn with<R>(&self, kind: Kind, read: impl FnOnce(&[Recipe]) -> R) -> R {
        let table = self.by_kind.read().unwrap_or_else(|e| e.into_inner());
        match table.get(&kind) {
            Some(recipes) => read(recipes),
            None => read(&[]),
        }
    }

    /// A copy of one kind's recipes, in data order.
    pub fn snapshot(&self, kind: Kind) -> Arc<[Recipe]> {
        self.by_kind
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&kind)
            .cloned()
            .unwrap_or_default()
    }

    /// The first recipe of `kind` whose item ingredients match `slots`, copied.
    #[allow(dead_code)] // read by the multi-slot machines once they are ported
    pub fn find(&self, kind: Kind, host: &dyn Host, slots: &[Option<ItemStack>]) -> Option<Recipe> {
        self.with(kind, |recipes| Recipe::find(recipes, host, slots).cloned())
    }

    /// Whether any recipe of `kind` accepts a single input, as a one-slot machine asks.
    pub fn accepts_one(&self, kind: Kind, host: &dyn Host, stack: &ItemStack) -> bool {
        self.with(kind, |recipes| {
            recipes.iter().any(|recipe| recipe.matches_one(host, stack))
        })
    }

    /// The first recipe of `kind` whose single input accepts `stack`, copied.
    pub fn find_one(&self, kind: Kind, host: &dyn Host, stack: &ItemStack) -> Option<Recipe> {
        self.with(kind, |recipes| {
            recipes
                .iter()
                .find(|recipe| recipe.matches_one(host, stack))
                .cloned()
        })
    }

    /// Read the first recipe of `kind` whose single input accepts `stack`, without
    /// copying it out of the table: the per-tick machines call this.
    pub fn with_one<R>(
        &self,
        kind: Kind,
        host: &dyn Host,
        stack: &ItemStack,
        read: impl FnOnce(&Recipe) -> R,
    ) -> Option<R> {
        self.with(kind, |recipes| {
            recipes
                .iter()
                .find(|recipe| recipe.matches_one(host, stack))
                .map(read)
        })
    }

    pub fn is_empty(&self) -> bool {
        self.by_kind
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .all(|recipes| recipes.is_empty())
    }
}

/// Read every registered processing recipe back out of the server's tables and publish them.
/// Called when the server's data loads, after the converted jar recipes were contributed.
pub fn rebuild(tables: &RecipeTables, host: &dyn mod_api::prelude::RecipesHost) {
    let mut all = Vec::new();
    for kind in Kind::ALL {
        for recipe in host.recipes_of_type(kind.id()).iter() {
            match parse(&recipe.id, &recipe.json) {
                Some(parsed) => all.push(parsed),
                None => log::warn!("{}: skipping malformed {} recipe", recipe.id, kind.id()),
            }
        }
    }
    tables.publish(all);
}

/// Parse one recipe file: `None` when it is another type or malformed.
pub fn parse(id: &str, json: &Value) -> Option<Recipe> {
    let kind = Kind::from_id(json.get("type")?.as_str()?)?;
    let ingredients = parse_item_ingredients(json.get("ingredients")?)?;
    let fluid_ingredients = parse_fluid_ingredients(json)?;
    let (results, fluid_results) = parse_results(json)?;
    let processing_time = json
        .get("processing_time")
        .and_then(Value::as_i64)
        .and_then(|t| i32::try_from(t).ok())
        .unwrap_or(0);
    Some(Recipe {
        id: id.to_owned(),
        kind,
        ingredients,
        fluid_ingredients,
        results,
        fluid_results,
        processing_time,
    })
}

/// `ingredients`: a list of item ingredients; a fluid ingredient entry (`fluid`/`amount`) is
/// skipped here and read by [`parse_fluid_ingredients`].
fn parse_item_ingredients(value: &Value) -> Option<Vec<Ingredient>> {
    let list = value.as_array()?;
    let mut out = Vec::new();
    for entry in list {
        if is_fluid_entry(entry) {
            continue;
        }
        let mut refs = Vec::new();
        flatten_item_refs(entry, &mut refs)?;
        if !refs.is_empty() {
            out.push(Ingredient(refs));
        }
    }
    Some(out)
}

/// Whether an `ingredients` entry is a fluid ingredient rather than an item one. 1.21.1
/// writes `{"type": "neoforge:single", "amount": ..., "fluid": ...}` or, for a tag,
/// `{"type": "neoforge:tag", "amount": ..., "tag": ...}`.
fn is_fluid_entry(value: &Value) -> bool {
    match value {
        Value::Object(o) => {
            o.contains_key("fluid")
                || o.contains_key("fluid_tag")
                || (o.contains_key("amount") && o.contains_key("tag"))
        }
        _ => false,
    }
}

/// One ingredient entry into its alternatives: a string, an `{item}`/`{tag}` object, an
/// `{id}` object or 26.3's `{#tag}`, or a list of any of them.
fn flatten_item_refs(value: &Value, out: &mut Vec<ItemRef>) -> Option<()> {
    match value {
        Value::String(s) => {
            out.push(parse_ref(s)?);
            Some(())
        }
        Value::Array(list) => {
            for entry in list {
                flatten_item_refs(entry, out)?;
            }
            Some(())
        }
        Value::Object(o) => {
            if let Some(Value::String(item)) = o.get("item") {
                out.push(ItemRef::Item(item.clone()));
                return Some(());
            }
            if let Some(Value::String(tag)) = o.get("tag") {
                out.push(ItemRef::Tag(Identifier::parse(tag).ok()?));
                return Some(());
            }
            if let Some(Value::String(id)) = o.get("id") {
                out.push(ItemRef::Item(id.clone()));
                return Some(());
            }
            // 26.3's object form of a tag is written with the `#` inside the id.
            if let Some(Value::String(tag)) = o.get("#tag") {
                out.push(ItemRef::Tag(Identifier::parse(tag).ok()?));
                return Some(());
            }
            None
        }
        _ => None,
    }
}

fn parse_ref(text: &str) -> Option<ItemRef> {
    match text.strip_prefix('#') {
        Some(tag) => Some(ItemRef::Tag(Identifier::parse(tag).ok()?)),
        None => Some(ItemRef::Item(text.to_owned())),
    }
}

/// Fluid ingredients from `fluidIngredients` and from fluid entries inside `ingredients`.
fn parse_fluid_ingredients(json: &Value) -> Option<Vec<FluidIngredient>> {
    let mut out = Vec::new();
    if let Some(list) = json.get("fluidIngredients").and_then(Value::as_array) {
        for entry in list {
            out.push(parse_fluid_ingredient(entry)?);
        }
    }
    if let Some(list) = json.get("ingredients").and_then(Value::as_array) {
        for entry in list {
            if is_fluid_entry(entry) {
                out.push(parse_fluid_ingredient(entry)?);
            }
        }
    }
    Some(out)
}

fn parse_fluid_ingredient(value: &Value) -> Option<FluidIngredient> {
    let o = value.as_object()?;
    // `create:fluid_tag` and the like name the tag in `tag`.
    let fluid = o
        .get("fluid")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            o.get("fluid_tag")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .filter(|_| o.get("tag").is_none());
    let tag = o
        .get("tag")
        .and_then(Value::as_str)
        .and_then(|t| Identifier::parse(t).ok());
    let amount = o
        .get("amount")
        .and_then(Value::as_i64)
        .and_then(|a| i32::try_from(a).ok())?;
    Some(FluidIngredient { fluid, tag, amount })
}

/// Item and fluid results: `results`/`fluidResults`, a result with an `amount` being a fluid.
fn parse_results(json: &Value) -> Option<(Vec<ItemResult>, Vec<FluidResult>)> {
    let mut items = Vec::new();
    let mut fluids = Vec::new();
    if let Some(list) = json.get("results").and_then(Value::as_array) {
        for entry in list {
            let o = entry.as_object()?;
            let id = o
                .get("id")
                .and_then(Value::as_str)
                .or_else(|| o.get("item").and_then(Value::as_str))?;
            if let Some(amount) = o.get("amount").and_then(Value::as_i64) {
                fluids.push(FluidResult {
                    id: id.to_owned(),
                    amount: i32::try_from(amount).ok()?,
                });
            } else {
                items.push(ItemResult {
                    id: id.to_owned(),
                    count: o
                        .get("count")
                        .and_then(Value::as_u64)
                        .and_then(|c| u32::try_from(c).ok())
                        .unwrap_or(1),
                    chance: o.get("chance").and_then(Value::as_f64).unwrap_or(1.0) as f32,
                });
            }
        }
    }
    if let Some(list) = json.get("fluidResults").and_then(Value::as_array) {
        for entry in list {
            let o = entry.as_object()?;
            let id = o
                .get("id")
                .and_then(Value::as_str)
                .or_else(|| o.get("fluid").and_then(Value::as_str))?;
            let amount = o
                .get("amount")
                .and_then(Value::as_i64)
                .and_then(|a| i32::try_from(a).ok())?;
            fluids.push(FluidResult {
                id: id.to_owned(),
                amount,
            });
        }
    }
    Some((items, fluids))
}

/// Roll a result list: each entry with `chance < 1` is kept with that odds, and a kept entry's
/// whole count is given (`ProcessingOutput` rolls once per output, not per item).
pub fn roll_results(
    results: &[ItemResult],
    mut next_float: impl FnMut() -> f32,
) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for result in results {
        if result.chance < 1.0 && next_float() >= result.chance {
            continue;
        }
        out.push((result.id.clone(), result.count));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn recipe(value: Value) -> Recipe {
        parse("ratatouille:test", &value).expect("parses")
    }

    #[test]
    fn kinds_round_trip() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_id(kind.id()), Some(kind));
        }
        assert_eq!(Kind::from_id("ratatouille:unknown"), None);
        assert_eq!(Kind::from_id("create:mixing"), None);
    }

    #[test]
    fn parses_1211_and_263_ingredients_alike() {
        let old = recipe(json!({
            "type": "ratatouille:threshing",
            "ingredients": [{"item": "minecraft:wheat"}, {"tag": "c:stones"}],
            "processing_time": 200,
            "results": [{"id": "ratatouille:wheat_kernels", "count": 2}, {"id": "ratatouille:wheat_kernels", "chance": 0.5}],
        }));
        let new = recipe(json!({
            "type": "ratatouille:threshing",
            "ingredients": ["minecraft:wheat", "#c:stones"],
            "processing_time": 200,
            "results": [{"id": "ratatouille:wheat_kernels", "count": 2}],
        }));
        assert_eq!(old.ingredients, new.ingredients);
        assert_eq!(
            old.ingredients[1],
            Ingredient(vec![ItemRef::Tag(Identifier::parse("c:stones").unwrap())])
        );
        assert_eq!(old.processing_time, 200);
        assert_eq!(old.results.len(), 2);
        assert_eq!(old.results[1].chance, 0.5);
    }

    #[test]
    fn alternatives_flatten_into_one_ingredient() {
        let r = recipe(json!({
            "type": "ratatouille:squeezing",
            "ingredients": [[{"item": "a:b"}, {"tag": "c:d"}], {"item": "a:e"}],
            "results": [],
        }));
        assert_eq!(r.ingredients.len(), 2);
        assert_eq!(r.ingredients[0].0.len(), 2);
        assert_eq!(r.processing_time, 0);
    }

    #[test]
    fn fluid_ingredients_parse_from_both_lists() {
        let r = recipe(json!({
            "type": "ratatouille:squeezing",
            "ingredients": [{"item": "ratatouille:sausage_casing"}, {"type": "neoforge:single", "amount": 250, "fluid": "ratatouille:mince_meat"}],
            "fluidIngredients": [{"tag": "c:water", "amount": 100}],
            "results": [{"id": "ratatouille:raw_sausage"}],
        }));
        assert_eq!(r.ingredients.len(), 1);
        assert_eq!(r.fluid_ingredients.len(), 2);
        assert_eq!(r.fluid_ingredients[0].amount, 100);
        assert_eq!(
            r.fluid_ingredients[1].fluid.as_deref(),
            Some("ratatouille:mince_meat")
        );
    }

    /// A fluid tag entry (`{"type": "neoforge:tag", ...}`) is a fluid, not an item tag.
    #[test]
    fn fluid_tag_entries_are_not_item_ingredients() {
        let r = recipe(json!({
            "type": "ratatouille:squeezing",
            "ingredients": [
                {"item": "ratatouille:sausage_casing"},
                {"type": "neoforge:tag", "amount": 250, "tag": "c:water"},
            ],
            "results": [{"id": "ratatouille:raw_sausage"}],
        }));
        assert_eq!(r.ingredients.len(), 1);
        assert_eq!(r.fluid_ingredients.len(), 1);
        assert_eq!(
            r.fluid_ingredients[0].tag,
            Some(Identifier::parse("c:water").unwrap())
        );
        assert_eq!(r.fluid_ingredients[0].fluid, None);
    }

    #[test]
    fn fluid_results_are_split_by_amount() {
        let r = recipe(json!({
            "type": "ratatouille:composting",
            "ingredients": [{"item": "ratatouille:compost_mass"}],
            "processing_time": 200,
            "results": [
                {"amount": 60, "id": "ratatouille:compost_residue_fluid"},
                {"id": "ratatouille:compost_mass", "count": 2},
            ],
        }));
        assert_eq!(r.fluid_results.len(), 1);
        assert_eq!(r.fluid_results[0].amount, 60);
        assert_eq!(r.results.len(), 1);
        assert_eq!(r.results[0].count, 2);
    }

    #[test]
    fn other_types_and_malformed_files_are_skipped() {
        assert_eq!(parse("x:y", &json!({"type": "create:mixing"})), None);
        assert_eq!(parse("x:y", &json!({"type": "ratatouille:baking"})), None);
        assert_eq!(
            parse(
                "x:y",
                &json!({"type": "ratatouille:baking", "ingredients": [{"nonsense": 1}]})
            ),
            None
        );
    }

    #[test]
    fn matching_is_a_perfect_bipartite_matching() {
        // Two identical ingredients need two slots.
        assert!(Recipe::matching(2, 2, |_, _| true));
        assert!(!Recipe::matching(2, 1, |_, _| true));
        // One ingredient accepts only the second slot.
        assert!(Recipe::matching(2, 2, |i, s| i == 0 || s == 1));
        assert!(!Recipe::matching(2, 2, |i, s| i == 0 && s == 0));
        assert!(Recipe::matching(0, 0, |_, _| false));
    }

    #[test]
    fn results_roll_per_entry_not_per_item() {
        let results = vec![
            ItemResult {
                id: "a".into(),
                count: 4,
                chance: 1.0,
            },
            ItemResult {
                id: "b".into(),
                count: 1,
                chance: 0.5,
            },
            ItemResult {
                id: "c".into(),
                count: 2,
                chance: 0.25,
            },
        ];
        let rolls = [0.6f32, 0.1];
        let mut it = rolls.into_iter();
        let out = roll_results(&results, || it.next().unwrap());
        assert_eq!(out, vec![("a".into(), 4), ("c".into(), 2)]);
        let mut it = [0.1f32, 0.9].into_iter();
        let out = roll_results(&results, || it.next().unwrap());
        assert_eq!(out, vec![("a".into(), 4), ("b".into(), 1)]);
    }

    #[test]
    fn tables_publish_and_snapshot() {
        let tables = RecipeTables::new();
        assert!(tables.is_empty());
        let r = recipe(json!({
            "type": "ratatouille:baking",
            "ingredients": [{"item": "a:b"}],
            "results": [{"id": "a:c"}],
        }));
        tables.publish(vec![r.clone()]);
        assert_eq!(&*tables.snapshot(Kind::Baking), &[r]);
        assert!(tables.snapshot(Kind::Freezing).is_empty());
        tables.publish(vec![]);
        assert!(tables.is_empty());
    }
}
