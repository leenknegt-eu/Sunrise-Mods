//! Recipes matched against placed food: what a held item makes of a served one.
//!
//! Upstream asks the recipe manager at each click (`DippingRecipes`, `ApplicationRecipes`,
//! `PressRecipes`, `CuttingRecipes`). Here the recipe files of those types are read once per data
//! load into a [`Book`], and [`resolve`] tries them in upstream's order.

use mod_api::serde_json::Value;
use mod_api::{Identifier, ItemStack, Recipe, ReloadContext, TagMembers};
use std::sync::{Arc, LazyLock, RwLock};

/// One result with the chance it is made.
#[derive(Clone, Debug)]
pub struct Output {
    pub stack: ItemStack,
    pub chance: f32,
}

/// `create:filling`: any of `items` takes `amount` mB of any of `fluids`.
#[derive(Clone, Debug)]
pub struct Filling {
    pub items: Vec<String>,
    pub fluids: Vec<String>,
    pub amount: u32,
    pub outputs: Vec<Output>,
}

/// `create:emptying`: any of `items` gives `amount` mB of `fluid` and leaves the outputs' first.
#[derive(Clone, Debug)]
pub struct Emptying {
    pub items: Vec<String>,
    pub fluid: String,
    pub amount: u32,
    pub outputs: Vec<Output>,
}

/// `create:deploying`: any of `applied` used on any of `base`.
#[derive(Clone, Debug)]
pub struct Applying {
    pub base: Vec<String>,
    pub applied: Vec<String>,
    pub outputs: Vec<Output>,
}

/// A recipe worked on a plate: `farmersdelight:cutting` with its tools, or what a rolling pin
/// does, `create:pressing` and `create:compacting` of one item (no tools named).
#[derive(Clone, Debug)]
pub struct Working {
    pub items: Vec<String>,
    pub tools: Option<Vec<String>>,
    pub outputs: Vec<Output>,
}

/// The recipes in force.
#[derive(Clone, Debug, Default)]
pub struct Book {
    pub filling: Vec<Filling>,
    pub emptying: Vec<Emptying>,
    pub applying: Vec<Applying>,
    pub cutting: Vec<Working>,
    pub rolling: Vec<Working>,
}

static BOOK: LazyLock<RwLock<Arc<Book>>> = LazyLock::new(RwLock::default);

/// The recipes read at the last data load.
pub fn book() -> Arc<Book> {
    BOOK.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Reads the recipes after a data load.
pub fn reload(context: &dyn ReloadContext) {
    let read = Reader {
        items: &|json| {
            let found = context.recipe_ingredient(&json.to_string()).ok()??;
            Some(found.order.clone())
        },
        stack: &|json| context.recipe_result(&json.to_string()).ok()?,
        fluids_in: &|tag| {
            let Some(tag) = Identifier::parse(tag)
                .ok()
                .and_then(|tag| context.tags().key(&tag))
            else {
                return Vec::new();
            };
            match context.tags().fluids(tag.typed()) {
                TagMembers::Members(fluids) => fluids
                    .into_iter()
                    .filter_map(|fluid| context.fluid_key_id(fluid).map(str::to_owned))
                    .collect(),
                _ => Vec::new(),
            }
        },
    };
    fn each<T>(
        context: &dyn ReloadContext,
        kind: &str,
        read: impl Fn(&Value) -> Option<T>,
    ) -> Vec<T> {
        let recipes: Arc<[Recipe]> = context.recipes_of_type(kind);
        recipes.iter().filter_map(|r| read(&r.json)).collect()
    }
    let mut rolling = each(context, "create:pressing", |json| read.rolling(json));
    rolling.extend(each(context, "create:compacting", |json| read.rolling(json)));
    let book = Book {
        filling: each(context, "create:filling", |json| read.filling(json)),
        emptying: each(context, "create:emptying", |json| read.emptying(json)),
        applying: each(context, "create:deploying", |json| read.applying(json)),
        cutting: each(context, "farmersdelight:cutting", |json| read.cutting(json)),
        rolling,
    };
    *BOOK.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(book);
}

/// Reads recipe files, given the game's own reading of their items and tags.
pub struct Reader<'a> {
    pub items: &'a dyn Fn(&Value) -> Option<Vec<String>>,
    pub stack: &'a dyn Fn(&Value) -> Option<ItemStack>,
    pub fluids_in: &'a dyn Fn(&str) -> Vec<String>,
}

impl Reader<'_> {
    pub fn filling(&self, json: &Value) -> Option<Filling> {
        let ingredients = json["ingredients"].as_array()?;
        let (fluids, amount) = ingredients.iter().find_map(|one| self.fluid(one))?;
        let item = ingredients.iter().find(|one| !is_fluid(one))?;
        Some(Filling {
            items: (self.items)(item)?,
            fluids,
            amount,
            outputs: self.outputs(&json["results"])?,
        })
    }

    pub fn emptying(&self, json: &Value) -> Option<Emptying> {
        let results = json["results"].as_array()?;
        let (fluids, amount) = results.iter().find_map(|one| self.fluid(one))?;
        Some(Emptying {
            items: (self.items)(json["ingredients"].get(0)?)?,
            fluid: fluids.into_iter().next()?,
            amount,
            outputs: self.outputs(&json["results"])?,
        })
    }

    pub fn applying(&self, json: &Value) -> Option<Applying> {
        Some(Applying {
            base: (self.items)(json["ingredients"].get(0)?)?,
            applied: (self.items)(json["ingredients"].get(1)?)?,
            outputs: self.outputs(&json["results"])?,
        })
    }

    /// `PlateRecipeEligibility`: one item in, no fluid in or out, and no heat.
    pub fn rolling(&self, json: &Value) -> Option<Working> {
        let [item] = json["ingredients"].as_array()?.as_slice() else {
            return None;
        };
        let results = json["results"].as_array()?;
        let heated = json["heat_requirement"]
            .as_str()
            .is_some_and(|heat| heat != "none");
        if heated || is_fluid(item) || results.iter().any(is_fluid) {
            return None;
        }
        Some(Working {
            items: (self.items)(item)?,
            tools: None,
            outputs: self.outputs(&json["results"])?,
        })
    }

    pub fn cutting(&self, json: &Value) -> Option<Working> {
        Some(Working {
            items: (self.items)(json["ingredients"].get(0)?)?,
            tools: Some(self.tools(&json["tool"])?),
            outputs: self.outputs(&json["result"])?,
        })
    }

    /// A cutting tool: an ingredient, a list of them, or an item ability, which is read as the
    /// tag of the tools that have it.
    fn tools(&self, json: &Value) -> Option<Vec<String>> {
        if let Some(list) = json.as_array() {
            return Some(list.iter().filter_map(|one| self.tools(one)).flatten().collect());
        }
        let Some(action) = json["action"].as_str() else {
            return (self.items)(json);
        };
        let tag = match action.split_once('_')?.0 {
            "axe" => "#minecraft:axes",
            "pickaxe" => "#minecraft:pickaxes",
            "shovel" => "#minecraft:shovels",
            "hoe" => "#minecraft:hoes",
            "sword" => "#minecraft:swords",
            "shears" => "minecraft:shears",
            "knife" => "#c:tools/knife",
            _ => return None,
        };
        (self.items)(&Value::from(tag))
    }

    /// The item results, `{"id": …, "chance": …}` or `{"item": {"id": …}, "chance": …}`. `None`
    /// when one of them is no item of this game.
    fn outputs(&self, json: &Value) -> Option<Vec<Output>> {
        json.as_array()?
            .iter()
            .filter(|one| !is_fluid(one))
            .map(|one| {
                let item = if one["item"].is_object() { &one["item"] } else { one };
                Some(Output {
                    stack: (self.stack)(item)?,
                    chance: one["chance"].as_f64().unwrap_or(1.0) as f32,
                })
            })
            .collect()
    }

    /// The fluids an ingredient or result names, and how much. `None` for one told apart by its
    /// components: upstream compares the fluid alone, and a served potion has no fluid here.
    fn fluid(&self, json: &Value) -> Option<(Vec<String>, u32)> {
        if !is_fluid(json) || !json["components"].is_null() {
            return None;
        }
        let amount = u32::try_from(json["amount"].as_u64()?)
            .ok()
            .filter(|amount| *amount > 0)?;
        let fluids = match json["tag"].as_str() {
            Some(tag) => (self.fluids_in)(tag),
            None => {
                let id = ["fluid", "id", "fluids"]
                    .iter()
                    .find_map(|key| json[*key].as_str())?;
                vec![Identifier::parse(id).ok()?.to_string()]
            }
        };
        Some((fluids, amount))
    }
}

/// Only a fluid has an `amount`; an item has a `count`.
fn is_fluid(json: &Value) -> bool {
    json.get("amount").is_some()
}

/// The stacks that come of `outputs`, `roll` giving a number from 0 to 1 for each uncertain one.
pub fn rolled(outputs: &[Output], roll: &mut dyn FnMut() -> f32) -> Vec<ItemStack> {
    outputs
        .iter()
        .filter(|output| output.chance >= 1.0 || roll() < output.chance)
        .map(|output| output.stack.clone())
        .collect()
}

fn has(ids: &[String], id: &str) -> bool {
    ids.iter().any(|one| one == id)
}

/// What an item is emptied into.
#[derive(Clone, Debug)]
pub struct Emptied {
    pub fluid: String,
    pub amount: u32,
    pub container: Option<ItemStack>,
}

/// What an item dipped into a fluid takes and becomes.
#[derive(Clone, Debug)]
pub struct Dip {
    pub amount: u32,
    pub result: ItemStack,
}

impl Book {
    pub fn emptied(&self, item: &str, roll: &mut dyn FnMut() -> f32) -> Option<Emptied> {
        let recipe = self.emptying.iter().find(|r| has(&r.items, item))?;
        Some(Emptied {
            fluid: recipe.fluid.clone(),
            amount: recipe.amount,
            container: rolled(&recipe.outputs, roll).into_iter().next(),
        })
    }

    /// The first filling of `item` with at most `available` mB of `fluid`.
    pub fn dipped(
        &self,
        item: &str,
        fluid: &str,
        available: u32,
        roll: &mut dyn FnMut() -> f32,
    ) -> Option<Dip> {
        self.filling
            .iter()
            .filter(|r| r.amount <= available && has(&r.items, item) && has(&r.fluids, fluid))
            .find_map(|r| {
                Some(Dip {
                    amount: r.amount,
                    result: rolled(&r.outputs, roll).into_iter().next()?,
                })
            })
    }

    /// `ApplicationRecipes.find`: the first result, and what comes with it.
    pub fn applied(
        &self,
        base: &str,
        applied: &str,
        roll: &mut dyn FnMut() -> f32,
    ) -> Option<(ItemStack, Vec<ItemStack>)> {
        self.applying
            .iter()
            .filter(|r| has(&r.base, base) && has(&r.applied, applied))
            .find_map(|r| {
                let mut made = rolled(&r.outputs, roll).into_iter();
                Some((made.next()?, made.collect()))
            })
    }

    /// `PlateSliceInteraction.candidates`: the recipes `tool` works on `item`, in order.
    pub fn worked<'a>(
        &'a self,
        item: &'a str,
        tool: &'a str,
        rolling_pin: bool,
    ) -> impl Iterator<Item = &'a Working> {
        let cutting = self.cutting.iter().filter(move |r| {
            r.tools.as_ref().is_none_or(|tools| has(tools, tool))
        });
        let rolling = self.rolling.iter().filter(move |_| rolling_pin);
        cutting.chain(rolling).filter(move |r| has(&r.items, item))
    }
}

/// What a click with an item makes of a served food (`FoodConversion.Outcome`).
#[derive(Clone, Debug)]
pub struct Outcome {
    pub result: ItemStack,
    /// What is left of the held item, and further results.
    pub leftovers: Vec<ItemStack>,
    /// The placed block may become the result's.
    pub converts_block: bool,
    /// The held item's crafting remainder is still to be added to `leftovers`.
    pub reconcile: bool,
    /// Servings used up by one held item.
    pub servings: u32,
}

/// What [`resolve`] asks of the game.
pub trait Kitchen {
    fn emptied(&mut self, item: &ItemStack) -> Option<Emptied>;
    fn dipped(&mut self, item: &ItemStack, fluid: &str, available: u32) -> Option<Dip>;
    fn applied(&mut self, base: &ItemStack, held: &ItemStack)
    -> Option<(ItemStack, Vec<ItemStack>)>;
    /// The crafting of `row` side by side, and its remainders.
    fn crafted(&mut self, row: Vec<ItemStack>, shapeless: bool)
    -> Option<(ItemStack, Vec<ItemStack>)>;
}

fn one(stack: &ItemStack) -> ItemStack {
    let mut one = stack.clone();
    let _ = one.set_count(1);
    one
}

/// `FoodConversion.resolve`: what `held` makes of `servings` of `shown`.
pub fn resolve(
    kitchen: &mut dyn Kitchen,
    shown: &ItemStack,
    held: &ItemStack,
    servings: u32,
) -> Option<Outcome> {
    // The empty container of a drink takes a serving of it.
    if let Some(container) = kitchen.emptied(shown).and_then(|e| e.container)
        && container.item() == held.item()
    {
        return Some(Outcome {
            result: one(shown),
            leftovers: Vec::new(),
            converts_block: false,
            reconcile: false,
            servings: 1,
        });
    }
    // A held fluid is poured over it.
    let poured = kitchen.emptied(held);
    let dip = poured
        .as_ref()
        .and_then(|p| kitchen.dipped(shown, &p.fluid, p.amount));
    let container =
        |poured: &Option<Emptied>| poured.iter().filter_map(|p| p.container.clone()).collect();
    if let (Some(p), Some(dip)) = (&poured, &dip)
        && dip.amount == p.amount
    {
        return Some(Outcome {
            result: dip.result.clone(),
            leftovers: container(&poured),
            converts_block: true,
            reconcile: false,
            servings: 1,
        });
    }
    let pair = [one(shown), one(held)];
    let crafted = kitchen
        .crafted(pair.to_vec(), false)
        .or_else(|| kitchen.crafted(pair.iter().rev().cloned().collect(), false));
    if let Some((result, leftovers)) = crafted {
        return Some(Outcome {
            result,
            leftovers,
            converts_block: true,
            reconcile: true,
            servings: 1,
        });
    }
    if let Some((result, leftovers)) = kitchen.applied(shown, held) {
        return Some(Outcome {
            result,
            leftovers,
            converts_block: true,
            reconcile: true,
            servings: 1,
        });
    }
    if servings < 2 {
        return None;
    }
    // One pour covers several servings.
    if let (Some(p), Some(dip)) = (&poured, &dip)
        && p.amount % dip.amount == 0
        && p.amount / dip.amount <= servings
    {
        let covered = p.amount / dip.amount;
        let mut result = dip.result.clone();
        result.set_count(dip.result.count() * covered).ok()?;
        return Some(Outcome {
            result,
            leftovers: container(&poured),
            converts_block: true,
            reconcile: false,
            servings: covered,
        });
    }
    // Several servings are crafted together with the item.
    (2..=servings.min(8)).find_map(|count| {
        let mut row = vec![one(shown); count as usize];
        row.push(one(held));
        let (result, leftovers) = kitchen.crafted(row, true)?;
        Some(Outcome {
            result,
            leftovers,
            converts_block: true,
            reconcile: false,
            servings: count,
        })
    })
}

/// `FoodConversion.reconcileContainers`: exactly one of the held item's crafting remainder.
pub fn reconcile(leftovers: Vec<ItemStack>, remainder: Option<ItemStack>) -> Vec<ItemStack> {
    let Some(remainder) = remainder else {
        return leftovers;
    };
    let mut out = leftovers;
    if let Some(at) = out.iter().position(|one| one.item() == remainder.item()) {
        out.remove(at);
    }
    out.push(remainder);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::serde_json::json;
    use mod_api::testing::FakeHost;

    const ITEMS: [&str; 9] = [
        "test:soup",
        "test:bowl",
        "test:toast",
        "test:honey_bottle",
        "test:glass_bottle",
        "test:honey_toast",
        "test:jam",
        "test:jam_toast",
        "test:crumbs",
    ];

    struct Fixture {
        host: FakeHost,
        book: Book,
        crafting: Vec<(Vec<&'static str>, &'static str, bool)>,
    }

    fn stack(host: &FakeHost, id: &str) -> Option<ItemStack> {
        Some(ItemStack::of(host.item_key(&Identifier::parse(id).ok()?)?))
    }

    fn name(host: &FakeHost, stack: &ItemStack) -> String {
        stack.item().id(host).unwrap().to_owned()
    }

    impl Kitchen for Fixture {
        fn emptied(&mut self, item: &ItemStack) -> Option<Emptied> {
            self.book.emptied(&name(&self.host, item), &mut || 0.0)
        }
        fn dipped(&mut self, item: &ItemStack, fluid: &str, available: u32) -> Option<Dip> {
            self.book
                .dipped(&name(&self.host, item), fluid, available, &mut || 0.0)
        }
        fn applied(
            &mut self,
            base: &ItemStack,
            held: &ItemStack,
        ) -> Option<(ItemStack, Vec<ItemStack>)> {
            self.book
                .applied(&name(&self.host, base), &name(&self.host, held), &mut || 0.0)
        }
        fn crafted(
            &mut self,
            row: Vec<ItemStack>,
            shapeless: bool,
        ) -> Option<(ItemStack, Vec<ItemStack>)> {
            let row: Vec<_> = row.iter().map(|s| name(&self.host, s)).collect();
            let (_, made, _) = self
                .crafting
                .iter()
                .find(|(want, _, free)| *want == row && (*free || !shapeless))?;
            Some((stack(&self.host, made)?, Vec::new()))
        }
    }

    fn with_reader<T>(host: &FakeHost, test: impl FnOnce(&Reader<'_>) -> T) -> T {
        test(&Reader {
            items: &|json| Some(vec![json.as_str()?.to_owned()]),
            stack: &|json| {
                let mut made = stack(host, json["id"].as_str()?)?;
                made.set_count(json["count"].as_u64().unwrap_or(1) as u32).ok()?;
                Some(made)
            },
            fluids_in: &|tag| vec![format!("{tag}_member")],
        })
    }

    fn fixture(poured: u32, taken: u32) -> Fixture {
        let mut host = FakeHost::new();
        host.registries
            .resolve_items(ITEMS.map(|id| Identifier::parse(id).unwrap()).to_vec())
            .unwrap();
        let book = with_reader(&host, |read| Book {
            filling: vec![
                read.filling(&json!({
                    "ingredients": ["test:toast", {"amount": taken, "fluid": "test:honey"}],
                    "results": [{"id": "test:honey_toast"}]
                }))
                .unwrap(),
            ],
            emptying: vec![
                read.emptying(&json!({
                    "ingredients": ["test:honey_bottle"],
                    "results": [{"id": "test:glass_bottle"}, {"id": "test:honey", "amount": poured}]
                }))
                .unwrap(),
            ],
            applying: vec![
                read.applying(&json!({
                    "ingredients": ["test:toast", "test:jam"],
                    "results": [{"id": "test:jam_toast"}, {"id": "test:crumbs", "chance": 0.5}]
                }))
                .unwrap(),
            ],
            ..Book::default()
        });
        Fixture { host, book, crafting: Vec::new() }
    }

    fn run(f: &mut Fixture, shown: &str, held: &str, servings: u32) -> Option<Outcome> {
        let (shown, held) = (stack(&f.host, shown)?, stack(&f.host, held)?);
        resolve(f, &shown, &held, servings)
    }

    #[test]
    fn a_poured_fluid_makes_the_filled_food_and_leaves_its_container() {
        let mut f = fixture(250, 250);
        let made = run(&mut f, "test:toast", "test:honey_bottle", 1).unwrap();
        assert_eq!(name(&f.host, &made.result), "test:honey_toast");
        assert_eq!(name(&f.host, &made.leftovers[0]), "test:glass_bottle");
        assert!(made.converts_block);
        assert_eq!(made.servings, 1);
    }

    #[test]
    fn a_large_pour_needs_the_servings_to_take_it_all() {
        let mut f = fixture(750, 250);
        assert!(run(&mut f, "test:toast", "test:honey_bottle", 2).is_none());
        let made = run(&mut f, "test:toast", "test:honey_bottle", 3).unwrap();
        assert_eq!((made.servings, made.result.count()), (3, 3));
        // 250 mB cannot be shared out by 100.
        let mut uneven = fixture(250, 100);
        assert!(run(&mut uneven, "test:toast", "test:honey_bottle", 8).is_none());
        // Too little for one serving.
        let mut short = fixture(100, 250);
        assert!(run(&mut short, "test:toast", "test:honey_bottle", 8).is_none());
    }

    #[test]
    fn an_empty_container_takes_a_serving_back() {
        let mut f = fixture(250, 250);
        let made = run(&mut f, "test:honey_bottle", "test:glass_bottle", 1).unwrap();
        assert_eq!(name(&f.host, &made.result), "test:honey_bottle");
        assert!(!made.converts_block && made.leftovers.is_empty());
    }

    #[test]
    fn an_applied_item_gives_the_deploying_result_and_its_extras() {
        let mut f = fixture(250, 250);
        let made = run(&mut f, "test:toast", "test:jam", 1).unwrap();
        assert_eq!(name(&f.host, &made.result), "test:jam_toast");
        assert_eq!(name(&f.host, &made.leftovers[0]), "test:crumbs");
        assert!(made.reconcile);
        // Crafting the two comes first, in either order.
        f.crafting.push((vec!["test:jam", "test:toast"], "test:crumbs", false));
        let made = run(&mut f, "test:toast", "test:jam", 1).unwrap();
        assert_eq!(name(&f.host, &made.result), "test:crumbs");
    }

    #[test]
    fn several_servings_are_crafted_only_by_a_shapeless_recipe() {
        let mut f = fixture(250, 250);
        let row = vec!["test:soup", "test:soup", "test:soup", "test:bowl"];
        f.crafting.push((row.clone(), "test:jam", false));
        assert!(run(&mut f, "test:soup", "test:bowl", 8).is_none());
        f.crafting.push((row, "test:jam", true));
        assert!(run(&mut f, "test:soup", "test:bowl", 2).is_none());
        assert_eq!(run(&mut f, "test:soup", "test:bowl", 8).unwrap().servings, 3);
    }

    #[test]
    fn an_uncertain_result_is_rolled() {
        let f = fixture(250, 250);
        let (_, extras) = f
            .book
            .applied("test:toast", "test:jam", &mut || 0.9)
            .unwrap();
        assert!(extras.is_empty());
    }

    #[test]
    fn one_crafting_remainder_is_given_once() {
        let f = fixture(250, 250);
        let of = |id| stack(&f.host, id).unwrap();
        let names = |list: Vec<ItemStack>| {
            list.iter().map(|s| name(&f.host, s)).collect::<Vec<_>>()
        };
        assert_eq!(
            names(reconcile(vec![of("test:bowl"), of("test:crumbs")], Some(of("test:bowl")))),
            ["test:crumbs", "test:bowl"]
        );
        assert_eq!(names(reconcile(vec![of("test:crumbs")], None)), ["test:crumbs"]);
    }

    #[test]
    fn a_rolling_pin_works_single_unheated_items_only() {
        let f = fixture(250, 250);
        with_reader(&f.host, |read| {
            let of = |json: Value| read.rolling(&json).is_some();
            let out = json!([{"id": "test:crumbs"}]);
            assert!(of(json!({"ingredients": ["test:toast"], "results": out})));
            assert!(!of(json!({"ingredients": ["test:toast", "test:jam"], "results": out})));
            assert!(!of(
                json!({"ingredients": ["test:toast"], "heat_requirement": "heated", "results": out})
            ));
            assert!(!of(
                json!({"ingredients": [{"fluid": "test:honey", "amount": 250}], "results": out})
            ));
            assert!(!of(json!({
                "ingredients": ["test:toast"],
                "results": [{"id": "test:honey", "amount": 250}]
            })));
        });
    }

    #[test]
    fn a_cutting_recipe_asks_for_its_tool() {
        let f = fixture(250, 250);
        let cutting = with_reader(&f.host, |read| {
            read.cutting(&json!({
                "ingredients": ["test:toast"],
                "result": [{"item": {"id": "test:crumbs", "count": 2}}],
                "tool": [{"action": "axe_dig"}, "test:knife"]
            }))
            .unwrap()
        });
        assert_eq!(cutting.outputs[0].stack.count(), 2);
        let book = Book { cutting: vec![cutting], ..Book::default() };
        assert_eq!(book.worked("test:toast", "test:knife", false).count(), 1);
        assert_eq!(book.worked("test:toast", "#minecraft:axes", false).count(), 1);
        assert_eq!(book.worked("test:toast", "test:spoon", true).count(), 0);
        assert_eq!(book.worked("test:jam", "test:knife", false).count(), 0);
    }
}
