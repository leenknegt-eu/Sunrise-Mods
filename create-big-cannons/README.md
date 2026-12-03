# Create Big Cannons for Sunrise

- **Popularity Rank:** #4 (8.42M Modrinth downloads)
- **Mod ID / Namespace:** `createbigcannons`
- **Modrinth:** https://modrinth.com/mod/create-big-cannons
- **Upstream Source:** https://github.com/Cannoneers-of-Create/CreateBigCannons
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/createbigcannons/sunrise/` + `assets/createbigcannons/items/`):**
  - All **135 blocks** (cannon mounts, barrels, breeches, chambers, autocannons, casting moulds, cannon drills, loaders, recoil springs, munition blocks, powder charges, big cartridges).
  - **4 molten metal fluids** (`molten_bronze`, `molten_cast_iron`, `molten_nethersteel`, `molten_steel`) with auto-generated flowing blocks, light emission (12), and buckets.
  - All **60 items** (ingots/nuggets/scraps, shells, autocannon cartridges, fuzes, tracer tips, gas mask, ram rod, worm, cannon crafting wand, cannon welder, armor inspection tool).
  - Creative tab (`itemGroup.createbigcannons`), all client item definitions, and all recipes/loot/tags from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Registers all 12 custom `createbigcannons:*` recipe types (`melting`, `munition_fuzing`, `fuze_removal`, `tracer_application`, `tracer_removal`, `cartridge_assembly`, `big_cartridge_filling`, and deployer variants).
  - Material tier charge limits (`log` → `wrought_iron` → `cast_iron` → `bronze` → `steel` → `nethersteel`), chamber loading (propellants + shells), `ram_rod` ramming, `worm` unloading, and firing live ballistic projectiles with gravity, air drag, smoke trails, and impact explosions.
  - `block_armor_inspection_tool` inspection and `create:wrench` breech opening / mount rotation.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
