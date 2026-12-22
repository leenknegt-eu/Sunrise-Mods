# Create: Some Assembly Required for Sunrise

- **Popularity Rank:** #48 (567k Modrinth downloads)
- **Mod ID / Namespace:** `someassemblyrequired`
- **Modrinth:** https://modrinth.com/mod/some-assembly-required
- **Upstream Source:** https://github.com/ochotonida/some-assembly-required
- **Upstream Jar:** `5.2.8` (1.21.1), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependencies:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`) and [`farmersdelight-sunrise`](../farmersdelight-sunrise) (`ported_farmersdelight = "=3.6.31-sunrise.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. A dedicated server with Create and Farmer's Delight loads the mod's data cleanly (blocks, items, recipes, loot, advancements), places the sandwich block, round-trips its block entity, rolls the chest loot and drops a sandwich with its contents; **player interactions and client drawing are not yet run in game**.

## What works

- The two blocks: the `sandwiching_station` and the `sandwich` block, with `facing`, `waterlogged` and `size` (1 to 16) states, the size-driven outline and no collision, waterlogging, support loss, piston popping, and rotation/mirroring for structures. The sandwich block's block entity saves its layers under `Sandwich`, syncs them to clients and drops them when broken, and pick-block gives the sandwich item back with its contents.
- The sandwiching station workflow, upstream's core: right-click a station with bread or a sandwich to place a sandwich block on it; right-click the sandwich (or the station under it) with ingredients to stack them, with the ingredient table's heights and the configured maximum; empty-hand clicks take the top layer off and throw it out (unless it leaves a container or the player is creative); a full sandwich shows the action-bar message.
- Every item: the 15 ingredient foods, the `sandwich` and the `spread`, with upstream's food values and effects (converted to 26.3 `minecraft:food` and `minecraft:consumable`), rarities, and the 16-stack sandwich.
- Sandwich names from the layers (`item.someassemblyrequired.sandwich.*`): only-bread, bread-with-toast, burger vs sandwich, open-faced, double-decker, potion sandwiches, and the ingredient-list variants.
- The ingredient table (`someassemblyrequired:ingredients`), 72 data files with display names, heights, hidden entries, display items, custom food and sounds, loaded from every data pack by a server reload listener and from a compiled-in copy for a client that is not hosting the world. Conditions (`neoforge:mod_loaded` and its combinators) are evaluated against the installed mods, with `farmersdelight` counting as loaded because the Farmer's Delight port is present.
- Sandwich food: nutrition and saturation summed over the layers as upstream's `createFoodProperties` does, the merged effect list (bonus effect first, equal effect instances merged by probability), and the configured Comfort/Nourishment bonus by unique-ingredient count. A sandwich that never had its food baked (a loot-generated one) gets it when eaten.
- Ingredient behaviours when eaten: milk bucket cures effects, honey bottle cures poison, chorus fruit teleports, suspicious stew applies its effects. Farmer's Delight's own consume effects ride along as the layers' custom consume-effect entries.
- Statistics (`someassemblyrequired:sandwiches_eaten`, `burgers_eaten`) and the seven advancements, with the two challenge advancements granted at 1000 eaten.
- Recipes: the sandwiching station, the raw burger bun, smelting/smoking/campfire cooking for the bread slice and burger bun, Farmer's Delight cutting-board recipes for bread, apple, carrot, golden carrot, beetroot, golden apple, enchanted golden apple, tomato, onion and the burger bun, and Create mechanical saw cutting recipes.
- Chest loot: sandwiches in village houses and in the other chests upstream targets, with upstream's weights, chances and nested loot tables.
- Create spout filling (`create::api::spouting::register_item_filling`): a spout over a belt or depot adds a layer to a sandwich, or makes a sandwich of a bread slice, by upstream's six recipes: milk, honey, chocolate, builder's tea and water, and any potion fluid as its bottle (250 mB, effects, colour and name kept; not splash or lingering). A sandwich with no room for one more layer passes. Other data packs may add `someassemblyrequired:sandwich_spouting` recipes. Tests cover the recipe reading, matching and the made sandwich; not checked in game.
- Tags (`sandwich_bread`, `burger_buns`, `special_sandwich_fillings`, `sandwiching_stations`, `c:foods/bread_slice`, `piglin_loved`, `mineable/axe`), the compostable data map, both config files.
- The mod's own creative tab, with upstream's items, order and icon and the two example sandwiches at its end.
- A potion layer gives the sandwich its potion's effects. The SDK has no read of a potion's effects, so the port carries vanilla's table of them; no mod can register further potions.
- The sandwich block's client renderer, drawing each layer as an item at its height with upstream's per-layer tilt.

## What doesn't

- **3D ingredient models in the sandwich block**: the SDK reports no "GUI 3D" flag for an item model, so a block-like ingredient (gold block, potato) is drawn flat in the block's layer stack instead of being turned on its side.
- **Sandwich item renderer** (the layered sandwich drawn in an inventory or hand): the mod SDK has no custom in-inventory item renderer; its client item extensions cover equipment layers, tooltip fonts and dropped-item bobbing, and its item model nodes draw models the mod declares. The item draws its template model instead.
- **Custom sounds**: the five `someassemblyrequired:block.sandwich.add_item.*` sound events are aliases for vanilla sound files with fixed pitch/volume. The port ships no audio and maps each to the vanilla event upstream's `sounds.json` names, with the same pitch and volume (a wool break, a fish flop, a honey block break, an ink sac, azalea leaves).
- **Textures, models and translations**: never copied; every item uses a vanilla template model and the player's own language files.
- **Spread tint and ingredient model overrides**: the spread's colour is drawn from its `spread_color` component through the held-item tint hook, but the ingredient models (custom model data on the spread) are upstream assets and are not ported, so ingredients draw their own item icons.
- **A sandwich or bread under an empty spout** passes on along the belt; upstream holds it there until fluid comes. The item-filling hook is asked only when the spout has fluid.
- **Create pressing recipes** (`pressing/*.json`, such as the bacon sandwich and the hamburger): `create:pressing` recipes, the press over a belt or depot, whose ingredient is a `neoforge:components` ingredient matching the sandwich's `sandwich_contents`. Create reads its pressing recipes by item id only, and `create::api` can add recipe types to a press over a basin, not over a belt or depot. **Blocked** until belt and depot pressing matches ingredients by component or takes an addon's callback, as item filling does.
- **Create item attributes** (`open_faced`, `burger`, `double_decker` filter attributes): no API to register Create item attribute types.
- **Create deployer recipes** (`SandwichDeployingRecipe`, an ingredient deployed onto a sandwich on a belt or depot): `create::api` has no hook in the deployer's recipe search, and Create reads `create:deploying` recipes by item id only, so a file cannot stand in for it.
- **`item_sub_predicate` types** (`sandwich_contents`, `is_double_decker`): no registration surface. The two advancements that used them fire the same events from code through mod triggers instead.
- **JEI plugin and sandwich preview**: a client dev tool, no Sunrise JEI.
- **`UpdateIngredientsPacket`**: not needed: the client reads a compiled-in copy of the ingredient table and the integrated server's reload publishes the live one in the same process. A multiplayer client does not see a server-only data pack's ingredient changes.
- **Miner's Delight compat**: that mod is not ported, so its ingredient entry stays off by its load condition. The three Create: Food bread slices load when the Create: Food port is installed; their model overrides are upstream assets and are not ported.
- **Sandwich food is baked when the sandwich is made**, not recomputed each time it is eaten (upstream's `getFoodProperties`): a config change applies to new sandwiches and to unbaked ones, not to sandwiches already carrying their effects. A sandwich that was never baked (loot, `/give`, the block's drops) shows no food in its tooltip until it is eaten; eating it applies its food then.
- **The `placed_block` advancement trigger and the item-use statistic** do not fire for the sandwich's own placement on a station: the SDK's placement helper is documented as running none of `BlockItem.place`'s advancement or statistic code.
- **The potion-sandwich name** is built on the server too (upstream shows the plain name on a dedicated server, where it cannot resolve the client's language keys); the port's text is a translatable component, so it resolves on the client.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is MIT: what was converted from it (recipes, loot tables, tags, the ingredient data) keeps its terms ([LICENSE](LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with ../farmersdelight-sunrise --with /path/to/create-sunrise/create
```
