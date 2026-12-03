# Create: Food for Sunrise

- **Popularity Rank:** #46 (1.16M Modrinth downloads)
- **Mod ID / Namespace:** `createfood`
- **Modrinth:** https://modrinth.com/mod/create-food
- **Upstream Source:** https://github.com/AverageAnime/create-food-multiloader
- **Upstream Jar:** `3.2.0` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Create: Food is an add-on based on expanding food content found in Minecraft.

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
