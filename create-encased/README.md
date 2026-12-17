# Create Encased for Sunrise

- **Popularity Rank:** #22 (2.63M Modrinth downloads)
- **Mod ID / Namespace:** `createcasing`
- **Modrinth:** https://modrinth.com/mod/create-encased
- **Upstream Source:** https://github.com/Iglee42/Create-Encased
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`), as below.

## What works

- **Wooden encased shafts and cogwheels act as Create's (alias options, #1076):** the 440 wooden encased shafts, cogwheels and large cogwheels act as Create's andesite or brass encased forms (`create::api::blocks::acts_as_with`), so they follow Create's wrench, bracket and contraption rules and ride on contraptions, which put them back as they were. `AliasOptions::with_replacement` makes the wrench uncase them into their own wood's bare shaft, cogwheel or large cogwheel (upstream's `getShaft`), not `create:shaft`. `AliasOptions::keep_own_renderer` keeps their own drawing standing (the wood's turning shaft, or the wood's shaftless cog with a half shaft on each open end); Create still syncs their speed and smokes them when overstressed. On a moving structure Create draws them as its own encased blocks (Create's shaft and cog, not the wood's): `create::api` has no moving draw for an addon. Not checked in game. A wooden encased block placed before this saved its kinetic state under the port's old block entity type (`encased_kinetic`, now `encased_wooden_kinetic`), so an old world's ones start without it and join their network afresh; not checked with an old world.
- **Valve handles on moving structures (#1061):** the 3 valve handles hang on to the block behind them (`create::api::contraptions::register_attachment`), as Create's `HandCrankBlock` rule takes upstream's `ValveHandleBlock` subclass, so a structure carries them with that block. Not checked in game.
- **Contraption controls take the actor casings (#1061):** the items of the 66 deployer, saw, drill, harvester, plough, roller and portable storage and fluid interface casings are opted in as contraption controls' filters (`create::api::contraptions::controlled`), as upstream tags them `#create:contraption_controlled`, so controls holding one turn off those casings on a moving structure. They are not in the tag itself (recipe viewers and datapacks don't see them there). Not checked in game.

- 771 blocks and 19 items, with recipes, loot, and non-cube collision/outline shapes for shafts, cogwheels, valve handles, depots, presses, pipes, and Create machine variants.
- **PR1+PR2 kinetics (577 blocks):**
  - 202 shafts, 15 small cogwheels, 14 large cogwheels, 296 encased cogwheels (wrenching end faces toggles `top_shaft`/`bottom_shaft`; side faces cycle `axis`), 9 gearboxes, 9 clutches, 9 gearshifts, 10 redstone-driven `*_automatic_clutch` blocks, 10 `*_configurable_gearbox` blocks (wrenching any face toggles its shaft end), 9 `*_encased_chain_drive` and 9 redstone-modulated `*_adjustable_chain_gearshift` blocks (with chain shape updates; their chains join Create's own `create:encased_chain_drive` and `create:adjustable_chain_gearshift` beside them, and a gearshift's `1 + (signal + 1) / 16` scales the chain), and 3 `*_valve_handle` generators (clicking spins at 16 RPM for 40 ticks).
- **Vertical Gearboxes & Recaser:** `vertical_*_gearbox` items place their matching gearbox with vertical axis; `recaser` cycles casing materials across `create` and `createcasing` encased blocks.
- **In-world encasing:** Right-clicking a Create or Create Encased shaft, cogwheel or fluid pipe with a casing block encases it in place and uses up one casing (nothing in creative). Breaking the encased block gives back the inner block, not the casing, as in Create. Create's own andesite and brass shaft/cogwheel encasing and its copper pipe casing are left to Create.
- **Encased Fluid Tanks:** `andesite`, `brass`, and `zinc` tanks act as Create's own fluid tanks (`create::api::blocks::acts_as`): 8,000 mB a block, joining into one multi-block tank when placed together, with Create's bucket, pipe and comparator handling. Fluid saved under the port's own tank keys before this is not read into Create's tank.
- Messages are translatable keys (`createcasing.sunrise.*`) in `assets/createcasing/lang/en_us.json`.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. Wooden encased shafts draw their wood's turning shaft, wooden encased cogwheels their wood's shaftless cogwheel and a half shaft on each open end, valve handles turn as whole blocks, the creative cogwheel draws Create's cog, and automatic clutches, configurable gearboxes and chain drives draw a turning half shaft on each shaft end. Create draws the blocks below. Seen in game: the wooden encased shafts and cogwheels.
- **PR4: 95 blocks act as Create's own** (`create::api::blocks::acts_as`), as upstream's classes extend Create's: the 16 bare shafts, 14 cogwheels and 14 large cogwheels; the 8 encased shafts, 8 encased cogwheels and 8 encased large cogwheels in casings Create doesn't have (as Create's andesite encased forms); and the 9 gearboxes, 9 clutches and 9 gearshifts. They follow Create's own rules for the wrench, clutch and gearshift redstone, placement and brackets, and ride on contraptions, which put them back as they were. Create draws them: bare shafts and cogwheels turn as their own models, and the encased blocks show Create's shafts and cogs inside their casing. Bare shafts and cogwheels can be waterlogged, as upstream. Seen in game: shafts, cogwheels (the large one at half speed), encased shafts and cogwheels, a gearbox, clutch and gearshift turning and drawing in their own materials; the clutch stopping and the gearshift reversing on redstone; the wrench turning a shaft's axis, picking one up (the port's own item in survival) and taking a casing off; a gearbox riding a mechanical bearing and put back as itself; all of it after reopening the world. In-world encasing with copper and railway casing worked too.
- **Machine casings act as Create's own machines** (`create::api::blocks::acts_as`): 180 casing blocks of deployer, depot, press, mixer, saw, drill, harvester, plough, roller, encased fan, chain conveyor, item drain, spout, mechanical pump, fluid valve, hose pulley, steam engine, steam whistle, portable fluid and storage interfaces, and fluid/glass/smart/encased fluid pipes. They reuse Create's block entity logic, so a cased deployer deploys, a cased press presses, a cased pipe carries fluids, and so on. Each Create machine has one block entity type shared by its casing variants.

## What doesn't

- **Blocked on `create::api` (create-sunrise):**
  - The slicer casings are Slice & Dice's machine, not Create's; `create::api` cannot register an addon's machine as Create's, so they stay plain blocks.
  - Chain drives and chain gearshifts, automatic clutches, configurable gearboxes and the creative cogwheel ride on a contraption as plain blocks with their block entity data, as upstream, which registers no movement or moving-interaction behaviour for them (nor for the valve handles beyond their attachment); a turning network doesn't run on a moving structure in Create either. What `create::api::contraptions` (#1061) can't do for them: draw their turning parts on the moving structure (it has no custom moving draw, so they show only their block models there). Not checked in game.
  - **Configurable gearbox turned by a bearing:** upstream's `ConfigurableGearboxBlock` is a `TransformableBlock` that turns its six shaft-end properties with the structure. `create::api::contraptions` has no transform callback, so a configurable gearbox that lands turned need not have its shaft ends turned with it (not checked in game).
  - **Cased drills, saws and portable storage interfaces on a moving structure:** upstream's `BlockMovementChecksImplMixin` makes them push nothing on their facing (`isNotSupportiveFallback`), as Create's own. Here they act as Create's but Create's rule names only its own blocks (`docs/addon-api.md`), and `create::api::contraptions` can add attachment faces but not unsupportive ones, so they should push the block they face (not checked in game).
- `mldeg_shaft` and the `*_encased_mldeg_shaft` blocks pass rotation as shafts; this port has no crafting recipe for them, so they come from the creative tab.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). The licence covers more than code upstream: see the text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
