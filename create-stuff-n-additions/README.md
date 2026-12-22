# Create Stuff 'N Additions for Sunrise

- **Popularity Rank:** #20 (2.87M Modrinth downloads)
- **Mod ID / Namespace:** `create_sa`
- **Modrinth:** https://modrinth.com/mod/create-stuff-additions
- **Upstream Source:** https://modrinth.com/mod/create-stuff-additions
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- 2 blocks (render props, no gameplay) and 81 items with vanilla-templated tool/armor stats, the port's own loot tables, and in-memory jar recipe loading (`src/jar_recipes.rs`).
- **Fuel:** jetpacks, exoskeletons, Portable Drill, Flamethrower, Block Picker and Grapplin Whisk keep their fuel in `minecraft:custom_data.fuel` (a new item starts empty; creative players burn none) and show it on the item bar (orange for fuel, blue for water). Copper gear runs on water; the rest on coal, charcoal, blaze powder/rod, coal blocks or lava buckets (a bucket leaves an empty bucket).
- **Refuelling:** right-click with fuel or water in one hand and gear or a tank in the other, or with raw fuel in hand to charge the worn chestplate. Tanks (small 800, medium 1,600, large 3,200; Creative Filling Tank infinite water) charge from the other hand and drain into the other hand's gear or the worn chestplate.
- **Jetpacks** thrust while the jump key is held (read from the server's `player_input`), burn fuel as they go, and cancel fall distance while thrusting. **Exoskeletons** give speed, haste and strength by tier while fuelled (andesite: speed; copper: speed + haste; brass: speed II + haste + strength; netherite: speed II + haste II + strength) and burn fuel slowly.
- **Portable Drill** breaks the 3x3 plane facing you, skipping unbreakable blocks and blocks the drill can't harvest, for 2 fuel per extra block and wear on the tool. **Block Picker** mines a block straight into your inventory with its real loot, with the harvest check, the blocked list (bedrock, spawners, portals, command blocks, ...), fuel and wear. **Flamethrower** burns living entities in an 8-block cone it has line of sight to. **Grapplin Whisk** launches you along your look direction for 20 fuel.
- **Copper Magnet** pulls dropped items to you while held. **Slime Boots** bounce you and cancel fall damage. **Slime Helmet** takes half the fall damage and adds 0.4 knockback resistance while worn. **Brass Drone** (use the item to release one, damage it to take it apart) follows its owner, fetches dropped items within three blocks to them and holds position when told to. **Drone Controller**: use it in the air to switch your drones between following and staying, or on a block to send them there; it reaches drones within 64 blocks. **Blazing tools** smelt what they break (any `minecraft:smelting` recipe) and set what they hit alight.
- Messages go through `Text::translate` with the keys in `assets/create_sa/lang/en_us.json`.

## What doesn't

- Experience tools and the Heap of Experience have no effect yet: their experience gain and repair behaviour is not documented anywhere the port can read, and no jar is available to port from.
- The Steam, Heat and Hydraulic Engines, Fan and Vault components, chains and the `incomplete_*` items are crafting intermediates and carry no behaviour of their own.
- The Brass Drone's behaviour is reconstructed, not ported: there was no upstream source to read. Sunrise has no mob-style goals or pathfinding for a general entity and no collision-aware `move_by`, so the drone steps by `teleport_to` through open air and does not path around walls.
- The jar's armor models and the drone's own model: the drone is drawn by a code renderer (`register_entity_renderers`, `EntityRenderer`) from vanilla block sprites, because the repo may not carry jar textures. Armor models wait on Sunrise's custom armor model support.
- No kinetic network participation: the mod has no kinetic blocks in this version.

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Modrinth says All Rights Reserved and the jar says AFL 3.0: none of its files are here, converted or not.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
