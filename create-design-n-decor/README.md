# Create: Design n' Decor for Sunrise

- **Popularity Rank:** #11 (5.08M Modrinth downloads)
- **Mod ID / Namespace:** `dndecor`
- **Modrinth:** https://modrinth.com/mod/create-design-n-decor
- **Upstream Source:** https://github.com/DrMango14/Create-Design-n-Decor
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial (see below). Unit tests and `cargo sunrise-mod check` pass; run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`): the cogwheels, flywheel, large fan, crushing wheel and millstone turned at the right speeds, the millstone milled dropped wheat, and the wrench grew a boiler to its large size with its four structure blocks. That run found and fixed two bugs: the text plate's part was attached twice, which stopped the game loading, and the cogwheels drew nothing (below).

## What works

- 847 blocks (with 26.3 loot conditions and non-cube VoxelShapes on 324 of them), `belt_connector`, recipes and loot tables.
- **PR1/PR2 kinetics:** 120 kinetic blocks join Create's network through `create::api::kinetics::register_part`: shafts and flywheels, all 33 `large_fan` variants, the `dndecor:belt` pulleys, the 32 `*_display_board` small cogs (no stress, as Create's display board), the 22 `*_crushing_wheel` shafts (8 SU/RPM), and the 22 `*_millstone` machines (half shaft below, small cog, 4 SU/RPM).
- **Stone Millstones:** a 10-slot `ITEMS` container that mills at the block's live speed (`create::api::kinetics::speed`), takes dropped millable items, and gives back its outputs (or the input) on an empty-hand click.
- **Storage Containers** (65): 20-slot `ITEMS` storage per block (Create's per-block vault capacity); a vanilla dye colours one, sandpaper, a water bucket or a wet sponge strips the colour, and none is used up. A comparator beside one reads how full it is, as `ItemHelper.calcRedstoneFromBlockEntity` does (each slot against its stack's limit, through the game's own comparator path).
- **Boilers** (8 metals): the wrench grows a boiler a size at a time (small, normal, medium, large) and shrinks it while sneaking; a small one wrenched while sneaking is picked up, its drops going to your inventory unless you are in creative. Every size above small is held by invisible `boiler_structure` blocks on the four sides around its axis, with upstream's rules: they are set when the boiler is placed or wrenched and again when a neighbour changes, rewritten if the size differs, cleared on shrinking; a boiler will not stand beside another boiler or another boiler's structure; the large size needs every side free (and builds over water and lava); a structure block with no boiler removes itself. Breaking a structure block breaks the whole boiler (it drops, unless you are in creative), and so does an explosion; the structure block's wrench and pick-block go to its boiler. Boiler and structure shapes are upstream's (a shell that reaches out of its block, and slabs 8 or 12 pixels deep, or a full block, on the structure side).
- **Redstone:** `stepped_lever` (15-step analog signal), `breaker_switch` (0/15), and `*_lamp` / `*_frontlight` toggling on a rising redstone edge.
- `text_plate` with a GUI text editor (translated) and in-world text, `belt_connector` linking two `create:shaft`s with `dndecor:belt`, and `create:wrench` rotation and mode cycling across the other block families.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. The coloured flywheels, fans and crushing wheels turn as whole blocks, display boards draw their turning cog and millstones their turning inside. Seen in game: the flywheel, large fan and crushing wheel.
- **PR4:** the 66 cogwheels and 66 large cogwheels (upstream's `DnDCogWheelBlock`, a Create `CogWheelBlock`; including `large_dark_metal_cogwheel` and `large_industrial_cogwheel`) act as Create's `create:cogwheel` and `create:large_cogwheel` (`create::api::blocks::acts_as`). They follow Create's own rules for placement, the wrench and brackets, ride on contraptions, and can be waterlogged, as upstream. Create draws them turning with their blockstate's model, which the jar leaves empty (upstream's `DnDCogwheelRenderer` draws them), so the port's own blockstates (`assets/dndecor/blockstates/`) put the jar's shaftless cog and Create's `cogwheel_shaft` there. Seen in game.

## What doesn't

- **Crushing wheels** are kinetic loads only: they do not crush. Upstream's are Create `CrushingWheelBlock`s; `create::api` cannot register an addon crushing wheel or its controller.
- **Display boards** turn with the network but show no flaps or text: upstream's are Create `FlapDisplayBlock`s, which `create::api` cannot extend yet (an alias of `create:display_board`, PR4b).
- **`dndecor:belt`** is a rotating pulley block that carries nothing: upstream's is a Create `BeltBlock` with item transport, which needs a belt API.
- **Storage Containers** are single blocks: upstream's are Create item vaults whose blocks join into one big inventory (`LARGE`) with one comparator for the whole, so a comparator here reads each block's own 20 slots.
- **Boilers** hold no fluid, as upstream. They differ from it in three small ways, each for lack of a Sunrise engine feature: a piston, a command or another mod that clears one structure block leaves the boiler standing and the next neighbour update fills the cell again (upstream's `onRemove` breaks the boiler; Sunrise has no write hook for a block's removal, only for a player's break and an explosion); a normal or medium structure block cannot be built over (upstream's `canBeReplaced(BlockPlaceContext)` lets it, but `replaceable` is one flag for every state and there is no per-state hook); and upstream's empty collision for an entity-less query (`CollisionContext.empty()`) is not expressible, since Sunrise keeps the ordinary shape there. `BlockState.liquid()`, which decides whether the large size builds over a cell, is read as "holds a fluid and is not a waterlogged or fluid-holding block".
- Connected textures (upstream's `CTBehaviour`s) are not ported yet.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
