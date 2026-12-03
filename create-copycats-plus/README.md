# Create: Copycats+ for Sunrise

- **Popularity Rank:** #3 (11.46M Modrinth downloads)
- **Mod ID / Namespace:** `copycats`
- **Modrinth:** https://modrinth.com/mod/copycats
- **Upstream Source:** https://github.com/copycats-plus/copycats
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 46 blocks, with the port's own loot tables. Recipes are read from the player's own jar and converted in memory when a world opens (`src/jar_recipes.rs`).
- A block can be applied as material (or auto-applied from the offhand on placement), cycled with the same material, saved with the world, and comes back with the wrench or when the copycat breaks.
- Applied materials are rendered on the client via `BlockEntityPart::block_entity_submit` cut to each copycat's exact outline shape with biome/block tinting, dynamic light, material place sounds, and ice/slime friction.
- Non-cube VoxelShapes across vanilla-templated shapes (slabs, stairs, doors, trapdoors, fences, walls, layers, panes, buttons, pressure plates) and custom shapes (beams, steps, panels, boards, slices, vertical stairs).

## What doesn't

- The connected textures switch changes nothing visually yet. Multi-part copycats (separate materials per half/byte/board face) use one material per block.
- Copycat shafts, cogwheels and pipes carry nothing (waits on Create's rotation and fluid interfaces).

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is All Rights Reserved: none of its files are here, converted or not.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
