# Create: Connected for Sunrise

- **Popularity Rank:** #6 (7.70M Modrinth downloads)
- **Mod ID / Namespace:** `create_connected`
- **Modrinth:** https://modrinth.com/mod/create-connected
- **Upstream Source:** https://github.com/hlysine/create_connected
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 109 blocks and 12 items, with recipes and loot.
- Item Silos expose 20-slot Sunrise item storage (compatible with hoppers and Create funnels, chutes, and arms).
- Create: Connected copycat blocks accept block materials, render them visually on the client cut to each block's outline with biome tinting, extract with wrench, refund on break, and save with the world.
- Linked transmitters on levers and buttons, filling and emptying fan catalysts (the filling is used up), and wrench settings.
- A kinetic battery charges from a neighbouring Create shaft; its charge is saved.

## What doesn't

- A battery gives nothing back. Gearboxes, clutches, brakes, shear pins, fluid vessels, bridges and the sequenced pulse generator do nothing.
- Linked buttons and levers send no redstone link signal.
- Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **Create's port, rotation:** a block of another mod can read a neighbouring shaft's speed, but can't pass rotation on, drive it, or put stress on it. Gearboxes, clutches, brakes, shear pins and the battery's output need it.
- **Create's port, fluids:** fluid vessels need Create's fluid pipes.
- **This port:** linked button and lever signals, sequenced pulse generator.

## Licence

Manifest: `AGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
