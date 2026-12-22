# Create Crafts & Additions for Sunrise

- **Popularity Rank:** #2 (11.70M Modrinth downloads)
- **Mod ID / Namespace:** `createaddition`
- **Modrinth:** https://modrinth.com/mod/createaddition
- **Upstream Source:** https://github.com/mrh0/createaddition
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Loaded in a client on 2026-12-22 (create-sunrise 0.2.6). Tried: the Alternator generates and fills a Modular Accumulator beside it, the Electric Motor turns a shaft and uses energy, the Rolling Mill passes rotation and turns with the wrench. Wires, the Liquid Blaze Burner, the Tesla Coil and the pump have not been tried.

## What works

- 23 blocks, 2 fluids and 27 items, with recipes and loot.
- **Wires:** spools join connectors and relays, with upstream's reach (16 blocks, 32 for the Large Connector) and number of wires (4 for a connector, 6 for a Large Connector, 8 for a relay's two sides together). What a connector moves is limited by the connector (1,000 FE/t, 5,000 for the Large Connector), not by the kind of wire. Wires hang in a curve in their own colour, and stay on when a contraption carries both ends.
- **Connectors** stick to the block they are placed on and serve only that block. The wrench turns the mode: *None*, *Pull* (block to network) and *Push* (network to block). Any block with FE works, other mods' included. The Redstone Relay goes on floors, ceilings and walls and joins its wires while powered. The light connector uses 1 FE/t.
- **Modular Accumulator:** 2,000,000 FE a block, joined with its neighbours, filled and emptied at its top and bottom. It is a display link source in upstream's five forms (stored, capacity, percent, bar and missing FE).
- **Kinetics:** the Electric Motor (64 SU per RPM, target RPM by hand, stopped by redstone; it keeps its RPM on a contraption), the Alternator and the Rolling Mill (9 slots) are parts of Create's network. The Servo Motor is a generator without a shaft end, as upstream's is.
- **Liquid Blaze Burner:** burns fluids by `createaddition:liquid_burning` recipes, and what a Blaze Burner burns. Its heat works for basins, fans and boilers. Mechanical Arms, hands and pipes feed it. It gives a comparator signal, wears goggles, and its blaze is drawn from Create's parts.
- **Tesla Coil:** charges what lies on a belt or depot under it: `createaddition:charging` recipes (components such as enchantments are kept) and any item that holds FE.
- **Electric Pump:** its speed is a value box on its sides (0 to 256 RPM), and it moves fluid between the tanks at its two ends.
- **Goggles:** connectors and relays (mode, FE/t), accumulators, the Tesla Coil, the burner, the motor and the alternator show upstream's lines.
- Any Create wrench works, also one another mod adds. Sneaking with it picks a machine up.
- Diamond Grit Sandpaper, the Straw, Barbed Wire, cakes and Biomass.

Worlds saved with an earlier version of the port:

- The Electric Pump's block entity has another type now, and the game leaves out a saved one of the old type without making a new one. The port gives such a pump its block entity a tick after its chunk loads, and it keeps its energy (at most 5,000 FE, upstream's size). Its speed could not be set before and starts at 32 RPM.
- A Liquid Blaze Burner's tank held 4,000 mB and holds 1,000 now. What an old one holds above that is kept and burnt down; it takes no more until there is room.

Unit tests cover the energy and the fuel. Placing the block entity has only been checked against the game's source, not in game.

The energy figures are the defaults of upstream's config file; there is no config file here.

## What doesn't

- The Portable Energy Interface and the *energy threshold* train condition: a movement behaviour isn't told which contraption or train it is on, can't stall it and can't read the block's data, and a schedule condition can't look into carriages. The interface is a plain block.
- The Digital Adapter is a plain block: it exists for ComputerCraft.
- The Electric Motor's RPM can't be a value box: `create::api::settings` refuses a block with a kinetic part. Click it with an empty hand instead (+16, sneaking -16).
- The Servo Motor's bearing (moving a contraption, its angles and redstone control) needs a contraption bearing in `create::api`; its top is drawn at rest.
- The Electric Pump isn't part of Create's pipe pressure: `create::api` has no pumps. It needs a tank at each end, not a pipe line.
- Tesla Coil charging as a step of a sequenced assembly: a mod can't read those recipes. The coil also doesn't shock players on redstone.
- A display link offers the accumulator's five forms as five sources, because a source has no settings of its own.
- Goggles on a relay don't say which side you look at, and its two sides hold their wires together.
- An accumulator is any joined group; upstream limits one to 3 x 3 x 5.
- The Liquid Blaze Burner's hat, and its flame under a basin, are not drawn.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
