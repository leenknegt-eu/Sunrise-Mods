# Blocker tier list

What stands between the ports and full parity, ranked. Written 2026-12-14; updated 2026-12-15,
2026-12-16 and 2026-12-18.

**Method.** Every port README's "What doesn't" (or "Not ported") section was searched for each
blocker. The score is the sum of Modrinth downloads of the mods listing that blocker ("weighted
downloads"), in millions: a measure of reach, not severity, so tiers also weigh whether the
blocker removes a mod's core feature or a secondary one. The four Functional ports (Deco, Bells &
Whistles, Interiors, Oxidized) and the deferred folders (TFMG, Misc & Things, Radars, Structures)
are excluded from the counts. A blocker can appear under several headings; it is counted in each.
Downloads are the root README's ranking (2026-12-09/10), the Farmer's Delight plan doc for the
five food add-ons (Slice & Dice 8.21, Central Kitchen 5.85, Delightful Creators 1.41, Some
Assembly Required 0.57, Ratatouille 0.48), and the port READMEs.

**Since the 2026-12-16 ranking** create-sunrise landed #1089 (basin recipe types and processing),
#1095 (spouting targets), #1112 (belt casings) and #1135 (`copy_from` in mechanical crafting),
and the ports adopted basin processing in Slice & Dice and Delightful Creators, belt casings in
Alloyed and `copy_from` in Jetpack. Several basin/spout adoptions were attempted and blocked with
specific reasons (Tier A below). Everything ranked above them earlier (PR2b, belt processing from
below, arm points, PR9a, PR6, PR3a, boiler heat, goggles, Redstone Link) has landed and left the
list. The queue after
this batch is PR9b, PR8, filter/settings, schematics, wrench behaviour,
block internals and PR10, then topics 18-26 (fan sources and catalyst direction,
goggles, mounted interfaces, arm offset, basin, spout, recipe types, packager
handlers, sequenced assembly).

## Tier S — systemic, removes a mod's core feature

| Blocker | Mods | Weighted | What it removes |
|---|---:|---:|---|
| Carried kinetic parts (PR9b) | 2 | 20.1M | Crafts & Additions' Servo Motor bearing (assembly, min/max angle, redstone, landing modes) and Big Cannons' contraption-mounted aiming, dual pitch/yaw interfaces, assembled weight stress and autocannon rapid fire. Copycats+ and Encased parts also keep working while mounted only as far as Create's own does. Java applies a fixed stress per block, and two drives in one block wait for a port. |
| Trains (PR10, later rounds) | 3 | 17.2M | Steam 'n' Rails' tracks, bogeys, couplers, buffers, semaphores, conductors and portable fuel interface do nothing for trains (the #1 mod, 13.75M); Blocks & Bogies' whole purpose (bogey styles, assembly, style menu); Railways Navigator's schedule instructions, conditions, penalty anchors and category filters. The first round is safe schedule data with a durable train id. |

## Tier A — broad secondary features, or a core feature of one mid-size mod

| Blocker | Mods | Weighted | What it removes |
|---|---:|---:|---|
| Mounted interfaces and shared storage | 2 | 10.6M | Utilities' void blocks on contraptions (mounted simple storage would drain the chest's shared pool; there is no mounted wireless item/energy/fluid/kinetic interface) and Slice & Dice's moving Sprinkler (needs the contraption's shared fluid storage and per-actor state). |
| Display link targets and sources (PR8) | 5 | 9.0M | Railways Navigator's advanced-display targets; Trading Floor's two trade sources; Nuclear, Power Grid and Bits n' Bobs' nixie text sources. |
| Basin/press and spout extras | 3 | 7.6M | Diesel Generators' mold compression and casting (the API drops the mold field and has no per-recipe check; spouting refuses `create:` targets), Some Assembly Required's content-matched pressing and item spouting (item filling on belts stays Create's), Ratatouille's Squeeze Basin (no press-cycle read, no starting the press over an addon block, no clearing its basin link). |
| Schematics API | 4 | 6.1M | Pattern Schematics' requirements, Tweaked Controllers' schematic requirement, Prismatic Shine's and Power Grid's schematic behaviours. Beyond the API, Pattern Schematics also needs Create's printer, table and clone tool. |
| Recipe registration and packager handlers | 1 | 5.9M | Central Kitchen's saw/deployer recipe books and its package unpacking handler: the automation glue is its purpose. It also wants an exact arm claw height (the API offers centre or top face). |
| Accessory or back slot | 1 | 4.4M | Jetpack can't be worn with an elytra (Sunrise engine feature). |
| Catalyst air-flow direction | 1 | 3.8M | Dragons Plus' dragon heads as ending catalysts (upstream requires the head to face the flow; the catalyst carries no direction). |
| Filter and settings API | 2 (4) | 3.4M (10.9M) | Numismatics' price sliders and vendor filters, Trading Floor's filter attributes; the #814 queue also counts Structures and Ore Excavation (they match by item and components today), and Food's cloth filters. |
| Hovering information and overlay icons | 2 | 2.9M | Numismatics' depositor/salepoint/vendor lines (`IHaveHoveringInformation`, shown without goggles, plus a custom overlay icon) and Hypertubes' sneak-to-enter hint; the goggles API only registers goggle-gated lines. |
| Air-current sources | 2 (+1) | 1.8M (5.6M) | Power Grid's electric fan and Ratatouille's spreader can't run Create's `AirCurrent` from a non-shaft source (acting as Create's encased fan would take shaft speed). Dreams & Desires' industrial fan has its own unported air current. |
| More block internals | 1 | 2.3M | Bits n' Bobs: weathered girders and brackets compatible with stock, then a chain pulley that scans and restores only its own rope and magnet; Encased piston poles are separate. |

## Tier B — one mod's main feature, or broad but minor

| Blocker | Mods | Weighted | Notes |
|---|---:|---:|---|
| Sequenced assembly reads | 3 | 9.8M | Slice & Dice's recipe lookup branch, Extended Wrenches and Ratatouille; a narrow branch of each despite the weight. |
| Custom minecart entities | 1 | 13.75M | Steam 'n' Rails' benchcart and jukebox cart; secondary content, and a Sunrise SDK gap, not `create::api`. |
| Wrench behaviour API | 1 | 1.1M | Extended Wrenches' main item is not a Create wrench (no turning, dismantling, pickup, radial menu). |
| Gamepad and joystick input | 1 | 1.4M | Tweaked Controllers' server side is done, but nothing sends controller input (an SDK input gap; upstream's keyboard/mouse profiles are a separate client port). |
| In-inventory item renderers | 3 | 3.2M | Some Assembly Required's layered sandwich, Numismatics' coins and Extended Wrenches' cog don't draw in hand or in the inventory (SDK gap). |
| Recipe registration (Power Grid) | 1 | 1.4M | The electromagnet's `magnetization` recipe type has no API plan. |

## Tier C — the long tail

Single-mod gaps, each one feature of one port: Hypertubes' detached camera and in-tube pose (1.34M);
Escalated's max shape size, map colours by name and client renderer bits (1.11M); Factory's fluid
light and dynamic relight (1.46M); Nuclear's blockless menu quick move and declared effects (1.21M);
Power Grid's inventory writes in item-use hooks and biome lookup (1.36M); Let the Adventure Begin's
early content-source pack hook and `.mcfunction` delivery (1.43M); Trading Floor's custom trading depot
(1.83M; its trade loop works); Jetpack's fixed server config; and the per-port renderer and menu items each
README lists.

## Not `create::api` (Sunrise engine, SDK, or Java-only)

Connected textures (Deco, Crystal Clear, Prismatic Shine, Framed, many others; cosmetic); ponder
scenes and JEI categories (Java-only); custom armor models and player poses; the accessory slot
(Jetpack); gamepad input (Tweaked Controllers); custom minecart entities (Steam 'n' Rails); item
renderers in the inventory; and the detached camera (Hypertubes). These wait on Sunrise or the SDK,
not on `create`, and are listed per port in their READMEs.

## Reading the tiers

- **By reach**, carried kinetic parts (PR9b, 20.1M) and trains (PR10, 17.2M) now lead: the earlier
  giants (contraptions, `acts_as`, basin/spout basics) have landed.
- **By severity**, the sharpest single-mod blockers are Steam 'n' Rails/PR10, Pattern
  Schematics/schematics, Extended Wrenches/wrench behaviour and Tweaked Controllers/Redstone Link
  (its whole purpose is still blocked by the client input) — in each case the mod's main feature.
- The basin/spout row is where reach and severity disagree most: Diesel Generators is 6.54M of
  its 7.6M, but only its molds are missing, and the API has no mold check to make them correct.
