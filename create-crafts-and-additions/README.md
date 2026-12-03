# Create Crafts & Additions for Sunrise

- **Popularity Rank:** #2 (11.70M Modrinth downloads)
- **Mod ID / Namespace:** `createaddition`
- **Modrinth:** https://modrinth.com/mod/createaddition
- **Upstream Source:** https://github.com/mrh0/createaddition
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/createaddition/sunrise/` + `assets/createaddition/items/`):**
  - All **23 blocks** (Rolling Mill, Alternator, Electric Motor, Servo Motor, Electric Pump, Creative Energy, Modular Accumulator, Accumulator, Tesla Coil, Small/Large/Light Connectors, Redstone Relay, Digital Adapter, Portable Energy Interface, Liquid Blaze Burner, Copper Wire Casing, Electrum Block, Biomass Pellet Block, Barbed Wire, Chocolate Cake, Honey Cake).
  - **2 world fluids** (`bioethanol`, `seed_oil`) with auto-generated flowing blocks and bucket items.
  - All **27 items** (copper/gold/electrum/festive/empty spools, copper/iron/gold/electrum/brass rods & wires, zinc & electrum sheets, electrum ingot/nugget/amulet, capacitor, biomass & pellet, cake bases, diamond grit & diamond grit sandpaper, straw).
  - Creative tab (`itemGroup.createaddition.main`) and client item definitions for all items & blocks.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Registers all 3 custom recipe types & raw serializers (`createaddition:rolling`, `createaddition:charging`, `createaddition:liquid_burning`) and loads them on data reload.
  - Per-dimension electrical grid (`EnergyGrid`) with BFS connected-component energy solver distributing FE across Creative Energy, Alternators (sampling adjacent `create:kinetic` `Theory`/`Speeds` NBT!), Modular Accumulators, Tesla Coils, Electric Motors, Redstone Relays, and Small Light Connectors (updating `powered` for dynamic light level 15).
  - Wire spool linking (`copper_spool`, `gold_spool`, `electrum_spool`, `festive_spool`) with distance & duplicate validation.
  - Rolling Mill item rolling, Tesla Coil FE-powered charging, Straw-on-Blaze-Burner conversion to Liquid Blaze Burner + liquid fuel bucketing, and `create:wrench` connector mode/girder cycling & machine rotation.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
