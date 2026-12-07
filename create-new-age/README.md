# Create: New Age for Sunrise

- **Popularity Rank:** #9 (5.90M Modrinth downloads)
- **Mod ID / Namespace:** `create_new_age`
- **Modrinth:** https://modrinth.com/mod/create-new-age
- **Upstream Source:** https://gitlab.com/antarcticgardens/create-new-age
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 36 blocks and 18 items, with recipes and loot.
- **PR1+PR2 kinetics:** Basic (128 RPM / 512 SU), Advanced (256 RPM / 2,048 SU), and Reinforced (256 RPM / 8,192 SU) Electric Motors consume FE to drive Create shafts (bare-hand adjusts RPM +/-16, Motor Extensions boost capacity); Stirling Engine burns heat to drive shafts (16 RPM / 512 SU); Generator Coil joins Create's kinetic network with magnet-scaled stress impact and generates FE/t from its own live speed.
- Full bidirectional stock Sunrise `ENERGY` buffers, wire linking (with spool drops on break), Energisers running tag-resolved `energising` recipes, daytime Solar Plates, Heat Pipes/Heaters (Create `blaze` tier), Nuclear Reactor fuel burning, and world persistence.

## What doesn't

- Wires and spinning kinetic partials (PR3) are not drawn visually.


## Licence

Manifest: `GPL-3.0-or-later AND BSD-3-Clause`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
