# Create: New Age for Sunrise

- **Popularity Rank:** #9 (5.90M Modrinth downloads)
- **Mod ID / Namespace:** `create_new_age`
- **Modrinth:** https://modrinth.com/mod/create-new-age
- **Upstream Source:** https://gitlab.com/antarcticgardens/create-new-age
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`): a generator coil inside a ring of 24 magnetite blocks turned with a creative motor (48 SU/RPM), carbon brushes passed its FE to a basic electric motor, which turned while the coil did and stopped with it, and at 256 RPM the motor's buffer filled at about 180 FE/t up to its 16,000 FE. Magnetite and thorium ore generate.

## What works

- 36 blocks and 18 items, with recipes, non-cube block shapes, loot, and `assets/create_new_age/lang/en_us.json` translations.
- **PR1+PR2 kinetics:**
  - Basic (128 max RPM / 512 SU / 15 FE/t, 16,000 FE), Advanced (256 max RPM / 2,048 SU / 60 FE/t, 64,000 FE), and Reinforced (256 max RPM / 8,192 SU / 240 FE/t, 128,000 FE) Electric Motors consume FE (`ceil(SU * suToEnergy)`) to drive Create shafts (bare-hand adjusts RPM +/-16, redstone disables, Basic/Advanced Motor Extensions directly behind the motor multiply SU by 2x/8x and add +64k/+256k FE, and `TargetRpm = 0` persists across reloads).
  - Stirling Engine burns heat every 20 ticks to drive shafts (16 RPM / 512 SU above 50 heat; 32 RPM / 1,024 SU above 100 heat; 32 SU/RPM).
  - Generator Coil joins Create's kinetic network (24 SU/RPM base impact plus magnet strength in the 5x5 perpendicular ring around its axis: magnetite 1, redstone 2, layered 4, fluxuated 8, netherite 24) and generates `floor(magnet_strength * |RPM| * 0.029296875)` FE/t from its live speed; Carbon Brushes relay shaft rotation along `facing` at 0 SU/RPM.
  - Basic (4 SU/RPM), Advanced (8 SU/RPM), and Reinforced (32 SU/RPM) Energisers join Create's kinetic network along `facing` and energise items at `4^tier * floor(|RPM| * 0.1)` FE/t. They also work the item on a belt segment or depot two below them (`create::api::processing`, as upstream's `BeltProcessingBehaviour`): an FE item with room is filled first, an item with an energising recipe is held while the energiser charges it (then converted, or removed), and the charge goes back to the energiser after ten ticks without the belt asking.
- **Electrical network & machines:**
  - Bidirectional stock Sunrise `ENERGY` buffers, Electrical Connectors (`inert`/`pull` modes interfacing with external FE blocks, catenary wire rendering via `block_entity_submit`), per-link `WireTier::max_transfer_fe()` bottlenecks without voiding unused pool energy, and spool drops on break.
  - Item Energisers with 2-slot `ModContainer` inventories running tag-resolved `energising` recipes, by click, through the inventory, or over a belt or depot.
  - Sky-exposure-checked daytime Solar Heating Plates, Heat Pipes, directional Heat Pumps, Heaters (Create `blaze` tier), Lamp Posts & FE-powered Street Lights, Nuclear Reactor Rods (containment and meltdown checks) with Reactor Fuel Acceptor (`ModContainer`), and world persistence.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. Motors draw a turning half shaft on each shaft end, generator coils turn as whole blocks, carbon brushes draw their shaft and coil, and the Stirling engine and energisers a turning shaft. Not yet seen in game.

## What doesn't

- Found in that run: the ore features were in `worldgen/configured_feature/` in the old format; 26.3 reads `worldgen/feature/`, and a placed feature naming an unread one shut the world down. `data/create_new_age/worldgen/` now has both ores in 26.3's format, without upstream's `create:config_filter` placement.
- Not yet tried in game: the Stirling engine, heat, solar plates, the reactor, street lights, connectors and wires, motor extensions, and energisers over a belt or depot.

## Licence

Manifest: `GPL-3.0-or-later AND BSD-3-Clause`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
