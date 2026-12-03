# Create Utilities for Sunrise

- **Popularity Rank:** #24 (2.34M Modrinth downloads)
- **Mod ID / Namespace:** `createutilities`
- **Modrinth:** https://modrinth.com/mod/create-utilities
- **Upstream Source:** https://github.com/Duqueeee/create-utilities
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

13 blocks (Void Motor, Void Chest, Void Tank, Void Battery, Void Steel, Graviton Tube, Amethyst Tiles) + 4 items, and native Rust 16-channel cross-dimensional Void Network & wrench channel cycling.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
