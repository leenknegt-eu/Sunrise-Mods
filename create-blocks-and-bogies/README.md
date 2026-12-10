# Create: Blocks & Bogies for Sunrise

- **Popularity Rank:** #47 (1.12M Modrinth downloads)
- **Mod ID / Namespace:** `create_bb`
- **Modrinth:** https://modrinth.com/mod/blocks-bogies
- **Upstream Source:** https://github.com/WeidosOddities/Blocks-And-Bogies
- **Upstream Jar:** `1.0.8` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 31 bogie blocks (`create_bb:l_020` … `create_bb:s_020_offset`), declared with upstream's properties: gold-block hardness 3 and explosion resistance 6, netherite block sounds, no occlusion, podzol map colour, a horizontal `axis` (`x`/`z`) and `waterlogged`, no block item (upstream registers none either), and Create's railway casing as the pick item.
- Their shared `create_bb:bogey` block entity, which keeps upstream's `BogeyData`: the block's default `BogeyStyle`, `UpsideDown=false`, and the `IsForwards`/`AssemblyDirection` the rotation writes. It is saved with the block entity, sent to clients, and its render box is the block inflated by two as upstream's `createRenderBoundingBox` is.
- The 12 rotatable blocks (the 11 `*_rot` variants and `s_020_offset`): right-clicking with an empty main hand flips `IsForwards` (a new bogie takes its first direction from `AssemblyDirection`, defaulting it to `SOUTH`), plays Create's `create:wrench_rotate` at a random pitch and shows the `create_bb.tooltips.rotation` action bar line, as `BogieFunctionality.rotateBogie` does.
- A sneaking wrench picks a bogie up as Create's wrench does for any block in `create:wrench_pickup`, which the player's jar supplies; the jar's loot table drops railway casing.
- Textures, blockstates, models and translations are read from the player's jar; the blockstate of every bogie is the jar's `create_bb:block/bogie/top`.

## What doesn't

- **Being a train bogie.** A bogie is Create's `AbstractBogeyBlock`, assembled onto a station's track and carried by a carriage; Sunrise's assembly only recognizes Create's own `small_bogey` and `large_bogey`, and there is no `BogeyStyle`/`BogeySizes`/`AbstractBogeyBlock` API. This waits on `create::api` PR10 (edge points, bogeys and track).
- **The style selection menu** (crouch and right-click): upstream's `BogieStyleSelectionScreen` and the `BogieMenuPacket`/`BogieStylePacket` payloads need Create's `BogeyStyle` registry and a client screen; `create::api` has neither (PR10). Sneaking with an empty hand does nothing here.
- **The 57 bogey styles and their renderers/visuals** (Walschaerts, Scotch yoke, pistonless, gearless, rodless, standard and trailing bogies, with the valve gear, rods and wheels drawn from OBJ models): client drawing of a carriage's bogeys, which needs the bogey API (PR10) and Create's client visual API.
- **The mixins** into Create's `AbstractBogeyBlock`, `BogeyMenuScreen`, `CarriageContraptionVisual`, `StationBlockEntity` and `TrackBlock`, which integrate the menu with assembly and track placement: PR10, as they change Create's own classes.
- **Steam 'n' Rails compatibility** (`MenuSwitchButton`, `RailwaysSelectionOverride`): the Steam 'n' Rails menu is not in this port's dependency and its integration needs the same bogey API (PR10).
- **The bundled `brassless_bogies` resource pack:** it is upstream material and is never shipped; it is a client resource pack, not content of the port.
- Upstream's wrench style cycling (`AbstractBogeyBlock.useItemOn`) does nothing: there is no `BogeyStyle` registry to cycle (PR10).
- Upstream adds no items, entities, recipes, advancements, worldgen, commands or sounds of its own, so none are missing. The jar's loot tables and block tags are not committed (licence); they load from the player's own jar.

## Licence

`LicenseRef-All-Rights-Reserved`: the jar's manifest says MIT while the repository says LGPL-3.0 for code and CC BY-SA 4.0 for assets, so the statements disagree and no upstream material is shipped. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
