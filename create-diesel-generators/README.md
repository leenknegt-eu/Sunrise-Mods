# Create: Diesel Generators for Sunrise

- **Popularity Rank:** #7 (6.54M Modrinth downloads)
- **Mod ID / Namespace:** `createdieselgenerators`
- **Modrinth:** https://modrinth.com/mod/create-diesel-generators
- **Upstream Source:** https://github.com/george8188625/Create-Diesel-Generators
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 43 blocks, 22 fluids and 15 items, with recipes and loot.
- Asphalt blocks, slabs, and stairs boost walking speed. Burners accept liquid fuel buckets (diesel, biodiesel, gasoline, ethanol, plant oil, crude oil, lava) and ignite.
- The oil scanner names a deterministic deposit per area. Oil barrels take dye, basin lids open, and a distillation controller turns a fluid tank into a distillation tank.

## What doesn't

- Engines, pumpjacks, distillation, fermenting, moulding, the burner and the sprayer do nothing. Engines take no fuel.
- Its recipe types load, and no machine runs them.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **Create's port, rotation:** a block of another mod can read a neighbouring shaft's speed, but can't pass rotation on, drive it, or put stress on it. Engines need it to drive anything.
- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). Fuel, pumpjacks, distillation and fermenting need it.
- **This port:** the burner, moulding, hammering and wire cutting where they don't need rotation or fluids.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
