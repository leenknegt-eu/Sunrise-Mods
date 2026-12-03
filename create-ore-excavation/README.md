# Create Ore Excavation for Sunrise

- **Popularity Rank:** #17 (3.73M Modrinth downloads)
- **Mod ID / Namespace:** `createoreexcavation`
- **Modrinth:** https://modrinth.com/mod/create-ore-excavation
- **Upstream Source:** https://github.com/tom5454/Create-Ore-Excavation
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 6 blocks and 8 items, with recipes and loot. The vein finder and the drill name a vein per area.

## What doesn't

- Nothing is drilled or extracted. The veins are the port's own invention, not the jar's vein recipes.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **This port:** drilling at the speed of a shaft beside it, and veins read from the jar's vein recipes.
- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). The extractor pumps fluid out of veins.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
