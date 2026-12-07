# Create Utilities for Sunrise

- **Popularity Rank:** #24 (2.34M Modrinth downloads)
- **Mod ID / Namespace:** `createutilities`
- **Modrinth:** https://modrinth.com/mod/create-utilities
- **Upstream Source:** https://github.com/Duqueeee/create-utilities
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 13 blocks and 4 items, with recipes and loot.
- **PR1+PR2 kinetics + `FLUIDS` + `ENERGY` + `ITEMS`:** Void Motor transmits rotational speed wirelessly across dimensions on 16 channels; Gearcube (6-way gearbox) and L-Shaped Gearbox join Create's kinetic network; Void Tank exposes Sunrise `FLUIDS` (32,000 mB/channel, reachable by Create pumps/pipes and buckets across dimensions); Void Battery exposes Sunrise `ENERGY` (200,000 FE/channel); Void Chest exposes 27-slot `ITEMS`.
- Wrench cycles channels (0..15); sneak-wrench toggles private player ownership. Everything persists in `createutilities/void_chests.nbt`.

## What doesn't

- Void Chest GUI screen, 3-item frequency slots, Graviton Tube, and spinning partials (PR3) are not ported yet.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
