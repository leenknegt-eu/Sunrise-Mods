# Create: Steam 'n' Rails for Sunrise

- **Popularity Rank:** #1 (13.75M + 2.79M 1.21.1 Modrinth downloads)
- **Mod ID / Namespace:** `railways`
- **Modrinth:** https://modrinth.com/mod/create-steam-n-rails (1.21.1 NeoForge jar: `create-steam-n-rails-1.21.1`)
- **Upstream Source:** https://github.com/Layers-of-Railways/Railway
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Native Rust gameplay logic + content data. Unit tests and `cargo sunrise-mod check` pass.

## What works

- 1,440 blocks and 458 items, in 4 creative tabs, with recipes and loot.
- Repainting colored and uncolored locometal and hazard stripes with paint pitchers (including `sandy_paint_pitcher` mapping to unprefixed base blocks), `empty_paint_pitcher` filling from fluid tanks or washing painted blocks, and reusable `paint_brush` color sampling & painting.
- All 32 `railways:*locometal_flywheel` blocks integrated into Create's kinetic network (`KineticPart::shaft(axis)`).
- Hand-openable locometal doors and trapdoors with iron block sounds and redstone control.
- `fuel_tank` fluid storage (`FLUIDS`, 8,000 mB) with bucket/container interaction and inspection.
- `copycat_headstock` and `copycat_headstock_bars` material application, wrench extraction, break drops, and light emission.
- Styled smokestacks, headstocks, and couplers, redstone-gated `smokestack_diesel`, smokestack particle emission, persistent track switch direction saving (`railways/switches.nbt`), conductor whistle dyeing (consuming dye) and sounding, and wrench cycling.

## What doesn't

- Tracks, bogeys, couplers, buffers, semaphores, conductors, and `portable_fuel_interface` do nothing for trains (waits on Create's railway/train API PR10).
- Spinning flywheel wheel visuals wait on `create::api` PR3.
- `benchcart` and `jukeboxcart` custom minecart entities (rail-mounted workbench/jukebox physics) are blocked on Sunrise custom minecart entity support (`SpawnBody` does not support minecart entities).

## Licence

Manifest: `LGPL-3.0-only`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
