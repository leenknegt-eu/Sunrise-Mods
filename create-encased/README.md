# Create Encased for Sunrise

- **Popularity Rank:** #22 (2.63M Modrinth downloads)
- **Mod ID / Namespace:** `createcasing`
- **Modrinth:** https://modrinth.com/mod/create-encased
- **Upstream Source:** https://github.com/Iglee42/Create-Encased
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`), as below.

## What works

- 771 blocks and 19 items, with recipes, loot, and non-cube collision/outline shapes for shafts, cogwheels, valve handles, depots, presses, pipes, and Create machine variants.
- **PR1+PR2 kinetics (577 blocks):**
  - 202 shafts, 15 small cogwheels, 14 large cogwheels, 296 encased cogwheels (wrenching end faces toggles `top_shaft`/`bottom_shaft`; side faces cycle `axis`), 9 gearboxes, 9 clutches, 9 gearshifts, 10 redstone-driven `*_automatic_clutch` blocks, 10 `*_configurable_gearbox` blocks (wrenching any face toggles its shaft end), 9 `*_encased_chain_drive` and 9 redstone-modulated `*_adjustable_chain_gearshift` blocks (with chain shape updates and `1 + (signal + 1) / 16` speed scaling), and 3 `*_valve_handle` generators (clicking spins at 16 RPM for 40 ticks).
- **Vertical Gearboxes & Recaser:** `vertical_*_gearbox` items place their matching gearbox with vertical axis; `recaser` cycles casing materials across `create` and `createcasing` encased blocks.
- **In-world encasing:** Right-clicking a Create or Create Encased shaft, cogwheel or fluid pipe with a casing block encases it in place and uses up one casing (nothing in creative). Breaking the encased block gives back the inner block, not the casing, as in Create. Create's own andesite and brass shaft/cogwheel encasing and its copper pipe casing are left to Create.
- **Encased Fluid Tanks:** `andesite`, `brass`, and `zinc` single-block 8,000 mB tanks on Sunrise `FLUIDS`, with bucket fill and drain (fluid buckets only: no milk, mob or powder snow buckets) and bare-hand inspection.
- Messages are translatable keys (`createcasing.sunrise.*`) in `assets/createcasing/lang/en_us.json`.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. Wooden encased shafts draw their wood's turning shaft, wooden encased cogwheels their wood's shaftless cogwheel and a half shaft on each open end, valve handles turn as whole blocks, the creative cogwheel draws Create's cog, and automatic clutches, configurable gearboxes and chain drives draw a turning half shaft on each shaft end. Create draws the blocks below. Seen in game: the wooden encased shafts and cogwheels.
- **PR4: 95 blocks act as Create's own** (`create::api::blocks::acts_as`), as upstream's classes extend Create's: the 16 bare shafts, 14 cogwheels and 14 large cogwheels; the 8 encased shafts, 8 encased cogwheels and 8 encased large cogwheels in casings Create doesn't have (as Create's andesite encased forms); and the 9 gearboxes, 9 clutches and 9 gearshifts. They follow Create's own rules for the wrench, clutch and gearshift redstone, placement and brackets, and ride on contraptions, which put them back as they were. Create draws them: bare shafts and cogwheels turn as their own models, and the encased blocks show Create's shafts and cogs inside their casing. Bare shafts and cogwheels can be waterlogged, as upstream. Seen in game: shafts, cogwheels (the large one at half speed), encased shafts and cogwheels, a gearbox, clutch and gearshift turning and drawing in their own materials; the clutch stopping and the gearshift reversing on redstone; the wrench turning a shaft's axis, picking one up (the port's own item in survival) and taking a casing off; a gearbox riding a mechanical bearing and put back as itself; all of it after reopening the world. In-world encasing with copper and railway casing worked too.

## What doesn't

- **Blocked on `create::api` PR4b (`acts_as` for Create's machines; PR4 itself covers only shafts, cogwheels, gearboxes, clutches and gearshifts):** the casing variants of Create's machines are placeable blocks with shapes, recipes and loot but do nothing yet: deployer, depot, press, mixer, saw, drill, harvester, plough, roller, slicer, encased fan, chain conveyor, item drain, spout, mechanical pump, fluid valve, fluid/glass/smart/encased fluid pipes, portable fluid and storage interfaces, steam engine, steam whistle and hose pulley. Their behaviour is Create's own block entity logic, which only an alias of a Create block can reuse. `fluid_tank` blocks are standalone 8,000 mB tanks; Create's multi-block tank merging needs the same.
- **Blocked on `create::api` (create-sunrise):**
  - Chain coupling between `*_encased_chain_drive` blocks and Create's own `create:encased_chain_drive` needs a `Chain` connection kind in `KineticPart`, which PR2 does not have (planned as PR2b). Encased chain drives and adjustable chain gearshifts do join and split their own neighbours.
  - The other kinetic blocks (wooden encased shafts and cogwheels, valve handles, chain drives, automatic clutches, configurable gearboxes, the creative cogwheel) on moving contraptions need PR9.
  - The wooden encased shafts and cogwheels stay this port's own kinetic parts. Acting as Create's, they would draw Create's shaft and cog instead of their wood's (PR4 gives an addon no way to draw its own turning parts), and the wrench would take their casing off to `create:shaft` instead of their wood's shaft.
- `mldeg_shaft` and the `*_encased_mldeg_shaft` blocks pass rotation as shafts; this port has no crafting recipe for them, so they come from the creative tab.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). The licence covers more than code upstream: see the text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
