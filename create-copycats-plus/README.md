# Create: Copycats+ for Sunrise

- **Popularity Rank:** #3 (11.46M Modrinth downloads)
- **Mod ID / Namespace:** `copycats`
- **Modrinth:** https://modrinth.com/mod/copycats
- **Upstream Source:** https://github.com/copycats-plus/copycats
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- 46 blocks, with the port's own loot tables and in-memory jar recipe loading (`src/jar_recipes.rs`).
- Material application (including offhand auto-apply on placement), orientation cycling, wrench extraction and axis/facing rotation (`create::api::wrench::is_wrench_stack`), break refund, world persistence, directional placement (`placement.rs`), multi-face `copycat_board` / `copycat_box` / `copycat_catwalk`, per-part multi-material support (`copycat_slab` `bottom`/`top`, `copycat_board`/`copycat_box`/`copycat_catwalk` 6 faces, `copycat_byte` 8 sub-voxels) with independent per-part wrench extraction & break-all refunds, non-cube VoxelShapes, per-dimension client/server aggregate dynamic light & ice/slime friction, material place sounds, and per-part client-side material rendering cut to each part's bounds with biome tinting.
- **Schematic item requirements (`create::api::schematics`):** all 46 copycat blocks declare their schematicannon cost as the copycat block item (2 for double slabs, popcount for `copycat_byte`) plus one item per applied material stored in the block entity NBT (including legacy single-material NBT).
- **Kinetic aliases:** `copycat_shaft`, `copycat_cogwheel`, and `copycat_large_cogwheel` act as Create's shaft and cogs with `acts_as_with(...keep_own_renderer())`. They use Create's kinetic network and contraption block/state and block-entity capture instead of a separate kinetic-part registration. Standing copycats keep their own material drawing and overstress tint. Not checked in game.
- **Fluid pipe:** `copycat_fluid_pipe` acts as Create's `create:fluid_pipe` (`create::api::blocks::acts_as`): it joins Create's pipe network, carries fluids, follows Create's connection and wrench rules, and keeps its copycat material look.
- **PR3/PR3a client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. The large cog's teeth and shaft use separate exact starting angles (`client::spin_phase`): its shaft stays aligned with a Create shaft and only the teeth receive the large-cog offset. Not checked in game.

## What doesn't

- Connected textures are not ported yet.
- **On moving contraptions (#1061):** the copycat shaft and cogwheels ride and land as Create's shaft and cogs do; upstream registers no movement or moving-interaction behaviour for them, so there is no `create::api::contraptions` callback to add. What it can't give: their material on the moving structure (it has no custom moving draw, so Create draws its alias renderer there), material rotation on landing, or mounted kinetics. Upstream's copycat doors' moving behaviours and its slab seat mixin are not ported either. Create's standing bracket draw is also suppressed by `keep_own_renderer`. The port still indexes refundable material by world position, so preserving material interactions and refunds after moving is not supported by the alias alone.

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is All Rights Reserved: none of its files are here, converted or not.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
