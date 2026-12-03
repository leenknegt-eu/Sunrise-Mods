# Create: Interiors for Sunrise

- **Popularity Rank:** #12 (5.05M Modrinth downloads)
- **Mod ID / Namespace:** `interiors`
- **Modrinth:** https://modrinth.com/mod/interiors
- **Upstream Source:** https://github.com/sudolev/CreateInteriorsMod
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

53 blocks (16 chairs, 16 floor chairs, 16 cushions, kelp seat, wall-mounted table), 136 recipes via `[[jar]]`, and native Rust dye recoloring + armrest/cropped-back/rotation wrench controls.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
