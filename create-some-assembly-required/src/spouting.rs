//! Filling sandwiches and bread under a Create spout: upstream's `FillingBySpoutMixin` with its
//! `sandwich_spouting` and `sandwich_potion_spouting` recipes, through
//! `create::api::spouting::register_item_filling`.
//!
//! A sandwich, or an item of the bread tag, on a belt or depot takes the first recipe that
//! matches the spout's fluid: the recipe's item becomes the top layer of a sandwich of what
//! was there.

use crate::contents::{self, Layer};
use crate::ids;
use crate::json;
use mod_api::serde_json::Value;
use mod_api::*;
use std::sync::{Arc, LazyLock, RwLock};

/// The recipe type both serializers are listed under (`ModRecipeTypes.SANDWICH_SPOUTING`), and
/// the fluid recipe's serializer.
pub const SPOUTING: &str = "someassemblyrequired:sandwich_spouting";
/// The potion recipe's serializer.
pub const POTION_SPOUTING: &str = "someassemblyrequired:sandwich_potion_spouting";

const POTION_FLUID: &str = "create:potion";
/// `PotionFluidHandler.getRequiredAmountForFilledBottle`.
const BOTTLE_AMOUNT: u32 = 250;

#[derive(Clone, Debug, PartialEq)]
enum Recipe {
    /// `SandwichFluidSpoutingRecipe`: a fluid ingredient and the layer it makes.
    Fluid {
        fluid: FluidRef,
        amount: u32,
        layer: Layer,
    },
    /// `SandwichPotionSpoutingRecipe`: a regular potion fluid makes its bottle.
    Potion,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FluidRef {
    Id(String),
    Tag(Identifier),
}

static RECIPES: LazyLock<RwLock<Arc<[Recipe]>>> = LazyLock::new(|| RwLock::new(Arc::from([])));

pub fn register(registrar: &mut dyn Registrar) {
    registrar.register_recipe_type(SPOUTING);
    registrar.register_raw_recipe_serializer(SPOUTING, SPOUTING);
    registrar.register_raw_recipe_serializer(POTION_SPOUTING, SPOUTING);
    #[cfg(not(test))]
    if let Err(error) = create::api::spouting::register_item_filling(SPOUTING, |query, simulate| {
        fill(query.host, query.stack, query.fluid, &query.fluid_key, simulate)
            .map(|(drain, output)| create::api::spouting::ItemFillResult::new(drain, output))
    }) {
        log::error!("sandwiches cannot be filled by spouts: {error}");
    }
}

/// Reads the recipes in force after a data load.
pub fn reload(context: &dyn ReloadContext) {
    let recipes = context
        .recipes_of_type(SPOUTING)
        .iter()
        .filter_map(|recipe| {
            let parsed = parse(&recipe.json);
            if parsed.is_none() {
                log::warn!("{}: malformed sandwich spouting recipe", recipe.id);
            }
            parsed
        })
        .collect();
    publish(recipes);
}

fn publish(recipes: Arc<[Recipe]>) {
    *RECIPES.write().unwrap_or_else(|e| e.into_inner()) = recipes;
}

fn parse(json: &Value) -> Option<Recipe> {
    if json["type"].as_str() == Some(POTION_SPOUTING) {
        return Some(Recipe::Potion);
    }
    let ingredient = &json["fluid"];
    let fluid = match ingredient["fluid"].as_str() {
        Some(id) => FluidRef::Id(Identifier::parse(id).ok()?.to_string()),
        None => FluidRef::Tag(Identifier::parse(ingredient["tag"].as_str()?).ok()?),
    };
    let amount = u32::try_from(ingredient["amount"].as_u64()?).ok()?;
    json["result"]["id"].as_str()?;
    let mut layer = json::compound_from_json(&json["result"]);
    layer.insert("count".into(), Tag::Int(1));
    (amount > 0).then_some(Recipe::Fluid {
        fluid,
        amount,
        layer: Layer::new(layer),
    })
}

impl Recipe {
    /// What it drains and the layer it makes of the fluid; `None` when it is for another fluid.
    fn matching(&self, host: &dyn Host, fluid: &str, fluid_key: &str) -> Option<(u32, Layer)> {
        match self {
            Self::Potion => (fluid == POTION_FLUID)
                .then(|| potion_layer(fluid_key))
                .flatten()
                .map(|layer| (BOTTLE_AMOUNT, layer)),
            Self::Fluid {
                fluid: wanted,
                amount,
                layer,
            } => {
                let matches = match wanted {
                    FluidRef::Id(id) => id == fluid,
                    FluidRef::Tag(tag) => host.tags().key(tag).is_some_and(|tag| {
                        host.fluid_key(fluid).is_some_and(|fluid| {
                            fluid.is_in_tag(host.tags(), tag.typed()) == Some(true)
                        })
                    }),
                };
                matches.then(|| (*amount, layer.clone()))
            }
        }
    }
}

/// `FillingBySpoutMixin`: how much of the fluid one item of `stack` takes, and the sandwich it
/// becomes. `None` for an item that is neither a sandwich nor bread, a fluid no recipe takes,
/// or a sandwich with no room for one more layer.
///
/// With `simulate` the sandwich's food is not worked out: only its presence is read.
fn fill(
    host: &dyn Host,
    stack: &ItemStack,
    fluid: &str,
    fluid_key: &str,
    simulate: bool,
) -> Option<(u32, ItemStack)> {
    let is_sandwich = stack.item().id(host) == Some(ids::SANDWICH_ITEM);
    if !is_sandwich && !crate::tags::item_key_in_tag(host, stack.item(), ids::SANDWICH_BREAD) {
        return None;
    }
    // One for the new layer, whatever its ingredient's height; bread alone counts nothing.
    let height = if is_sandwich {
        contents::total_height_of_layers(&contents::layers(stack)) + 1
    } else {
        1
    };
    if height > crate::config::values().maximum_sandwich_height {
        return None;
    }
    let recipes = RECIPES.read().unwrap_or_else(|e| e.into_inner()).clone();
    let (drain, layer) = recipes
        .iter()
        .find_map(|recipe| recipe.matching(host, fluid, fluid_key))?;
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    let filled = contents::of(host, &[one, layer.to_stack(host)?])?;
    let filled = if simulate {
        filled
    } else {
        crate::foods::refresh(host, &filled)
    };
    Some((drain, filled))
}

/// The potion bottle a regular potion fluid fills (`PotionFluidHandler.fillBottle`), read from
/// the fluid as Create saves it whole: `minecraft:potion|<contents>`. Splash and lingering
/// potion fluids are not for sandwiches.
///
/// The contents are a potion id alone, or, with anything custom,
/// `<potion>;<colour>;n<name>;<effects>;<colour effects>`, the name in hex and the effects the
/// hex of their list's network NBT.
fn potion_layer(fluid_key: &str) -> Option<Layer> {
    let encoded = fluid_key.strip_prefix("minecraft:potion|")?;
    let mut contents = Compound::new();
    let mut fields = encoded.split(';');
    let potion = fields.next()?;
    if !potion.is_empty() {
        contents.insert("potion".into(), Tag::String(potion.into()));
    }
    if let Some(colour) = fields.next() {
        let (name, effects) = (fields.next()?, fields.next()?);
        if !colour.is_empty() {
            contents.insert("custom_color".into(), Tag::Int(colour.parse().ok()?));
        }
        if let Some(name) = name.strip_prefix('n') {
            let name = String::from_utf8(unhex(name)?).ok()?;
            contents.insert("custom_name".into(), Tag::String(name.as_str().into()));
        }
        if !effects.is_empty() {
            let (effects, _) = Tag::from_network_bytes(&unhex(effects)?, None).ok()?;
            contents.insert("custom_effects".into(), effects);
        }
    }
    Some(Layer::new(Compound::from_iter([
        ("id".into(), Tag::String("minecraft:potion".into())),
        ("count".into(), Tag::Int(1)),
        (
            "components".into(),
            Tag::Compound(Compound::from_iter([(
                "minecraft:potion_contents".into(),
                Tag::Compound(contents),
            )])),
        ),
    ])))
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len() / 2)
        .map(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    const BREAD: &str = ids::BREAD_SLICE;

    /// The shipped recipes with the items and the bread tag they need, in a fake host.
    fn with_game(test: impl FnOnce(&FakeHost)) {
        let dir = format!(
            "{}/data/someassemblyrequired/recipe/sandwich_spouting",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        let tags = crate::tags::ItemTags {
            sandwich_bread: [BREAD.to_owned()].into(),
            burger_buns: Default::default(),
        };
        crate::tags::with_tags(tags, || {
            publish(
                files
                    .iter()
                    .map(|path| {
                        let text = std::fs::read_to_string(path).unwrap();
                        parse(&serde_json::from_str(&text).unwrap())
                            .unwrap_or_else(|| panic!("{}", path.display()))
                    })
                    .collect(),
            );
            let mut host = FakeHost::new();
            let items = [
                BREAD,
                ids::SANDWICH_ITEM,
                "minecraft:potion",
                "minecraft:honey_bottle",
                "minecraft:milk_bucket",
                "create:builders_tea",
                "create:chocolate_bucket",
                "minecraft:stone",
            ];
            host.registries
                .resolve_items(items.map(|id| Identifier::parse(id).unwrap()).to_vec())
                .unwrap();
            for item in items {
                // The fake host has no crafting remainders, which are asked without this.
                host.registries.item_component(
                    item,
                    "minecraft:use_remainder",
                    Tag::Compound(Compound::new()),
                );
            }
            test(&host);
        });
    }

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    fn layer_ids(stack: &ItemStack) -> Vec<String> {
        contents::layers(stack).iter().map(Layer::id).collect()
    }

    #[test]
    fn bread_becomes_a_sandwich_with_the_fluid_on_top() {
        with_game(|host| {
            for (fluid, layer) in [
                ("create:honey", "minecraft:honey_bottle"),
                ("minecraft:milk", "minecraft:milk_bucket"),
                ("create:tea", "create:builders_tea"),
                ("create:chocolate", "create:chocolate_bucket"),
                ("minecraft:water", "minecraft:potion"),
            ] {
                let (drain, made) =
                    fill(host, &stack(host, BREAD, 5), fluid, fluid, false).expect(fluid);
                assert_eq!(drain, 250, "{fluid}");
                assert_eq!(made.item().id(host), Some(ids::SANDWICH_ITEM));
                assert_eq!(made.count(), 1, "one item of the stack");
                assert_eq!(layer_ids(&made), [BREAD, layer]);
                assert!(crate::foods::has_baked_effects(&made), "{fluid}");
            }
        });
    }

    #[test]
    fn a_sandwich_keeps_its_layers_below_the_new_one() {
        with_game(|host| {
            let (_, one) = fill(host, &stack(host, BREAD, 1), "create:honey", "", false).unwrap();
            let (_, two) = fill(host, &one, "minecraft:milk", "", false).unwrap();
            assert_eq!(
                layer_ids(&two),
                [BREAD, "minecraft:honey_bottle", "minecraft:milk_bucket"]
            );
        });
    }

    #[test]
    fn other_items_and_other_fluids_pass() {
        with_game(|host| {
            let stone = stack(host, "minecraft:stone", 1);
            assert!(fill(host, &stone, "create:honey", "create:honey", true).is_none());
            let bread = stack(host, BREAD, 1);
            assert!(fill(host, &bread, "minecraft:lava", "minecraft:lava", true).is_none());
        });
    }

    #[test]
    fn a_full_sandwich_is_not_filled() {
        with_game(|host| {
            let height = crate::config::values().maximum_sandwich_height as usize;
            let of = |layers: usize| {
                contents::with_contents(
                    host,
                    &stack(host, ids::SANDWICH_ITEM, 1),
                    &vec![stack(host, "minecraft:stone", 1); layers],
                )
            };
            assert!(fill(host, &of(height - 1), "create:honey", "", true).is_some());
            assert!(fill(host, &of(height), "create:honey", "", true).is_none());
        });
    }

    #[test]
    fn a_potion_fluid_adds_its_own_bottle() {
        with_game(|host| {
            let bread = stack(host, BREAD, 1);
            let potion = |key: &str| {
                fill(host, &bread, POTION_FLUID, key, false).map(|(drain, made)| {
                    assert_eq!(drain, 250);
                    contents::layers(&made)[1]
                        .component("minecraft:potion_contents")
                        .cloned()
                        .unwrap()
                })
            };
            assert_eq!(
                potion("minecraft:potion|minecraft:swiftness"),
                Some(Tag::Compound(Compound::from_iter([(
                    "potion".into(),
                    Tag::String("minecraft:swiftness".into())
                )])))
            );
            // Only the regular bottle is a sandwich filling.
            assert!(potion("minecraft:splash_potion|minecraft:swiftness").is_none());
            assert!(potion("minecraft:lingering_potion|minecraft:swiftness").is_none());

            let effects = Tag::List(vec![Tag::Compound(Compound::from_iter([
                ("id".into(), Tag::String("minecraft:glowing".into())),
                ("duration".into(), Tag::Int(40)),
            ]))]);
            let hex: String = effects
                .to_network_bytes()
                .unwrap()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            let key = format!("minecraft:potion|;-13083194;n6a616d;{hex};minecraft:glowing,0,1");
            assert_eq!(
                potion(&key),
                Some(Tag::Compound(Compound::from_iter([
                    ("custom_color".into(), Tag::Int(-13_083_194)),
                    ("custom_name".into(), Tag::String("jam".into())),
                    ("custom_effects".into(), effects),
                ])))
            );
            // A key this port cannot read makes nothing.
            assert!(potion("minecraft:potion|minecraft:swiftness;zz;;;").is_none());
        });
    }

    #[test]
    fn a_potion_layer_gives_the_sandwich_its_effects() {
        with_game(|host| {
            let (_, made) = fill(
                host,
                &stack(host, BREAD, 1),
                POTION_FLUID,
                "minecraft:potion|minecraft:strong_swiftness",
                false,
            )
            .unwrap();
            let food = crate::foods::of_layers(host, &contents::layers(&made));
            let speed = food
                .effects
                .iter()
                .find(|e| {
                    e.effect.get(&"id".into()) == Some(&Tag::String("minecraft:speed".into()))
                })
                .expect("the potion's effect");
            assert_eq!(speed.probability, 1.0);
            assert_eq!(speed.effect.get(&"amplifier".into()), Some(&Tag::Int(1)));
            assert_eq!(speed.effect.get(&"duration".into()), Some(&Tag::Int(1800)));
        });
    }

    #[test]
    fn the_shipped_recipes_load_with_create() {
        for name in [
            "builders_tea",
            "chocolate_bucket",
            "honey_bottle",
            "milk_bucket",
            "potion",
            "water_bottle",
        ] {
            let text = std::fs::read_to_string(format!(
                "{}/data/someassemblyrequired/recipe/sandwich_spouting/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            assert!(!text.contains("neoforge:never"), "{name} is switched off");
        }
    }
}
