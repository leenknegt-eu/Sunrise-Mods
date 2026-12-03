# Create Stuff 'N Additions for Sunrise

- **Popularity Rank:** #20 (2.87M Modrinth downloads)
- **Mod ID / Namespace:** `create_sa`
- **Modrinth:** https://modrinth.com/mod/create-stuff-additions
- **Upstream Source:** https://modrinth.com/mod/create-stuff-additions
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 2 blocks and 81 items, with the port's own loot tables. Recipes are read from the player's own jar and converted in memory when a world opens (`src/jar_recipes.rs`).
- Tools and armour work as iron ones. A jetpack lifts while rising, and the grapplin whisk gives a hop.

## What doesn't

- Jetpacks need no fuel. The flamethrower, block picker, portable drill, drone and the rest do nothing.

## Waits on

- **This port:** almost everything: jetpack and flamethrower fuel, the block picker, portable drill, drone, magnet and tanks. None of it needs Create's networks.

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Modrinth says All Rights Reserved and the jar says AFL 3.0: none of its files are here, converted or not.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
