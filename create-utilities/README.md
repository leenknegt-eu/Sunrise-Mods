# Create Utilities for Sunrise

- **Popularity Rank:** #24 (2.34M Modrinth downloads)
- **Mod ID / Namespace:** `createutilities`
- **Modrinth:** https://modrinth.com/mod/create-utilities
- **Upstream Source:** https://github.com/Duqueeee/create-utilities
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 13 blocks and 4 items, with recipes and loot. The void chest shares plain items between chests on one of 16 channels, across levels: an item goes in and out by hand. Items and channels are saved.

## What doesn't

- It has no inventory screen and takes no items with a name, enchantments or contents. Hoppers don't reach it.
- The void motor, tank and battery and the graviton tube do nothing.
- Create's port runs only its own blocks, so nothing here joins its rotation, fluid, item or train networks.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
