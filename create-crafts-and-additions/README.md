# Create Crafts & Additions for Sunrise

- **Popularity Rank:** #2 (11.70M Modrinth downloads)
- **Mod ID / Namespace:** `createaddition`
- **Modrinth:** https://modrinth.com/mod/createaddition
- **Upstream Source:** https://github.com/mrh0/createaddition
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 23 blocks, 2 fluids and 27 items, with recipes and loot.
- Wires between connectors with a spool (empty spool returned; breaking a connector drops its spools) and bidirectional stock Sunrise `ENERGY` capability on accumulators, alternators, Tesla coils, electric motors, and creative energy.
- **PR1+PR2 kinetics:** Electric Motor drives Create shafts (bare-hand adjusts RPM +/-16 up to 256, consumes FE/t and refreshes Create's network when starting/stopping); Alternator (8 SU/RPM) and Rolling Mill (8 SU/RPM) join Create's kinetic network directly and respect overstress.
- Rolling Mill (1 input + 9 outputs via `ITEMS`), Tesla Coil exact FE recipe charging, Barbed Wire slow+damage, and Liquid Blaze Burner (`FLUIDS` 4,000 mB tank + bucket/pipe fuel burning).

## What doesn't

- Electric pump, portable energy interface, and digital adapter are not ported yet; wires and spinning partials are not drawn visually (spinning partials wait on `create::api` PR3; blaze burner boiler heat hooks wait on PR7).

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
