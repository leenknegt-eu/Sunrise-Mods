# Create: Bits 'n' Bobs for Sunrise

- **Popularity Rank:** #26 (2.30M Modrinth downloads)
- **Mod ID / Namespace:** `bits_n_bobs`
- **Modrinth:** https://modrinth.com/mod/create-bits-n-bobs
- **Upstream Source:** https://github.com/Industrialists-Of-Create/Create-Bits-n-Bobs
- **Upstream Jar:** `2.3.5` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Decorative and mechanical additions to create!

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
