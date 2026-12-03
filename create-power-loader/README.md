# Create: Power Loader for Sunrise

- **Popularity Rank:** #21 (2.81M Modrinth downloads)
- **Mod ID / Namespace:** `create_power_loader`
- **Modrinth:** https://modrinth.com/mod/create-power-loader
- **Upstream Source:** https://github.com/hlysine/create_power_loader
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 4 blocks, with recipes and loot. A loader beside a turning Create shaft keeps chunks loaded: 1 at 16 RPM, and for brass 3x3 at 64 and 5x5 at 128. Its tickets are saved.

## What doesn't

- It draws no stress, and works beside a shaft, not on one. Stations and trains don't carry loaders.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). The licence covers more than code upstream: see the text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
