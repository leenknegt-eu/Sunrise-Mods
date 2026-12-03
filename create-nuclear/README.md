# Create Nuclear for Sunrise

- **Popularity Rank:** #44 (1.21M Modrinth downloads)
- **Mod ID / Namespace:** `createnuclear`
- **Modrinth:** https://modrinth.com/mod/createnuclear
- **Upstream Source:** https://github.com/orgs/Create-Nuclear-Team/repositories
- **Upstream Jar:** `2.0.2` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

A Create addon that adds nuclear reactors to Create, along with all the dangers associated with radiation!

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
