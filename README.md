# Sunrise Mods — Create Addon Ports

Native & content ports of the **most popular [Create](https://modrinth.com/mod/create) mod addons** (32 so far, out of the top 50) for **[Sunrise](https://playsunrise.net)** (Minecraft: Java Edition 26.3 in Rust), built to be compatible with **[`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise)** (`create` `6.0.11-0.2.0` with `create::api` #815–#818, pinned to Sunrise SDK `814d486a73389a36d02a4e5b1e04e43edd13a439`). The API landed after the `6.0.11-0.2.0` release, so the ports need create-sunrise's `main` until a release carries it.

## Asset Policy

Original Java mod jars' textures, models, sounds, and localization files are **never copied into this repository**. Each port references its upstream jar via `[[jar]]` in `sunrise-mod.toml` (verified by SHA-512): the player brings that jar, and Sunrise loads its assets/data passively underneath the Sunrise port's declarations and native Rust code.

Recipes, loot tables and other data converted from a jar are committed only when upstream's licence allows it. When upstream is All Rights Reserved, or its licence statements disagree, the port carries no upstream material at all, converted or not, and only the `[[jar]]` reference. Mods whose licence forbids ports or derivatives are not ported.

## Top 25 Create Addons (Ranked by Modrinth Popularity)

Filtered to addons that are compatible with `create-sunrise` (excluding non-Create mods, loader forks/duplicates, Java shader patches, and addons strictly dependent on unported third-party mods such as Farmer's Delight, Valkyrien Skies 2, Simulated physics, KubeJS, Rechiseled, or Tom's Simple Storage).

| Rank | Directory | Addon | Mod ID | Modrinth Downloads | Status |
|---:|---|---|---|---:|---|
| 1 | [`create-steam-n-rails/`](create-steam-n-rails/) | Create: Steam 'n' Rails | `railways` | 13.75M (+2.79M 1.21.1) | Partial |
| 2 | [`create-crafts-and-additions/`](create-crafts-and-additions/) | Create Crafts & Additions | `createaddition` | 11.70M | Partial |
| 3 | [`create-copycats-plus/`](create-copycats-plus/) | Create: Copycats+ | `copycats` | 11.46M | Partial |
| 4 | [`create-big-cannons/`](create-big-cannons/) | Create Big Cannons | `createbigcannons` | 8.42M | Partial |
| 5 | [`create-deco/`](create-deco/) | Create Deco | `createdeco` | 8.23M | **Functional** |
| 6 | [`create-connected/`](create-connected/) | Create: Connected | `create_connected` | 7.70M | Partial |
| 7 | [`create-diesel-generators/`](create-diesel-generators/) | Create: Diesel Generators | `createdieselgenerators` | 6.54M | Partial |
| 8 | [`create-enchantment-industry/`](create-enchantment-industry/) | Create: Enchantment Industry | `create_enchantment_industry` | 6.49M | Partial |
| 9 | [`create-new-age/`](create-new-age/) | Create: New Age | `create_new_age` | 5.90M | Partial |
| 10 | [`create-bells-and-whistles/`](create-bells-and-whistles/) | Create: Bells & Whistles | `bellsandwhistles` | 5.27M | **Functional** |
| 11 | [`create-design-n-decor/`](create-design-n-decor/) | Create: Design n' Decor | `dndecor` | 5.08M | Partial |
| 12 | [`create-interiors/`](create-interiors/) | Create: Interiors | `interiors` | 5.05M | **Functional** |
| 13 | [`create-jetpack/`](create-jetpack/) | Create Jetpack | `create_jetpack` | 4.38M | Partial |
| 14 | [`create-structures/`](create-structures/) | Create: Structures | `create_structures` | 3.80M | Not working |
| 15 | [`create-dragons-plus/`](create-dragons-plus/) | Create: Dragons Plus | `create_dragons_plus` | 3.78M | Partial |
| 16 | [`create-dreams-and-desires/`](create-dreams-and-desires/) | Create: Dreams & Desires | `dndesires` | 3.77M | Partial |
| 17 | [`create-ore-excavation/`](create-ore-excavation/) | Create Ore Excavation | `createoreexcavation` | 3.73M | Partial |
| 18 | [`create-goggles/`](create-goggles/) | Create Goggles | `creategoggles` | 3.43M | Partial |
| 19 | [`create-framed/`](create-framed/) | Create: Framed | `createframed` | 2.96M | Decorative |
| 20 | [`create-stuff-n-additions/`](create-stuff-n-additions/) | Create Stuff 'N Additions | `create_sa` | 2.87M | Partial |
| 21 | [`create-power-loader/`](create-power-loader/) | Create: Power Loader | `create_power_loader` | 2.81M | Partial |
| 22 | [`create-encased/`](create-encased/) | Create Encased | `createcasing` | 2.65M | Partial |
| 23 | [`create-oxidized/`](create-oxidized/) | Create: Oxidized | `create_oxidized` | 2.48M | **Functional** |
| 24 | [`create-utilities/`](create-utilities/) | Create Utilities | `createutilities` | 2.34M | Partial |
| 25 | [`create-railways-navigator/`](create-railways-navigator/) | Create Railways Navigator | `createrailwaysnavigator` | 2.33M | Partial |

**Status.** *Functional*: run in a client, and what a player does with it in a world works as upstream's does. What is left is in its README, and is only cosmetic (connected textures, advancements), optional compat with other mods, or behaviour on moving contraptions, which waits on `create::api` PR9a. Create Deco, Bells & Whistles, Interiors and Oxidized are Functional (2026-12-09). Create Utilities, Create Encased, Design n' Decor and New Age have also been run in a client, and Enchantment Industry and Crafts & Additions loaded in one; they are Partial. The others haven't been run yet. *Partial*: some of its features work. *Simplified*: a small stand-in for the
feature. *Decorative*: building blocks that work as blocks. *Not working*: don't install it.

## What works across ports

- **Items (`ITEMS`):** Create's funnels, chutes and arms interoperate with the rolling mill (#2), autocannon ammo container (#4), shipping containers (#5), item silos (#6), bulk fermenter (#7), mechanical grindstone (#8), item energisers & reactor fuel acceptor (#9), storage containers (#11), smart hopper & hydraulic press (#16), drilling machine & fluid extractor (#17), and void chest (#24).
- **Fluids (`FLUIDS`):** With `create-sunrise` `6.0.11-0.2.0`, Create's pumps and pipes reach addon `ModFluidTanks` on fuel tanks (#1), liquid blaze burner (#2), fluid vessels (#6), diesel engines / burners / oil barrels / canisters / distillation tanks / pumpjack heads (#7), all Enchantment Industry XP machines (#8), Dragons Plus fluid hatch & fragile tanks (#15), fluid hatch (#16), fluid extractor (#17), encased fluid tanks (#22), and cross-dimension void tanks (#24).
- **Energy (`ENERGY`):** Stock Sunrise energy buffers are exposed by Crafts & Additions (#2), New Age (#9), and Create Utilities' void battery (#24).
- **Kinetics (`create::api::kinetics`, #815 and #816):** Addon motors, engines, hand cranks, kinetic batteries, void motors, gearboxes, clutches, gearshifts, shafts, cogwheels, and stress-drawing machines join Create's kinetic networks directly across #1, #2, #3, #4, #6, #7, #8, #9, #11, #13, #16, #17, #18, #21, #22, and #24.
- **Kinetics on the client (#817):** Goggles and stressometers read addon kinetic blocks, overstressed ones smoke, and their turning parts are drawn as upstream draws them in every port above except Big Cannons (#4) and Jetpack (#13).
- **Blocks acting as Create's (`create::api::blocks::acts_as`, #818):** Addon shafts, cogwheels, encased forms, gearboxes, clutches and gearshifts whose upstream classes extend Create's take Create's own rules, drawing and contraption handling: 95 blocks in Encased (#22) and the 132 cogwheels of Design n' Decor (#11). Copycats+'s kinetic copycats and Connected's inverted clutch and gearshift can't use it yet (see their READMEs).
- **`create::api` progress:** kinetic reads (#815), addon kinetic parts (#816), their client drawing (#817) and blocks acting as Create's transmission blocks (#818) are merged and used by the ports. Still to come, in order: railway reads (PR10a), `acts_as` for Create's machines (PR4b), per-face kinetic ratios and propagation links (PR2b), fan processing types (PR6), addon blocks on contraptions (PR9a/PR9b), display link targets (PR8), boiler heaters (PR7) and the later train APIs (PR10). See [`docs/create-addon-api-roadmap.md`](docs/create-addon-api-roadmap.md). Each port's README lists what works and what doesn't.

## Next 25 (#26-#50)

| Rank | Addon | Mod ID | Modrinth Downloads | Status |
|---:|---|---|---:|---|
| 26 | Create: Bits 'n' Bobs | `bits_n_bobs` | 2.30M | Not started |
| 27 | Create: Pattern Schematics | `create_pattern_schematics` | 2.22M | Not started |
| 28 | Create: The Factory Must Grow | `tfmg` | 2.00M | Not porting: licence |
| 29 | Create: Misc and Things | `create_things_and_misc` | 1.91M | Not porting: licence |
| 30 | Create: Trading Floor | `trading_floor` | 1.83M | Partial |
| 31 | Create: Liquid Fuel | `createliquidfuel` | 1.83M | Partial |
| 32 | Create: Radars | `create_radar` | 1.82M | Not porting: licence |
| 33 | Create: Structures Arise | `create_structures_arise` | 1.71M | Partial |
| 34 | Create: Extended Cogwheels | `extendedgears` | 1.67M | Partial |
| 35 | Create: Numismatics | `numismatics` | 1.56M | Not started |
| 36 | Create: Factory | `create_factory` | 1.46M | Partial |
| 37 | Create: Copper & Zinc | `create_copper_and_zinc` | 1.45M | Partial |
| 38 | Create: Tweaked Controllers | `create_tweaked_controllers` | 1.44M | Not started |
| 39 | Create: Ultimate Factory | `create_ultimate_factory` | 1.44M | Partial |
| 40 | Create: Let The Adventure Begin | `create_ltab` | 1.43M | Not started |
| 41 | Create: Power Grid | `powergrid` | 1.36M | Not started |
| 42 | Create: Hypertubes | `create_hypertube` | 1.34M | Not started |
| 43 | Alloyed | `alloyed` | 1.33M | Not started |
| 44 | Create Nuclear | `createnuclear` | 1.21M | Not started |
| 45 | Create: Crystal Clear | `crystal_clear` | 1.18M | Not started |
| 46 | Create: Food | `createfood` | 1.16M | Not started |
| 47 | Create: Blocks & Bogies | `create_bb` | 1.12M | Not started |
| 48 | Create: Prismatic Shine | `createprism` | 1.11M | Not started |
| 49 | Create: Escalated | `escalated` | 1.10M | Not started |
| 50 | Create: Extended Wrenches | `extendedwrenches` | 1.09M | Not started |

The seven ported so far (#30, #31, #33, #34, #36, #37, #39) pass their unit tests and `cargo sunrise-mod check`, but none has been run in a game client yet, so none is Functional. Each port's README lists what works and what waits on `create::api`.

*Not porting: licence*: #28's licence binds forks to its no-AI contribution policy, #29 is CC BY-ND (no derivatives), and #32's licence forbids
ports. Extended Cogwheels (#34) was ported from its Fabric 1.20.1 build, the only one it has; Crystal Clear (#45) has the same problem and is not ported yet. Bits 'n' Bobs (#26),
Power Grid (#41) and Radars (#32) also require mods outside Create (`azimuth` and `struts`, `architectury`, Create Big Cannons).

## Checking & Building an Addon

Each ported addon can be verified with `cargo sunrise-mod`, against a create-sunrise checkout of `main` (Encased and
Design n' Decor don't build against one without #818):

```sh
cd <addon-dir>
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
```

## Shared code and data

A mod's crate can't depend on a path outside its folder, so the ports hold copies of `shared/*.rs`. Edit them there, then run
`python3 tools/sync_shared.py` (`--check` only compares). `tools/upgrade-jar-data` converts an older jar's recipes and loot
tables to 26.3; rerunning it overwrites them.

`tools/run-in-client.sh WORLD PORT_DIR...` builds create-sunrise (`CREATE_DIR`) and the ports into a launcher profile and starts
a real client on a private display for `sunrise-ctl` to drive (`tools/run-in-client.sh ctl ...`); its header has the setup.
Some failures only show there: a block JSON declaring its template's property, or a part attached twice, stops the game loading.

## Licence

The code here is GPL-3.0-or-later ([LICENSE](LICENSE)). A port of a GPL, LGPL or AGPL mod keeps that mod's licence. What was
converted from a permissively licensed mod keeps its terms, in the port's own `LICENSE`. Each port's README and manifest say
which apply.
