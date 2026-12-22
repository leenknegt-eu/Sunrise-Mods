# Sunrise Mods — Create Addon Ports and the Farmer's Delight Base

Native & content ports of the **most popular [Create](https://modrinth.com/mod/create) mod addons** (46 of the top 50 have a port's code so far) for **[Sunrise](https://playsunrise.net)** (Minecraft: Java Edition 26.3 in Rust), built to be compatible with **[`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise)** (`create` `6.0.11-0.2.6` with `create::api` through #1287, pinned to Sunrise SDK `814d486a73389a36d02a4e5b1e04e43edd13a439`). The five food addons build on the **[Farmer's Delight port](farmersdelight-sunrise/)** vendored here (`ported_farmersdelight` `3.6.31-sunrise.2`, pinned to the same SDK).

Filtered to addons that are compatible with `create-sunrise` (excluding non-Create mods, loader forks/duplicates, Java shader patches, and addons strictly dependent on unported third-party mods such as Valkyrien Skies 2, Simulated physics, KubeJS, Rechiseled, or Tom's Simple Storage). Farmer's Delight was on that list; its port now lives in this repo, and the five addons that need it are ported.

## Plan

Decided 2026-12-10:

1. **Addons that need Simulated or Sable are planned, not excluded.** Create Aeronautics (10.0M downloads) and the rest of the Aeronautics family wait until Sable runs on Sunrise. Sable has not been forked, so none of these is started.
2. **Farmer's Delight addons are ported.** The [Farmer's Delight port](farmersdelight-sunrise/) is current: Refabricated 3.6.31 (`3.6.31-sunrise.2`), re-pinned to the same SDK as the Create ports, and vendored in this repo so the addons that need it build in-tree. Slice & Dice, Central Kitchen, Delightful Creators, Some Assembly Required and Ratatouille are ported (Partial); see [the base port and its addons](#farmers-delight-base-port-and-its-addons).
3. **Other addons that need an unported mod are planned.** Each waits on its base mod, named in its row. Compat layers for a base mod are listed the same way, because they have no content without it.
4. **"Not started" means there is no code in this repo.** A row marked "needs" stays not started until its base exists. Nothing is ported around a missing base.

How the list is numbered:

- **Ranks 1–50** keep the numbers they had. Port READMEs cite these numbers, so they stay fixed. Downloads are as recorded in the previous README (2026-12-09).
- **Ranks 51–100** are the next 50 Create addons by Modrinth downloads, not already in 1–50, including the blocked ones. Downloads are from 2026-12-10.
- **Not tracked:** performance patches and client-only tools (for example Create: LazyTick, Create: Dynamic Lights), forks and loader duplicates (for example the Fabric ports of Create addons), and non-Create mods.

## Status at a glance

| Status | Count |
|---|---:|
| Partial | 44 |
| Functional | 4 |
| Decorative | 1 |
| Not working | 2 |
| Scaffolded | 1 |
| Not porting: licence | 5 |
| Not started | 25 |
| Not started: needs a base mod | 20 |

Of the Partial rows, the ones listed under Nearly done are the furthest along.

## Ranked list

### Ranks 1–50: ported, or planned from #26

| Rank | Directory | Addon | Mod ID | Modrinth downloads | Status |
|---:|---|---|---|---:|---|
| 1 | [`create-steam-n-rails/`](create-steam-n-rails/) | Create: Steam 'n' Rails | `railways` | 13.75M (+2.79M 1.21.1) | Partial |
| 2 | [`create-crafts-and-additions/`](create-crafts-and-additions/) | Create Crafts & Additions | `createaddition` | 11.70M | Partial |
| 3 | [`create-copycats-plus/`](create-copycats-plus/) | Create: Copycats+ | `copycats` | 11.46M | Partial |
| 4 | [`create-big-cannons/`](create-big-cannons/) | Create Big Cannons | `createbigcannons` | 8.42M | Not working |
| 5 | [`create-deco/`](create-deco/) | Create Deco | `createdeco` | 8.23M | Functional |
| 6 | [`create-connected/`](create-connected/) | Create: Connected | `create_connected` | 7.70M | Partial |
| 7 | [`create-diesel-generators/`](create-diesel-generators/) | Create: Diesel Generators | `createdieselgenerators` | 6.54M | Partial |
| 8 | [`create-enchantment-industry/`](create-enchantment-industry/) | Create: Enchantment Industry | `create_enchantment_industry` | 6.49M | Partial |
| 9 | [`create-new-age/`](create-new-age/) | Create: New Age | `create_new_age` | 5.90M | Partial |
| 10 | [`create-bells-and-whistles/`](create-bells-and-whistles/) | Create: Bells & Whistles | `bellsandwhistles` | 5.27M | Functional |
| 11 | [`create-design-n-decor/`](create-design-n-decor/) | Create: Design n' Decor | `dndecor` | 5.08M | Partial |
| 12 | [`create-interiors/`](create-interiors/) | Create: Interiors | `interiors` | 5.05M | Functional |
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
| 23 | [`create-oxidized/`](create-oxidized/) | Create: Oxidized | `create_oxidized` | 2.48M | Functional |
| 24 | [`create-utilities/`](create-utilities/) | Create Utilities | `createutilities` | 2.34M | Partial |
| 25 | [`create-railways-navigator/`](create-railways-navigator/) | Create Railways Navigator | `createrailwaysnavigator` | 2.33M | Partial |
| 26 | [`create-bits-n-bobs/`](create-bits-n-bobs/) | Create: Bits 'n' Bobs | `bits_n_bobs` | 2.30M | Partial |
| 27 | [`create-pattern-schematics/`](create-pattern-schematics/) | Create: Pattern Schematics | `create_pattern_schematics` | 2.22M | Partial |
| 28 | [`create-tfmg/`](create-tfmg/) | Create: The Factory Must Grow | `tfmg` | 2.00M | Not porting: licence |
| 29 | [`create-misc-and-things/`](create-misc-and-things/) | Create: Misc and Things | `create_things_and_misc` | 1.91M | Not porting: licence |
| 30 | [`create-trading-floor/`](create-trading-floor/) | Create: Trading Floor | `trading_floor` | 1.83M | Partial |
| 31 | [`create-liquid-fuel/`](create-liquid-fuel/) | Create: Liquid Fuel | `createliquidfuel` | 1.83M | Partial |
| 32 | [`create-radars/`](create-radars/) | Create: Radars | `create_radar` | 1.82M | Not porting: licence |
| 33 | [`create-structures-arise/`](create-structures-arise/) | Create: Structures Arise | `create_structures_arise` | 1.71M | Partial |
| 34 | [`create-extended-cogwheels/`](create-extended-cogwheels/) | Create: Extended Cogwheels | `extendedgears` | 1.67M | Partial |
| 35 | [`create-numismatics/`](create-numismatics/) | Create: Numismatics | `numismatics` | 1.56M | Partial |
| 36 | [`create-factory/`](create-factory/) | Create: Factory | `create_factory` | 1.46M | Partial |
| 37 | [`create-copper-and-zinc/`](create-copper-and-zinc/) | Create: Copper & Zinc | `create_copper_and_zinc` | 1.45M | Partial |
| 38 | [`create-tweaked-controllers/`](create-tweaked-controllers/) | Create: Tweaked Controllers | `create_tweaked_controllers` | 1.44M | Partial |
| 39 | [`create-ultimate-factory/`](create-ultimate-factory/) | Create: Ultimate Factory | `create_ultimate_factory` | 1.44M | Partial |
| 40 | [`create-let-the-adventure-begin/`](create-let-the-adventure-begin/) | Create: Let The Adventure Begin | `create_ltab` | 1.43M | Scaffolded |
| 41 | [`create-power-grid/`](create-power-grid/) | Create: Power Grid | `powergrid` | 1.36M | Partial |
| 42 | [`create-hypertubes/`](create-hypertubes/) | Create: Hypertubes | `create_hypertube` | 1.34M | Partial |
| 43 | [`create-alloyed/`](create-alloyed/) | Alloyed | `alloyed` | 1.33M | Partial |
| 44 | [`create-nuclear/`](create-nuclear/) | Create Nuclear | `createnuclear` | 1.21M | Partial |
| 45 | [`create-crystal-clear/`](create-crystal-clear/) | Create: Crystal Clear | `crystal_clear` | 1.18M | Partial |
| 46 | [`create-food/`](create-food/) | Create: Food | `createfood` | 1.16M | Partial |
| 47 | [`create-blocks-and-bogies/`](create-blocks-and-bogies/) | Create: Blocks & Bogies | `create_bb` | 1.12M | Partial |
| 48 | [`create-prismatic-shine/`](create-prismatic-shine/) | Create: Prismatic Shine | `createprism` | 1.11M | Partial |
| 49 | [`create-escalated/`](create-escalated/) | Create: Escalated | `escalated` | 1.10M | Partial |
| 50 | [`create-extended-wrenches/`](create-extended-wrenches/) | Create: Extended Wrenches | `extendedwrenches` | 1.09M | Partial |

### Ranks 51–100: not yet started

These have no port in this repo. The "needs" rows wait on a base mod, and nothing is started for them. Ranks 52, 53
and 60 were in this list; they are ported and listed under [Farmer's Delight base port and its
addons](#farmers-delight-base-port-and-its-addons).

| Rank | Addon (Modrinth slug) | Licence | Modrinth downloads | Status |
|---:|---|---|---:|---|
| 51 | Create Aeronautics (`create-aeronautics`) | LicenseRef-Simulated-Project-License | 10,010,279 | Not started: needs Sable |
| 54 | Rechiseled: Create (`rechiseled-create`) | All Rights Reserved | 3,069,322 | Not started: needs Rechiseled |
| 55 | Create Contraption Terminals (`create-contraption-terminals`) | MIT | 2,815,916 | Not started: needs Tom's Simple Storage |
| 56 | Clockwork (`create-clockwork`) | Apache-2.0 | 2,236,869 | Not started: needs Valkyrien Skies 2 |
| 57 | KubeJS Create (`kubejs-create`) | LGPL-3.0-only | 2,181,009 | Not started: needs KubeJS |
| 58 | Create Questing (`create-questing`) | CC-BY-SA-4.0 | 1,608,515 | Not started: needs FTB Quests |
| 59 | Create Ultimine (`create-ultimine`) | GPL-3.0-only | 1,602,499 | Not started: needs FTB Ultimine |
| 61 | Create: Compatible Storage (`create-compatible-storage`) | GPL-3.0-or-later | 1,200,435 | Not started |
| 62 | Create Propulsion: Simulated (`create-propulsion-simulated`) | LicenseRef-GPL-3.0-and-CC-BY-NC-SA-4.0 | 1,190,402 | Not started: needs Sable and Create Aeronautics |
| 63 | Sophisticated Backpacks Create Integration (`sophisticated-backpacks-create-integration`) | All Rights Reserved | 1,110,902 | Not started: needs Sophisticated Backpacks |
| 64 | Create: Ballast (`create-ballast`) | All Rights Reserved | 1,103,104 | Not started |
| 65 | Create: Interactive (`interactive`) | All Rights Reserved | 1,103,032 | Not started: needs Valkyrien Skies 2 |
| 66 | Create: Bitterballen (`create-bitterballen`) | MIT | 1,096,070 | Not started |
| 67 | Create: Vibrant Vaults (`create-vibrant-vaults`) | MIT | 1,052,837 | Not started |
| 68 | Create: Components and Additions (`create-ca`) | LGPL-3.0-or-later | 1,047,331 | Not started |
| 69 | Create Sifting (`create-sifting`) | LGPL-3.0-only | 1,035,235 | Not started |
| 70 | Create: High Pressure (`create-high-pressure`) | MIT | 1,004,207 | Not started |
| 71 | Create: Shuffle Filter (`create-shuffle-filter`) | MIT | 1,003,134 | Not started |
| 72 | Copycats+ aeronautics weight (`copycats-plus-aeronautics-weight`) | MIT | 992,603 | Not started: needs Sable |
| 73 | Create: Storage [Neo/Forge] (`create-storage-neo-forge`) | GPL-3.0-or-later | 990,773 | Not started |
| 74 | Create: Trimmed (`create-trimmed`) | MIT | 989,693 | Not started |
| 75 | Create: Cardboarded Conveynience (`create-cardboarded-conveynience`) | MIT | 981,251 | Not started |
| 76 | Create: Ender Transmission (`create-ender-transmission`) | All Rights Reserved | 961,585 | Not started |
| 77 | Create Mechanical Extruder (`create-mechanical-extruder`) | LGPL-3.0-only | 955,338 | Not started |
| 78 | Create Mechanical Spawner (`create-mechanical-spawner`) | LGPL-3.0-only | 955,257 | Not started |
| 79 | Create More: Parallel Pipes (`create-more-parallel-pipes`) | Lambda License | 936,370 | Not porting: licence |
| 80 | CTOV - Create: Structures (`ctov-create-structures`) | CC-BY-NC-ND-4.0 | 919,617 | Not started: needs CTOV |
| 81 | MaidUseHandCrank (`maidusehandcrank`) | MIT | 917,596 | Not started: needs Touhou Little Maid |
| 82 | Create Cobblestone (`create-cobblestone`) | CC0-1.0 | 897,777 | Not started |
| 83 | Create Compressed (`create-compressed`) | All Rights Reserved | 886,840 | Not porting: licence |
| 84 | Create: Aeroworks (`create-aeroworks`) | LicenseRef-Create-Aeroworks-License | 873,478 | Not started: needs Sable |
| 85 | Create: Garnished (`create-garnished`) | MIT | 869,240 | Not started |
| 86 | Sophisticated Storage Create Integration (`sophisticated-storage-create-integration`) | All Rights Reserved | 857,398 | Not started: needs Sophisticated Storage |
| 87 | Create: Molten Vents (`create-molten-vents`) | MIT | 852,640 | Not started |
| 88 | Create Big Cannons: Advanced Technologies (`create-big-cannons-advanced-technologies`) | MIT | 820,921 | Not started |
| 89 | CC:C Bridge (`cccbridge`) | Apache-2.0 | 812,199 | Not started: needs CC: Tweaked |
| 90 | Carry On + Create Aeronautics Compat (`carryon-aeronautics-compat`) | MIT | 776,782 | Not started: needs Create Aeronautics and Carry On |
| 91 | Create: Easy Structures (`create-easy-structures`) | All Rights Reserved | 769,864 | Not started |
| 92 | Create Confectionery (`create-confectionery`) | MIT | 755,103 | Not started |
| 93 | CBC: Compact Mount (`cbc-compact-mount`) | MIT | 718,795 | Not started |
| 94 | Create: Sound of Steam (`create-sound-of-steam`) | MIT | 714,224 | Not started |
| 95 | Create: Estrogen (`create-estrogen`) | LGPL-3.0-only | 701,753 | Not started: needs Estrogen |
| 96 | Create: Mobile Packages (`create-mobile-packages`) | MIT | 696,043 | Not started |
| 97 | Create Aeronautics: Encased Fluid Pipes (`create-aeronautics-encased-fluid-pipes`) | MIT | 688,125 | Not started: needs Create Aeronautics |
| 98 | Create Deep Seas [BETA] (`create-deep-seas`) | All Rights Reserved | 680,248 | Not started: needs Sable |
| 99 | Create: Curios Jetpack & Backtank (`create-curios-jetpack`) | All Rights Reserved | 660,399 | Not started |
| 100 | Create: Aquatic Ambitions (`create-aquatic-ambitions`) | MIT | 657,966 | Not started |

## Farmer's Delight base port and its addons

[`farmersdelight-sunrise/`](farmersdelight-sunrise/) is the base mod the food addons build on: a native port of
Farmer's Delight Refabricated 3.6.31 (Minecraft 26.3), version `3.6.31-sunrise.2`, pinned to the same Sunrise SDK
`814d486a73389a36d02a4e5b1e04e43edd13a439` as the Create ports. FD's code and assets are MIT, so the port carries its
assets and its 45 translations; see its [README](farmersdelight-sunrise/README.md), `NOTICE` and
`LICENSE-farmersdelight`. Its `PROGRESS.md` is the port's append-only log.

| Directory | Addon | Mod ID | Modrinth downloads | Status |
|---|---|---|---:|---|
| [`farmersdelight-sunrise/`](farmersdelight-sunrise/) | Farmer's Delight (base) | `ported_farmersdelight` | — | Ported: 3.6.31 |
| [`create-slice-and-dice/`](create-slice-and-dice/) | Create: Slice & Dice (#52) | `sliceanddice` | 8,212,283 | Partial |
| [`create-central-kitchen/`](create-central-kitchen/) | Create: Central Kitchen (#53) | `create_central_kitchen` | 5,852,967 | Partial |
| [`delightful-creators/`](delightful-creators/) | Delightful Creators (#60) | `delightfulcreators` | 1,414,040 | Partial |
| [`create-some-assembly-required/`](create-some-assembly-required/) | Create: Some Assembly Required | `someassemblyrequired` | 567,412 | Partial |
| [`create-ratatouille/`](create-ratatouille/) | Create: Ratatouille | `ratatouille` | 475,821 | Partial |

Each addon declares `ported_farmersdelight = "=3.6.31-sunrise.2"` and needs both bases to check:
`cargo sunrise-mod check --with ../farmersdelight-sunrise --with /path/to/create-sunrise/create`.

## Nearly done

Partial ports whose README names what is in and what is left. These are the furthest along; none is Functional yet.

- **Pattern Schematics (#27)**: items, their recipes and tooltips work; the repeating print does not yet; loaded in a client on 2026-12-22, not tried further.
- **Liquid Fuel (#31)**: the burner's liquid tank and data map work; turning the liquid into burn time and heat needs a way to change Create's own blaze burner, which `create::api` doesn't have.
- **Structures Arise (#33)**: converted worldgen data and the config are in; loaded in a client on 2026-12-22, its structures not looked for; structure NBT comes from the player's own jar.
- **Tweaked Controllers (#38)**: run in a client on 2026-12-10 for the lectern and frequency-menu checks listed in its README.
- **Alloyed (#43)**: run in a client on 2026-12-10 (create-sunrise `main`) for the items listed in its README.
- **Crystal Clear (#45)**: run in a single-player client on 2026-12-10: content loads, blocks place, encase and turn, scaffolding, loot and recipes load.

## Status

On 2026-12-22, 49 ports and the Farmer's Delight port ran together in one client (create-sunrise 0.2.6, single player): the world opens and each of their 7,250
blocks can be placed. Each README says what else was tried. Left out: Big Cannons and Structures
(not working), Let the Adventure Begin (scaffolded), and TFMG, Misc & Things and Radars (not ported).

**Status.** *Functional*: run in a client, and what a player does with it in a world works as upstream's does. What is left is in its README, and is only cosmetic (connected textures, advancements), optional compat with other mods, or behaviour on moving contraptions, which waits on `create::api` PR9a. Create Deco, Bells & Whistles, Interiors and Oxidized are Functional (2026-12-09). Create Utilities, Create Encased, Design n' Decor and New Age have also been run in a client, and Enchantment Industry and Crafts & Additions loaded in one; they are Partial. The others haven't been run yet. *Partial*: some of its features work. *Simplified*: a small stand-in for the
feature. *Decorative*: building blocks that work as blocks. *Not working*: don't install it.
- **Nearly done:** Partial, with its remaining gaps named (see above).
- **Not started:** no code yet. "needs X" means it waits on base mod X.
- **Not porting: licence:** the licence forbids a port, or the port is blocked until the authors approve it.

## Asset Policy

Original Java mod jars' textures, models, sounds, and localization files are **never copied into this repository**. Each port references its upstream jar via `[[jar]]` in `sunrise-mod.toml` (verified by SHA-512): the player brings that jar, and Sunrise loads its assets/data passively underneath the Sunrise port's declarations and native Rust code.

Recipes, loot tables and other data converted from a jar are committed only when upstream's licence allows it. When upstream is All Rights Reserved, or its licence statements disagree, the port carries no upstream material at all, converted or not, and only the `[[jar]]` reference. Mods whose licence forbids ports or derivatives are not ported.


## What works across ports

- **Items (`ITEMS`):** Create's funnels, chutes and arms interoperate with the rolling mill (#2), autocannon ammo container (#4), shipping containers (#5), item silos (#6), bulk fermenter (#7), mechanical grindstone (#8), item energisers & reactor fuel acceptor (#9), storage containers (#11), smart hopper & hydraulic press (#16), drilling machine & fluid extractor (#17), and void chest (#24).
- **Fluids (`FLUIDS`):** Since `create-sunrise` `6.0.11-0.2.0`, Create's pumps and pipes reach addon `ModFluidTanks` on fuel tanks (#1), liquid blaze burner (#2), fluid vessels (#6), diesel engines / burners / oil barrels / canisters / distillation tanks / pumpjack heads (#7), all Enchantment Industry XP machines (#8), Dragons Plus fluid hatch & fragile tanks (#15), fluid hatch (#16), fluid extractor (#17), encased fluid tanks (#22), and cross-dimension void tanks (#24).
- **Energy (`ENERGY`):** Stock Sunrise energy buffers are exposed by Crafts & Additions (#2), New Age (#9), and Create Utilities' void battery (#24).
- **Kinetics (`create::api::kinetics`, #815 and #816):** Addon motors, engines, hand cranks, kinetic batteries, void motors, gearboxes, clutches, gearshifts, shafts, cogwheels, and stress-drawing machines join Create's kinetic networks directly across #1, #2, #3, #4, #6, #7, #8, #9, #11, #13, #16, #17, #18, #21, #22, and #24.
- **Kinetics on the client (#817):** Goggles and stressometers read addon kinetic blocks, overstressed ones smoke, and their turning parts are drawn as upstream draws them in every port above.
- **Blocks acting as Create's (`create::api::blocks::acts_as`, #818):** Addon shafts, cogwheels, encased forms, gearboxes, clutches and gearshifts whose upstream classes extend Create's take Create's own rules, drawing and contraption handling: 95 blocks in Encased (#22) and the 132 cogwheels of Design n' Decor (#11). Copycats+'s shaft and cogwheels keep their own material drawing through the alias options (#1076); Connected's inverted clutch and gearshift can't use it yet (see its README).
- **`create::api` progress:** through #1112 (kinetic reads #815, kinetic parts #816, client drawing #817, `acts_as` #818, railway reads #829, PR4a kinetic machines #831, PR2a per-face ratios and chain drives #832, belt/depot processing #833, boiler heaters #837, PR4a fluids #949, spouts and item drains #989, hose pulleys #993 with tests/docs #998, depots #999, belts #1000, deployers, saws, rollers, encased fans and crushing wheels #1003, chain conveyors, display boards and portable interfaces #1004, item vaults and fluid tanks #1006, steam engines, whistles and blaze burners #1018, extra kinetic connections #1039, belt/depot processing from below #1047, arm interaction points #1055, addon behaviours on moving contraptions #1061, fan processing types #1068, exact spin phase and alias options #1076, the boiler heat query #1077, goggles predicates and tooltip lines #1078, Redstone Link participants #1079, addon basin recipe types and basin processing #1089, spouting targets #1095, addon belt casings #1112, girders and brackets #1146, rope pulleys #1152, schedule entries #1158, wrenches #1179, encased piston poles #1186, display links #1196, filters #1200, schematic requirements #1206, spouting into basins #1210, basin contents and recipe predicates #1211, schedule conditions #1223, track edge points #1229, bogeys #1241, track materials #1268, scroll settings #1283, and item filling #1287) merged and used by the ports; non-API #830, #834, #835, #836, #947, #978, #996, #1027 and the train, logistics and contraption fixes up to #1087 merged too. Still to come: PR9b carried kinetic parts, air current sources (#1318, in review), mounted interfaces, presses over addon basins, and the smaller topics in the #814 queue. See [`docs/create-addon-api-roadmap.md`](docs/create-addon-api-roadmap.md) for the queue and [`docs/blocker-tier-list.md`](docs/blocker-tier-list.md) for the importance ranking behind it. Each port's README lists what works and what doesn't.


## Checking & Building an Addon

Each ported addon can be verified with `cargo sunrise-mod`, against a create-sunrise checkout of `main` (the
Farmer's Delight addons also need `--with farmersdelight-sunrise`):

```sh
cd <addon-dir>
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
```

The five Farmer's Delight addons also need the base port in this repo:

```sh
cd create-slice-and-dice
cargo sunrise-mod check --with ../farmersdelight-sunrise --with /path/to/create-sunrise/create
```


## Shared code and data

A mod's crate can't depend on a path outside its folder, so the ports hold copies of `shared/*.rs`. Edit them there, then run
`python3 tools/sync_shared.py` (`--check` only compares). Some ports have changed their copy or their `placed_blocks.txt` on purpose, and
running it without `--check` overwrites those: look at the diff. `tools/upgrade-jar-data` converts an older jar's recipes and loot
tables to 26.3; rerunning it overwrites them.

`tools/run-in-client.sh WORLD PORT_DIR...` builds create-sunrise (`CREATE_DIR`) and the ports into a launcher profile and starts
a real client on a private display for `sunrise-ctl` to drive (`tools/run-in-client.sh ctl ...`); its header has the setup.
Some failures only show there: a block JSON declaring its template's property stops the game loading. So does a part attached
twice, which each port's `the_registration_is_not_refused` test catches.
`python3 tools/check_block_states.py` reads the block files of every port for the first kind, for shapes with unknown or missing
states and for tags in the wrong folder, without starting a game.


## Licence

The code here is GPL-3.0-or-later ([LICENSE](LICENSE)). A port of a GPL, LGPL or AGPL mod keeps that mod's licence. What was
converted from a permissively licensed mod keeps its terms, in the port's own `LICENSE`. Each port's README and manifest say
which apply. The Farmer's Delight port in [`farmersdelight-sunrise/`](farmersdelight-sunrise/) is MIT, code and assets; its
`NOTICE`, `LICENSE-farmersdelight` and `LICENSE-fabric-api` carry upstream's terms.
