# Create: Radars for Sunrise

- **Popularity Rank:** #32 (1.82M Modrinth downloads)
- **Mod ID / Namespace:** `create_radar`
- **Modrinth:** https://modrinth.com/mod/create-radars
- **Upstream Source:** https://github.com/Arsenalists-of-Create/Create-Radar
- **Upstream Jar:** `5.1.3-1.21.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Related Port:** Integrates with [`create-big-cannons`](../create-big-cannons/) (`createbigcannons`, Rank #4)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Adding Radars (& more) to Create!

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
