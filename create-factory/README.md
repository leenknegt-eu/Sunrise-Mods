# Create: Factory for Sunrise

- **Popularity Rank:** #36 (1.46M Modrinth downloads)
- **Mod ID / Namespace:** `create_factory`
- **Modrinth:** https://modrinth.com/mod/create-factory
- **Upstream Source:** https://github.com/Antop90fr1/CreateFactory/tree/1.21.1-dev
- **Upstream Jar:** `0.7b-1.21.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

🍬 A lot of new foods added to Create!

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
