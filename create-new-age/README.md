# Create: New Age for Sunrise

- **Popularity Rank:** #9 (5.90M Modrinth downloads)
- **Mod ID / Namespace:** `create_new_age`
- **Modrinth:** https://modrinth.com/mod/create-new-age
- **Upstream Source:** https://gitlab.com/antarcticgardens/create-new-age
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 36 blocks and 18 items, with recipes and loot.
- Full FE energy system exposed via Sunrise's stock `ENERGY` capability on Carbon Brushes, Electrical Connectors, and all three Energiser tiers.
- Generator Coils scan surrounding magnet rings and adjacent Create shaft RPM to generate real FE/t into Carbon Brushes; Electrical Connectors link with Copper / Overcharged Iron / Gold / Diamond wires (dropping spools on break).
- Energisers consume real FE from their buffer/grid to run `create_new_age:energising` recipes (tag-resolved).
- Solar Heating Plates (daytime), Heat Pipes, Heaters (updating Create `blaze` heat tier), and Nuclear Reactor Fuel Acceptors / Rods / Heat Vents burning `nuclear_fuel` into heat. All energy, heat, fuel, and wire links are saved with the world.

## What doesn't

- Motors and the Stirling engine cannot drive Create shafts yet, and generator coils put no stress on the shaft beside them. Wires are not drawn visually.

## Waits on

- **Create's port, rotation:** a block of another mod can read a neighbouring shaft's speed, but can't pass rotation on, drive it, or put stress on it. Motors and the Stirling engine need it, and a generator can't load the shaft it turns.

## Licence

Manifest: `GPL-3.0-or-later AND BSD-3-Clause`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
