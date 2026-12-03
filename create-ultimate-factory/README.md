# Create: Ultimate Factory for Sunrise

- **Popularity Rank:** #39 (1.44M Modrinth downloads)
- **Mod ID / Namespace:** `create_ultimate_factory`
- **Modrinth:** https://modrinth.com/mod/create-ultimate-factory
- **Upstream Source:** See Modrinth page
- **Upstream Jar:** `2.2.4` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

An addon for the Create mod developed to increase automation possibilities, adding 30 (reasonably) balanced recipes to the game.

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
