# Create Utilities for Sunrise

- **Popularity Rank:** #24 (2.34M Modrinth downloads)
- **Mod ID / Namespace:** `createutilities`
- **Modrinth:** https://modrinth.com/mod/create-utilities
- **Upstream Source:** https://github.com/Duqueeee/create-utilities
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 13 blocks and 4 items, with recipes and loot.
- Void Chest: 27 slots on each of 16 channels, shared by every chest on the channel across levels, offered as Sunrise `ITEMS` storage (hoppers, Create funnels/chutes/arms) with full item components kept.
- Void Battery: 200,000 FE per channel shared across all levels, exposed via Sunrise's stock `ENERGY` capability (interoperates with Crafts & Additions, New Age, and other Sunrise energy mods).
- Void Tank: 32,000 mB per channel shared across all levels, fillable and emptiable by hand with buckets.
- Wrench cycles channels (0..15); sneak-wrench toggles private player ownership on any Void block. All contents, energy, fluids, channels, and owners are saved in `createutilities/void_chests.nbt`.

## What doesn't

- Void Chest has no chest GUI screen or lid animation yet, and channels use 0..15 + private owner lock rather than upstream's 3-item frequency slots.
- The void motor (waits on Create rotation) and graviton tube do nothing.
- Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
