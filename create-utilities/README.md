# Create Utilities for Sunrise

- **Popularity Rank:** #24 (2.34M Modrinth downloads)
- **Mod ID / Namespace:** `createutilities`
- **Modrinth:** https://modrinth.com/mod/create-utilities
- **Upstream Source:** https://github.com/Duqueeee/create-utilities
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`): the void motor carried 16 RPM to a receiver and its fan's stress back, the void chests shared a hopper's items, the void tanks a bucket of water, the wrench moved a receiver to channel #1 (it stopped), and the gearcube and L-shaped gearbox turned their shafts. That run found and fixed two bugs: the bars and scaffolding declared their template's properties, which stopped the game loading, and the goggles showed nothing on a void motor.

## What works

- 13 blocks and 4 items, with recipes, loot, proper bars/scaffolding templates, and non-cube collision/outline shapes.
- **Owner-scoped wireless channels & 3-item frequency GUI:** Every Void block scopes its pool by `(Option<OwnerUuid>, ChannelKey)`. Wrench cycles channels `0..15`, sneak-wrench toggles private player ownership, and sneak+empty-hand opens the 3-slot Frequency selector GUI (`createutilities:void_frequency`). Channel switching immediately resyncs live `ENERGY` / `FLUIDS` / `OutRpm` state with zero FE or fluid duplication.
- **Void Chest:** 27-slot `ITEMS` capability + interactive 27-slot chest GUI (`createutilities:void_chest`), persisted across dimensions in `createutilities/void_chests.nbt`.
- **Void Battery & Void Tank:** 200,000 FE/channel via Sunrise `ENERGY`; 32,000 mB/channel via Sunrise `FLUIDS` with bucket fill/drain.
- **PR1+PR2 kinetics:** Void Motor transmits rotational speed wirelessly with matching stress impact applied on the sender and available capacity propagated to receivers, resetting `OutRpm` cleanly on channel switch, sender break, and reload; Gearcube (6-way gearbox) and L-Shaped Gearbox (relative `facing` + `facing_2` with wrench rotation) join Create's kinetic network.
- **Graviton Tube & Void Steel Scaffolding:** Graviton Tube pulls nearby dropped items (or repels entities while sneaking); Void Steel Scaffolding supports climbing via `is_scaffolding`.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. The Void Motor, Gearcube and L-Shaped Gearbox draw a turning half shaft on each shaft end. The Void Motor sends its own figures to clients, so the goggles show a sender's stress impact and a receiver's capacity.

## What doesn't

- **Void blocks on moving contraptions remain blocked.** Create's simple mounted storage (#1061) extracts a block entity's local inventory; a Void Chest has no local block entity inventory and only lends access to its shared channel. Copying that pool into mounted storage would take items away from the other chests. The API offers no mounted wireless item, energy, or fluid capability for the chest, battery, or tank, and no mounted kinetic network for the Void Motor.
- **Not yet tried in game:** the void battery (no FE source in the run), the graviton tube, climbing the scaffolding, the frequency GUI and private channels. The wireless pools (FE, mB, RPM) are keyed `(owner, channel)` and saved in `createutilities/void_chests.nbt`; a freshly placed Void Battery or Void Tank joins the channel's pool without draining it (fixed in this pass, with a test).
- Messages are translatable keys (`createutilities.sunrise.*`) in `assets/createutilities/lang/en_us.json`.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
