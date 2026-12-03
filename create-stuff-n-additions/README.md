# Create Stuff 'N Additions for Sunrise

- **Popularity Rank:** #20 (2.87M Modrinth downloads)
- **Mod ID / Namespace:** `create_sa`
- **Modrinth:** https://modrinth.com/mod/create-stuff-additions
- **Upstream Source:** https://modrinth.com/mod/create-stuff-additions
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 2 blocks and 81 items, with the port's own loot tables. Recipes are read from the player's own jar and converted in memory when a world opens (`src/jar_recipes.rs`).
- Fuelable jetpacks store fuel on the item stack (`minecraft:custom_data.fuel`), consume fuel while flying, and refuel with coal/charcoal/blaze powder or filling/fueling tanks.
- Grapplin Whisk launches along the player's look vector; Flamethrower damages and ignites living entities in an 8-block flame cone using fuel; Portable Drill mines 3x3 areas; Copper Magnet pulls nearby dropped item entities toward the player.

## What doesn't

- Block picker, brass drone, slime boots bounce, and per-tier tool/armor stat overrides are not ported yet.

## Waits on

- **This port:** block picker, brass drone, slime boots, and per-tier tool/armor stats. None of it needs Create's networks.

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Modrinth says All Rights Reserved and the jar says AFL 3.0: none of its files are here, converted or not.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
