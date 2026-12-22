//! What one held item gives to a tank or takes from it without a tank of its own: Create's
//! `create:emptying` and `create:filling` recipes and the bottles of `GenericItemEmptying` and
//! `GenericItemFilling`. The recipes are read at each data load.

use mod_api::serde_json::Value;
use mod_api::{
    Components, Compound, FluidStack, Host, Identifier, Ingredient, ItemStack, ReloadContext, Tag,
};
use std::sync::{Arc, LazyLock, RwLock};

const GLASS_BOTTLE: &str = "minecraft:glass_bottle";
const WATER: &str = "minecraft:water";
/// Create's potion fluid, told apart by its components.
const POTION_FLUID: &str = "create:potion";
const CONTENTS: &str = "minecraft:potion_contents";
const BOTTLE_TYPE: &str = "create:potion_fluid_bottle_type";
/// What a bottle holds (`PotionFluidHandler`).
const BOTTLE: u32 = 250;
/// The bottles of `PotionFluid.BottleType`.
const BOTTLES: [(&str, &str); 3] = [
    ("minecraft:potion", "regular"),
    ("minecraft:splash_potion", "splash"),
    ("minecraft:lingering_potion", "lingering"),
];

/// A `create:filling` recipe: `amount` mB of a fluid make the item into the first result.
struct Filling {
    item: Ingredient,
    fluid: Wanted,
    amount: u32,
    result: ItemStack,
}

/// A `create:emptying` recipe: the item gives `fluid` and leaves `rest`.
struct Emptying {
    item: Ingredient,
    fluid: FluidStack,
    rest: Option<ItemStack>,
}

/// The fluid a filling takes (`SizedFluidIngredient`).
struct Wanted {
    fluids: Fluids,
    /// The components it must have (`DataComponentFluidIngredient`, not strict).
    components: Option<Compound>,
}

enum Fluids {
    Named(Vec<String>),
    Tag(String),
}

#[derive(Default)]
pub struct Book {
    filling: Vec<Filling>,
    emptying: Vec<Emptying>,
}

static BOOK: LazyLock<RwLock<Arc<Book>>> = LazyLock::new(RwLock::default);

/// The recipes of the last data load.
pub fn book() -> Arc<Book> {
    BOOK.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Reads the recipes after a data load.
pub fn load(cx: &dyn ReloadContext) {
    let item = |json: &Value| {
        let json = crate::fan_recipes::ingredient_json(json);
        cx.recipe_ingredient(&json.to_string()).ok()?
    };
    let stack = |json: &Value| cx.recipe_result(&json.to_string()).ok()?;
    let filling = |json: &Value| {
        let ingredients = json["ingredients"].as_array()?;
        let (fluid, amount) = wanted(ingredients.iter().find(|one| is_fluid(one))?)?;
        Some(Filling {
            item: item(ingredients.iter().find(|one| !is_fluid(one))?)?,
            fluid,
            amount,
            result: stack(json["results"].get(0)?)?,
        })
    };
    let emptying = |json: &Value| {
        let results = json["results"].as_array()?;
        let (wanted, amount) = wanted(results.iter().find(|one| is_fluid(one))?)?;
        let Fluids::Named(names) = &wanted.fluids else {
            return None;
        };
        let mut fluid = FluidStack::new(cx.fluid_key(names.first()?)?, amount);
        fluid.components = wanted.components.map(|patch| Box::new(Components::from(patch)));
        Some(Emptying {
            item: item(json["ingredients"].get(0)?)?,
            fluid,
            rest: results.iter().find(|one| !is_fluid(one)).and_then(stack),
        })
    };
    let recipes = |kind| cx.recipes_of_type(kind);
    let book = Book {
        filling: recipes("create:filling").iter().filter_map(|r| filling(&r.json)).collect(),
        emptying: recipes("create:emptying").iter().filter_map(|r| emptying(&r.json)).collect(),
    };
    *BOOK.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(book);
}

/// Only a fluid has an `amount`; an item has a `count`.
fn is_fluid(json: &Value) -> bool {
    json.get("amount").is_some()
}

/// A recipe's fluid and how many mB of it.
fn wanted(json: &Value) -> Option<(Wanted, u32)> {
    let amount = u32::try_from(json["amount"].as_u64()?).ok().filter(|amount| *amount > 0)?;
    let named = |json: &Value| match json {
        Value::String(id) => Some(vec![id.clone()]),
        Value::Array(ids) => ids.iter().map(|id| id.as_str().map(str::to_owned)).collect(),
        _ => None,
    };
    let fluids = match json["tag"].as_str() {
        Some(tag) => Fluids::Tag(tag.to_owned()),
        None => Fluids::Named(
            ["fluid", "fluids", "id"].iter().find_map(|key| named(&json[*key]))?,
        ),
    };
    let components = match &json["components"] {
        Value::Null => None,
        json => match nbt(json)? {
            Tag::Compound(patch) => Some(patch),
            _ => return None,
        },
    };
    Some((Wanted { fluids, components }, amount))
}

/// JSON as the NBT a component is kept in.
fn nbt(json: &Value) -> Option<Tag> {
    Some(match json {
        Value::String(text) => Tag::String(text.as_str().into()),
        Value::Bool(value) => Tag::Byte(i8::from(*value)),
        Value::Number(number) => {
            if let Some(whole) = number.as_i64() {
                i32::try_from(whole).map_or(Tag::Long(whole), Tag::Int)
            } else {
                Tag::Double(number.as_f64()?.to_bits())
            }
        }
        Value::Array(list) => Tag::List(list.iter().map(nbt).collect::<Option<_>>()?),
        Value::Object(map) => Tag::Compound(
            map.iter()
                .map(|(key, value)| Some((key.as_str().into(), nbt(value)?)))
                .collect::<Option<_>>()?,
        ),
        Value::Null => return None,
    })
}

/// A component of a fluid.
fn component<'a>(fluid: &'a FluidStack, id: &str) -> Option<&'a Tag> {
    fluid.components.as_deref()?.as_nbt().get(&id.into())
}

#[cfg(not(test))]
pub(crate) fn fluid_id(host: &dyn Host, key: mod_api::FluidKey) -> Option<&str> {
    key.id(host)
}

#[cfg(test)]
pub(crate) fn fluid_id(host: &dyn Host, key: mod_api::FluidKey) -> Option<&'static str> {
    [
        WATER,
        "minecraft:lava",
        POTION_FLUID,
        "create_dragons_plus:dragon_breath",
    ]
    .into_iter()
    .find(|id| host.fluid_key(id) == Some(key))
}

impl Wanted {
    fn test(&self, host: &dyn Host, fluid: &FluidStack) -> bool {
        let Some(key) = fluid.key() else {
            return false;
        };
        let named = match &self.fluids {
            Fluids::Named(ids) => fluid_id(host, key).is_some_and(|id| ids.iter().any(|one| one == id)),
            Fluids::Tag(tag) => Identifier::parse(tag)
                .ok()
                .and_then(|id| host.tags().key(&id))
                .and_then(|tag| host.tags().fluid_in_tag(key, tag.typed()))
                .unwrap_or(false),
        };
        named
            && self.components.iter().flat_map(|patch| patch.iter()).all(|(id, value)| {
                let id = id.to_string_lossy();
                component(fluid, &id) == Some(value)
            })
    }
}

fn item(host: &dyn Host, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, 1)
}

/// The potion an item's or fluid's `minecraft:potion_contents` names, when it names nothing else.
fn plain_potion(contents: &Tag) -> Option<String> {
    match contents {
        Tag::String(id) => Some(id.to_string_lossy()),
        Tag::Compound(contents) if contents.len() == 1 => match contents.get(&"potion".into())? {
            Tag::String(id) => Some(id.to_string_lossy()),
            _ => None,
        },
        _ => None,
    }
}

impl Book {
    /// `GenericItemEmptying.emptyItem`: the fluid one of `held` gives and what is left of it.
    pub fn empty(&self, host: &dyn Host, held: &ItemStack) -> Option<(FluidStack, Option<ItemStack>)> {
        if let Some(recipe) = self.emptying.iter().find(|recipe| recipe.item.test(host, held)) {
            return Some((recipe.fluid.clone(), recipe.rest.clone()));
        }
        let id = held.item().id(host)?;
        let (_, bottle) = BOTTLES.iter().find(|(item, _)| *item == id)?;
        let contents = held.components()?.as_nbt().get(&CONTENTS.into())?;
        let water = *bottle == "regular" && plain_potion(contents).as_deref() == Some(WATER);
        let fluid = if water {
            FluidStack::new(host.fluid_key(WATER)?, BOTTLE)
        } else {
            let mut fluid = FluidStack::new(host.fluid_key(POTION_FLUID)?, BOTTLE);
            fluid.components = Some(Box::new(Components::from(Compound::from([
                (CONTENTS.into(), contents.clone()),
                (BOTTLE_TYPE.into(), Tag::String((*bottle).into())),
            ]))));
            fluid
        };
        Some((fluid, item(host, GLASS_BOTTLE)))
    }

    /// `FluidHatchFillingRecipeTransfer` and `GenericItemFilling`: how many mB of `fluid` one of
    /// `held` takes, and what it becomes.
    pub fn fill(&self, host: &dyn Host, held: &ItemStack, fluid: &FluidStack) -> Option<(u32, ItemStack)> {
        let recipe = self
            .filling
            .iter()
            .find(|recipe| recipe.item.test(host, held) && recipe.fluid.test(host, fluid));
        if let Some(recipe) = recipe {
            return Some((recipe.amount, recipe.result.clone()));
        }
        if held.item().id(host) != Some(GLASS_BOTTLE) {
            return None;
        }
        let (bottle, contents) = match fluid_id(host, fluid.key()?)? {
            WATER => {
                let water = Compound::from([("potion".into(), Tag::String(WATER.into()))]);
                (BOTTLES[0].0, Tag::Compound(water))
            }
            POTION_FLUID => {
                let kind = match component(fluid, BOTTLE_TYPE) {
                    Some(Tag::String(kind)) => kind.to_string_lossy(),
                    _ => BOTTLES[0].1.to_owned(),
                };
                let (bottle, _) = BOTTLES.iter().find(|(_, of)| *of == kind)?;
                (*bottle, component(fluid, CONTENTS)?.clone())
            }
            _ => return None,
        };
        let mut made = item(host, bottle)?;
        made.apply_components(&Compound::from([(CONTENTS.into(), contents)])).ok()?;
        Some((BOTTLE, made))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::filter::tests::stack;
    use mod_api::prelude::BlockStatesHost;
    use mod_api::serde_json::json;
    use mod_api::testing::FakeHost;

    /// A host that knows the bottles, their fluids and dragon breath.
    pub fn bottles() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = [
            GLASS_BOTTLE,
            "minecraft:potion",
            "minecraft:splash_potion",
            "minecraft:lingering_potion",
            "minecraft:dragon_breath",
            "minecraft:stone",
        ];
        let ids = ids.map(|id| Identifier::parse(id).unwrap());
        host.registries.resolve_items(ids).unwrap();
        host.registries
            .resolve_fluids([WATER, POTION_FLUID, "create_dragons_plus:dragon_breath"])
            .unwrap();
        host
    }

    #[test]
    fn a_bottle_comes_back_as_it_was_poured() {
        let mut host = bottles();
        let book = Book::default();
        let glass = item(&host, GLASS_BOTTLE).unwrap();
        for (bottle, potion, fluid) in [
            ("minecraft:potion", WATER, WATER),
            ("minecraft:potion", "minecraft:swiftness", POTION_FLUID),
            ("minecraft:splash_potion", WATER, POTION_FLUID),
            ("minecraft:lingering_potion", "minecraft:healing", POTION_FLUID),
        ] {
            let mut held = item(&host, bottle).unwrap();
            let contents = Compound::from([("potion".into(), Tag::String(potion.into()))]);
            held.apply_components(&Compound::from([(CONTENTS.into(), Tag::Compound(contents))]))
                .unwrap();
            let (poured, rest) = book.empty(&host, &held).unwrap();
            assert_eq!(fluid_id(&host, poured.key().unwrap()), Some(fluid));
            assert_eq!((poured.amount, rest.as_ref()), (BOTTLE, Some(&glass)));
            assert_eq!(book.fill(&host, &glass, &poured), Some((BOTTLE, held)));
        }
        let stone = stack(&mut host, "minecraft:stone", 1);
        assert!(book.empty(&host, &stone).is_none());
    }

    #[test]
    fn a_recipes_fluid_is_read_with_its_components() {
        let host = bottles();
        let night = json!({"amount": 25, "fluids": "create:potion", "components": {
            "create:potion_fluid_bottle_type": "regular",
            "minecraft:potion_contents": {"potion": "minecraft:night_vision"}}});
        let (night, amount) = wanted(&night).unwrap();
        assert_eq!(amount, 25);
        let potion = |id: &str| {
            let mut fluid = FluidStack::new(host.fluid_key(POTION_FLUID).unwrap(), 1);
            let contents = Compound::from([("potion".into(), Tag::String(id.into()))]);
            fluid.components = Some(Box::new(Components::from(Compound::from([
                (CONTENTS.into(), Tag::Compound(contents)),
                (BOTTLE_TYPE.into(), Tag::String("regular".into())),
            ]))));
            fluid
        };
        assert!(night.test(&host, &potion("minecraft:night_vision")));
        assert!(!night.test(&host, &potion("minecraft:swiftness")));

        let breath = json!({"type": "neoforge:single", "amount": 250,
            "fluid": "create_dragons_plus:dragon_breath"});
        let (breath, _) = wanted(&breath).unwrap();
        let of = |id: &str| FluidStack::new(host.fluid_key(id).unwrap(), 1);
        assert!(breath.test(&host, &of("create_dragons_plus:dragon_breath")));
        assert!(!breath.test(&host, &of(WATER)));
        assert!(wanted(&json!({"amount": 0, "fluid": WATER})).is_none());
    }
}
