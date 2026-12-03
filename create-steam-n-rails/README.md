# Create: Steam 'n' Rails for Sunrise

- **Popularity Rank:** #1 (13.75M + 2.79M 1.21.1 Modrinth downloads)
- **Mod ID / Namespace:** `railways`
- **Modrinth:** https://modrinth.com/mod/create-steam-n-rails (1.21.1 NeoForge jar: `create-steam-n-rails-1.21.1`)
- **Upstream Source:** https://github.com/Layers-of-Railways/Railway
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 1,440 blocks and 458 items, in 4 creative tabs, with recipes and loot.
- Repainting locometal and hazard stripes with paint pitchers (the pitcher is not used up), placing styled smokestacks, headstocks and couplers, smoke from smokestacks, and wrench settings.

## What doesn't

- Tracks, bogeys, couplers, buffers, semaphores, conductors and the portable fuel interface do nothing for trains.
- A track switch shows a direction when used; it routes nothing and forgets it.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **Create's port, trains:** another mod's track, bogey or train part can't join Create's trains yet.

## Licence

Manifest: `LGPL-3.0-only`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
