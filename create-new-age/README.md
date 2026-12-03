# Create: New Age for Sunrise

- **Popularity Rank:** #9 (5.90M Modrinth downloads)
- **Mod ID / Namespace:** `create_new_age`
- **Modrinth:** https://modrinth.com/mod/create-new-age
- **Upstream Source:** https://gitlab.com/antarcticgardens/create-new-age
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/create_new_age/sunrise/` + `assets/create_new_age/items/`):**
  - All **36 blocks** (5 Magnet tiers, Generator Coil, Carbon Brushes, Electrical Connector, Wire Blocks, Basic/Advanced/Reinforced Electric Motors & Extensions, Basic/Advanced/Reinforced Energisers, Solar Heating Plates, Heat Pipe/Pump, Heater, Stirling Engine, Nuclear Reactor Casing/Glass/Rod/Fuel Acceptor/Heat Vent, Corium, Thorium Ore, Lamp Post, Street Light with 0..15 `state_light`).
  - All **18 items** (Thorium, Radioactive Thorium, Nuclear Fuel, Blank & Copper Circuits, Overcharged Iron/Gold/Diamond ingots/sheets/wires).
  - Creative tab, all client item definitions, and all recipes/loot/tags from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Registers `create_new_age:energising` recipe type & loads energising recipes on data reload.
  - Magnetic generator solver reading surrounding magnet tiers and adjacent `create:kinetic` shaft speed (`Theory`/`Speeds` NBT).
  - Nuclear fuel loading on Reactor Fuel Acceptors (igniting Reactor Rods and heating nearby Heaters), Energiser overcharging, Street Light toggling, and `create:wrench` connector mode / machine orientation cycling.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
