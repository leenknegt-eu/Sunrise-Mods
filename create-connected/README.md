# Create: Connected for Sunrise

- **Popularity Rank:** #6 (7.70M Modrinth downloads)
- **Mod ID / Namespace:** `create_connected`
- **Modrinth:** https://modrinth.com/mod/create-connected
- **Upstream Source:** https://github.com/hlysine/create_connected
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/create_connected/sunrise/` + `assets/create_connected/items/`):**
  - All **109 blocks** (Item Silo, Fluid Vessel, Creative Fluid Vessel, Kinetic Battery, Brass/Parallel/Six-Way Gearboxes, Inverted Clutch/Gearshift, Centrifugal/Freewheel/Overstress Clutches, Brake, Shear Pin, Encased Chain Cogwheel, Cross Connectors, Crank Wheels, Brass Chute, Sequenced Pulse Generator, Inventory Bridge & Access Port, Kinetic Bridge, Dashboard, Linked Levers/Buttons, Copycat extensions, Empty & Filled Fan Catalysts).
  - All **12 items** (vertical gearbox variants, charged kinetic battery, control chip, copycat box/catwalk, linked transmitter, redstone link wildcard, music discs).
  - Creative tab (`itemGroup.create_connected.main`), all client item definitions, and all **275 recipes** + tags (including `#create:fan_processing_catalysts/*` compatible with `create-sunrise`!) from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Empty fan catalyst filling (water/lava/campfire/soul campfire/powder snow/dyes) and wrench emptying.
  - Vertical gearbox & charged kinetic battery placement, and linked transmitter upgrading of vanilla levers/buttons.
  - Kinetic battery charging from adjacent `create:kinetic` shaft speeds (updating `level` 0..5 and `power` 0..15).
  - `create:wrench` adjustments on brass gearboxes, item silos, fluid vessels, overstress clutches, and axis/facing blocks.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
