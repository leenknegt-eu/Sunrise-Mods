# Create: Dreams & Desires for Sunrise

- **Popularity Rank:** #16 (3.77M Modrinth downloads)
- **Mod ID / Namespace:** `dndesires`
- **Modrinth:** https://modrinth.com/mod/create-dreams-and-desires
- **Upstream Source:** https://github.com/LopyLuna/Create-Flavored
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

80 blocks, 5 milkshake world fluids with buckets, 8 items, all 5 custom recipe types (`dragon_breathing`, `freezing`, `hydraulic_compacting`, `sanding`, `seething`), and native Rust wrench controls.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
