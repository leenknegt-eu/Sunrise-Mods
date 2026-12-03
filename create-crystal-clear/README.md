# Create: Crystal Clear for Sunrise

- **Popularity Rank:** #45 (1.18M Modrinth downloads)
- **Mod ID / Namespace:** `crystal_clear`
- **Modrinth:** https://modrinth.com/mod/create-crystal-clear
- **Upstream Source:** https://github.com/Cyvack/Crystal-Clear-Arch
- **Upstream Jar:** `2.1-Beta` (fabric)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

{FABRIC AND FORGE} A mod that adds glass casings to create

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
