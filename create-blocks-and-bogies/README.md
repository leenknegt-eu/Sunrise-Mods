# Create: Blocks & Bogies for Sunrise

- **Popularity Rank:** #47 (1.12M Modrinth downloads)
- **Mod ID / Namespace:** `create_bb`
- **Modrinth:** https://modrinth.com/mod/blocks-bogies
- **Upstream Source:** https://github.com/WeidosOddities/Blocks-And-Bogies
- **Upstream Jar:** `1.0.8-1.21.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Adds larger train bogies with (and without) valve gear, and more

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
