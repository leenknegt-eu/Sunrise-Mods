# Create: Connected for Sunrise

- **Popularity Rank:** #6 (7.70M Modrinth downloads)
- **Mod ID / Namespace:** `create_connected`
- **Modrinth:** https://modrinth.com/mod/create-connected
- **Upstream Source:** https://github.com/hlysine/create_connected
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 109 blocks and 12 items, with recipes and loot.
- **PR1+PR2 kinetics:** Parallel Gearbox (same-direction 4-way), Six-Way Gearbox, Brass Gearbox, Inverted Clutch, Inverted Gearshift, Brake (redstone stress spike), Freewheel/Centrifugal/Overstress Clutches, Shear Pin (snaps on overstress), Cross Connectors, Encased Chain Cogwheel, hand-crankable Crank Wheels, and bidirectional Kinetic Battery (charges from Create shafts at 4 SU/RPM, discharges 32 RPM / 512 SU when redstone-powered).
- **FLUIDS & ITEMS:** Fluid Vessel & Creative Fluid Vessel expose Sunrise `FLUIDS` (8,000 mB, reachable by Create pumps/pipes); Item Silo exposes 20-slot `ITEMS`.
- Connected copycats (material rendering + persistence), Sequenced Pulse Generator redstone pulse sequencing, Linked Transmitter upgrades, fan catalysts, and wrench controls.

## What doesn't

- Linked buttons/levers do not transmit Create Redstone Link wireless signals yet; inventory/kinetic bridges and spinning partials wait on later `create::api` PRs (PR3).


## Licence

Manifest: `AGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
