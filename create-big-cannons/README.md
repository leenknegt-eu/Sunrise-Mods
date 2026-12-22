# Create Big Cannons for Sunrise

- **Popularity Rank:** #4 (8.42M Modrinth downloads)
- **Mod ID / Namespace:** `createbigcannons`
- **Modrinth:** https://modrinth.com/mod/create-big-cannons
- **Upstream Source:** https://github.com/Cannoneers-of-Create/CreateBigCannons
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Not working on the pinned Sunrise: **the game refuses to start with it** (tried 2026-12-22). Sunrise reads every data file under a folder named `tags` as a tag, and the upstream jar has block armour and casting time files in such folders (`data/c/block_armor/tags/obsidians.json`). A port can't leave files of its jar out, so this needs a fix in Sunrise. Unit tests and `cargo sunrise-mod check` pass; what follows has not run in game.

## What works

- 135 blocks, 4 molten fluids and 60 items, with recipes and loot.
- Loading mounts or breeches with propellant (`powder_charge`, `big_cartridge`), shells (including `bag_of_grapeshot`), and all 7 fuzes (`impact`, `timed`, `proximity`, `delayed_impact`, `inertia`, `delayed_inertia`, `wired`, persisted across saves), ramming with `ram_rod` (required to fire, from breech or barrel), unloading with `worm`, multi-block barrel scanning from the mount's pivot height with overcharge bursting, and redstone/hand firing.
- Sub-stepped ballistic projectile simulation (no wall tunneling) with distinct shell detonation effects (HE, AP penetration, Shrapnel/Grapeshot burst, Smoke screen, Fluid splash) and full in-flight shell persistence across world saves/reloads (position, velocity, shell spec, armed fuze/delay/age state, gravity/drag, and origin).
- Molten casting in sand-packed moulds, `ITEMS` storage on `autocannon_ammo_container`, and non-cube VoxelShapes.
- **PR2 kinetics:** Cannon Mount, Cannon Drill (actively bores `unbored_*` blocks via `create::api::kinetics::speed`), Cannon Builder (completes `incomplete_*` blocks), Cannon Loader (automatically rams loaded chambers), Yaw Controller, and all 5 kinetic breeches (`cast_iron_sliding_breech`, `bronze_sliding_breech`, `steel_sliding_breech`, `steel_screw_breech`, `nethersteel_screw_breech`). `fixed_cannon_mount` is non-kinetic.
- **PR3 client drawing:** those kinetic blocks draw their turning parts in step with Create's shafts: Cannon Mount (its pitch shaft), Cannon Mount Extension, Yaw Controller, Cannon Drill/Builder/Loader (a shaft along their axis), the sliding breeches (a shaft through) and the screw breeches (a half shaft on their facing).
- **Mounts:** a cannon is found two blocks from a Cannon Mount (on the side away from its shaft) or in front of a Fixed Cannon Mount, and shoots away from its closed end. Without a cannon a mount does not fire. Mounts are placed facing the way upstream places them, and a wrench on the side of a Cannon Mount turns it upside down. Cannons that older versions of this port fired from other spots around a mount still fire.
- **Fixed mount pitch** (`create::api::settings`): the value box on the Fixed Cannon Mount sets the pitch of the shot from -45 to 45 degrees. The cannon itself stays drawn level.
- **Display links** (`create::api::display`): "Cannon Yaw" and "Cannon Pitch" from a Cannon Mount, its extension or a Yaw Controller. Upstream has one source with a setting for the axis.
- **Goggles** (`create::api::goggles`): yaw, pitch and strength of the cannon on both mounts. The strength is the number of charges this port lets the weakest block take.
- **Mechanical arms** (`create::api::arms`): load a shell and then a big cartridge into a mounted cannon with a quick-firing breech, at most one item every two seconds. That cannon needs no ramming.
- **Basin foundry lid** (`create::api::basin`): on top of a basin, melts its contents with the mod's melting recipes. An idle lid looks for a recipe once a second, and a melt goes on after its chunk was unloaded.
- **Schematics** (`create::api::schematics`): a cast mould packed with sand also costs the casting sand.
- Wrenches other mods register work as Create's does (`create::api::wrench`).

- 15 block files named a sound type (`minecraft:wood`, `minecraft:metal`) where Sunrise wants a block whose sounds to use; they now name one (`minecraft:oak_planks`, `minecraft:iron_block`). A client run of other ports on 2026-12-09 showed that this stops the game loading; this port has not been run itself.

## What doesn't

- Cannons do not leave the world as a contraption, so Cannon Mounts can't aim: `create::api` has no way for an addon to assemble and turn a contraption of its own, and no second kinetic interface on one block for the mount's yaw shaft. A cannon on a Cannon Mount always shoots about 14 degrees above level, which is the pitch the goggles and display links show.
- The Fixed Cannon Mount has no yaw setting: `create::api::settings` keeps one number per block.
- Autocannons don't fire, so arms don't load them and the goggles show no rate of fire.
- Tracers, and the power stored in a placed big cartridge, are not kept in the world. A schematic therefore asks for a plain big cartridge; `ItemRequirement` can't ask for item components either.
- The basin foundry lid shows no lava particles while it melts. Hover text on casts and incomplete cannons shows without goggles upstream, which `create::api::goggles` doesn't offer.
- Breechblock, rotating-mount and carriage-axle partials are not drawn: the jar ships no `block/*_breechblock` or `block/*_screw_lock` models, and the mount's yaw/pitch offsets and the breeches' opening progress are not synced to the client.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's source and localization are MIT; its textures and models are CC BY-NC-SA and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
