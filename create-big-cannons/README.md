# Create Big Cannons for Sunrise

- **Popularity Rank:** #4 (8.42M Modrinth downloads)
- **Mod ID / Namespace:** `createbigcannons`
- **Modrinth:** https://modrinth.com/mod/create-big-cannons
- **Upstream Source:** https://github.com/Cannoneers-of-Create/CreateBigCannons
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 135 blocks, 4 molten fluids and 60 items, with recipes and loot.
- Loading a mount or breech with charges, shell, and fuze (Impact, Timed, Proximity, Delayed Impact), ramming, worm unloading, multi-block barrel scanning with length-scaled muzzle velocity and overcharge barrel bursting, and redstone/hand firing.
- **PR2 kinetics:** Cannon Mount, Fixed Cannon Mount, Cannon Drill, Cannon Builder, Cannon Loader, and Yaw Controller join Create's kinetic network as 8 SU/RPM loads.

## What doesn't

- Casting, boring, autocannons, armour penetration, and aimed/pitched contraption mounts are not ported yet (contraption aiming waits on `create::api` PR9). A shell in flight is not saved.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's source and localization are MIT; its textures and models are CC BY-NC-SA and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
