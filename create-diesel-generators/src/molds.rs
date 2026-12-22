//! Molds: the `mold_type` component and its names and models, compression molding under Create's
//! mechanical press (`BasinRecipeMixin`, `CompressionMoldingRecipe`) and casting by a spout over a
//! basin (`BasinSpoutCasting`).
//!
//! Neither uses the mold up. The rules are plain code, tested here; what calls Create is built only
//! outside tests.

use crate::engine::{FluidSlotSpec, parse_mold_recipe};
use mod_api::serde_json::Value;
use mod_api::{
    BuildCreativeModeTabContentsEvent, Compound, CreativeTabPlacement, CreativeTabVisibility, Host,
    Identifier, ItemNameEvent, ItemPart, ItemStack, LoopContext, Registrar,
    RegisterSelectItemModelPropertyEvent, Tag, Text,
};

pub const MOLD: &str = "createdieselgenerators:mold";
/// `CDGDataComponents.MOLD_TYPE`, which also names the item model's `select` property.
pub const MOLD_TYPE: &str = "createdieselgenerators:mold_type";
pub const COMPRESSION_MOLDING: &str = "createdieselgenerators:compression_molding";
pub const CASTING: &str = "createdieselgenerators:casting";
const CREATIVE_TAB: &str = "createdieselgenerators:main";

/// The mold types upstream registers, in the order its creative tab lists them.
pub const MOLD_TYPES: [&str; 4] = [
    "createdieselgenerators:bar",
    "createdieselgenerators:bowl",
    "createdieselgenerators:chain",
    "createdieselgenerators:lines",
];

/// `MoldItem.getMold`: the type a mold stack carries; a blank mold has none.
pub fn mold_type(stack: &ItemStack) -> Option<String> {
    match stack.components()?.as_nbt().get(&MOLD_TYPE.into())? {
        Tag::String(id) => Some(id.to_string_lossy()),
        _ => None,
    }
}

/// `stack` as a mold of `mold`.
fn with_mold_type(mut stack: ItemStack, mold: &str) -> Option<ItemStack> {
    let patch = Compound::from([(MOLD_TYPE.into(), Tag::String(mold.into()))]);
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// `MoldItem.getName`: `mold.<namespace>.<path>`.
pub fn mold_name_key(mold: &str) -> String {
    format!("mold.{}", mold.replacen(':', ".", 1))
}

struct MoldItemPart;

#[mod_api::sunrise_part]
impl ItemPart for MoldItemPart {
    fn item_name(&self, _context: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        if let Some(mold) = event.stack.project().as_ref().and_then(mold_type) {
            *event.name = Some(Text::translate(mold_name_key(&mold), Vec::new()));
        }
    }
}

/// The `select` property `assets/createdieselgenerators/items/mold.json` picks its model by
/// (`MoldItemRenderer`).
pub fn register_model_property(event: &mut RegisterSelectItemModelPropertyEvent<'_>) {
    let Ok(id) = Identifier::parse(MOLD_TYPE) else {
        return;
    };
    event.register(id, |_config| {
        Ok((
            |when: &Tag| match when {
                Tag::String(mold) => Ok(mold.to_string_lossy()),
                _ => Err("expected a mold type id".to_owned()),
            },
            |_host: &dyn mod_api::ClientHost, input: &mod_api::ItemModelPropertyInput<'_>| {
                mold_type(input.stack)
            },
        ))
    });
}

/// One mold of each type at the end of the port's tab.
pub fn fill_creative_tab(host: &dyn Host, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
    if event.tab != CREATIVE_TAB {
        return;
    }
    let Some(item) = Identifier::parse(MOLD).ok().and_then(|id| host.item_key(&id)) else {
        return;
    };
    for mold in MOLD_TYPES {
        if let Some(stack) = ItemStack::new(item, 1).and_then(|s| with_mold_type(s, mold)) {
            let _ = event.output.insert(
                CreativeTabPlacement::Last,
                stack,
                CreativeTabVisibility::Both,
            );
        }
    }
}

/// `BasinRecipeMixin`: the last mold in the basin (its input slots, then its outputs) has to be of
/// the recipe's type. `molds` are the types of the basin's mold items, blank ones as `None`.
pub fn press_allows(recipe: &Value, molds: &[Option<String>]) -> bool {
    match (recipe.get("mold").and_then(Value::as_str), molds.last()) {
        (Some(wanted), Some(Some(mold))) => mold == wanted,
        _ => false,
    }
}

/// A loaded casting recipe: what a spout needs to know of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastingRecipe {
    pub id: String,
    pub mold: String,
    pub fluid: FluidSlotSpec,
}

impl CastingRecipe {
    /// Reads a recipe's JSON; `None` for one without a mold or a fluid.
    pub fn read(id: &str, json: &Value) -> Option<Self> {
        let rule = parse_mold_recipe(json)?;
        Some(Self {
            id: id.to_owned(),
            mold: rule.mold,
            fluid: rule.fluid_inputs.into_iter().find(|f| f.amount > 0)?,
        })
    }
}

/// `BasinSpoutCasting.fillBlock`: the first recipe whose mold is in the basin (any of them, unlike
/// the press) and whose fluid the spout holds enough of.
pub fn castable<'a>(
    recipes: &'a [CastingRecipe],
    molds: &[Option<String>],
    available: u32,
    is_fluid: impl Fn(&FluidSlotSpec) -> bool,
) -> Option<&'a CastingRecipe> {
    recipes.iter().find(|r| {
        molds.iter().flatten().any(|m| *m == r.mold)
            && u32::try_from(r.fluid.amount).is_ok_and(|need| need <= available)
            && is_fluid(&r.fluid)
    })
}

pub fn register(r: &mut dyn Registrar) {
    let mold = r.item_key(MOLD);
    r.item_part(mold, MoldItemPart);
    #[cfg(not(test))]
    glue::register(r);
}

#[cfg(not(test))]
mod glue {
    use super::*;
    use crate::machines::fluid_in_tag;
    use create::api::basin::{self, RecipeCheck};
    use create::api::spouting::{Behaviour, Fill, register_basin_behaviour};
    use mod_api::{
        FLUIDS, FluidResource, FluidStack, HostTransaction, LevelRef, ResourceHandler, ServerHost,
        TransactionContext,
    };

    /// The types of the mold items in the basin, inputs first.
    fn molds_in(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<Option<String>> {
        let Some(contents) = basin::contents(host, level, pos) else {
            return Vec::new();
        };
        contents
            .inputs
            .iter()
            .chain(&contents.outputs)
            .filter(|s| s.item().id(host) == Some(MOLD))
            .map(mold_type)
            .collect()
    }

    fn right_mold(check: &RecipeCheck<'_>) -> bool {
        check
            .raw_json
            .and_then(|json| mod_api::serde_json::from_str(json).ok())
            .is_some_and(|json: Value| {
                press_allows(&json, &molds_in(check.host, check.level, check.pos))
            })
    }

    fn casting_recipes() -> Vec<CastingRecipe> {
        basin::recipes(CASTING)
            .unwrap_or_default()
            .iter()
            .filter_map(|r| {
                let json = basin::recipe_json(CASTING, &r.id)?;
                CastingRecipe::read(&r.id, &mod_api::serde_json::from_str(&json).ok()?)
            })
            .collect()
    }

    /// Pours the recipe's fluid into the basin and runs the recipe there. A simulated pour does
    /// the same and is then undone, so it never answers what the pour itself would refuse.
    fn cast(host: &mut dyn ServerHost, fill: &Fill, simulate: bool) -> u32 {
        let molds = molds_in(&*host, fill.level, fill.target);
        if molds.iter().all(Option::is_none)
            || basin::can_continue(&*host, fill.level, fill.target) != Some(true)
        {
            return 0;
        }
        let recipes = casting_recipes();
        let Some(recipe) = castable(&recipes, &molds, fill.available, |f| {
            if f.is_tag {
                fluid_in_tag(&*host, fill.fluid, &f.fluid_or_tag)
            } else {
                f.fluid_or_tag == fill.fluid
            }
        }) else {
            return 0;
        };
        let amount = recipe.fluid.amount as u32;
        let Some(fluid) = host.fluid_key(fill.fluid) else {
            return 0;
        };
        let mut fits = false;
        let _ = host.transaction(|host, tx: &TransactionContext| {
            let Some(tanks) = fill.level.capability(host, &FLUIDS, fill.target, None) else {
                return Err(());
            };
            let resource = FluidResource::of(&FluidStack::new(fluid, 1));
            if tanks.insert(host, tx, &resource, amount) != Ok(amount)
                || basin::apply_recipe(host, fill.level, fill.target, CASTING, &recipe.id)
                    != Some(true)
            {
                return Err(());
            }
            fits = true;
            if simulate { Err(()) } else { Ok(()) }
        });
        if fits { amount } else { 0 }
    }

    pub fn register(r: &mut dyn Registrar) {
        basin::register_press_recipe_type(r, COMPRESSION_MOLDING).expect("valid recipe type");
        basin::register_recipe_predicate(COMPRESSION_MOLDING, right_mold)
            .expect("valid recipe type");
        basin::register_recipe_type(r, CASTING).expect("valid recipe type");
        basin::register_recipe_type(r, crate::machines::BASIN_FERMENTING)
            .expect("valid recipe type");
        register_basin_behaviour("createdieselgenerators:basin_casting", Behaviour::new(cast))
            .expect("valid behaviour id");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn mold(id: &str) -> Option<String> {
        Some(format!("createdieselgenerators:{id}"))
    }

    fn recipe(id: &str, mold: &str, fluid: &str, amount: i32) -> CastingRecipe {
        CastingRecipe::read(
            id,
            &json!({
                "ingredients": [{ "type": "fluid_stack", "fluid": fluid, "amount": amount }],
                "mold": format!("createdieselgenerators:{mold}"),
                "results": [{ "id": "minecraft:stick" }]
            }),
        )
        .unwrap()
    }

    #[test]
    fn the_press_wants_the_last_mold_in_the_basin_to_be_the_recipes() {
        let bucket = json!({ "mold": "createdieselgenerators:bowl" });
        assert!(press_allows(&bucket, &[mold("bowl")]));
        assert!(press_allows(&bucket, &[mold("bar"), mold("bowl")]));
        assert!(!press_allows(&bucket, &[mold("bowl"), mold("bar")]));
        assert!(!press_allows(&bucket, &[mold("bowl"), None]), "a blank mold is the last");
        assert!(!press_allows(&bucket, &[]), "no mold, no molding");
        assert!(!press_allows(&json!({}), &[mold("bowl")]));
    }

    #[test]
    fn casting_takes_any_mold_the_right_fluid_and_enough_of_it() {
        let recipes = [
            recipe("a:bar", "bar", "create:chocolate", 250),
            recipe("a:chain", "chain", "a:iron", 90),
        ];
        let find = |molds: &[Option<String>], fluid: &str, available| {
            castable(&recipes, molds, available, |f| f.fluid_or_tag == fluid).map(|r| r.id.clone())
        };
        assert_eq!(find(&[mold("bar"), mold("chain")], "create:chocolate", 250), Some("a:bar".into()));
        assert_eq!(find(&[mold("bar"), mold("chain")], "a:iron", 1_000), Some("a:chain".into()));
        assert_eq!(find(&[mold("bar")], "create:chocolate", 249), None);
        assert_eq!(find(&[mold("chain")], "create:chocolate", 1_000), None);
        assert_eq!(find(&[None], "create:chocolate", 1_000), None);
        assert_eq!(find(&[], "create:chocolate", 1_000), None);
    }

    #[test]
    fn a_mold_is_named_after_its_type() {
        assert_eq!(mold_name_key("createdieselgenerators:lines"), "mold.createdieselgenerators.lines");
    }

    /// Every mold recipe and model names a mold type upstream has.
    #[test]
    fn the_data_uses_known_mold_types() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |p: std::path::PathBuf| -> Value {
            mod_api::serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
        };
        let recipes = root.join("data/createdieselgenerators/recipe");
        let mut seen = 0;
        for dir in ["compression_molding", "casting"] {
            for file in std::fs::read_dir(recipes.join(dir)).unwrap() {
                let json = read(file.unwrap().path());
                assert!(MOLD_TYPES.contains(&json["mold"].as_str().unwrap()));
                seen += 1;
            }
        }
        assert!(seen > 0);
        let model = read(root.join("assets/createdieselgenerators/items/mold.json"));
        let cases = model["model"]["cases"].as_array().unwrap();
        let whens: Vec<_> = cases.iter().map(|c| c["when"].as_str().unwrap()).collect();
        assert_eq!(whens, MOLD_TYPES);
        assert_eq!(model["model"]["property"], MOLD_TYPE);
    }
}
