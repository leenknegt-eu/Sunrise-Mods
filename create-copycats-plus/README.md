# Create: Copycats+ for Sunrise

- **Popularity Rank:** #3 (11.46M Modrinth downloads)
- **Mod ID / Namespace:** `copycats`
- **Modrinth:** https://modrinth.com/mod/copycats
- **Upstream Source:** https://github.com/copycats-plus/copycats
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 46 blocks, with the port's own loot tables and in-memory jar recipe loading (`src/jar_recipes.rs`).
- Material application (including offhand auto-apply on placement), orientation cycling, wrench extraction, break refund, world persistence, non-cube VoxelShapes, dynamic light, place sounds, ice/slime friction, and client-side material rendering cut to block outline with biome tinting.
- **PR2 kinetics:** `copycat_shaft`, `copycat_cogwheel`, and `copycat_large_cogwheel` declare `axis` and participate directly in Create's kinetic network.

## What doesn't

- Connected textures and per-part multi-material copycats are not ported yet; copycat fluid pipe segments wait on `create::api` behaviour aliases (PR4); spinning partial rendering waits on PR3.

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is All Rights Reserved: none of its files are here, converted or not.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
