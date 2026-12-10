# Create: Ultimate Factory for Sunrise

- **Popularity Rank:** #39 (1.44M Modrinth downloads)
- **Mod ID / Namespace:** `create_ultimate_factory`
- **Modrinth:** https://modrinth.com/mod/create-ultimate-factory
- **Upstream Source:** See Modrinth page
- **Upstream Jar:** `2.2.4` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. The port's own code, unit tests and `cargo sunrise-mod check` pass; the recipe conversion was checked in a game client on 2026-12-10 (all 37 recipes convert at world load and after `/reload`, the originals stay filtered, and a compat recipe is absent while its mod is not installed).

## What works

- The jar's 37 recipes, converted in memory and registered at world load (`src/jar_recipes.rs`): extra crushing, mixing, compacting, haunting and splashing outputs for Create's machines.
- Load conditions are kept, so the compat recipes (for Aeronautics, The Factory Must Grow and Wands & Staffs) only load when that mod is installed.
- The conversion writes 26.3's ingredients (`"id"`, `"#tag"`) and flattens nested 1.21.1 results (`{"item": {"id": ...}}` to `{"id": ...}`).

## What doesn't

- Nothing beyond the recipes: the upstream has no blocks or items of its own.
- No recipes are shipped in this repository, so the mod does nothing without the player's own copy of the jar.

## Licence

Manifest: All Rights Reserved. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is All Rights Reserved: none of its files are here, converted or not. Its recipes are read from the player's own copy of the jar at runtime. Textures, models, sounds and translations are read from that jar too.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
