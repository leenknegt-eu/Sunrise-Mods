# Create: Extended Cogwheels for Sunrise

- **Popularity Rank:** #34 (1.67M Modrinth downloads)
- **Mod ID / Namespace:** `extendedgears`
- **Modrinth:** https://modrinth.com/mod/extended-cogwheels
- **Upstream Source:** https://github.com/Rabbitminers/Extended-Cogs
- **Upstream Jar:** `2.1.1-1.20.1-0.5.1.f-fabric` (fabric)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

A small mod to add more cog types to create

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
