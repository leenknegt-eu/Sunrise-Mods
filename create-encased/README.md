# Create Encased for Sunrise

- **Popularity Rank:** #22 (2.65M Modrinth downloads)
- **Mod ID / Namespace:** `createcasing`
- **Modrinth:** https://modrinth.com/mod/create-encased
- **Upstream Source:** https://github.com/iglee42/CreateCasing
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

771 encased shaft, cogwheel, gearbox, pipe, press, mixer, depot, and chain-drive blocks + 19 items, 563 recipes via `[[jar]]`, and native Rust wrench axis/facing rotation.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
