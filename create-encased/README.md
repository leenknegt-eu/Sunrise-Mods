# Create Encased for Sunrise

- **Popularity Rank:** #22 (2.65M Modrinth downloads)
- **Mod ID / Namespace:** `createcasing`
- **Modrinth:** https://modrinth.com/mod/create-encased
- **Upstream Source:** https://github.com/iglee42/CreateCasing
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 771 blocks and 19 items, with recipes and loot, and wrench rotation.
- **PR2 kinetics + `FLUIDS`:** All 574 encased/custom shafts, cogwheels, large cogwheels, gearboxes, configurable gearboxes, clutches, automatic clutches, gearshifts, and chain drives participate directly in Create's kinetic network (with live redstone tracking on clutches & gearshifts), and all 3 encased fluid tanks (`andesite`, `brass`, `zinc`) expose 8,000 mB Sunrise `FLUIDS`.

## What doesn't

- Encased presses, mixers, depots, fans, drills, saws, deployers, and fluid pipe segments wait on `create::api` behaviour aliases (PR4); spinning partials wait on PR3.


## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
