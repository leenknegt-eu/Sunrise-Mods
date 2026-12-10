# Create: Extended Cogwheels for Sunrise

- **Popularity Rank:** #34 (1.67M Modrinth downloads)
- **Mod ID / Namespace:** `extendedgears`
- **Modrinth:** https://modrinth.com/mod/extended-cogwheels
- **Upstream Source:** https://github.com/Rabbitminers/Extended-Cogs
- **Upstream Jar:** `2.1.1-1.20.1-0.5.1.f-fabric` (Fabric 1.20.1; no NeoForge 1.21.1 build exists, so its code is older-era)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- The four blocks `half_shaft_cogwheel`, `large_half_shaft_cogwheel`, `shaftless_cogwheel` and `large_shaftless_cogwheel`, each with its own block definition, non-cube VoxelShape (per `axis`, and per `axis_direction` for the half-shaft ones), matching collision shape, waterlogging from the chain template as Create's own cogwheels have it, a self-drop loot table, mineable tags and a creative tab entry.
- **Kinetics** (`create::api::kinetics`): all four are cogs of Create's network - small cogs mesh with small ones and large cogs with large ones - with no stress impact, as Create's cogwheels have none. A half-shaft cogwheel has exactly one shaft end, on the face its `axis_direction` property points at; a shaftless cogwheel has none, but still meshes as a cog.
- Placement: the half-shaft cogwheels take the clicked face's axis, and the half shaft points at the block clicked, or away from it while sneaking (upstream's rule). A shaftless cogwheel follows Create's `getAxisForPlacement` as far as the API can see it: sneaking uses the clicked face's axis; a large one above a rotation speed controller turns across it; on a small cogwheel it takes that cogwheel's axis; else the clicked face's axis (the shafts' preferred axis is not ported, see below).
- The wrench, in either hand, turns the axis about the clicked face's axis - with Create's neighbour-shape update before the write and its rotate sound after - and picks the cogwheel up when sneaking.
- A shaft used on a shaftless cogwheel in creative (not sneaking) puts Create's `cogwheel` (or `large_cogwheel`) in its place, keeping the axis, the waterlogged state and the shaft; in survival the click is left to the shaft, as upstream.
- Client drawing: Create's shaftless cog (small or large) and, for a half shaft, Create's half shaft on the shaft end, turning in step with Create's parts and flashing while overstressed.
- The jar's 15 crafting, cutting and deploying recipes are converted in memory at world load from the player's own copy of the jar (`src/jar_recipes.rs`): the upstream's data sits under 1.20.1's `recipes/` directory, which 26.3 never loads, so the reload listener reads that directory and `data_pack_files` contributes the converted recipes as `extendedgears:jar/<path>`.

## What doesn't

- The dynamic cogwheel **material system** (using an ingot or plate on an encased cogwheel to change its inner cog's texture, speed limit and stress limit, with materials reloaded from `data/extendedgears/cogwheels/*.json`) is not ported: it acts on Create's encased cogwheel block entities, and `create::api` gives an addon no way to replace their rendering or their kinetic figures.
- The preferred-axis step of Create's shaftless-cogwheel placement is not ported: `mod_api` reads block states (`LevelHost::block_state`), but it has no query for an arbitrary block's `IRotate.hasShaftTowards` (or `ICogWheel`), so the port cannot tell which neighbours have a shaft end toward the placed block. It falls back to the clicked face's axis, as Create does when no preferred axis is found; the small-cog rule recognises Create's plain and encased cogwheels and this port's own.
- Behaviour on moving contraptions and assembly waits on Create's movement-behaviour API for addon blocks.
- The jar's item tags (`c:cogwheel` and its small/large halves) and recipe-book advancements use legacy 1.20.1 data paths that 26.3 doesn't load; none are re-created here.
- The jar's loot tables are legacy too and ignored; the four in this repository are the port's own self-drop tables.
- `assets/extendedgears/items/*.json` are the port's own one-line item model definitions pointing at the jar's block models, because 1.20.1's `models/item` files are no longer read. They draw as far as the Create models the jar's block models parent to exist at runtime.
- Not yet run in a game client.

## Licence

Manifest: `MIT` (Modrinth) - the jar says `GNU GPLv3`, so the statements disagree. Following the Copycats+ rule, only behaviour is ported and no upstream source material is committed: no jar, no textures, sounds or translations, no upstream models, and no converted recipes or loot. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)), and the four `assets/extendedgears/items/*.json` are the port's own item model definitions pointing at the jar's block models. The jar's recipes are read from the player's own copy of the jar at runtime, and so are its textures, models, sounds and translations.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
