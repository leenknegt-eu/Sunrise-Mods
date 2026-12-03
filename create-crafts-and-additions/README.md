# Create Crafts & Additions for Sunrise

- **Popularity Rank:** #2 (11.70M Modrinth downloads)
- **Mod ID / Namespace:** `createaddition`
- **Modrinth:** https://modrinth.com/mod/createaddition
- **Upstream Source:** https://github.com/mrh0/createaddition
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 23 blocks, 2 fluids and 27 items, with recipes and loot.
- Wires between connectors with a spool (an empty spool comes back). Alternators read a neighbouring Create shaft and feed accumulators, Tesla coils and light connectors. Grids are saved with the world.
- The rolling mill: one input slot and nine output slots, filled and emptied by hand, by hoppers and by Create's funnels, chutes and arms. It works at the speed of a turning Create shaft beside it, rolls upstream's recipes (tags included), and drops its contents when broken.
- Tesla coil recipes by hand: the held item is used up.

## What doesn't

- The rolling mill puts no stress on the shaft beside it, and shows no animation or particles. One placed by an earlier version may need placing again. A Tesla coil recipe costs at most the coil's 40,000 FE, whatever it asks for.
- Electric motors, the electric pump, the portable energy interface, the digital adapter and the liquid blaze burner have no effect.
- Wires are not drawn, and a broken connector does not give back its wire.
- Only the rolling mill offers the item storage Create's funnels, chutes and arms use. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
