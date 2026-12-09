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
- Loading mounts or breeches with propellant (`powder_charge`, `big_cartridge`), shells (including `bag_of_grapeshot`), and all 7 fuzes (`impact`, `timed`, `proximity`, `delayed_impact`, `inertia`, `delayed_inertia`, `wired`, persisted across saves), ramming with `ram_rod` (required to fire, from breech or barrel), unloading with `worm`, multi-block barrel scanning from the mount's pivot height with overcharge bursting, and redstone/hand firing.
- Sub-stepped ballistic projectile simulation (no wall tunneling) with distinct shell detonation effects (HE, AP penetration, Shrapnel/Grapeshot burst, Smoke screen, Fluid splash) and full in-flight shell persistence across world saves/reloads (position, velocity, shell spec, armed fuze/delay/age state, gravity/drag, and origin).
- Molten casting in sand-packed moulds, `ITEMS` storage on `autocannon_ammo_container`, and non-cube VoxelShapes.
- **PR2 kinetics:** Cannon Mount, Cannon Drill (actively bores `unbored_*` blocks via `create::api::kinetics::speed`), Cannon Builder (completes `incomplete_*` blocks), Cannon Loader (automatically rams loaded chambers), Yaw Controller, and all 5 kinetic breeches (`cast_iron_sliding_breech`, `bronze_sliding_breech`, `steel_sliding_breech`, `steel_screw_breech`, `nethersteel_screw_breech`). `fixed_cannon_mount` is non-kinetic.
- **PR3 client drawing:** those kinetic blocks draw their turning parts in step with Create's shafts: Cannon Mount (its pitch shaft), Cannon Mount Extension, Yaw Controller, Cannon Drill/Builder/Loader (a shaft along their axis), the sliding breeches (a shaft through) and the screw breeches (a half shaft on their facing).

- 15 block files named a sound type (`minecraft:wood`, `minecraft:metal`) where Sunrise wants a block whose sounds to use; they now name one (`minecraft:oak_planks`, `minecraft:iron_block`). A client run of other ports on 2026-12-09 showed that this stops the game loading; this port has not been run itself.

## What doesn't

- Contraption-mounted aiming/pitching (including `cannon_mount`'s dual pitch + yaw interfaces on one block, and assembled contraption weight stress) and autocannon rapid fire wait on `create::api` contraption and multi-interface kinetic APIs (PR9).
- Breechblock, rotating-mount and carriage-axle partials are not drawn: the jar ships no `block/*_breechblock` or `block/*_screw_lock` models, and the mount's yaw/pitch offsets and the breeches' opening progress are not synced to the client.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's source and localization are MIT; its textures and models are CC BY-NC-SA and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
