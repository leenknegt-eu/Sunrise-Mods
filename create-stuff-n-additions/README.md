# Create Stuff 'N Additions for Sunrise

- **Popularity Rank:** #20 (2.87M Modrinth downloads)
- **Mod ID / Namespace:** `create_sa`
- **Modrinth:** https://modrinth.com/mod/create-stuff-additions
- **Upstream Source:** https://modrinth.com/mod/create-stuff-additions
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 2 blocks and 81 items with per-tier tool/armor stats, own loot tables, and in-memory jar recipe loading (`src/jar_recipes.rs`).
- Fuelable jetpacks (`minecraft:custom_data.fuel` + refueling), Grapplin Whisk, 8-block cone Flamethrower, 3x3 Portable Drill, Copper Magnet, Slime Boots (fall-damage negation + bounce), and Block Picker (mines directly into inventory).

## What doesn't

- Brass Drone / Drone Controller and custom kinetic/fluid gadgets wait on later passes.


## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Modrinth says All Rights Reserved and the jar says AFL 3.0: none of its files are here, converted or not.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
