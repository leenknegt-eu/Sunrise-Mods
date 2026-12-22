# Create: Extended Cogwheels for Sunrise

- **Popularity Rank:** #34 (1.67M Modrinth downloads)
- **Mod ID / Namespace:** `extendedgears`
- **Modrinth:** https://modrinth.com/mod/extended-cogwheels
- **Upstream Source:** https://github.com/Rabbitminers/Extended-Cogs
- **Upstream Jar:** `2.1.1-1.20.1-0.5.1.f-fabric` (Fabric 1.20.1; no NeoForge 1.21.1 build exists, so its code is older-era)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- The four blocks `half_shaft_cogwheel`, `large_half_shaft_cogwheel`, `shaftless_cogwheel` and `large_shaftless_cogwheel`, each with its own block definition, non-cube VoxelShape (per `axis`, and per `axis_direction` for the half-shaft ones), matching collision shape, waterlogging from the chain template as Create's own cogwheels have it, a self-drop loot table, mineable tags and a creative tab entry.
- **Kinetics** (`create::api::kinetics`): all four are cogs of Create's network - small cogs mesh with small ones and large cogs with large ones - with no stress impact, as Create's cogwheels have none. A half-shaft cogwheel has exactly one shaft end, on the face its `axis_direction` property points at; a shaftless cogwheel has none, but still meshes as a cog.
- **Placement:** the half-shaft cogwheels take the clicked face's axis, and the half shaft points at the block clicked, or away from it while sneaking (upstream's rule). A shaftless cogwheel follows Create's `getAxisForPlacement`: sneaking uses the clicked face's axis; a large one above a rotation speed controller turns across it; on a small cogwheel it takes that cogwheel's axis; else it lines up with the shaft ends beside it that point at it (`create::api::kinetics::face_speed`), when they are all along one axis; else the clicked face's axis. The small-cogwheel rule knows Create's plain and encased cogwheels and this port's own.
- **Wrench:** Create's wrench or any registered with `create::api::wrench`, in either hand, turns the axis about the clicked face's axis and picks the cogwheel up when sneaking. In survival the cogwheel goes to the player's inventory.
- **Shafts:** a shaft used on a shaftless cogwheel (not sneaking) puts Create's `cogwheel` or `large_cogwheel` in its place, keeping the axis and the waterlogged state. It uses up one shaft outside creative.
- **Materials:** planks, or an ingot or plate of copper, iron, brass or steel, used on one of the port's cogwheels change what its cog is made of, and nothing is used up. The material is saved with the block. Cogwheels start as spruce, and so do those placed before this was there. Vanilla's stripped logs each have their look; bamboo and other mods' planks look like an oak log, upstream's fallback for planks without a stripped log.
- **Drawing:** the jar's own cog in its material and, for a half shaft, Create's half shaft on the shaft end, turning in step with Create's parts and flashing while overstressed.
- **Contraptions:** upstream registers nothing special for these blocks, so they ride as plain blocks and keep their data.
- The jar's 15 crafting, cutting and deploying recipes are converted in memory at world load from the player's own copy of the jar (`src/jar_recipes.rs`): the upstream's data sits under 1.20.1's `recipes/` directory, which 26.3 never loads, so the reload listener reads that directory and `data_pack_files` contributes the converted recipes as `extendedgears:jar/<path>`.

## What doesn't

- **Materials on Create's own cogwheels:** upstream also lets planks and metals be used on Create's plain and encased cogwheels. `create::api` gives an addon no way to change how Create's blocks draw or to keep data on them, so the material also goes when a shaft makes a shaftless cogwheel Create's.
- **Materials from data packs:** upstream reads the items of its four metals from `data/extendedgears/cogwheels/*.json`, whose tags are 1.20.1's; here they are the ingots and plates of the current `c:` tags. Upstream's speed and stress limits are left out: a mix-up in its reader means no cogwheel can reach them.
- **Stripped logs of other mods' planks:** upstream retextures the model when it is drawn; here each look is a model file, so there is one for each of vanilla's woods.
- The jar's item tags (`c:cogwheel` and its small/large halves) and recipe-book advancements use legacy 1.20.1 data paths that 26.3 doesn't load; none are re-created here.
- The jar's loot tables are legacy too and ignored; the four in this repository are the port's own self-drop tables.
- `assets/extendedgears/items/*.json` are the port's own one-line item model definitions pointing at the jar's block models, because 1.20.1's `models/item` files are no longer read. They draw as far as the Create models the jar's block models parent to exist at runtime.

## Licence

Manifest: `MIT` (Modrinth) - the jar says `GNU GPLv3`, so the statements disagree. Following the Copycats+ rule, only behaviour is ported and no upstream source material is committed: no jar, no textures, sounds or translations, no upstream models, and no converted recipes or loot. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)), and the four `assets/extendedgears/items/*.json` and the 30 `assets/extendedgears/models/block/material/*.json` are the port's own, and only name the jar's, Create's and vanilla's models and textures. The jar's recipes are read from the player's own copy of the jar at runtime, and so are its textures, models, sounds and translations.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
