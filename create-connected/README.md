# Create: Connected for Sunrise

- **Popularity Rank:** #6 (7.70M Modrinth downloads)
- **Mod ID / Namespace:** `create_connected`
- **Modrinth:** https://modrinth.com/mod/create-connected
- **Upstream Source:** https://github.com/hlysine/create_connected
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 109 blocks and 12 items, with recipes, loot tables, non-cube VoxelShapes, and `en_us.json` translations for Sunrise messages.
- **PR1+PR2 kinetics:** Parallel Gearbox (same-direction 4-way), Six-Way Gearbox, Brass Gearbox (all-flipped `Rotation::Straight` or standard `Rotation::Gearbox`), Inverted Clutch, Inverted Gearshift, Brake (redstone stress spike), Freewheel Clutch (direction-checked), Centrifugal Clutch (RPM threshold-checked + sneak-wrench threshold cycling), Overstress Clutch (auto-decouples on overstress and resets on rising redstone signal), Shear Pin (snaps on overstress), Cross Connectors, Encased Chain Cogwheel, hand-crankable Crank Wheels (shaft into attached block + facing rotation), bidirectional Kinetic Battery (charges at any positive RPM, drops impact to 0 when full, discharges 32 RPM / 512 SU on redstone), and linked Kinetic Bridge -> Kinetic Bridge Destination rotation transfer.
- **FLUIDS & ITEMS:** Fluid Vessel (8,000 mB `ModFluidTanks`), Creative Fluid Vessel (infinite drain / void insert `FLUIDS` capability + bucket binding), Item Silo (20-slot `ITEMS`), Brass Chute (1-slot `ITEMS` with pull/push transfer), Inventory Bridge & Inventory Access Port (`ITEMS` forwarding).
- **Redstone & Copycats:** Sequenced Pulse Generator (real redstone signal emission + `Output`/`Wait`/`Loop`/`End` instruction sequencing + preset cycling), Linked Levers and Linked Buttons (interactive toggle/timed pulse + weak/direct redstone output), Dashboard toggle, Connected copycats (material rendering + persistence), fan catalysts, and wrench controls.

## What doesn't

- Linked buttons/levers do not transmit Create Redstone Link wireless signals yet (waits on Create Redstone Link API).
- Brass Gearbox per-face independent rotation inversion beyond all-flipped `Rotation::Straight` / `Rotation::Gearbox` waits on a per-face `Rotation` variant in `create::api::kinetics` (PR2 only offers `Straight`, `Gearbox`, `Split(f32)`).
- Spinning client partials wait on client kinetic APIs (`PR3`).

## Licence

Manifest: `AGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
