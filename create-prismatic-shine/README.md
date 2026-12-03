# Create: Prismatic Shine for Sunrise

- **Popularity Rank:** #48 (1.11M Modrinth downloads)
- **Mod ID / Namespace:** `createprism`
- **Modrinth:** https://modrinth.com/mod/create-prismatic-shine
- **Upstream Source:** See Modrinth page
- **Upstream Jar:** `1.2.2` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

A remake version of Create: Crystal Clear, adds glass casings and illumination casings to create

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
