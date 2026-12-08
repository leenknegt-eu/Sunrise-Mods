# Create Crafts & Additions for Sunrise

- **Popularity Rank:** #2 (11.70M Modrinth downloads)
- **Mod ID / Namespace:** `createaddition`
- **Modrinth:** https://modrinth.com/mod/createaddition
- **Upstream Source:** https://github.com/mrh0/createaddition
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Native Rust gameplay logic + content data. Unit tests and `cargo sunrise-mod check` pass.

## What works

- 23 blocks, 2 fluids and 27 items, with recipes and loot.
- Electrical grids with wire spools (Copper 256 FE/t, Gold 1024 FE/t, Electrum 4096 FE/t, Festive 256 FE/t), connector `push`/`pull`/`none` modes, redstone-gated `redstone_relay`, `modular_accumulator` multiblock connectivity, and bidirectional Sunrise `ENERGY` buffers without FE duplication.
- **PR1+PR2 kinetics:** Electric Motor and Servo Motor drive Create shafts (preserving saved 0 RPM, syncing on reload, pausing FE burn while overstressed); Alternator (8 SU/RPM) and Rolling Mill (8 SU/RPM, aligned to `facing` axis, 9-slot non-stalling output) join Create's kinetic network directly.
- Tesla Coil charging (preserving full `ItemStack` components such as enchanted books), Diamond Grit Sandpaper (`create:sandpaper_polishing` & copper scraping), Electric Pump (`FLUIDS`), Barbed Wire slow+damage, and Liquid Blaze Burner (`FLUIDS` + `createaddition:liquid_burning` recipes).

## What doesn't

- `portable_energy_interface` and `digital_adapter` are not ported yet; wire beams and spinning partials are not drawn visually (spinning partials wait on `create::api` PR3; blaze burner boiler heat hooks wait on PR7).

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
