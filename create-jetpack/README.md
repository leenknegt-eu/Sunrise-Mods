# Create Jetpack for Sunrise

- **Popularity Rank:** #13 (4.38M Modrinth downloads)
- **Mod ID / Namespace:** `create_jetpack`
- **Modrinth:** https://modrinth.com/mod/create-jetpack
- **Upstream Source:** https://github.com/PssbleTrngle/CreateJetpack
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Simplified. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- Two jetpacks with recipes and loot. Rising lifts, hovering can be switched, and air and switches are saved per player.

## What doesn't

- Air belongs to the player, not the jetpack, starts full and refills only in creative mode.
- There are no keys, no HUD, no particles and no worn model. The backtank's air is not used.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code and data are MIT; its `assets/` are All Rights Reserved and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
