# `create::api`: the order of the PRs

Drafted by an agent for the Sunrise-Mods addon ports. Last audited on 2026-12-18 against the ports' READMEs
(including the #26-#50 and Farmer's Delight ports), create-sunrise's code on main after #1140, and the roadmap
comment on [#814](https://github.com/OlaHulleberg/create-sunrise/issues/814), updated the same day. The #814
comment is the authoritative tracker; this file is the longer version and may lag it. The importance ranking
behind the order (weighted by how many mods wait and how prominent they are) is in
[`docs/blocker-tier-list.md`](blocker-tier-list.md); where the two disagree it is size, not importance, that
moves an item down this queue (see the note at the end).

The maintainer's terms on #814: keep `create::api` to what a port needs today, one area at a time, each PR
opened after the one before it merges. The order follows how many ports wait on each piece, how prominent
those ports are, and how large the piece is.

## Done

| PR | What | Ports it serves |
|---|---|---|
| #815 (PR1) | Kinetic reads (`kinetics::speed`, `stress`, `client::*`) | Every port that read a shaft's speed from NBT |
| #816 (PR2) | Other mods' blocks as kinetic parts (`register_part`, `refresh`) | New Age, Crafts & Additions, Diesel Generators, Connected, Utilities, Power Loader, Design n' Decor, Dreams & Desires, Encased, Jetpack, Big Cannons, Ore Excavation, Enchantment Industry |
| #817 (PR3) | Kinetic parts on the client: drawing, goggles, effects | Every port above, visually |
| #818 (PR4) | Blocks acting as Create's (`blocks::acts_as`): shafts, cogwheels, their encased forms, gearboxes, clutches, gearshifts | Encased, Copycats+, Extended Cogwheels, Design n' Decor |
| [#829](https://github.com/OlaHulleberg/create-sunrise/pull/829) (PR10a) | Railway reads (`trains::stations`, `trains`), and `Schedule::waited` so a departure countdown survives a reload | Railways Navigator |
| [#830](https://github.com/OlaHulleberg/create-sunrise/pull/830) (not API) | A conductor is required to run a schedule and drive each way | Trains |
| [#831](https://github.com/OlaHulleberg/create-sunrise/pull/831) (PR4a, first family) | `acts_as` for the press, mixer, drill, harvester and plough; an alias without slots keeps its own `Items` | Encased, Design n' Decor |
| [#832](https://github.com/OlaHulleberg/create-sunrise/pull/832) (PR2a) | Per-face ratios (`Rotation::Faces`) and chain drives (`KineticPart::with_chain`) | Connected, Encased |
| [#833](https://github.com/OlaHulleberg/create-sunrise/pull/833) | Belt/depot processing for other mods' machines (`create::api::processing`: `register_belt_processing`, `Process::{Pass,Hold,Remove,Convert}`) | New Age, Enchantment Industry, Slice & Dice, Ratatouille, Delightful Creators |
| [#834](https://github.com/OlaHulleberg/create-sunrise/pull/834) (not API) | A noOcclusion block hides no face of its neighbour; the block under a track shows between its ties | Every block with a `noOcclusion` declaration |
| [#835](https://github.com/OlaHulleberg/create-sunrise/pull/835) (not API) | Any block's blaze property heats a basin, not only Create's burner | Crafts & Additions |
| [#836](https://github.com/OlaHulleberg/create-sunrise/pull/836) (not API) | A boiler reads its heat when Create does: from `updateShape` below the tank, and never on load | Boilers in every port |
| [#837](https://github.com/OlaHulleberg/create-sunrise/pull/837) (PR7) | Boiler heaters for other mods' blocks (`create::api::boiler`: `register_heater`, `blaze_burner`) | Crafts & Additions, Power Grid, Central Kitchen |
| [#947](https://github.com/OlaHulleberg/create-sunrise/pull/947) (not API) | Held keys drive a train: W/S at the controls and a linked controller's buttons (merged 2026-12-14) | Trains |
| [#949](https://github.com/OlaHulleberg/create-sunrise/pull/949) (PR4a, fluids family) | `acts_as` for Create's fluid pipes (plain, encased, glass and smart), pump and valve | Encased, Copycats+, Bits 'n' Bobs |
| [#978](https://github.com/OlaHulleberg/create-sunrise/pull/978) (not API) | Backtanks come from `#create:pressurized_air_sources`, not only Create's two | Jetpack, Create Goggles |
| [#989](https://github.com/OlaHulleberg/create-sunrise/pull/989) (PR4a) | `acts_as` for Create's spout and item drain | Encased, Bits 'n' Bobs |
| [#993](https://github.com/OlaHulleberg/create-sunrise/pull/993) (PR4a; tests/docs follow-up [#998](https://github.com/OlaHulleberg/create-sunrise/pull/998)) | `acts_as` for Create's hose pulley | Encased |
| [#996](https://github.com/OlaHulleberg/create-sunrise/pull/996) (not API) | Items stay on a moving elevator's floor | Contraptions |
| [#999](https://github.com/OlaHulleberg/create-sunrise/pull/999) (PR4a) | `acts_as` for Create's depot (the standard nine slots; not a custom trading depot) | Encased, Design n' Decor |
| [#1000](https://github.com/OlaHulleberg/create-sunrise/pull/1000) (PR4a) | `acts_as` for Create's belt (a whole opted-in chain, aliases included) | Encased, Design n' Decor, Alloyed |
| [#1003](https://github.com/OlaHulleberg/create-sunrise/pull/1003) (PR4a) | `acts_as` for Create's deployer, mechanical saw, roller, encased fan and crushing wheel | Encased, Design n' Decor |
| [#1004](https://github.com/OlaHulleberg/create-sunrise/pull/1004) (PR4a) | `acts_as` for Create's chain conveyor, display board and portable fluid/storage interfaces | Encased, Design n' Decor, Copycats+ |
| [#1006](https://github.com/OlaHulleberg/create-sunrise/pull/1006) (PR4a) | `acts_as` for Create's item vault and fluid tank | Encased, Design n' Decor, Bits 'n' Bobs |
| [#1018](https://github.com/OlaHulleberg/create-sunrise/pull/1018) (PR4a, last slice) | `acts_as` for Create's steam engine, steam whistle and blaze burner (not the lit burner, whistle extensions, custom fuel rules or new heaters; the millstone and crushing wheel controller were out of scope) | Encased |
| [#1027](https://github.com/OlaHulleberg/create-sunrise/pull/1027) (not API) | Goggles on stacked tanks, comparators at vaults, blocked gantry carriages and chain particles | Contraptions, tanks, vaults |
| [#1039](https://github.com/OlaHulleberg/create-sunrise/pull/1039) (PR2b) | Extra kinetic connections for addon blocks: propagation links and connection forwarding | Connected (Cross Connector), Bits 'n' Bobs, Escalated |
| [#1047](https://github.com/OlaHulleberg/create-sunrise/pull/1047) | Belt and depot processing from below | Enchantment Industry |
| [#1055](https://github.com/OlaHulleberg/create-sunrise/pull/1055) | Mechanical arm interaction points for addon blocks | Central Kitchen, Slice & Dice |
| [#1061](https://github.com/OlaHulleberg/create-sunrise/pull/1061) (PR9a) | Addon blocks on moving contraptions | Interiors, Bells & Whistles, Utilities, Encased, Copycats+, Railways Navigator, Power Loader |
| [#1068](https://github.com/OlaHulleberg/create-sunrise/pull/1068) (PR6) | Fan processing types for other mods | Dragons Plus, Dreams & Desires, Nuclear, Power Grid |
| [#1076](https://github.com/OlaHulleberg/create-sunrise/pull/1076) (PR3a) | Exact spin phase, per-alias renderer and replacement options | Copycats+, Encased |
| [#1077](https://github.com/OlaHulleberg/create-sunrise/pull/1077) | Boiler heat query: read a block's heat without a boiler | Central Kitchen, Ratatouille |
| [#1078](https://github.com/OlaHulleberg/create-sunrise/pull/1078) | Goggles wearing predicates and items, and addon goggle tooltips | Create Goggles, Trading Floor, Factory, Hypertubes, Numismatics, Power Grid, Ratatouille, Slice & Dice |
| [#1079](https://github.com/OlaHulleberg/create-sunrise/pull/1079) | Redstone Link participants for addon blocks | Connected, Tweaked Controllers |
| [#1089](https://github.com/OlaHulleberg/create-sunrise/pull/1089) | Addon basin recipe types and basin processing | Diesel Generators, Slice & Dice, Delightful Creators, Ratatouille, Some Assembly Required, Factory, Encased |
| [#1095](https://github.com/OlaHulleberg/create-sunrise/pull/1095) | Addon spouting targets for blocks and block entities | Diesel Generators, Some Assembly Required |
| [#1112](https://github.com/OlaHulleberg/create-sunrise/pull/1112) | Addon belt casings on Create's belt | Alloyed |
| [#1135](https://github.com/OlaHulleberg/create-sunrise/pull/1135) | Copy a source stack's components in mechanical crafting | Jetpack |

## In review

None API: [#1141](https://github.com/OlaHulleberg/create-sunrise/pull/1141) (a bearing-carried parts test, item 11) and [#1133](https://github.com/OlaHulleberg/create-sunrise/pull/1133) (a belt click-count fix) are open.

Train bugs found while testing #830 (not API). Both diverge from Create on Java:
- The block under a track is see-through from above, between the ties: **fixed by #834** (`track.json` now says
  `occludes: false`).
- Holding W or S at a train's controls does nothing, and a linked controller's buttons send nothing: **fixed by
  #947** (merged 2026-12-14). The port cancelled the press in `key_mapping_pre`, and a cancelled press reads as
  not held on Sunrise `814d486`; Create cancels no key event (`ControlsHandler`).

## Next, in order

| Item | Plan | What | Ports waiting | Size |
|---|---|---|---|---|
| 11 | PR9b | Contraption-mounted kinetics: multi-interface blocks, contraption weight stress, a real bearing controller | Big Cannons (#4), Crafts & Additions (#2); Copycats+ and Encased parts keeping working while mounted | Large, design note first |
| 12 | PR8 | Display link targets, and sources for addon blocks | Railways Navigator (#25), Trading Floor (#30); also Nuclear, Power Grid, Slice & Dice sources and Bits 'n' Bobs' nixie text | Medium |
| 13 | Filter and settings API | Create's item filtering (`FilterItem` lists and attributes) and the settings widgets addons reuse (`ScrollValueBehaviour`, `ValueBoxTransform`) | Numismatics (#35), Trading Floor (#30), Structures (#14), Ore Excavation (#17); also Food's cloth filters | Small to medium |
| 14 | Schematics API | Registering what an addon block or item requires of a schematic, and applying a pattern schematic to connected blocks on a contraption | Pattern Schematics (#27, its whole point), Tweaked Controllers (#38, schematic requirement) | Medium |
| 15 | Wrench behaviour API | An addon item behaving as Create's wrench: turning, dismantling, picking up blocks, the radial menu | Extended Wrenches (#50), Hypertubes (#42) | Small |
| 16 | More block internals | Chain pulley and rope machinery, girder and bracket connection behaviour, piston extension poles, belt cover models and stored casings | Bits 'n' Bobs (#26), Alloyed (#43) | Medium, design note first |
| 17 | PR10 | Trains, later rounds: schedule entries, then edge points, bogeys and track; each round needs a design note first, the first starting now | Steam 'n' Rails (#1), Railways Navigator (#25), Blocks & Bogies (#47) | Large each |

Items 13-16 carry ports beyond the top-50 audit behind the #814 comment (the Farmer's Delight addons and
#26-#50); the tier list in [`docs/blocker-tier-list.md`](blocker-tier-list.md) has the full weights. Item numbers
identify topics, as on #814, not a sequence: the merged items keep their numbers in the comment.

## Design notes to write now

They run in parallel with the queue; each implementation still waits its turn.

- PR10's first rounds (schedule entries and conditions), which is what #1 and #25 need.
- Component-copying mechanical crafting results (Jetpack #13): the crafter today keeps only an item id and a count.
- Blaze-burner upgrade (Dragons Plus #15, Enchantment Industry #8): check in game first whether the smithing recipes
  already apply; it largely overlaps PR7 and PR4a.
- Splitting basin/press from spout casting.

## Fixes in create-sunrise, not API

- None open: basin heat merged as #835, backtanks by `#create:pressurized_air_sources` merged as #978.

## Blockers not on the #814 queue

Gaps the ports hit in the 2026-12-17 adoption round that the #814 roadmap does not list yet
(bead `dop` and its children record the work; the #814 comment lists them too, without queue numbers):

- **Air current sources.** No API lets a mod's own fan block run Create's `AirCurrent`: Power
  Grid's electric fan is driven by current, not a shaft, and Ratatouille's spreader rides a fan.
  Acting as Create's encased fan would take shaft speed instead. Bead filed 2026-12-17.
- **Fan catalyst air-flow direction.** The catalyst a `FanProcessingType` receives carries no
  flow direction, so Dragons Plus's dragon heads cannot count as ending catalysts (upstream
  requires the head to face the flow).
- **Goggles overlay icon and un-gated hovering information.** `create::api::goggles` offers
  goggle-gated tooltip lines only. Numismatics' depositors, salepoint and vendor use
  `IHaveHoveringInformation` (shown without goggles) and the salepoint sets its own overlay
  icon, so registering there would hide the lines from players without goggles.
- **Mounted wireless interfaces and menus.** Utilities' void blocks would need mounted item,
  energy, fluid and kinetic interfaces (and a menu); mounted storage alone would take items
  from the chest's shared pool.
- **Exact arm interaction offset.** `create::api::arms` offers the centre or the top face, not
  an arbitrary offset; Central Kitchen's cutting board and skillet claw aims 1/16 above the
  bottom.
- **Press over an addon's basin-like block.** `create::api::basin` answers only for a real
  `create:basin`, and exposes no press cycle, no way to start the press over another block and
  no way to clear its basin link; Ratatouille's Squeeze Basin needs all three. It also drops
  non-standard recipe fields and has no per-recipe check, so Diesel Generators' mold
  requirement can't be enforced (registering its type would run mold-less recipes that
  differ only by mold).
- **Basin slot access for addon machines.** `create::api::basin` runs only recipes it has
  loaded in Create's JSON shape and gives no access to a basin's inventory, so Delightful
  Creators converts Farmer's Delight cutting recipes into a basin type at data load (its own
  documented design call) instead of reading the basin's slots as upstream does.
- **Spouting on Create's own basin**: `create::api::spouting` refuses `create:` targets, and
  the basin API can't be filled from a spout (Diesel Generators' casting).
- **Spout filling of items on a belt or depot**, and **belt/depot pressing that accepts addon
  recipes matching an item by its contents**: Some Assembly Required's sandwich spouting and
  pressing recipes. `addon-spouting.md` says item filling stays Create's own, and the basin
  press API is for a basin.
- **Gamepad and joystick input** (an SDK gap, not `create::api`): Tweaked Controllers' server
  side is done, but nothing can send controller input, the controller's main input.

## Waiting for a port to ask

- Kinetic parts declared as data (every kinetic port already calls `register_part` in code).
- A machine hum (`tickAudio`).

Display sources, goggle lines, the spin phase offset and burner feeding are now asked for: they are in the
queue above.

## Not checked yet

- Nothing local: the #26-#50 ports and the Farmer's Delight addons were audited for the 2026-12-15 update; the
  per-blocker weights and every remaining gap are in [`docs/blocker-tier-list.md`](blocker-tier-list.md).

Each PR follows #815 to #817: engine and glue unit tests, a probe mod run in game on the pinned build (single
player and a dedicated server), a timing of the hot paths it touches against main, and its first consumer port
updated in Sunrise-Mods.
