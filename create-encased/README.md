# Create Encased for Sunrise

- **Popularity Rank:** #22 (2.65M Modrinth downloads)
- **Mod ID / Namespace:** `createcasing`
- **Modrinth:** https://modrinth.com/mod/create-encased
- **Upstream Source:** https://github.com/iglee42/CreateCasing
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 771 blocks and 19 items, with recipes and loot. The wrench turns blocks.

## What doesn't

- Every encased shaft, cogwheel, gearbox, press, mixer, depot and pipe is a still block.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **Create's port, rotation:** a block of another mod can read a neighbouring shaft's speed, but can't pass rotation on, drive it, or put stress on it. Every encased shaft, cogwheel and gearbox needs it, and an encased press or mixer has to be Create's own machine.
- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). The encased pipes need it.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
