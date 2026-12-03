# Create: Copper & Zinc for Sunrise

- **Popularity Rank:** #37 (1.45M Modrinth downloads)
- **Mod ID / Namespace:** `create_copper_and_zinc`
- **Modrinth:** https://modrinth.com/mod/create-copper-zinc
- **Upstream Source:** See Modrinth page
- **Upstream Jar:** `2.0.0` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

An addon for the Create mod providing recipes for Veridium and Asurine, to give the player renewable sources of Copper and Zinc.

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
