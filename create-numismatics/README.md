# Create: Numismatics for Sunrise

- **Popularity Rank:** #35 (1.56M Modrinth downloads)
- **Mod ID / Namespace:** `numismatics`
- **Modrinth:** https://modrinth.com/mod/numismatics
- **Upstream Source:** https://github.com/Layers-of-Railways/CreateNumismatics
- **Upstream Jar:** `1.1.0+neoforge-mc1.21.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Aesthetic & Functional Create styled currency mod

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
