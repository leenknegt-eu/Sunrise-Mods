# Create: Copycats+ for Sunrise

- **Popularity Rank:** #3 (11.46M Modrinth downloads)
- **Mod ID / Namespace:** `copycats`
- **Modrinth:** https://modrinth.com/mod/copycats
- **Upstream Source:** https://github.com/copycats-plus/copycats
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/copycats/sunrise/` + `assets/copycats/items/`):**
  - All **46 blocks** mapped to native Sunrise vanilla templates (`stone_slab`, `stone_stairs`, `oak_fence`, `oak_fence_gate`, `cobblestone_wall`, `oak_door`/`iron_door`, `oak_trapdoor`/`iron_trapdoor`, `ladder`, `glass_pane`, buttons, pressure plates, snow layer, ghost block with empty collision, plus beams, boards, bytes, slopes, slices, vertical stairs/steps, shafts, cogwheels, fluid pipes) with `dynamic_light: true`.
  - Both composite items (`copycat_box`, `copycat_catwalk`), **2 creative tabs** (`Decorative` and `Functional`), and tags from the verified `[[jar]]`.
  - **Recipes** are read from the player's own copy of the jar and converted in memory when a world opens (`src/jar_recipes.rs`): its licence (All Rights Reserved) forbids shipping converted copies. The loot tables are the port's own. Not yet run in game.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Material application on right-click with any valid block item (respecting deny rules), `create:wrench` material extraction, sneak+wrench connected-texture toggling, break-block material refund in survival, and `copycat_box` / `copycat_catwalk` placement.
  - Dynamic light emission (`BlockPart::light_emission` + `level.check_light`) so emissive materials (glowstone, sea lantern, froglights, shroomlight, magma, etc.) dynamically illuminate the world.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
