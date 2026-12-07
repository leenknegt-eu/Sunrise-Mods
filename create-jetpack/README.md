# Create Jetpack for Sunrise

- **Popularity Rank:** #13 (4.38M Modrinth downloads)
- **Mod ID / Namespace:** `create_jetpack`
- **Modrinth:** https://modrinth.com/mod/create-jetpack
- **Upstream Source:** https://github.com/PssbleTrngle/CreateJetpack
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- Two jetpacks with armor attributes, recipes, and loot, storing pressurized air directly on the item stack (`minecraft:custom_data.Air`, scaling with `create:capacity`).
- **PR1+PR2 kinetics:** Placed jetpacks join Create's kinetic network (`KineticPart::half(Up).with_impact(4.0)`), refill from their live kinetic speed, right-click equip onto an empty chest slot, and preserve air when broken.
- Dedicated `G` (engine) and `H` (hover) keybinds, client-predicted flight/hover physics at upstream burn rates, and client HUD gauge.

## What doesn't

- Thruster particles, worn 3D backtank model layer, and elytra boost are not ported yet.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code and data are MIT; its `assets/` are All Rights Reserved and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
