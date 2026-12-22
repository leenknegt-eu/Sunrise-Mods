# Create: Copper & Zinc for Sunrise

- **Popularity Rank:** #37 (1.45M Modrinth downloads)
- **Mod ID / Namespace:** `create_copper_and_zinc`
- **Modrinth:** https://modrinth.com/mod/create-copper-zinc
- **Upstream Source:** See Modrinth page
- **Upstream Jar:** `2.0.0` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. The port's own code, unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6). Its features have not been tried in game.

## What works

- The jar's six recipes, converted in memory and registered at world load (`src/jar_recipes.rs`): crushing and milling veridium give crushed copper and copper nuggets, asurine gives crushed zinc and zinc nuggets, and mixing 3 clay balls, flint and 250 mB water makes asurine, or 50 mB lava veridium.
- The conversion writes 26.3's ingredients (`"id"`, `"#tag"`) and flattens the nested 1.21.1 results (`{"item": {"id": ...}}` to `{"id": ...}`).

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
