# Create: Dreams & Desires for Sunrise

- **Popularity Rank:** #16 (3.77M Modrinth downloads)
- **Mod ID / Namespace:** `dndesires`
- **Modrinth:** https://modrinth.com/mod/create-dreams-and-desires
- **Upstream Source:** https://github.com/LopyLuna/Create-Flavored
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 80 blocks, 5 fluids and 13 items (including all 5 drinkable bottled milkshakes with upstream food stats, status effects, and glass bottle return), with recipes and loot. The wrench turns blocks.
- Smart Hopper: 5-slot Sunrise item storage that pulls from containers above and pushes into containers along its facing direction.
- Hydraulic Press: 10-slot Sunrise item storage (1 input + 9 outputs) running `hydraulic_compacting` and `pressing` recipes at the speed of a turning Create shaft beside it.

## What doesn't

- Kinetic blocks (cog cranks, gearboxes, flywheel, Stirling engine), custom fan sail recipes, and fluid hatch/gauge wait on Create's port.

## Waits on

- **Create's port, rotation:** a block of another mod can read a neighbouring shaft's speed, but can't pass rotation on, drive it, or put stress on it. Cog cranks, gearboxes, the flywheel and the Stirling engine need it.
- **Create's port, fans:** its fans run only Create's own four processing types, not an addon's. The sails' freezing, sanding, seething and dragon-breathing recipes need it.
- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). The fluid hatch and gauge need it.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
