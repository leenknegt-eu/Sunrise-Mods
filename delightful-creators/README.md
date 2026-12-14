# Delightful Creators for Sunrise

- **Popularity:** 1.4M Modrinth downloads
- **Mod ID / Namespace:** `delightfulcreators`
- **Modrinth:** https://modrinth.com/mod/delightful-creators
- **Upstream Source:** https://github.com/Flomik10002/DelightfulCreatorsFabric
- **Upstream Jar:** `1.2.1` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependencies:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`) and [`farmersdelight-sunrise`](https://github.com/play-go/farmersdelight-sunrise) (`ported_farmersdelight = "=3.6.31-sunrise.1"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**. The mod's one machine, the Mechanical Cutter, is blocked on `create::api`.

## What works

- **19 fluids**, each a world fluid with upstream's ids and numbers: `tomato_sauce`, `hot_cocoa`, `melon_juice`, `apple_cider`, `beetroot_soup`, `chicken_soup`, `noodle_soup`, `pumpkin_soup`, `vegetable_soup`, `fish_stew`, `beef_stew`, `rabbit_stew`, `mushroom_stew`, `glow_berry_custard`, `ratatouille`, `dog_food`, `baked_cod_stew`, `bone_broth` and `cooked_rice`. Each has its source and `flowing_*` forms, its `<name>_block` liquid block, its `<name>_bucket`, upstream's tint, still/flow/overlay sprites (melon juice and apple cider use vanilla water's), density 3000 and viscosity 4000. Soups flow at tick delay 30 with drop-off 2; melon juice and apple cider at 5 and 1, all with slope-find distance 2, as `ModFluids`.
- **30 incomplete meal items** (`incomplete_*`), each edible as upstream's `ModFoods`: nutrition 3, saturation 1.8, eaten in 0.8 s; the 19 that upstream gives `INCOMPLETE_BOWL` leave a bowl. They are the transitional items of the assemblies below.
- **The processing recipes**, carried from the jar: 19 `create:filling` (a bowl or bottle plus a fluid makes the Farmer's Delight meal), 19 `create:mixing` (ingredients to fluid, heated where upstream says so), 5 `create:emptying` (a meal back to its fluid and container), 4 `create:compacting` (cake and three cookies), 2 `create:deploying`, 1 `farmersdelight:cutting` (Create dough to raw pasta with a knife) and 29 `create:sequenced_assembly` lines that turn Farmer's Delight ingredients into its dishes through deploying and filling steps.
- **The Farmer's Delight filling recipe** for chocolate pie, moved from `farmersdelight`'s namespace to ours (see below).
- **Three advancements**: `root`, `almost_done` (all 30 incompletes) and `fluid_bucket` (all 19 buckets), with 26.3's icon and background formats.
- **The creative tab** `delightfulcreators:delightfulcreators` listing upstream's incompletes then buckets in its order, and `incomplete_vegetable_noodles` added to vanilla's Food & Drinks tab as `DelightfulCreators.addCreative` does.
- **The convention tags** `c:bale`, `c:bone_broth_ingredients`, `c:dumplings_ingredients`, `c:mushroom_rice_ingredients`, and `minecraft:water`'s fluid tag with all 38 fluid ids.
- Item names, textures and models come from the player's own upstream jar (`[[jar]]`); item definitions under `assets/delightfulcreators/items/` point at them.

## What doesn't

- **The Mechanical Cutter** (block, block entity, item, head renderer, partial models, loot table, crafting recipe, its `mechanicalCutter.basinProcessing` config, JEI category and Ponder scene). It is a Create machine with its own recipe matching: it cuts items on belts, depots and in the world and processes items in a basin below. `create::api` offers no way for an addon's block to match its own recipes on Create's belts/depots or in a basin, and no pressing-behaviour or head-renderer hook; `acts_as` a mechanical press would process Create's pressing recipes, not Farmer's Delight cutting recipes. It waits on `create::api::processing` (PR #833, in review, per [`../docs/create-addon-api-roadmap.md`](../docs/create-addon-api-roadmap.md)). Upstream's `delightfulcreators:cutting_processing` recipe type and its JEI subcategory are only used by it.
- **The sequenced-assembly food fallback** (`FoodPropertiesFallbackMixin`): upstream overwrites `IItemStackExtension.getFoodProperties` so every assembly transitional item is edible. The SDK has no per-stack food override: food is a fixed item component, and `ItemPart` has no food hook.
- **The runtime recipe fallbacks** (`RecipeManagerMixin` with `CookingPotFallbackRecipes` and `SawBarkFallbackRecipes`): upstream derives Create filling/deploying/sequenced-assembly recipes from every loaded Farmer's Delight cooking recipe, and adds a bark/straw bonus to Create's generated saw-stripping recipes. The SDK has no hook that adds or rewrites recipes at data load; `RecipesHost` is read-only and `recipes_received` is a client-side notification. Pre-generating them would not match upstream, which sees every mod's recipes.
- **The creative tab's icon**: upstream's is the Mechanical Cutter item, which is blocked; the tab uses `incomplete_vegetable_noodles` instead. Its contents and order are upstream's.
- **Fluid-type extras beyond the look**: upstream's `canSwim(true)`, honey-drink sound, fog colour, shader fog and the solid render layer it forces on tomato sauce are not part of the fluid look the SDK registers (sprite, tint, density, viscosity, temperature, light level). The liquid block is a copy of water, so water's own movement applies.
- **The `minecraft:water` fluid tag's gameplay effect**: the tag is carried, but a mod fluid has no bit in vanilla's fluid masks, so it matches no world-generation predicate and changes no entity movement (an engine limitation, documented with the fluid API).
- **The Farmer's Delight integration recipe's id**: Sunrise's file fence allows only the mod's own namespaces plus vanilla and convention tags, and `farmersdelight` belongs to the Farmer's Delight package, so `data/farmersdelight/recipe/integration/create/filling/chocolate_pie.json` ships as `data/delightfulcreators/recipe/integration/create/filling/chocolate_pie.json`. The recipe itself is unchanged.

## Licence

Manifest: `CC0-1.0`. The port's own code and data are CC0-1.0 ([the text](LICENSE)); upstream Delightful Creators is CC0-1.0 too, © Flomik. Textures, models, sounds and translations are read from the player's own copy of the upstream jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/farmersdelight-sunrise --with /path/to/create-sunrise/create
```
