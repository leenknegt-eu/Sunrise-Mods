# Create Stuff 'N Additions for Sunrise

- **Popularity Rank:** #20 (2.87M Modrinth downloads)
- **Mod ID / Namespace:** `create_sa`
- **Modrinth:** https://modrinth.com/mod/create-stuff-additions
- **Upstream Source:** https://modrinth.com/mod/create-stuff-additions
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

2 blocks & 81 brass/copper/zinc/rose-quartz tools, armor, jetpacks, grapplin whisk, and portable gadgets, plus native Rust jetpack lift and gadget activation.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```

## Recipes

Read from the player's own copy of the jar and converted in memory when a world opens (`src/jar_recipes.rs`): Modrinth
lists the mod as All Rights Reserved, so no converted copies are shipped. Not yet run in game.
