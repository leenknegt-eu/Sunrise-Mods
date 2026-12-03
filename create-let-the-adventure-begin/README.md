# Create: Let The Adventure Begin for Sunrise

- **Popularity Rank:** #40 (1.43M Modrinth downloads)
- **Mod ID / Namespace:** `create_ltab`
- **Modrinth:** https://modrinth.com/mod/create-let-the-adventure-begin
- **Upstream Source:** https://github.com/not-jun0/Create-Let-The-Adventure-Begin
- **Upstream Jar:** `4.1.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

A addon that implements many unique and balanced, create themed structures

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
