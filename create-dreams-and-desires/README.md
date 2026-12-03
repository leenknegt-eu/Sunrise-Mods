# Create: Dreams & Desires for Sunrise

- **Popularity Rank:** #16 (3.77M Modrinth downloads)
- **Mod ID / Namespace:** `dndesires`
- **Modrinth:** https://modrinth.com/mod/create-dreams-and-desires
- **Upstream Source:** https://github.com/LopyLuna/Create-Flavored
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 80 blocks, 5 fluids and 8 items, with recipes and loot. The wrench turns blocks.

## What doesn't

- Every machine. Its recipe types load, and nothing runs them.
- The five bottled milkshakes are not declared.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **Create's port, rotation:** a block of another mod can read a neighbouring shaft's speed, but can't pass rotation on, drive it, or put stress on it. Cog cranks, gearboxes, the flywheel and the Stirling engine need it.
- **Create's port, fans:** its fans run only Create's own four processing types, not an addon's. The sails' freezing, sanding, seething and dragon-breathing recipes need it.
- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). The fluid hatch and gauge need it.
- **This port:** the smart hopper (item storage works today) and the hydraulic press, at the speed of a shaft beside it.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
