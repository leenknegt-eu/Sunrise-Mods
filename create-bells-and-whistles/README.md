# Create: Bells & Whistles for Sunrise

- **Popularity Rank:** #10 (5.27M Modrinth downloads)
- **Mod ID / Namespace:** `bellsandwhistles`
- **Modrinth:** https://modrinth.com/mod/bellsandwhistles
- **Upstream Source:** https://github.com/sudoLev/BellsAndWhistlesMod
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/bellsandwhistles/sunrise/` + `assets/bellsandwhistles/items/`):**
  - All **38 blocks** (Andesite/Brass/Copper/Metal/Polished Stone Pilots, Bogie Steps, Door Steps, Climbable Grab Rails, Metro & Corrugated Metro Casings/Panels, Folding & Sliding Metro Doors, Metro Trapdoor & Window, Ornate Iron Trapdoor, Light-emitting Headlight, Station Platform).
  - Creative tab, all client item definitions, and all 53 recipes + loot tables + tags from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - `create:wrench` horizontal rotation on pilots, steps, panels, platforms, and headlights, plus sneak+wrench face cycling on headlights and visibility toggling on metro doors.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
