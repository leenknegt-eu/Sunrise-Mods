# Create: Blocks & Bogies for Sunrise

- **Popularity Rank:** #47 (1.12M Modrinth downloads)
- **Mod ID / Namespace:** `create_bb`
- **Modrinth:** https://modrinth.com/mod/blocks-bogies
- **Upstream Source:** https://github.com/WeidosOddities/Blocks-And-Bogies
- **Upstream Jar:** `1.0.8` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: the wrench goes to the next style, with its block and message. No train has been assembled on them in game.

## What works

- 31 bogie blocks (`create_bb:l_020` … `create_bb:s_020_offset`), declared with upstream's properties: gold-block hardness 3 and explosion resistance 6, netherite block sounds, no occlusion, podzol map colour, a horizontal `axis` (`x`/`z`) and `waterlogged`, no block item (upstream registers none either), and Create's railway casing as the pick item.
- Their shared `create_bb:bogey` block entity, which keeps upstream's `BogeyData`: the block's default `BogeyStyle`, `UpsideDown=false`, and the `IsForwards`/`AssemblyDirection` the rotation writes. It is saved with the block entity, sent to clients, and its render box is the block inflated by two as upstream's `createRenderBoundingBox` is.
- The 12 rotatable blocks (the 11 `*_rot` variants and `s_020_offset`): right-clicking with an empty main hand flips `IsForwards` (a new bogie takes its first direction from `AssemblyDirection`, defaulting it to `SOUTH`), plays Create's `create:wrench_rotate` at a random pitch and shows the `create_bb.tooltips.rotation` action bar line, as `BogieFunctionality.rotateBogie` does.
- **Train bogies.** Every bogie is registered with Create's bogey API (`create::api::trains::bogeys`), with upstream's wheel radius for its class (6.5, 12.5 or 16.5 sixteenths) and wheel points 2 blocks apart, so a station assembles a train on it as on Create's own. The bogie rides with the train and lands back with its `BogeyData`.
- **The 56 styles**, in upstream's order and in Create's `create:standard` group. The jar also translates a 57th, `single_axle_rodless`, which upstream never registers.
- **The wrench goes through the styles** (`AbstractBogeyBlock.useItemOn`): not sneaking, it gives a bogie the next style of its group, sets that style's block where it differs (keeping `axis`, `waterlogged` and the rest of the `BogeyData`), changes the size when the style lacks the bogie's, names the style on the action bar and waits a second. It works on Create's small and large bogeys too, which is how a bogie is made: none has an item. The round starts and ends at Create's own style.
- A schematic asks a railway casing for each bogie (`AbstractBogeyBlock.getRequiredItems`).
- A sneaking wrench picks a bogie up as Create's wrench does for any block in `create:wrench_pickup`, which the player's jar supplies; the jar's loot table drops railway casing.
- Textures, blockstates, models and translations are read from the player's jar; the blockstate of every bogie is the jar's `create_bb:block/bogie/top`.

## What doesn't

- **The look of the styles.** A moving carriage draws a bogie as its block's own model, and all 31 blocks have the same one in the jar (`create_bb:block/bogie/top`), so the wheels, rods and valve gear are missing and two styles look alike. Create's bogey API has no renderer for a style and size (`BogeyRenderer`, `BogeyVisual`), and no sounds or particles for a style.
- **The style selection menu** (sneak and right-click with an empty hand), `BogieMenuPacket` and `BogieStylePacket`: left out while the styles look alike; the wrench goes through them instead.
- **The coupling's place.** Upstream's `getConnectorAnchorOffset` puts it further out on longer bogies; the bogey API hangs every coupling one block out.
- **`IsForwards` and `AssemblyDirection`** are kept, but turn nothing that is drawn, for the same missing renderer. The carriage and station mixins that set and read them have no counterpart in the API.
- **Upstream's mixins into Create's bogey menu and track placement**, and the Steam 'n' Rails menu buttons (`MenuSwitchButton`, `RailwaysSelectionOverride`), which belong to the menu.
- **The bundled `brassless_bogies` resource pack:** it is upstream material and is never shipped; it is a client resource pack, not content of the port.
- Upstream adds no items, entities, recipes, advancements, worldgen, commands or sounds of its own, so none are missing. The jar's loot tables and block tags are not committed (licence); they load from the player's own jar.

## Licence

`LicenseRef-All-Rights-Reserved`: the jar's manifest says MIT while the repository says LGPL-3.0 for code and CC BY-SA 4.0 for assets, so the statements disagree and no upstream material is shipped. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
