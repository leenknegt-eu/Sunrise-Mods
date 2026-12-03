# Create: Power Loader for Sunrise

- **Popularity Rank:** #21 (2.81M Modrinth downloads)
- **Mod ID / Namespace:** `create_power_loader`
- **Modrinth:** https://modrinth.com/mod/create-power-loader
- **Upstream Source:** https://github.com/hlysine/create_power_loader
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

4 chunk loader blocks (`andesite_chunk_loader`, `brass_chunk_loader` & empty variants), plus native Rust rotational RPM sampling from adjacent `create:kinetic` shafts to compute active 1x1 / 3x3 / 5x5 chunk loading radii.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
