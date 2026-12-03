# Create Ore Excavation for Sunrise

- **Popularity Rank:** #17 (3.73M Modrinth downloads)
- **Mod ID / Namespace:** `createoreexcavation`
- **Modrinth:** https://modrinth.com/mod/create-ore-excavation
- **Upstream Source:** https://github.com/tom5454/Create-Ore-Excavation
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 6 blocks and 8 items, with recipes and loot.
- Real `createoreexcavation:vein` and `drilling` recipes loaded from the datapack with deterministic `RandomSpreadStructurePlacement` chunk veins respecting dimension/biome whitelists and priorities.
- Vein Finder scans the current chunk and a 5-chunk radius, reporting the nearest vein and compass direction.
- Drilling Machine: real 10-slot Sunrise item storage (slot 0 = drill bit, slots 1..=9 = ore outputs reachable by hoppers and Create funnels/chutes/arms), ticking at the speed of a turning Create shaft beside it and producing real ore stacks.

## What doesn't

- The fluid extractor waits on Create's fluid pipe journals, and the vein atlas UI is not ported yet.

## Waits on

- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). The extractor pumps fluid out of veins.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
