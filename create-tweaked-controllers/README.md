# Create: Tweaked Controllers for Sunrise

- **Popularity Rank:** #38 (1.44M Modrinth downloads)
- **Mod ID / Namespace:** `create_tweaked_controllers`
- **Modrinth:** https://modrinth.com/mod/create-tweaked-controllers
- **Upstream Source:** https://github.com/getItemFromBlock/Create-Tweaked-Controllers
- **Upstream Jar:** `1.21.1-1.2.7` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Scaffolded (ready for content & native porting)

## Overview

An addon for the Create Minecraft mod that adds a way of controlling contraptions using an advanced controller

Original jar textures, models, sounds, and localization files are referenced externally via `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml) and are never committed to this repository.

## Validation

```sh
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
