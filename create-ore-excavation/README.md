# Create Ore Excavation for Sunrise

- **Popularity Rank:** #17 (3.73M Modrinth downloads)
- **Mod ID / Namespace:** `createoreexcavation`
- **Modrinth:** https://modrinth.com/mod/create-ore-excavation
- **Upstream Source:** https://github.com/tom5454/Create-Ore-Excavation
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 6 blocks and 8 items, with recipes and loot.
- Loads real `createoreexcavation:vein`, `drilling`, and `extracting` datapack recipes with deterministic chunk veins and a 5-chunk directional Vein Finder.
- **PR1+PR2 kinetics + `FLUIDS` + `ITEMS`:** Drilling Machine (16 SU/RPM, 10-slot `ITEMS`), Fluid Extractor (16 SU/RPM, drill slot + 16,000 mB `FLUIDS` tank pumping extracted vein fluids for Create pipes/pumps), and Kinetic Input (6-way shaft) all join Create's kinetic network directly.

## What doesn't

- Vein Atlas GUI and spinning kinetic partials (PR3) are not ported yet.


## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
