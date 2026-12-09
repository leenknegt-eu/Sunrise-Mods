# Create Crafts & Additions for Sunrise

- **Popularity Rank:** #2 (11.70M Modrinth downloads)
- **Mod ID / Namespace:** `createaddition`
- **Modrinth:** https://modrinth.com/mod/createaddition
- **Upstream Source:** https://github.com/mrh0/createaddition
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Loaded in a client on 2026-12-09; its machines were not tried.

## What works

- 23 blocks, 2 fluids and 27 items, with recipes and loot.
- Electrical grids with wire spools (Copper 256 FE/t, Gold 1024 FE/t, Electrum 4096 FE/t, Festive 256 FE/t), catenary wire beam rendering between connected connectors and relays (distinct colors per wire type, synced to block entity NBT and drawn via `block_entity_submit`), connector `push`/`pull`/`none` modes, redstone-gated `redstone_relay`, `modular_accumulator` multiblock connectivity, and bidirectional Sunrise `ENERGY` buffers without FE duplication.
- **PR1+PR2 kinetics:** Electric Motor (one shaft end on its `facing`; 64 SU per RPM of capacity, 16,384 SU at 256 RPM; runs its target RPM at 480 FE/t per 256 RPM, starts on more than two ticks' FE, stops on a redstone signal, keeps its RPM across reloads), Alternator (shaft ends along its `facing` axis, 64 SU/RPM, makes FE at its own speed: 360 FE/t at 256 RPM) and Rolling Mill (shaft ends along its `facing` axis, 8 SU/RPM, works at its own speed, 9-slot non-stalling output) are parts of Create's kinetic network. Servo Motor is Create's generator with no shaft end on any face, as upstream's is.
- Tesla Coil charging (preserving full `ItemStack` components such as enchanted books), Diamond Grit Sandpaper (`create:sandpaper_polishing` & copper scraping), Electric Pump (`FLUIDS`), Barbed Wire slow+damage, and Liquid Blaze Burner (`FLUIDS` + `createaddition:liquid_burning` recipes).
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. The Electric Motor and Alternator draw a turning half shaft on each shaft end, the Rolling Mill its two turning shafts, and the Servo Motor its bearing top. Not yet seen in game.

- 4 block files named a sound type (`minecraft:wood`, `minecraft:metal`) where Sunrise wants a block whose sounds to use; they now name one (`minecraft:oak_planks`, `minecraft:iron_block`). Loading it in a client on 2026-12-09 showed that this stops the game loading; its machines were not tried.

## What doesn't

- `portable_energy_interface` and `digital_adapter` are not ported yet; the Servo Motor's bearing (assembling a contraption, its min/max angle and redstone control) waits on a `create::api` contraption bearing; the Servo Motor's bearing top is drawn at rest. Blaze burner boiler heat hooks wait on PR7.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
