# Create: Liquid Fuel for Sunrise

- **Popularity Rank:** #31 (1.83M Modrinth downloads)
- **Mod ID / Namespace:** `createliquidfuel`
- **Modrinth:** https://modrinth.com/mod/create-liquid-fuel
- **Upstream Source:** https://github.com/Forsteri123/CreateLiquidFuel
- **Upstream Jar:** `3.0.0-1.21.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

Pump in liquid fuel to blaze burners

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
