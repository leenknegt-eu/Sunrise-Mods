# Create: Power Loader for Sunrise

- **Popularity Rank:** #21 (2.81M Modrinth downloads)
- **Mod ID / Namespace:** `create_power_loader`
- **Modrinth:** https://modrinth.com/mod/create-power-loader
- **Upstream Source:** https://github.com/hlysine/create_power_loader
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 4 blocks, with recipes and loot.
- **PR1+PR2 kinetics:** Andesite (8 SU/RPM) and Brass (16 SU/RPM) Chunk Loaders join Create's kinetic network directly, read their own live RPM (stopping automatically when overstressed), and keep 1x1 / 3x3 / 5x5 chunks loaded with world-saved tickets.

## What doesn't

- Loaders mounted on moving trains/contraptions wait on `create::api` PR9/PR10; spinning partials wait on PR3.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). The licence covers more than code upstream: see the text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
