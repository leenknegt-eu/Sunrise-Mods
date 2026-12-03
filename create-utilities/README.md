# Create Utilities for Sunrise

- **Popularity Rank:** #24 (2.34M Modrinth downloads)
- **Mod ID / Namespace:** `createutilities`
- **Modrinth:** https://modrinth.com/mod/create-utilities
- **Upstream Source:** https://github.com/Duqueeee/create-utilities
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 13 blocks and 4 items, with recipes and loot. The void chest: 27 slots on each of 16 channels, shared by every chest on the channel across levels. A stack goes in or out by hand, and hoppers and Create's funnels, chutes and arms reach it. Items keep their name, enchantments and contents. Items and channels are saved in `createutilities/void_chests.nbt` in the world's folder.

## What doesn't

- It has no inventory screen, lid animation, or private channels: upstream's are set by an owner and three items, here by a wrench from 0 to 15.
- Void chest contents and channels saved by an earlier version of this port are not carried over.
- The void motor, tank and battery and the graviton tube do nothing.
- Only the void chest offers the item storage Create's funnels, chutes and arms use. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
