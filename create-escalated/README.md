# Create: Escalated for Sunrise

- **Popularity Rank:** #49 (1.10M Modrinth downloads)
- **Mod ID / Namespace:** `escalated`
- **Modrinth:** https://modrinth.com/mod/escalated
- **Upstream Source:** https://github.com/Create-In-Locomotion/Create-Escalated
- **Upstream Jar:** `1.3.2` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

A mod to add functional, aesthetic, and rotation-powered escalators to Create.

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
