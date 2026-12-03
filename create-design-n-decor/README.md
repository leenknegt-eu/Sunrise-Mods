# Create: Design n' Decor for Sunrise

- **Popularity Rank:** #11 (5.08M Modrinth downloads)
- **Mod ID / Namespace:** `dndecor`
- **Modrinth:** https://modrinth.com/mod/create-design-n-decor
- **Upstream Source:** https://github.com/DrMango14/Create-Design-n-Decor
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

846 blocks (boilers, catwalks, lamps, frontlights, bolts, containers, display boards, diagonal girders, slabs/stairs/walls, ornate panes), `belt_connector`, 1,109 recipes via `[[jar]]`, and native Rust lamp/bolt/boiler/catwalk/wrench interactions.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
