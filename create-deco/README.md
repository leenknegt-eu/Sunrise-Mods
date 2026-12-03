# Create Deco for Sunrise

- **Popularity Rank:** #5 (8.23M Modrinth downloads)
- **Mod ID / Namespace:** `createdeco`
- **Modrinth:** https://modrinth.com/mod/create-deco
- **Upstream Source:** https://github.com/talrey/CreateDeco
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/createdeco/sunrise/` + `assets/createdeco/items/`):**
  - All **389 blocks** (industrial bricks/slabs/stairs/walls, sheet metal, catwalks, catwalk railings & stairs, cage lamps with `state_light` 15, doors, trapdoors, ladders, metal bars, mesh fences, windows & panes, decals, placards, hulls, supports, support wedges, coinstacks, 16-color shipping containers).
  - All **13 items** (coins, industrial iron ingot/nugget/sheet, andesite/zinc sheets, netherite nugget).
  - **2 creative tabs** (`Create Deco Bricks` and `Create Deco Props`), all client item definitions, and all **1,569 recipes** (including Create pressing, stonecutting, crafting, smelting/blasting) from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Coin stacking (1..=8 layers) when right-clicking coinstacks with matching coins/coinstacks.
  - Cage lamp bare-hand toggling and sneak+wrench inversion.
  - `create:wrench` adjustments on catwalks (`bottom`), catwalk stairs (`railing_left`/`railing_right`/rotation), support wedges (`orientation` 1..4 / rotation), shipping containers (`axis`/`large`), placards, and decals.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
