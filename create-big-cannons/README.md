# Create Big Cannons for Sunrise

- **Popularity Rank:** #4 (8.42M Modrinth downloads)
- **Mod ID / Namespace:** `createbigcannons`
- **Modrinth:** https://modrinth.com/mod/create-big-cannons
- **Upstream Source:** https://github.com/Cannoneers-of-Create/CreateBigCannons
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 135 blocks, 4 molten fluids and 60 items, with recipes and loot.
- Loading a mount or breech with charges, a shell, and a fuze (Impact, Timed, Proximity, or Delayed Impact), ramming, the worm, and firing via redstone signal or bare-hand click. What is loaded is used up, saved, and drops when the block breaks.
- Multi-block cannon barrel scanning along the facing axis (muzzle position and velocity scale with barrel length) and overcharge barrel bursting when charges exceed the weakest barrel block's `CannonMaterial` limit.

## What doesn't

- Casting, boring, autocannons, armour penetration and mounts that aim/pitch are not ported. A shell in flight is not saved.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's source and localization are MIT; its textures and models are CC BY-NC-SA and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
