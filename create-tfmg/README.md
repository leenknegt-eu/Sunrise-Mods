# Create: The Factory Must Grow for Sunrise

- **Popularity Rank:** #28 (2.00M Modrinth downloads)
- **Mod ID / Namespace:** `tfmg`
- **Modrinth:** https://modrinth.com/mod/create-tfmg
- **Upstream Source:** https://github.com/DrMango14/Create-The_Factory_Must_Grow
- **Upstream Jar:** `1.2.0` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Heavy Engineering & Oil For The Create Mod

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
