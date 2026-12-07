# Create: Steam 'n' Rails for Sunrise

- **Popularity Rank:** #1 (13.75M + 2.79M 1.21.1 Modrinth downloads)
- **Mod ID / Namespace:** `railways`
- **Modrinth:** https://modrinth.com/mod/create-steam-n-rails (1.21.1 NeoForge jar: `create-steam-n-rails-1.21.1`)
- **Upstream Source:** https://github.com/Layers-of-Railways/Railway
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 1,440 blocks and 458 items, in 4 creative tabs, with recipes and loot.
- Repainting locometal and hazard stripes with paint pitchers (the pitcher is not used up), placing styled smokestacks, headstocks and couplers, smoke from smokestacks, persistent track switch direction saving (`railways/switches.nbt`), and wrench settings.

## What doesn't

- Tracks, bogeys, couplers, buffers, semaphores, conductors and the portable fuel interface do nothing for trains (waits on Create's railway/train API PR10).


## Licence

Manifest: `LGPL-3.0-only`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
