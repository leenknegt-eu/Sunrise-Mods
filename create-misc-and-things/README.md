# Create: Misc and Things for Sunrise

- **Popularity Rank:** #29 (1.91M Modrinth downloads)
- **Mod ID / Namespace:** `create_things_and_misc`
- **Modrinth:** https://modrinth.com/mod/create-misc-and-things
- **Upstream Source:** See Modrinth page
- **Upstream Jar:** `4.1.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

🔧 Add useful and fun things to Create

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
