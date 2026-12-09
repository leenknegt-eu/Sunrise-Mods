# Create: Connected for Sunrise

- **Popularity Rank:** #6 (7.70M Modrinth downloads)
- **Mod ID / Namespace:** `create_connected`
- **Modrinth:** https://modrinth.com/mod/create-connected
- **Upstream Source:** https://github.com/hlysine/create_connected
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 109 blocks and 12 items, with recipes, loot tables, non-cube VoxelShapes, and `en_us.json` translations for Sunrise messages.
- **PR1+PR2 kinetics:** Parallel Gearbox, Six-Way Gearbox, Brass Gearbox (all-flipped `Rotation::Straight` or standard `Rotation::Gearbox`), Inverted Clutch, Inverted Gearshift, Brake (`16,384` SU/RPM redstone stress spike), Freewheel Clutch (direction-checked + sneak-wrench direction toggle), Centrifugal Clutch (RPM threshold-checked + sneak-wrench threshold cycling), Overstress Clutch (delayed auto-uncouple on overstress, reset on rising redstone signal or wrench), Shear Pin (snaps on overstress), Encased Chain Cogwheel (shaft + small cog), hand-crankable Crank Wheels (`crank_wheel` small cog / `large_crank_wheel` large cog, `32` RPM / `8` SU/RPM, 10-tick impulse), bidirectional Kinetic Battery (`512` su-hours capacity, charges at `64` SU/RPM while turning on a network with capacity, discharges `64` RPM / `32` SU/RPM on redstone, power propagation along facing, sneak-wrench rotation direction), and linked Kinetic Bridge (`16` SU/RPM default, `2^(scroll/10)`) -> Kinetic Bridge Destination rotation transfer.
- **FLUIDS & ITEMS:** Fluid Vessel (8,000 mB `ModFluidTanks`), Creative Fluid Vessel (infinite drain / void insert `FLUIDS` capability + bucket binding), Item Silo (20-slot `ITEMS`), Brass Chute (1-slot `ITEMS` with pull/push transfer), Inventory Bridge & Inventory Access Port (`ITEMS` forwarding).
- **Redstone & Copycats:** Sequenced Pulse Generator (real redstone signal emission + `Output`/`Wait`/`Loop`/`End` instruction sequencing + preset cycling), Linked Levers and Linked Buttons (interactive toggle/timed pulse + weak/direct redstone output), Dashboard toggle, Connected copycats (material rendering + persistence), fan catalysts, and wrench controls.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. Shear pins and both crank wheels turn as whole blocks (with their handles), kinetic bridges draw their turning half shaft and coupler, the encased chain cogwheel its cog and shaft ends, and every other kinetic block a turning half shaft on each shaft end. Not yet seen in game.

## What doesn't

- Linked buttons/levers do not transmit Create Redstone Link wireless signals yet (waits on Create Redstone Link API).
- Cross Connectors (`cross_connector`, `andesite_encased_cross_connector`, `brass_encased_cross_connector`) lack a block entity and connection-forwarding hook (`IConnectionForwardingBlock`) in `create::api::kinetics` (planned as PR2b).
- Encased Chain Cogwheel lateral chain-drive links wait on a chain-drive API in `create::api::kinetics` (planned as PR2b).
- The Inverted Clutch and Inverted Gearshift stay this port's own kinetic parts and don't act as Create's (PR4, `acts_as`): they invert Create's redstone rule (the clutch passes rotation only while powered), which acting as Create's would undo.
- Brass Gearbox per-face inversion patterns, Parallel Gearbox (`face.AxisDirection == source.AxisDirection`), Six-Way Gearbox `0.5x`/`2x` axis speed ratio, and `FACING`-only output uncoupling on Freewheel/Centrifugal Clutch (when driven from the output face while uncoupled) wait on per-face `Rotation` support in `create::api::kinetics` (PR2 only offers `Straight`, `Gearbox`, `Split(f32)`; planned as PR2b).

## Licence

Manifest: `AGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
