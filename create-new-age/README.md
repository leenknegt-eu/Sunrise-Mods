# Create: New Age for Sunrise

- **Popularity Rank:** #9 (5.90M Modrinth downloads)
- **Mod ID / Namespace:** `create_new_age`
- **Modrinth:** https://modrinth.com/mod/create-new-age
- **Upstream Source:** https://gitlab.com/antarcticgardens/create-new-age
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: the Basic Motor turns a shaft and uses energy, the Generator Coil passes rotation, and magnetite and thorium ore generate. Heat, wires, energisers and the reactor have not been tried in game as they are now.

## What works

- 36 blocks and 18 items, with recipes, loot, block outlines and both ores' generation.
- **Generation:** a Generator Coil (24 SU/RPM and the strength of its magnets) makes `strength * RPM * 15/512` FE/t from the magnets in the middle three places of each side of the square two blocks around it (12 places: magnetite 1, redstone 2, layered and respawn anchor 4, fluxuated 8, netherite 24). Carbon Brushes collect from up to 8 coils in line with them and give the energy to the blocks they touch.
- **Wires:** they join Electrical Connectors and Street Lights up to 16 blocks apart. A connector holds no energy: in *Pull* mode it takes from the block it sits on, and energy goes the shortest way, over at most 24 wires, in even shares to the blocks the other connectors sit on, this mod's or another's. Each wire carries what its tier allows a tick. A sneaking use on nothing forgets the bound connector.
- **Motors:** Basic (128 RPM, 512 SU), Advanced (256 RPM, 2,048 SU) and Reinforced (256 RPM, 8,192 SU), running at part of their stress when short of energy. A wrench has one run with a redstone signal instead of without. An empty hand changes the speed by 16 RPM. An extension behind a motor adds 64,000 or 256,000 FE and multiplies its stress by what its value box says (up to 200% or 800%).
- **Energisers** charge FE items and run `energising` recipes on the belt or depot two blocks below them, at `4^tier * floor(RPM / 10)` FE/t.
- **Heat:** pipes warm over anything that heats a boiler, solar plates by the sky's light, and each block shares its heat with those it touches once a second, melting to lava past 10,000. Pumps, Stirling Engines (16 or 32 RPM) and Heaters use it. A Heater heats a boiler above it, a seething one more than a Blaze Burner does.
- **Reactor:** a Fuel Acceptor fills the rods in line with it, rods make heat while they have fuel, vents draw it. A rod past 26,000 or a working rod that is broken explodes and leaves corium.
- **Street Lights** give the light set on their value box (with a wrench in hand) for as many FE/t. Lamp Posts join as they are placed or wrenched.
- **Goggles** show heat, energy, efficiency, mode, fuel and use on every machine.
- **Wrench:** turns blocks as upstream's do, and picks them up when sneaking. Create's own handling can't, as another mod's data can't add to `create:wrench_pickup`.
- Machines keep their heat, fuel, energy and settings on contraptions and with the world. Wires drop when a contraption takes a connector.

Worlds saved with an earlier version of the port:

- Street Lights and motor extensions have a block entity type of their own now. The game leaves out a saved one of the old type, and makes none for a block that had none. The port gives such a block its block entity a tick after its chunk loads. A light keeps its energy, wires and level. An extension is set to its most (200% or 800%), as it always gave that before.
- Energisers have no slots any more: what lay in them drops when the chunk first loads.

Unit tests cover the saved figures. Placing the block entity and dropping the items have only been checked against the game's source, not in game.

## What doesn't

- A motor's speed has no value box: `create::api::settings` refuses a block that is also a kinetic part (`ConflictingRole`).
- Value boxes have no translated labels, and their offset can't follow the block's facing.
- Radiation, and corium falling, cooling and hurting.
- Encased heat pipes and the magnet placement helper.
- The wire from the hand to the bound connector is not drawn.
- The config file: every figure is upstream's default. The ores are placed without upstream's `create:config_filter`.
- The Advanced Motor Extension's value goes by 4%, not 8%, so that it can be set back to 100%.

## Licence

Manifest: `GPL-3.0-or-later AND BSD-3-Clause`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
