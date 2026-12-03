# Create: Oxidized for Sunrise

- **Popularity Rank:** #23 (2.48M Modrinth downloads)
- **Mod ID / Namespace:** `create_oxidized`
- **Modrinth:** https://modrinth.com/mod/create_oxidized
- **Upstream Source:** https://modrinth.com/mod/create_oxidized
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

All 45 automated `create:filling` copper oxidation recipes loaded via `[[jar]]` and natively executed by `create-sunrise`'s Spout.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
