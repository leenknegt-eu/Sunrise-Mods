# Create Goggles for Sunrise

- **Popularity Rank:** #18 (3.43M Modrinth downloads)
- **Mod ID / Namespace:** `creategoggles`
- **Modrinth:** https://modrinth.com/mod/create-goggles
- **Upstream Source:** https://github.com/Robocraft999/CreateGoggles
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 5 backtank blocks and 17 items with exact armor-tier stats, recipes, loot, and the 26.3 `creategoggles:goggle` armor trim.
- **PR1+PR2 kinetics:** Wearing any addon goggle helmet or `creategoggles:goggle`-trimmed helmet renders a Create-style HUD overlay via `create::api::kinetics::client::*`, and bare-hand right-click reports live RPM + network stress impact/capacity via `create::api::kinetics::stress`.
- All 5 placed armor backtanks (`leather`, `chainmail`, `iron`, `golden`, `diamond`) join Create's kinetic network (4 SU/RPM), refill air from turning shafts, right-click equip onto an empty chest slot, and preserve air when broken.

## What doesn't

- Per-subsystem custom goggle lines for addon blocks wait on `create::api` PR3.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
