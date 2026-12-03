# Create: Hypertubes for Sunrise

- **Popularity Rank:** #42 (1.34M Modrinth downloads)
- **Mod ID / Namespace:** `create_hypertube`
- **Modrinth:** https://modrinth.com/mod/hypertube
- **Upstream Source:** https://github.com/PedroRok/CreateHypertubes
- **Upstream Jar:** `0.6.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Travel arround the world with tubes!

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
