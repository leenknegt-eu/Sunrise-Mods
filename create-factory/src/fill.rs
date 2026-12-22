//! What a held item takes from a jar and gives to one: upstream's `JarBlock.tryFillHeldItem`
//! and `tryEmptyHeldItem`, which ask Create's `FillingBySpout` and `GenericItemEmptying`.
//!
//! Both go by Create's `create:filling` and `create:emptying` recipes first, of any mod or
//! data pack, then by the glass bottle's own water rules. Items with a fluid handler of their
//! own are left to the handler interaction that follows. The recipes are read at each data load.

use crate::tank::{CAPACITY, Tank};
use mod_api::serde_json::Value;
use mod_api::{Component, Compound, Identifier, ItemStack, JavaString, ReloadContext, Tag, TagMembers};
use std::sync::{Arc, LazyLock, RwLock};

const WATER: &str = "minecraft:water";
const GLASS_BOTTLE: &str = "minecraft:glass_bottle";
const POTION: &str = "minecraft:potion";
/// What a glass bottle holds (`PotionFluidHandler.getRequiredAmountForFilledBottle`).
const BOTTLE: u32 = 250;

/// A `create:filling` recipe: any of `items` with `amount` mB of any of `fluids` makes `result`.
#[derive(Clone, Debug)]
pub struct Filling {
    pub items: Vec<String>,
    pub fluids: Vec<String>,
    pub amount: u32,
    pub result: ItemStack,
}

/// A `create:emptying` recipe: any of `items` gives `amount` mB of `fluid` and leaves `rest`.
#[derive(Clone, Debug)]
pub struct Emptying {
    pub items: Vec<String>,
    pub fluid: String,
    pub amount: u32,
    pub rest: Option<ItemStack>,
}

/// The recipes in force.
#[derive(Clone, Debug, Default)]
pub struct Book {
    pub filling: Vec<Filling>,
    pub emptying: Vec<Emptying>,
}

/// What a click with an item makes of the jar.
#[derive(Clone, Debug)]
pub struct Exchange {
    /// The jar's tank afterwards.
    pub tank: Tank,
    /// What one held item becomes; `None` when nothing is left of it.
    pub made: Option<ItemStack>,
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
    let book = Book {
        filling: context
            .recipes_of_type("create:filling")
            .iter()
            .filter_map(|recipe| read.filling(&recipe.json))
            .collect(),
        emptying: context
            .recipes_of_type("create:emptying")
            .iter()
            .filter_map(|recipe| read.emptying(&recipe.json))
            .collect(),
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
            result: (self.stack)(json["results"].get(0)?)?,
        })
    }

    pub fn emptying(&self, json: &Value) -> Option<Emptying> {
        let results = json["results"].as_array()?;
        let (fluids, amount) = results.iter().find_map(|one| self.fluid(one))?;
        Some(Emptying {
            items: (self.items)(json["ingredients"].get(0)?)?,
            fluid: fluids.into_iter().next()?,
            amount,
            rest: results
                .iter()
                .find(|one| !is_fluid(one))
                .and_then(|one| (self.stack)(one)),
        })
    }

    /// The fluids an ingredient or result names, and how much. `None` for one told apart by its
    /// components, a potion: a jar keeps a fluid's id only.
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

impl Book {
    /// `JarBlock.tryFillHeldItem`: one of the held item takes what it needs from the jar.
    /// `None` when the jar's fluid does not fill it or there is too little.
    pub fn fill_held(
        &self,
        item: &str,
        tank: &Tank,
        stack_of: &dyn Fn(&str) -> Option<ItemStack>,
    ) -> Option<Exchange> {
        let fluid = tank.fluid.as_deref().filter(|_| !tank.is_empty())?;
        let (amount, made) = self
            .filling
            .iter()
            .find(|recipe| has(&recipe.items, item) && has(&recipe.fluids, fluid))
            .map(|recipe| (recipe.amount, recipe.result.clone()))
            .or_else(|| {
                (item == GLASS_BOTTLE && fluid == WATER)
                    .then(|| water_bottle(stack_of))
                    .flatten()
                    .map(|bottle| (BOTTLE, bottle))
            })?;
        if amount > tank.amount {
            return None;
        }
        let mut left = tank.clone();
        left.drain(fluid, amount);
        Some(Exchange {
            tank: left,
            made: Some(made),
        })
    }

    /// `JarBlock.tryEmptyHeldItem`: one of the held item is emptied into the jar, if all of its
    /// fluid fits.
    pub fn empty_held(
        &self,
        item: &str,
        is_water_bottle: bool,
        tank: &Tank,
        stack_of: &dyn Fn(&str) -> Option<ItemStack>,
    ) -> Option<Exchange> {
        let recipe = self
            .emptying
            .iter()
            .find(|recipe| has(&recipe.items, item));
        let (fluid, amount, made) = match recipe {
            Some(recipe) => (recipe.fluid.as_str(), recipe.amount, recipe.rest.clone()),
            None if is_water_bottle => (WATER, BOTTLE, stack_of(GLASS_BOTTLE)),
            None => return None,
        };
        if amount > CAPACITY {
            return None;
        }
        let mut filled = tank.clone();
        (filled.fill(fluid, amount) == amount).then_some(Exchange { tank: filled, made })
    }
}

/// `minecraft:potion_contents` as written.
#[derive(Clone, Copy)]
struct PotionContents;

impl Component for PotionContents {
    type Value = Tag;
    fn id(&self) -> &str {
        "minecraft:potion_contents"
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

fn has(ids: &[String], id: &str) -> bool {
    ids.iter().any(|one| one == id)
}

fn water_bottle(stack_of: &dyn Fn(&str) -> Option<ItemStack>) -> Option<ItemStack> {
    let mut bottle = stack_of(POTION)?;
    let contents = Compound::from([(JavaString::from("potion"), Tag::String(WATER.into()))]);
    bottle.set(&PotionContents, Tag::Compound(contents)).ok()?;
    Some(bottle)
}

/// Whether `stack` is a plain bottle of water. The other potions are a fluid with components,
/// which a jar does not keep.
pub fn is_water_bottle(item: &str, stack: &ItemStack) -> bool {
    if item != POTION {
        return false;
    }
    match stack.get(&PotionContents) {
        Some(Tag::Compound(contents)) => {
            contents.get(&"potion".into()) == Some(&Tag::String(WATER.into()))
                && contents.get(&"custom_effects".into()).is_none()
        }
        Some(Tag::String(potion)) => potion.to_string_lossy() == WATER,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::serde_json::json;
    use mod_api::testing::FakeHost;

    const ITEMS: [&str; 7] = [
        "minecraft:bread",
        "minecraft:honey_bottle",
        GLASS_BOTTLE,
        POTION,
        "create_factory:waffle",
        "create_factory:chocolate_waffle",
        "create_factory:glow_berries_jam_roll",
    ];

    /// Runs `test` with a source of stacks of [`ITEMS`].
    fn with_items(test: impl FnOnce(&FakeHost, &dyn Fn(&str) -> Option<ItemStack>)) {
        let mut host = FakeHost::default();
        host.registries
            .resolve_items(ITEMS.map(|id| Identifier::parse(id).unwrap()).to_vec())
            .unwrap();
        let host = host;
        test(&host, &|id| {
            Some(ItemStack::of(host.item_key(&Identifier::parse(id).ok()?)?))
        });
    }

    fn reader_book(
        stack_of: &dyn Fn(&str) -> Option<ItemStack>,
        filling: &[Value],
        emptying: &[Value],
    ) -> Book {
        let read = Reader {
            items: &|json| Some(vec![json.as_str()?.to_owned()]),
            stack: &|json| stack_of(json["id"].as_str()?),
            fluids_in: &|tag| match tag {
                "c:honey" => vec!["create:honey".to_owned()],
                _ => Vec::new(),
            },
        };
        Book {
            filling: filling.iter().filter_map(|r| read.filling(r)).collect(),
            emptying: emptying.iter().filter_map(|r| read.emptying(r)).collect(),
        }
    }

    fn id(host: &FakeHost, stack: &Option<ItemStack>) -> String {
        stack.as_ref().unwrap().item().id(host).unwrap().to_owned()
    }

    #[test]
    fn a_shipped_filling_recipe_fills_the_held_item_from_the_jar() {
        with_items(|host, stack_of| {
            let mut shipped = Vec::new();
            for entry in std::fs::read_dir("data/create_factory/recipe").unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "json") {
                    let json: Value =
                        mod_api::serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
                    if json["type"] == "create:filling" {
                        shipped.push(json);
                    }
                }
            }
            assert!(!shipped.is_empty());
            let book = reader_book(stack_of, &shipped, &[]);
            let jar = Tank::of("create_factory:glow_berries_jam", 400);
            let got = book.fill_held("minecraft:bread", &jar, stack_of).unwrap();
            assert_eq!(id(host, &got.made), "create_factory:glow_berries_jam_roll");
            assert_eq!(got.tank, Tank::of("create_factory:glow_berries_jam", 150));
            // Too little left for a second, and another jam makes nothing of a waffle's fluid.
            assert!(book.fill_held("minecraft:bread", &got.tank, stack_of).is_none());
            assert!(book.fill_held("minecraft:stone", &jar, stack_of).is_none());
        });
    }

    #[test]
    fn a_fluid_tag_matches_each_of_its_fluids() {
        with_items(|host, stack_of| {
            let book = reader_book(
                stack_of,
                &[json!({
                    "ingredients": [
                        GLASS_BOTTLE,
                        {"type": "neoforge:tag", "amount": 250, "tag": "c:honey"}
                    ],
                    "results": [{"id": "minecraft:honey_bottle"}]
                })],
                &[],
            );
            let got = book
                .fill_held(GLASS_BOTTLE, &Tank::of("create:honey", 250), stack_of)
                .unwrap();
            assert_eq!(id(host, &got.made), "minecraft:honey_bottle");
            assert!(got.tank.is_empty());
        });
    }

    #[test]
    fn a_potion_recipe_is_not_read_as_any_potion() {
        with_items(|_, stack_of| {
            let book = reader_book(
                stack_of,
                &[json!({
                    "ingredients": [
                        "minecraft:bread",
                        {
                            "type": "neoforge:components",
                            "amount": 25,
                            "fluids": "create:potion",
                            "components": {"minecraft:potion_contents": {"potion": "minecraft:strong_healing"}}
                        }
                    ],
                    "results": [{"id": "create_factory:waffle"}]
                })],
                &[],
            );
            assert!(book.filling.is_empty());
        });
    }

    #[test]
    fn a_glass_bottle_takes_water_and_gives_it_back() {
        with_items(|host, stack_of| {
            let book = Book::default();
            let filled = book
                .fill_held(GLASS_BOTTLE, &Tank::of(WATER, 1000), stack_of)
                .unwrap();
            let bottle = filled.made.clone().unwrap();
            assert_eq!(filled.tank, Tank::of(WATER, 750));
            assert!(is_water_bottle(bottle.item().id(host).unwrap(), &bottle));

            let emptied = book.empty_held(POTION, true, &filled.tank, stack_of).unwrap();
            assert_eq!(id(host, &emptied.made), GLASS_BOTTLE);
            assert_eq!(emptied.tank, Tank::of(WATER, 1000));
            // Another potion is not water.
            let mut healing = stack_of(POTION).unwrap();
            healing
                .set(
                    &PotionContents,
                    Tag::Compound(Compound::from([(
                        "potion".into(),
                        Tag::String("minecraft:healing".into()),
                    )])),
                )
                .unwrap();
            assert!(!is_water_bottle(POTION, &healing));
            assert!(book.empty_held(POTION, false, &filled.tank, stack_of).is_none());
        });
    }

    #[test]
    fn an_item_is_emptied_only_when_all_of_it_fits() {
        with_items(|host, stack_of| {
            let book = reader_book(
                stack_of,
                &[],
                &[json!({
                    "ingredients": ["minecraft:honey_bottle"],
                    "results": [
                        {"id": GLASS_BOTTLE},
                        {"amount": 250, "id": "create:honey"}
                    ]
                })],
            );
            let empty = |tank: &Tank| book.empty_held("minecraft:honey_bottle", false, tank, stack_of);
            let got = empty(&Tank::default()).unwrap();
            assert_eq!(id(host, &got.made), GLASS_BOTTLE);
            assert_eq!(got.tank, Tank::of("create:honey", 250));
            assert!(empty(&Tank::of("create:honey", CAPACITY - 250)).is_some());
            assert!(empty(&Tank::of("create:honey", CAPACITY - 249)).is_none());
            assert!(empty(&Tank::of(WATER, 1)).is_none());
        });
    }
}
