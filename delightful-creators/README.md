# Delightful Creators for Sunrise

- **Popularity:** 1.4M Modrinth downloads
- **Mod ID / Namespace:** `delightfulcreators`
- **Modrinth:** https://modrinth.com/mod/delightful-creators
- **Upstream Source:** https://github.com/Flomik10002/DelightfulCreatorsFabric
- **Upstream Jar:** `1.2.1` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependencies:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`) and [`farmersdelight-sunrise`](../farmersdelight-sunrise) (`ported_farmersdelight = "=3.6.31-sunrise.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game. The Mechanical Cutter's belt and depot cutting runs on `create::api::processing`, and its basin cutting on `create::api::basin`. Its world-item mode is not ported.

## What works

- **The Mechanical Cutter** (`delightfulcreators:mechanical_cutter`): a horizontal kinetic block with Create's facing, a shaft along the facing's axis and ends on both of its faces, wood sounds and hardness 1.5 / blast resistance 6; its block entity, item, loot table, crafting recipe, and its place in the creative tab (whose icon it is). It cannot be placed directly above a basin (`canSurvive`), and its frame shape is the one Create's mechanical processors use, with Create's 14-pixel player outline.
- **Cutting on belts and depots** (`BeltProcessingCallbacks` over `create::api::processing`): the item two below the cutter is matched against Farmer's Delight cutting-board recipes that take a knife (the cutter stands in an iron knife), as upstream's `getRecipe`; the press cycle is Create's (`PressingBehaviour`: 240 ticks at the block's speed, the head's lowest point at 120, the saved `Running`/`Ticks`/`Mode`/`Finished` keys), an arriving item starts it when a recipe takes it, and at the head's lowest point the recipe's chance results are rolled with the level's random and merged by item and components up to each stack limit (`rollRecipeResults`). The leftover is held until the cycle ends, then offered again, as Create's press callbacks do.
- **Cutting in a basin** (`create::api::basin`; upstream's `tryProcessInBasin`, `applyBasinRecipe`, the basin checker, and the `mechanicalCutter.basinProcessing` server config, default `true`). Not run in game: unit tests drive the decisions through a fake basin, and `cargo sunrise-mod check` builds the code against create-sunrise.
  - **The recipes.** Upstream cuts with Farmer's Delight's own cutting-board recipes, reaching into the basin's slots. `create::api::basin` runs only basin recipes it has loaded, and gives no slot access. So at every data load the port also writes each `farmersdelight:cutting` recipe as a `delightfulcreators:basin_cutting` recipe (`delightfulcreators:basin_cutting/<namespace>/<path>`), through the `data_pack_files` hook. The written recipe has the first ingredient as its input (`getInput`) and every result with its count and chance. The type is registered through `basin::register_recipe_type` and is not added to Create's own press.
  - **Which recipes the Cutter uses** (`matchStaticFilters`, `KnifeCuttingRecipes.isKnifeRecipe`). This is decided when the Cutter runs, from the Farmer's Delight recipe behind each one: its tool must take an iron knife, and the config must be on. Create's `matching_recipes` and `recipe_matches` check the basin's filter, the input, and room for the outputs.
  - **Starting a cycle** (`updateBasin`). An idle Cutter that is turning looks at the basin two blocks below. If nothing waits at the basin's spout (`can_continue`), it starts a basin cycle with the first knife recipe that matches.
  - **Cutting** (`tryProcessInBasin`). At the head's lowest point the recipe is applied (`apply_recipe`): one item is taken, and the results are rolled and routed to the basin's outputs or its spout.
  - **Repeating** (`onPressingCompleted`). A finished cycle starts again with the same recipe while the basin still matches it and nothing waits at the spout. Otherwise the Cutter looks again.
  - **A removed basin** (`onBasinRemoved`) stops the cycle.
  - Create does not wake another mod's block when a basin's contents change, so an idle Cutter polls every 10 game ticks.
  - Upstream keeps the running recipe only in memory. The port saves its id as `BasinRecipe`, beside Create's press keys, so a cycle reloaded mid-way still cuts.
  - **Differences from upstream:**
    - Create's match checks room for one simulated roll of the results. Upstream checks every possible result at full count.
    - Create's apply adds the taken item's crafting remainder. Upstream's `applyInBasin` does not.
    - The written recipes exist as their own recipe type in the recipe manager, beside Farmer's Delight's.
    - The knife check is the one the belt path uses, so it shares that path's reading of the tool ingredient.
- **19 fluids**, each a world fluid with upstream's ids and numbers: `tomato_sauce`, `hot_cocoa`, `melon_juice`, `apple_cider`, `beetroot_soup`, `chicken_soup`, `noodle_soup`, `pumpkin_soup`, `vegetable_soup`, `fish_stew`, `beef_stew`, `rabbit_stew`, `mushroom_stew`, `glow_berry_custard`, `ratatouille`, `dog_food`, `baked_cod_stew`, `bone_broth` and `cooked_rice`. Each has its source and `flowing_*` forms, its `<name>_block` liquid block, its `<name>_bucket`, upstream's tint, still/flow/overlay sprites (melon juice and apple cider use vanilla water's), density 3000 and viscosity 4000. Soups flow at tick delay 30 with drop-off 2; melon juice and apple cider at 5 and 1, all with slope-find distance 2, as `ModFluids`.
- **30 incomplete meal items** (`incomplete_*`), each edible as upstream's `ModFoods`: nutrition 3, saturation 1.8, eaten in 0.8 s; the 19 that upstream gives `INCOMPLETE_BOWL` leave a bowl. They are the transitional items of the assemblies below.
- **The processing recipes**, carried from the jar: 19 `create:filling` (a bowl or bottle plus a fluid makes the Farmer's Delight meal), 19 `create:mixing` (ingredients to fluid, heated where upstream says so), 5 `create:emptying` (a meal back to its fluid and container), 4 `create:compacting` (cake and three cookies), 2 `create:deploying`, 1 `farmersdelight:cutting` (Create dough to raw pasta with a knife) and 29 `create:sequenced_assembly` lines that turn Farmer's Delight ingredients into its dishes through deploying and filling steps.
- **The Farmer's Delight filling recipe** for chocolate pie, moved from `farmersdelight`'s namespace to ours (see below).
- **Three advancements**: `root`, `almost_done` (all 30 incompletes) and `fluid_bucket` (all 19 buckets), with 26.3's icon and background formats.
- **The creative tab** `delightfulcreators:delightfulcreators` listing upstream's incompletes, buckets and the Cutter in its order, and `incomplete_vegetable_noodles` added to vanilla's Food & Drinks tab as `DelightfulCreators.addCreative` does.
- **The convention tags** `c:bale`, `c:bone_broth_ingredients`, `c:dumplings_ingredients`, `c:mushroom_rice_ingredients`, and `minecraft:water`'s fluid tag with all 38 fluid ids.
- Item names, textures and models come from the player's own upstream jar (`[[jar]]`); item definitions under `assets/delightfulcreators/items/` point at them.

## What doesn't

- **The basin cutting's particles** (`pressingBehaviour.particleItems`): these belong to the head's renderer, which is not ported (below).
- **The Cutter's world-item processing** (`tryProcessInWorld`, `PressingBehaviour.Mode.WORLD`, its item-entity scan and particles): #833 covers belts and depots; dropped items are not offered to a registered machine.
- **The Cutter's sequenced-assembly step** (`delightfulcreators:cutting_processing`, its `CuttingProcessingRecipe` serializer and JEI assembly subcategory): `create::api` exposes no sequenced-assembly machinery for a mod's own step type. No shipped recipe uses it.
- **The Cutter's head**: its renderer, partial models, pressing particles and the mechanical-press sound. The SDK has no block-entity partial-model renderer; the block draws its static model from the jar.
- **The press's free-running cycle on belts and depots**: a belt or depot cycle advances only while the Cutter holds an item, so a second item can wait for the rest of the cycle the first began. Create's press would have finished that cycle in the gap. Basin cycles advance in the block entity's own tick.
- **The Cutter item's `AssemblyOperatorBlockItem` placement**: clicking a belt, depot, basin or weighted ejector places it two blocks above. The placement hook lends a level view with no `canBeReplaced` read, so the item is a plain block item placed where clicked.
- **The Cutter's shaft-aligned placement**: `getPreferredHorizontalFacing` reads neighbouring shaft ends through a server-only API, and the placement hook lends no `ServerHost`. The block faces the player, as upstream's fallback does.
- **JEI's Mechanical Cutting category and the Ponder scene**: client compat for the Cutter's recipes; Ponder is not in create-sunrise.
- **The sequenced-assembly food fallback** (`FoodPropertiesFallbackMixin`): upstream overwrites `IItemStackExtension.getFoodProperties` so every assembly transitional item is edible. The SDK has no per-stack food override: food is a fixed item component, and `ItemPart` has no food hook.
- **The runtime recipe fallbacks** (`RecipeManagerMixin` with `CookingPotFallbackRecipes` and `SawBarkFallbackRecipes`): upstream derives Create filling/deploying/sequenced-assembly recipes from every loaded Farmer's Delight cooking recipe, and adds a bark/straw bonus to Create's generated saw-stripping recipes. The SDK has no hook that adds or rewrites recipes at data load; `RecipesHost` is read-only and `recipes_received` is a client-side notification. Pre-generating them would not match upstream, which sees every mod's recipes.
- **Fluid-type extras beyond the look**: upstream's `canSwim(true)`, honey-drink sound, fog colour, shader fog and the solid render layer it forces on tomato sauce are not part of the fluid look the SDK registers (sprite, tint, density, viscosity, temperature, light level). The liquid block is a copy of water, so water's own movement applies.
- **The `minecraft:water` fluid tag's gameplay effect**: the tag is carried, but a mod fluid has no bit in vanilla's fluid masks, so it matches no world-generation predicate and changes no entity movement (an engine limitation, documented with the fluid API).
- **The Farmer's Delight integration recipe's id**: Sunrise's file fence allows only the mod's own namespaces plus vanilla and convention tags, and `farmersdelight` belongs to the Farmer's Delight package, so `data/farmersdelight/recipe/integration/create/filling/chocolate_pie.json` ships as `data/delightfulcreators/recipe/integration/create/filling/chocolate_pie.json`. The recipe itself is unchanged.

## Licence

Manifest: `CC0-1.0`. The port's own code and data are CC0-1.0 ([the text](LICENSE)); upstream Delightful Creators is CC0-1.0 too, © Flomik. Textures, models, sounds and translations are read from the player's own copy of the upstream jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with ../farmersdelight-sunrise --with /path/to/create-sunrise/create
```
