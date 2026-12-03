# Create Ore Excavation for Sunrise

- **Popularity Rank:** #17 (3.73M Modrinth downloads)
- **Mod ID / Namespace:** `createoreexcavation`
- **Modrinth:** https://modrinth.com/mod/create-ore-excavation
- **Upstream Source:** https://github.com/tom5454/Create-Ore-Excavation
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

6 blocks (drilling machine, extractor, sample drill, kinetic input, IO block), 8 items (vein finder, drills, raw gems), 3 custom recipe types (`drilling`, `extracting`, `vein`), and native Rust deterministic chunk vein scanning & extraction.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
