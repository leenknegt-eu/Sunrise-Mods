# Create Jetpack for Sunrise

- **Popularity Rank:** #13 (4.38M Modrinth downloads)
- **Mod ID / Namespace:** `create_jetpack`
- **Modrinth:** https://modrinth.com/mod/create-jetpack
- **Upstream Source:** https://github.com/PssbleTrngle/CreateJetpack
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- Two jetpacks with armor attributes, recipes, and loot.
- Pressurized air is stored directly on the jetpack item stack (`minecraft:custom_data.Air`, matching Create Backtanks, scaling with `create:capacity` enchantment).
- Placed jetpack blocks refill beside a turning Create shaft, can be right-click equipped onto an empty chest slot, and preserve their air when broken.
- Dedicated `G` (engine) and `H` (hover) keybindings, client-predicted flight & hover physics at upstream burn rates (450s thrust / 900s hover per 900 air), and a client HUD air/toggle gauge.

## What doesn't

- Thruster particles, worn 3D backtank model layer, and elytra boost are not ported yet.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code and data are MIT; its `assets/` are All Rights Reserved and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
