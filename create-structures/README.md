# Create: Structures for Sunrise

- **Popularity Rank:** #14 (3.80M Modrinth downloads)
- **Mod ID / Namespace:** `create_structures`
- **Modrinth:** https://modrinth.com/mod/create-structures
- **Upstream Source:** https://github.com/FusionSwarly/Create-Structures
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

All 47 upstream Create worldgen structures (windmills, workshops, outposts, ruins) loaded passively from the verified `[[jar]]` against `create-sunrise`.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
