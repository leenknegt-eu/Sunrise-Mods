# Create: Design n' Decor for Sunrise

- **Popularity Rank:** #11 (5.08M Modrinth downloads)
- **Mod ID / Namespace:** `dndecor`
- **Modrinth:** https://modrinth.com/mod/create-design-n-decor
- **Upstream Source:** https://github.com/DrMango14/Create-Design-n-Decor
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Decorative. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 847 blocks (including `text_plate` with its iron/zinc recipes and loot) and one item, with recipes and loot. Lamps switch by hand, and the wrench turns and restyles blocks.

## What doesn't

- Text plate text editing UI is not ported yet. Most shapes are full cubes, and connected textures are missing.
- Boilers, containers and display boards only look the part.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
