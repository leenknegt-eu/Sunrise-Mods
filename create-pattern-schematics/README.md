# Create: Pattern Schematics for Sunrise

- **Popularity Rank:** #27 (2.22M Modrinth downloads)
- **Mod ID / Namespace:** `create_pattern_schematics`
- **Modrinth:** https://modrinth.com/mod/create-pattern-schematics
- **Upstream Source:** https://github.com/cakeGit/Pattern-Schematics-Multiloader
- **Upstream Jar:** `2.0.10` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Build with repeating schematics!

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
