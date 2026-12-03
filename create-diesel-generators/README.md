# Create: Diesel Generators for Sunrise

- **Popularity Rank:** #7 (6.54M Modrinth downloads)
- **Mod ID / Namespace:** `createdieselgenerators`
- **Modrinth:** https://modrinth.com/mod/create-diesel-generators
- **Upstream Source:** https://github.com/george8188625/Create-Diesel-Generators
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/createdieselgenerators/sunrise/` + `assets/createdieselgenerators/items/`):**
  - All **43 blocks** (Diesel / Large / Huge Diesel Engines, Distillation Tank, Basin Lid, Bulk Fermenter, Burner, Canister, Chemical Turret, Oil Barrel, Pumpjack Bearing/Crank/Head/Hole, Andesite Girder & Struts, Asphalt & Chip Wood blocks/slabs/stairs, Sheet Metal Panel, and 16 Concrete-Encased Fluid Pipes).
  - All **22 world fluids** (`crude_oil`, `diesel`, `biodiesel`, `gasoline`, `ethanol`, `plant_oil`, plus 16 colored `*_cement` fluids) with auto-generated flowing fluid blocks and bucket items.
  - All **15 items** (Oil Scanner, Distillation Controller, Engine Piston/Silencer/Turbocharger, Chemical Sprayer, Lighter, Hammer, Wire Cutters, Mold, Entity Filter, Kelp Handle, Track Layers Bag, Wood Chip).
  - Creative tab (`itemGroup.cdg_creative_tab`), all client item definitions, and all recipes/loot/tags from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Registers all 7 custom `createdieselgenerators:*` recipe types (`distillation`, `basin_fermenting`, `bulk_fermenting`, `compression_molding`, `casting`, `hammering`, `wire_cutting`).
  - Deterministic chunk oil deposit scanner (`oil_scanner`), diesel engine fueling & silencer/turbocharger upgrades, distillation controller conversion on `create:fluid_tank`, oil barrel dyeing, basin lid toggling, and wrench interactions.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
