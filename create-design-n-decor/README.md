# Create: Design n' Decor for Sunrise

- **Popularity Rank:** #11 (5.08M Modrinth downloads)
- **Mod ID / Namespace:** `dndecor`
- **Modrinth:** https://modrinth.com/mod/create-design-n-decor
- **Upstream Source:** https://github.com/DrMango14/Create-Design-n-Decor
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 847 blocks (including `text_plate` with iron/zinc recipes & loot) and 1 item, with recipes and loot.
- **PR2 kinetics, `ITEMS`, and `FLUIDS`:** 240 colored cogwheels, industrial cogwheels, flywheels, large fans, stone crushing wheels, and stone millstones join Create's kinetic network; 64 colored Storage Containers expose 27-slot Sunrise `ITEMS` storage; 8 Boilers expose 8,000 mB Sunrise `FLUIDS` storage.
- Lamps/frontlights toggle by hand and the wrench turns/restyles blocks.

## What doesn't

- Text plate editing UI, display board integration (PR8), connected textures, and spinning kinetic partials (PR3) are not ported yet.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
