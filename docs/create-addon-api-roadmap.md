# `create::api`: the order of the PRs

Drafted by an agent for the Sunrise-Mods addon ports. Last audited on 2026-12-30 against the ports' READMEs
(including the #26-#50 and Farmer's Delight ports), create-sunrise's code on main after #1641 (includes 0.2.13,
#1634), and the roadmap comment on [#814](https://github.com/OlaHulleberg/create-sunrise/issues/814), updated the
same day. The #814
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
| [#1146](https://github.com/OlaHulleberg/create-sunrise/pull/1146) | Addon girder families and brackets | Bits 'n' Bobs, Alloyed |
| [#1152](https://github.com/OlaHulleberg/create-sunrise/pull/1152) | Addon rope pulley families | Bits 'n' Bobs |
| [#1158](https://github.com/OlaHulleberg/create-sunrise/pull/1158) (PR10, first slice) | Safe schedules, TrainKey and detailed schedule reads | Steam 'n' Rails, Railways Navigator |
| [#1179](https://github.com/OlaHulleberg/create-sunrise/pull/1179) | Addon wrench items | Extended Wrenches, Hypertubes |
| [#1186](https://github.com/OlaHulleberg/create-sunrise/pull/1186) | Encased piston extension poles | Bits n' Bobs |
| [#1196](https://github.com/OlaHulleberg/create-sunrise/pull/1196) (PR8) | Display link targets and sources for addon blocks | Railways Navigator, Trading Floor, Nuclear, Power Grid, Bits 'n' Bobs |
| [#1200](https://github.com/OlaHulleberg/create-sunrise/pull/1200) | Evaluate Create's filter stacks (`create::api::filter`) | Numismatics, Trading Floor, Structures, Ore Excavation |
| [#1206](https://github.com/OlaHulleberg/create-sunrise/pull/1206) | Register schematic item requirements for addon blocks | Tweaked Controllers, Prismatic Shine, Power Grid |
| [#1210](https://github.com/OlaHulleberg/create-sunrise/pull/1210) | Spout into Create's basin from addon behaviours | Diesel Generators |
| [#1211](https://github.com/OlaHulleberg/create-sunrise/pull/1211) | Basin contents, recipe JSON and recipe predicates | Ratatouille, Delightful Creators, Diesel Generators |
| [#1223](https://github.com/OlaHulleberg/create-sunrise/pull/1223) (PR10) | Register addon schedule wait conditions | Railways Navigator, Steam 'n' Rails |
| [#1229](https://github.com/OlaHulleberg/create-sunrise/pull/1229) (PR10) | Register addon railway edge points | Railways Navigator |
| [#1241](https://github.com/OlaHulleberg/create-sunrise/pull/1241) (PR10) | Register addon railway bogeys | Blocks & Bogies |
| [#1268](https://github.com/OlaHulleberg/create-sunrise/pull/1268) (PR10) | Register addon railway track materials | Blocks & Bogies, Steam 'n' Rails |
| [#1283](https://github.com/OlaHulleberg/create-sunrise/pull/1283) | Register addon scroll-value settings widgets | Numismatics, Power Grid |
| [#1287](https://github.com/OlaHulleberg/create-sunrise/pull/1287) | Dynamic item filling for spouts (`register_item_filling`) | Some Assembly Required |
| [#1318](https://github.com/OlaHulleberg/create-sunrise/pull/1318) | Air current sources and catalyst direction | Power Grid, Ratatouille, Dragons Plus |
| [#1335](https://github.com/OlaHulleberg/create-sunrise/pull/1335) | Un-gated hovering tooltips and custom overlay icons | Numismatics, Hypertubes |
| [#1368](https://github.com/OlaHulleberg/create-sunrise/pull/1368) | Explicit offset for addon arm interaction points | Central Kitchen |
| [#1379](https://github.com/OlaHulleberg/create-sunrise/pull/1379) | Read, start and clear mechanical press cycles for addon basins | Ratatouille |
| [#1382](https://github.com/OlaHulleberg/create-sunrise/pull/1382) | Addon train conductors with schedule clicks and state updates | Steam 'n' Rails |
| [#1384](https://github.com/OlaHulleberg/create-sunrise/pull/1384) | Addon mounted menus for moving containers | Utilities |
| [#1386](https://github.com/OlaHulleberg/create-sunrise/pull/1386) | Contraption item use, actor listing and deployer filters | Utilities, Interiors |
| [#1389](https://github.com/OlaHulleberg/create-sunrise/pull/1389) | Portable fuel tanks and docking interfaces; mounted fluid storage and interfaces | Steam 'n' Rails, Utilities |
| [#1396](https://github.com/OlaHulleberg/create-sunrise/pull/1396) | General contraption hinges for addon blocks | Interiors, Bells & Whistles |
| [#1402](https://github.com/OlaHulleberg/create-sunrise/pull/1402) | Addon recipe types, conversions and deployer search | Central Kitchen, Power Grid |
| [#1408](https://github.com/OlaHulleberg/create-sunrise/pull/1408) | Package unpacking handlers for addon blocks | Central Kitchen |
| [#1411](https://github.com/OlaHulleberg/create-sunrise/pull/1411) | Sequenced assembly for addon machines | Ratatouille, Slice & Dice, Extended Wrenches |
| [#1423](https://github.com/OlaHulleberg/create-sunrise/pull/1423) | Scroll settings on kinetic blocks (`register_part` + `register_scroll_value`) | Crafts & Additions, Connected, Diesel Generators, New Age, Dreams & Desires, Power Loader, Encased, Power Grid |
| [#1432](https://github.com/OlaHulleberg/create-sunrise/pull/1432) | Direct belt input for addon blocks (`register_belt_input`) | Enchantment Industry, Trading Floor |
| [#1434](https://github.com/OlaHulleberg/create-sunrise/pull/1434) | Filter slots for addon blocks (`register_filter_slot`) | Enchantment Industry, Dreams & Desires, Trading Floor |
| [#1438](https://github.com/OlaHulleberg/create-sunrise/pull/1438) | Display source modes, labels and progress bars | Crafts & Additions, Connected, Encased |
| [#1490](https://github.com/OlaHulleberg/create-sunrise/pull/1490) | Contraption actor hooks: stall, saved data, structure item/tank access and active area | Addon blocks working on moving structures |
| [#1491](https://github.com/OlaHulleberg/create-sunrise/pull/1491) | Read and change moving blocks; register sliding doors | Addon blocks on moving structures; doors on trains and elevators |
| [#1496](https://github.com/OlaHulleberg/create-sunrise/pull/1496) | Editor rows for addon schedule conditions | Railways Navigator, Steam 'n' Rails |
| [#1501](https://github.com/OlaHulleberg/create-sunrise/pull/1501) | Addon schedule instructions, with editor rows | Railways Navigator, Steam 'n' Rails |
| [#1509](https://github.com/OlaHulleberg/create-sunrise/pull/1509) | Addon schematic items that print repeated copies (`register_schematic_item`) | Pattern Schematics |
| [#1518](https://github.com/OlaHulleberg/create-sunrise/pull/1518) (follow-up [#1523](https://github.com/OlaHulleberg/create-sunrise/pull/1523)) | Addon-owned item storage on moving structures (`register_mounted_items`), `MovingInteraction::block_data`, and cart/clock/train stack fixes | Utilities, Slice & Dice |
| [#1520](https://github.com/OlaHulleberg/create-sunrise/pull/1520) (mostly not API) | `with_shift_step` on schedule inputs, stress tooltips on addon blocks acting as Create's, plus goggles/Shift/station fixes | Every port with aliased kinetic blocks or schedule inputs |
| [#1528](https://github.com/OlaHulleberg/create-sunrise/pull/1528) (follow-up [#1533](https://github.com/OlaHulleberg/create-sunrise/pull/1533)) | Draw addon blocks on moving structures (`MovementBehaviour.renderInContraption`) | Steam 'n' Rails, Framed, Copycats+ |
| [#1532](https://github.com/OlaHulleberg/create-sunrise/pull/1532) (mostly not API) | `register_mounted_dispense`, `register_always_active`, `register_dispenser_storage` and new `MovementContext` helpers; dispensers, droppers, funnels, basins and burners work on moving structures | Contraptions |
| [#1537](https://github.com/OlaHulleberg/create-sunrise/pull/1537) (follow-up [#1538](https://github.com/OlaHulleberg/create-sunrise/pull/1538)) | Schedule conditions look into the train's carriages (`ConditionContext::blocks`, `items`, `fluids`) | Crafts & Additions |
| [#1539](https://github.com/OlaHulleberg/create-sunrise/pull/1539) | Addon blocks say which faces push nothing (`register_unsupportive`) | Encased |
| [#1541](https://github.com/OlaHulleberg/create-sunrise/pull/1541) (follow-up [#1547](https://github.com/OlaHulleberg/create-sunrise/pull/1547)) | Block settings picked from a list of options (`ScrollValueSpec::options`, translation keys) | Connected, Diesel Generators, Power Loader |
| [#1551](https://github.com/OlaHulleberg/create-sunrise/pull/1551) (follow-up [#1554](https://github.com/OlaHulleberg/create-sunrise/pull/1554)) | Addon fuel for trains (`create::api::trains::fuel::register_fuel`), closes #1390 (builds on [#1549](https://github.com/OlaHulleberg/create-sunrise/pull/1549)) | Steam 'n' Rails |
| [#1557](https://github.com/OlaHulleberg/create-sunrise/pull/1557) | Bogey renderers, sounds, particles and couplings (`create::api::trains::bogeys`) | Steam 'n' Rails, Blocks & Bogies |
| [#1560](https://github.com/OlaHulleberg/create-sunrise/pull/1560) (follow-up [#1566](https://github.com/OlaHulleberg/create-sunrise/pull/1566)) | Track types of materials and the bogeys that run on them (`track::Material::with_track_type`, `bogeys::TrackTypes`), plus loading older addon track and unreachable-station checks | Steam 'n' Rails |
| [#1567](https://github.com/OlaHulleberg/create-sunrise/pull/1567) (follow-up [#1569](https://github.com/OlaHulleberg/create-sunrise/pull/1569)) | Extra particles from addon fan types (`FanProcessingType::extra_particles`, `ExtraParticle`) | Dreams & Desires, Nuclear |
| [#1572](https://github.com/OlaHulleberg/create-sunrise/pull/1572) (follow-up [#1574](https://github.com/OlaHulleberg/create-sunrise/pull/1574)) | Addon item attributes for attribute filters (`create::api::attributes::register_attribute`) | Some Assembly Required |
| [#1575](https://github.com/OlaHulleberg/create-sunrise/pull/1575) (follow-up [#1576](https://github.com/OlaHulleberg/create-sunrise/pull/1576)) | Addon block readings for threshold switches (`create::api::threshold::register_observable`) and negative thresholds kept on reload | Connected |
| [#1578](https://github.com/OlaHulleberg/create-sunrise/pull/1578) | Read a fluid tank's boiler (`create::api::boiler::boiler`) | Dreams & Desires, Connected |
| [#1583](https://github.com/OlaHulleberg/create-sunrise/pull/1583) (docs/tests follow-up [#1587](https://github.com/OlaHulleberg/create-sunrise/pull/1587)) | Read a train signal's state on server and client (`trains::signals::state`, `client_state`) | Steam 'n' Rails |
| [#1588](https://github.com/OlaHulleberg/create-sunrise/pull/1588) (docs follow-up [#1593](https://github.com/OlaHulleberg/create-sunrise/pull/1593)) | An empty spout holds an addon's fillable items (`spouting::register_fillable_item`, refs #1362) | Some Assembly Required |
| [#1596](https://github.com/OlaHulleberg/create-sunrise/pull/1596) | Minimum speed level and indicator radii for kinetic parts (`SpeedLevel`, `with_minimum_speed`, `with_indicator_radii`, `speed_requirement_fulfilled`) | Slice & Dice, Dreams & Desires |
| [#1600](https://github.com/OlaHulleberg/create-sunrise/pull/1600) (follow-up [#1602](https://github.com/OlaHulleberg/create-sunrise/pull/1602)) | Addon edge points know the train over them (`trains::points::train_over`) and observers see newly assembled trains | Railways Navigator |
| [#1603](https://github.com/OlaHulleberg/create-sunrise/pull/1603) (follow-up [#1605](https://github.com/OlaHulleberg/create-sunrise/pull/1605)) | Placement helpers for addon blocks (`create::api::placement`) | Connected |
| [#1612](https://github.com/OlaHulleberg/create-sunrise/pull/1612) (follow-up [#1613](https://github.com/OlaHulleberg/create-sunrise/pull/1613)) | Display targets reserve lines, give their outline and name lines (`reserve`, `is_reserved`, `TargetBounds`, `with_bounds`, `with_line_name`) | Railways Navigator |
| [#1614](https://github.com/OlaHulleberg/create-sunrise/pull/1614) (follow-up [#1616](https://github.com/OlaHulleberg/create-sunrise/pull/1616)) | Sequence context for kinetic parts (`Sequence`, `with_sequence`) | Encased |
| [#1618](https://github.com/OlaHulleberg/create-sunrise/pull/1618) (follow-up [#1619](https://github.com/OlaHulleberg/create-sunrise/pull/1619)) | Self-turning pumps (`OwnSpeedFn`, `with_own_speed`) | Crafts & Additions |
| [#1633](https://github.com/OlaHulleberg/create-sunrise/pull/1633) | Bogeys on several track types, and per-style track types (`TrackTypes::with_also`, `Geometry::with_style_tracks`) | Steam 'n' Rails, Blocks & Bogies |

Notable `create-sunrise` parity fixes merged since #1515 (not API): #1522 (chutes under crushing wheels, cart
structures, coupled carts in portals), #1531/#1540 (Create's settings files and screen), #1534 (depots, creative
crates and other mods' chests as moving storage), #1535/#1536 (moving seats dismount at solid blocks), #1546 (no
structure begins with a brittle block), #1549/#1550 (trains burn cargo fuel and run faster, including at red
signals), #1556 (cart structures after a crash), #1559 (large bogey data on big trains), #1564 (bearings,
windmills and printing deployers on moving structures), #1565 (milk and fluid brightness in glass pipes), #1568
(tracks, engines, girders and schematics visuals), #1581 (boilers at chunk borders keep their heat),
#1582/#1585/#1592 (train signal light parity), #1586/#1598 (creative tank boilers, including over chunk borders,
refs #1579), #1589 (cannon cost after a crash and Java structure data), #1591 (clicks, wrenches and gadgets),
#1606/#1608/#1609/#1611 (display link outlines and saved reserved lines), #1607/#1610/#1617/#1621/#1623/#1625/#1627
(stack sizes, canisters, languages, train schedules/curves, tank levels, riders, contraptions, hoppers, and
Java-saved block/item data), #1626/#1631 (creative fluid tanks moving together), #1630 (moving structures draw
other mods' blocks by their own renderer), #1632/#1636 (addon edge point leftovers, fixes #1238), #1635 (riding
cogwheels drawn once and mesh), #1637/#1641 (trains on very close wheels land on the right side and spot), and
#1639 (mobs keeping seats through a crash, cheaper cabins, bearings after unloaded chunks).

The ports adopted everything through #1287 on 2026-12-22.

## In review

- [#1642](https://github.com/OlaHulleberg/create-sunrise/pull/1642): wrench style cycling, size click, `displayName`, `defaultData`, particle options, and placed-bogey renderers (`#1557` leftovers of `#1266`).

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
| 17 | PR10 - trains, what is left | Train category filters remain where a port asks | Steam 'n' Rails (#1), Railways Navigator (#25), Blocks & Bogies (#47) | Small (bead `5c9.19`) |

Gaps the 2026-12-22 adoption found outside the numbered queue (weights in the tier list): #1423 (scroll
settings on kinetic blocks), #1432 (direct belt input), #1434 (filter slots), #1438 (display source
options), #1491 (moving-block access and sliding doors), #1528/#1533 (drawing addon blocks on moving
structures), #1557 (bogey renderers, sounds, particles and couplings) and #1560/#1566 (track types of materials
and bogeys) merged. Still open:

- Mounted energy storage (6 ports); energy and kinetic interfaces have no Create-on-Java counterpart.

Items 13-16 carry ports beyond the top-50 audit behind the #814 comment (the Farmer's Delight addons and
#26-#50); the tier list in [`docs/blocker-tier-list.md`](blocker-tier-list.md) has the full weights. Item numbers
identify topics, as on #814, not a sequence: the merged items keep their numbers in the comment.

## Design notes to write now

They run in parallel with the queue; each implementation still waits its turn.

- Blaze-burner upgrade (Dragons Plus #15, Enchantment Industry #8): probe the existing smithing transforms first.
- Splitting basin/press from spout casting.

## Fixes in create-sunrise, not API

- None open: basin heat merged as #835, backtanks by `#create:pressurized_air_sources` merged as #978.

## Not create::api

Gamepad and joystick input (Tweaked Controllers' main input) is an SDK gap, not `create::api`: bead `hq4`,
with `rzu` for analog movement values.

## Waiting for a port to ask

- Kinetic parts declared as data (every kinetic port already calls `register_part` in code).
- A machine hum (`tickAudio`).

## Not checked yet

- Nothing local: the #26-#50 ports and the Farmer's Delight addons were audited for the 2026-12-15 update; the
  per-blocker weights and every remaining gap are in [`docs/blocker-tier-list.md`](blocker-tier-list.md).

Each PR follows #815 to #817: engine and glue unit tests, a probe mod run in game on the pinned build (single
player and a dedicated server), a timing of the hot paths it touches against main, and its first consumer port
updated in Sunrise-Mods.
