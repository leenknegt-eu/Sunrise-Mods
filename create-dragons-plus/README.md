# Create: Dragons Plus for Sunrise

- **Popularity Rank:** #15 (3.78M Modrinth downloads)
- **Mod ID / Namespace:** `create_dragons_plus`
- **Modrinth:** https://modrinth.com/mod/create-dragons-plus
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateDragonsPlus
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

4 blocks (`fluid_hatch`, `dragon_breath_cauldron`, fragile fluid tanks), 52 world fluids (dragon breath + tinted liquid dyes with auto-generated buckets), `blaze_upgrade_smithing_template`, `ending` & `freezing` recipe types, and native Rust cauldron bottling & wrench logic.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
