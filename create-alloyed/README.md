# Alloyed for Sunrise

- **Popularity Rank:** #43 (1.33M Modrinth downloads)
- **Mod ID / Namespace:** `alloyed`
- **Modrinth:** https://modrinth.com/mod/create-alloyed
- **Upstream Source:** https://github.com/cassiancc/Alloyed
- **Upstream Jar:** `3.0.12+1.21.1-neoforge` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

A mod adding Bronze and Steel, crafted in a Forge and used for compatibility and decoration!

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
