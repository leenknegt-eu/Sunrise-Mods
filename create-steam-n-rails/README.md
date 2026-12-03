# Create: Steam 'n' Rails for Sunrise

- **Popularity Rank:** #1 (13.75M + 2.79M 1.21.1 Modrinth downloads)
- **Mod ID / Namespace:** `railways`
- **Modrinth:** https://modrinth.com/mod/create-steam-n-rails (1.21.1 NeoForge jar: `create-steam-n-rails-1.21.1`)
- **Upstream Source:** https://github.com/Layers-of-Railways/Railway
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/railways/sunrise/` + `assets/railways/items/`):**
  - All **1,440 blocks** (custom wood/monorail/wide/narrow tracks, bogeys, 32-color locometal blocks/boilers/smokeboxes/windows/doors/trapdoors/ladders/hazard stripes, smokestacks, buffers, headstocks, couplers, semaphores, track switches, fuel tank, portable fuel interface, conductor whistle/vent).
  - All **458 non-block items** (16 conductor caps, 33 paint pitchers, paint brush, remote lens, benchcart, jukeboxcart, variant smokestack/headstock/coupler items, incomplete sequenced-assembly items).
  - `railways:paint` fluid declaration & **4 creative tabs** (`base`, `caps`, `palettes`, `tracks`).
  - All **2,858 recipes** (including Create mixing, sequenced assembly, mechanical crafting, and item application), **1,437 loot tables**, and **715 tags** loaded passively from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - In-place locometal & hazard-stripe repainting across all 32 palette colors using paint pitchers, preserving blockstate properties.
  - Styled smokestack, wooden/copycat headstock, and coupler variant placement.
  - `create:wrench` state cycling (coupler modes, smokestack styles/parts/diesel toggle, semaphore flip, headstock/buffer styles & upside-down/diagonal, locometal door/trapdoor `windowed`, boiler `gullet`/`smokebox` & `raised`, facing/axis rotation).
  - Conductor whistle dyeing & sounding, track coupler mode cycling, track switch direction cycling, and client-side smokestack smoke particle animation (`animate_tick`).

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
