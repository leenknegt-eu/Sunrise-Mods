# Create Jetpack for Sunrise

- **Popularity Rank:** #13 (4.38M Modrinth downloads)
- **Mod ID / Namespace:** `create_jetpack`
- **Modrinth:** https://modrinth.com/mod/create-jetpack
- **Upstream Source:** https://github.com/PssbleTrngle/CreateJetpack
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

Copper & Netherite Jetpacks (chest-equippable blocks + placeable items), custom `copy_components_mechanical_crafting` recipe serializer, and native Rust pressurized-air flight & hover engine.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
