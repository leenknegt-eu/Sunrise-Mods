# Create Goggles for Sunrise

- **Popularity Rank:** #18 (3.43M Modrinth downloads)
- **Mod ID / Namespace:** `creategoggles`
- **Modrinth:** https://modrinth.com/mod/create-goggles
- **Upstream Source:** https://github.com/Robocraft999/CreateGoggles
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 5 backtank blocks and 17 items, with recipes, loot, and the 26.3 goggle armor trim (`trim_pattern`, `trim_material`, and `smithing_trim` recipe).
- Each goggle helmet and backtank uses its matching armor tier protection and durability (leather, chainmail, iron, gold, diamond, netherite, turtle, copper/netherite diving, cardboard).
- Wearing any Create Goggles helmet or any helmet trimmed with `creategoggles:goggle` renders a Create-style kinetic HUD overlay right of the crosshair when looking at `create:*` kinetic blocks, plus empty-handed right-click readout.

## What doesn't

- Goggle-helmet overlay reads `Theory`/`Over` from `create:kinetic` rather than Create's full per-subsystem tooltip lines. Backtank armor chestplates do not yet refill air when placed.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
