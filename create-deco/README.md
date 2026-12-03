# Create Deco for Sunrise

- **Popularity Rank:** #5 (8.23M Modrinth downloads)
- **Mod ID / Namespace:** `createdeco`
- **Modrinth:** https://modrinth.com/mod/create-deco
- **Upstream Source:** https://github.com/talrey/CreateDeco
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Decorative. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 389 blocks and 13 items, with recipes and loot. Coin stacks grow by a coin stack at a time with layer-accurate VoxelShapes (1..8).
- All 16 colored shipping containers expose 27-slot Sunrise item storage (compatible with hoppers and Create funnels/chutes/arms).
- Lamps switch by hand, and the wrench turns and restyles blocks.

## What doesn't

- Connected textures and some decorative non-cube shapes are missing.
- The jar's 1,700 recipe-book advancements are left out.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's repository is CC0 (the text here), Modrinth says MIT and the jar says All Rights Reserved.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
