# Create: Crystal Clear for Sunrise

- **Popularity Rank:** #45 (1.18M Modrinth downloads)
- **Mod ID / Namespace:** `crystal_clear`
- **Modrinth:** https://modrinth.com/mod/create-crystal-clear
- **Upstream Source:** https://github.com/Cyvack/Crystal-Clear-Arch
- **Upstream Jar:** `2.1.0` (Fabric 1.20.1; the only build upstream has, so its code is older-era) referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass, and it was run in a game client (single player, 2026-12-10): the content loads, blocks place, encase and turn, the scaffolding stacks, loot drops and the jar's recipes load. What is marked with 0.2.6 came after that run and has not been checked in game.

## What works

- All 32 blocks of the jar, with their block items:
  - 8 glass casings (andesite, brass, copper and train, each in a glass and a clear glass form), as plain decorative blocks that skip their faces against another glass casing and let light through as glass does.
  - 6 metal glass scaffoldings (andesite, brass and copper, glass and clear), climbable and waterloggable, that never fall nor break, whose `bottom` follows what holds them, and whose item stacks a column when clicked on itself (`MetalScaffoldingBlock`, `MetalScaffoldingBlockItem`).
  - 18 encased forms: glass and clear glass encased shafts, small cogwheels and large cogwheels for the andesite, brass and train casings, with the `axis` / `top_shaft` / `bottom_shaft` state properties the jar's blockstates use.
- The encased forms **act as Create's own encased forms** (`create::api::blocks::acts_as`): they join Create's kinetic network, take stress, follow Create's wrench rules, and Create draws their turning shafts and cogs inside the port's casing models. Three block entity types, as upstream: `glass_encased_shaft`, `glass_encased_cog`, `glass_encased_large_cog`.
- **In-world encasing** (upstream's `EncasingRegistry` variants): right-clicking a Create shaft, cogwheel or large cogwheel with a matching casing item replaces it with the port's encased block, keeping the axis and, for cogs, a shaft end toward each neighbour with a shaft facing back. Copper casings have no encased forms upstream and do nothing. As in Create 6.0.11 nothing is used up, a sneaking player or one who may not build passes, and the client predicts success so the casing is not placed. Either hand can hold the casing (0.2.6).
- **Schematics (0.2.6):** the material checklist and the schematicannon charge Create's shaft, cogwheel or large cogwheel for the 18 encased forms, not the encased block (`create::api::schematics::register_item_requirement`).
- **Wrench (0.2.6):** a sneaking wrench picks up the casings and the scaffolding, in survival into the inventory. Any wrench registered with `create::api::wrench` works. Create sees to the encased forms.
- **Contraptions:** the encased forms ride on contraptions as Create's own do. Upstream registers no moving behaviour for the casings or the scaffolding. Not checked in game.
- The mod's own creative tab, as upstream: titled "Crystal Clear", icon the copper glass casing, listing the 8 casings and 6 scaffoldings; the encased shaft and cogwheel items are hidden from it, as upstream hides them.
- **Connected textures** for the 8 casings and 6 encased shafts (`assets/crystal_clear/sunrise/connected/`), joining the same block with the omnidirectional table Create's own casings use.
- The jar's 14 crafting recipes, converted in memory at world load from the player's own copy of the jar (`src/jar_recipes.rs`): the upstream is a 1.20.1 build, so its data sits under the legacy `recipes/` directory, which 26.3 never loads; the reload listener reads that directory and `data_pack_files` contributes the converted recipes as `crystal_clear:jar/<path>`.
- The port's own loot tables (casings and scaffolding drop themselves, an encased form drops Create's shaft, cogwheel or large cogwheel), the `minecraft:climbable` and `minecraft:mineable/pickaxe` tags the jar adds to, and item model definitions of the port's own pointing at the jar's item models.
- **`create:casing` block and item tags:** the casings are in both, added as the world's data loads (`src/create_tags.rs`). Not checked in game.

Checked in a single-player game client on 2026-12-10: the mod loads beside Create (70869 block states, 2406 items), all 32 blocks place with the jar's states, a casing clicked on a shaft or cogwheel encases it keeping its axis and shaft ends while using nothing up, a sneak-wrench takes the casing off to Create's bare shaft, a creative motor drives the port's encased shaft on Create's kinetic network, scaffolding stands unsupported and its item stacks a column, and the converted recipes are real recipes (`/recipe give` unlocks them).

## What doesn't

- **Connected textures of the encased cogwheels and the scaffolding** (`GlassEncasedCogCTBehaviour` with its separate side shifts, `MetalScaffoldingCTBehaviour` with three shifts): the data rules join by block, state, tag or height, not by "holds the same casing", and a rule has one sprite set and one table. The casings' and encased shafts' connected textures are ported.
- **Recipe-book advancements** (14 `data/crystal_clear/advancements/recipes/...` files): 1.20.1 data paths that 26.3 does not load; they only unlock recipes in the recipe book.
- **The dynamic encasing registry fixer** (`EncasingRegistryFixerEvent` and its mixin): upstream adds its variants to blocks registered after it, other mods' shaft-like blocks included. In Sunrise, encasing is handled for Create's own shaft, cogwheel and large cogwheel by the port's right-click; another mod's block acting as Create's takes no casing (Create's own rule for aliased blocks).
- **The jar's `create_crystal_clear` data under `assets/`** (10 more recipes for steel casings that have no registered blocks): upstream never loads it either, and the steel casing is not a block of the jar.
- **Ponder scenes, item tooltips and JEI**: upstream registers no ponder scenes; Create's tooltips are Create's own.
- Not checked in game: how the connected textures look, carriage on moving contraptions, and multiplayer or a dedicated server. The single-player run checked block states, encasing, kinetics, scaffolding, loot, the creative tab and the recipes.

## Licence

Manifest: `LicenseRef-All-Rights-Reserved`. The jar says All Rights Reserved while Modrinth says MIT, so the statements disagree; by the repository's rule the port treats it as All Rights Reserved. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). No upstream material is committed: no assets, no converted recipes or loot. The jar's recipes are read from the player's own copy of the jar at runtime, and its textures, models, sounds and translations are read from that jar. The `assets/crystal_clear/items/*.json`, the connected-texture rules and the loot tables (generated at load from the block list) are the port's own.

## Validation

```sh
cargo test --lib   # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
