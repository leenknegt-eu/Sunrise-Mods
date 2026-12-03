# Create: Structures Arise for Sunrise

- **Popularity Rank:** #33 (1.71M Modrinth downloads)
- **Mod ID / Namespace:** `create_structures_arise`
- **Modrinth:** https://modrinth.com/mod/create-structures-arise
- **Upstream Source:** https://github.com/SmartStreamLabs/Create--Structures-Arise
- **Upstream Jar:** `176.49.49` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

This mod added 28 new create structures to your minecraft world.

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
