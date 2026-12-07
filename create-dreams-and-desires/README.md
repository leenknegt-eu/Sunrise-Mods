# Create: Dreams & Desires for Sunrise

- **Popularity Rank:** #16 (3.77M Modrinth downloads)
- **Mod ID / Namespace:** `dndesires`
- **Modrinth:** https://modrinth.com/mod/create-dreams-and-desires
- **Upstream Source:** https://github.com/LopyLuna/Create-Flavored
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 80 blocks, 5 fluids and 13 items (including all 5 drinkable bottled milkshakes with upstream effects & glass bottle return), with recipes and loot.
- **PR1+PR2 kinetics + `FLUIDS` + `ITEMS`:** Hydraulic Press (8 SU/RPM, 10-slot `ITEMS` running `hydraulic_compacting` & `pressing`), Smart Hopper (5-slot active `ITEMS` pull/push), Fluid Hatch (`FLUIDS` 4,000 mB), hand-crankable Cog Cranks, Creative Gear Motor (bare-hand adjusts RPM), Industrial Fan, Inverse Gearshift, Omni Gearbox, Omni Speed Controller, Powered Flywheel, heat-driven Stirling Engine, Gold Mixer, and Multimeter (bare-hand shows live RPM & SU impact/capacity).

## What doesn't

- Custom fan sail processing types (freezing, sanding, seething, dragon breathing) wait on `create::api` PR6; spinning partials wait on PR3.


## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
