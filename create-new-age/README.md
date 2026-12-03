# Create: New Age for Sunrise

- **Popularity Rank:** #9 (5.90M Modrinth downloads)
- **Mod ID / Namespace:** `create_new_age`
- **Modrinth:** https://modrinth.com/mod/create-new-age
- **Upstream Source:** https://gitlab.com/antarcticgardens/create-new-age
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 36 blocks and 18 items, with recipes and loot.
- Energiser recipes by hand use up the held item. The generator coil tells what it would make from its magnets and a neighbouring shaft.

## What doesn't

- There is no energy: energisers cost none and generators make none. Motors, heat, solar plates and the Stirling engine do nothing.
- Nuclear fuel only lights the reactor's rods and heaters.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **This port:** energy. Sunrise has stock energy storage, so generators, energisers, wires, solar plates and heat can be ported now, with generators working from a shaft's speed.
- **Create's port, rotation:** a block of another mod can read a neighbouring shaft's speed, but can't pass rotation on, drive it, or put stress on it. Motors and the Stirling engine need it, and a generator can't load the shaft it turns.

## Licence

Manifest: `GPL-3.0-or-later AND BSD-3-Clause`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
