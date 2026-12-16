# Blocker tier list

What stands between the ports and full parity, ranked. Written 2026-12-14; updated 2026-12-15 and 2026-12-16.

**Method.** Every port README's "What doesn't" (or "Not ported") section was searched for each
blocker. The score is the sum of Modrinth downloads of the mods listing that blocker ("weighted
downloads") — a measure of reach, not severity, so tiers also weigh whether the blocker removes a
mod's core feature or a secondary one. The four Functional ports (Deco, Bells & Whistles,
Interiors, Oxidized) and the deferred folders (TFMG, Misc & Things, Radars, Structures) are
excluded: a blocker listed there does not stop them being Functional. A blocker can appear under
several headings (e.g. Encased's spout casing is both PR4a and basin/spout); it is counted in each.
Downloads are the figures in the root README's ranking (2026-12-09/10), plus the Farmer's Delight
plan doc for Some Assembly Required (0.57M) and Ratatouille (0.48M). PR labels follow the #814 roadmap
comment as of 2026-12-16 (PR4a/PR2a/PR2b/PR9a/PR9b splits included); the roadmap's queue order differs
from this ranking where size moves an item down (PR10 last despite blocking the #1 mod; PR2b first
despite contraptions' larger weight). Most Tier S/A entries have since landed: PR2b (#1039), belt processing from below (#1047), arm points (#1055), PR9a (#1061), fan processing (#1068), PR3a (#1076), boiler heat (#1077), goggles (#1078) and Redstone Link (#1079); basin processing is in review as #1089. The weights below still show the reach each gap had while it was open.

## Tier S — systemic, removes core features

| Blocker | Mods | Weighted | What it removes |
|---|---:|---:|---|
| Contraptions (PR9/PR9a/PR9b; PR9a merged as #1061) | 15 | 60.7M | Everything that must work while moving: Utilities' void blocks, Big Cannons' aiming, Power Loader, heated/interacting blocks on contraptions, flywheels and chain carriages in Bits 'n' Bobs, the Servos' bearing in Crafts & Additions, Slice & Dice's moving Sprinkler, seats and displays on trains. The single biggest blocker in the repo. (Roadmap items 4 and 11.) |
| `acts_as` for Create's machines (PR4a, all machine families landed) | 4 | 21.0M | No longer blocked: Encased's ~25 machine casings (deployer, press, mixer, saw, spout, pump, pipes…), Copycats+' fluid pipe, and Design n' Decor's crushing wheels and display boards can reuse Create's block-entity logic. (Copycats+' kinetic copycats still wait on PR3a's renderer choice; Trading Floor's custom trading depot and Connected's inverted clutch/gearshift remain outside what `acts_as` covers.) PR4a is complete as scoped and has left the queue: transmission #818, kinetic machines #831, the fluids family #949, and #989, #993, #999, #1000, #1003, #1004, #1006 and #1018 are done. The millstone, the crushing wheel controller, the lit burner variants and a custom trading depot were not in its scope. |
| Basin/press & spout processing | 7 | 21.3M | Processing in basins and by spout/press: Diesel Generators' molding, Slice & Dice's basin cutting, Delightful Creators' basin mode, Ratatouille's squeeze basin, Some Assembly Required's spout filling and pressing recipes, Factory's spout-click filling. (Roadmap item 10; basin in review as #1089.) |
| Trains (PR10) | 3 | 17.2M | Steam 'n' Rails' tracks, bogeys, couplers, buffers, semaphores and conductors do nothing for trains (the #1 mod, 13.8M); Blocks & Bogies' whole purpose (bogey styles, train assembly); Railways Navigator's schedule instructions, penalty anchors and train categories. (Roadmap item 17.) |

## Tier A — broad, mostly secondary features

| Blocker | Mods | Weighted | What it removes |
|---|---:|---:|---|
| Display links (PR8) | 6 | 17.2M | Display-link sources/targets: Railways Navigator's advanced displays driven by links, Trading Floor's trade displays, Nuclear's reactor readouts, Bits 'n' Bobs' nixie text (also needs a glyph renderer), Slice & Dice and Power Grid display sources. (Roadmap item 12; bead `k9m` for sources.) |
| Goggle tooltips & predicate | 8 | 19.7M | Goggle information lines on addon blocks (Slice & Dice is 8.2M of the weight), and Create's own goggle overlay not recognising addon helmets (Create Goggles itself). Severity is low per mod — information lines only. (Roadmap item 8; merged as #1078.) |
| Fan processing (PR6) | 5 | 10.6M | Custom fan types beyond Create's four: Dragons Plus and Dreams & Desires fan processing is core to those mods; Nuclear's enriched/snow-powder recipes; Power Grid's electric fan; Ratatouille's spreader also needs `AirCurrent`, which no PR covers. (Roadmap item 5; merged as #1068.) |
| Arm interaction points | 2 | 14.1M | Create's mechanical arm cannot be taught to use addon blocks: Central Kitchen's arm points for FD machines (its main feature) and Slice & Dice's slicer point. (Roadmap item 3; merged as #1055.) |
| Redstone Link participants | 2 | 9.1M | Tweaked Controllers' entire purpose (buttons/axes do not transmit) and Connected's linked transmitters. (Roadmap item 9; merged as #1079.) |

## Tier B — a core feature of one or two mods, or broad but minor

| Blocker | Mods | Weighted | What it removes |
|---|---:|---:|---|
| Custom minecart entities | 1 | 13.8M | Steam 'n' Rails' benchcart and jukeboxcart (secondary content on the #1 mod). Sunrise `SpawnBody` does not support minecart entities. |
| Sequenced-assembly API | 4 | 11.2M | Mostly minor: Extended Wrenches' incomplete item is a plain item (no progress bar), Delightful Creators' `cutting_processing` step (no shipped recipe uses it), Slice & Dice's sequenced branch, Ratatouille's demolder step. |
| Potion-effects read (`potion_contents`) | 2 | 8.8M | Slice & Dice's instant/registry potion effects and Some Assembly Required's potion sandwich layers contribute no effects. |
| Fluid tank resize at runtime | 2 | 9.4M | Nuclear's reactor fluid inputs can't scale with reactor size; Slice & Dice's sprinkler capacity is fixed at the default (config ignored). |
| Block-removal write hook | 3 | 7.6M | Non-player removals can't run block logic: Design n' Decor's boilers survive a piston/`/setblock`, Tweaked Controllers' controller doesn't drop, Escalated's chain cleanup misses non-player breaks. |
| Belt processing below the belt | 1 | 6.5M | Enchantment Industry's Gem Cutter and Affix Augmentor (their hook is a lower appliance; #833 only covers machines above the belt). Bead `wf6`. The mods are also Apotheosis-coupled. |
| Boiler heat query | 2 | 6.3M | #837 registers heaters but offers no public `findHeat`: Central Kitchen's cooking speed-up from burner heat and Ratatouille's oven/compost heat. Bead `8ab`. |
| Filter items (`FilterItem`) | 3 | 4.5M | Create's attribute/list filters can't be read: Numismatics' vendor/depositor filters, Trading Floor's filter matching, Food's cloth filters. Bead `fra`. |
| Component-copying mechanical crafting | 1 | 4.4M | Jetpack: mechanical crafting loses the backtank's air and Capacity (smithing keeps them). Bead `x4h`. |
| Far propagation links (`addPropagationLocations`) | 2 | 3.4M | Bits 'n' Bobs' gigantic-cogwheel 5:1 drive to cogwheels three blocks away; Escalated's diagonal walkway propagation. Bead `m8e`. |
| Scroll-value / value-box UI | 2 | 3.4M | Create's `ScrollValueBehaviour`/`ValueBoxTransform` are internal: Numismatics' price sliders and Power Grid's value boards are replaced by buttons/bars. Bead `0gz`. |
| Schematic system internals | 1 | 2.2M | Pattern Schematics' whole point: repeating prints, table slot, clone tool, quill behaviour. Also needs component-type registration (next row). Bead `i49`. |
| Data component type registration | 1 | 2.2M | Pattern Schematics' three clone components. (Sunrise SDK.) Bead `trn`. |
| Wrench behaviour for addon items | 1 | 1.1M | Extended Wrenches' entire point: turn/dismantle/pickup, radial menu, minecart kill. Bead `4ng`. Roadmap item 15 (also Hypertubes). |
| PR3a + alias write-back | 2 | 14.1M | Copycats+'s large cog can start a few degrees off (no exact `client::spin` phase), an alias can't keep its own renderer, and Encased's wooden encased blocks uncase into `create:shaft` instead of their wooden shaft. Severity is minor per mod. Roadmap item 6; merged as #1076 (beads `b51`, `4fr`). |

## Tier C — long tail (single-mod SDK gaps and minor features)

Each of these blocks one mod, usually one feature; several are already filed as beads.

| Blocker | Mod | Weighted | Notes |
|---|---|---:|---|
| No accessory/back slot | Jetpack | 4.4M | Can't wear with an elytra, so no boost. Engine feature. |
| Create bug: backtank air not shared | Jetpack | 4.4M | No longer blocked: fixed by #978 (non-API); `create_engine::equipment::Gear` reads `#create:pressurized_air_sources`, and Jetpack's worn backtanks keep their air under Create's `create:backtank_air` key. |
| In-inventory item renderer | SAR, Numismatics, Extended Wrenches | 3.2M | Layered sandwich/cog don't draw in hand or inventory. |
| Other-namespace tag fence | Crystal Clear, Prismatic Shine, Escalated | 3.4M | Can't add to `create:casing`, `create:wrench_pickup`, `#create:safe_nbt`. Minor behaviour plus tag completeness. |
| Schematic requirements | Prismatic Shine, Tweaked Controllers | 2.6M | `SpecialBlockItemRequirement` has no API. |
| Entity-goal registration | Alloyed, Nuclear | 2.5M | Alloyed's fox on a lit Forge; Nuclear's irradiated animals (also need mob AI work). |
| Glyph/text renderer | Bits 'n' Bobs | 2.3M | Nixie text needs a dynamic glyph atlas (with PR8). |
| Early pack hook + `.mcfunction` delivery | LTAB | 1.4M | The jar's predicates are read before any hook (client crash, bead `y00`); functions can't be delivered as `.mcfunction` (bead `u2m`). |
| Structure-start hook | Structures Arise | 1.7M | Per-world biome/dimension/terrain config checks and the reload command. |
| Runtime recipe matching / block conversion | Food | 1.2M | Display transformations and large-bowl dipping. |
| `left_click_block` has no player | Food | 1.2M | Shift-left-click eating. Bead `1lx`. |
| Cooking-result hook | Food | 1.2M | Furnace/campfire remainders. Bead `uze`. |
| Mob effect declaration | Nuclear | 1.2M | Radiation/iodine effects; dose damage is applied directly instead. Bead `2x8`. |
| Blockless `menu_quick_move` | Nuclear | 1.2M | Shift-click into blueprint ghost slots. Bead `yxr`. |
| No biome lookup | Power Grid | 1.4M | Ambient temperature uses the plains default. Bead `27g`. |
| Inventory writes in use hooks | Power Grid | 1.4M | Wire items can't be consumed on placement. Bead `64c`. |
| Template property removal | Tweaked Controllers | 1.4M | Lectern inherits `waterlogged`. Bead `2vk`. |
| Fluid-block light | Factory | 1.5M | Glow jam's liquid block stays dark (its tank light works). Bead `n4y`. |
| Dynamic relight on BE-data change | Factory | 1.5M | Jar light follows its tank only on chunk load/state change. Bead `hge` (create-sunrise bug). |
| Detached camera / in-tube pose | Hypertubes | 1.3M | Beads `87g` (camera), `d6b` (highlight replace). Tube surface rendering is ported. |
| Middle-click clone item | Prismatic Shine | 1.1M | Bead `fn4`. |
| Shape cap (64 boxes) | Escalated | 1.1M | Stepped escalator collision. Bead `o81`. |
| Analog movement input | Escalated | 1.1M | Buttons work; sticks don't. Bead `rzu`. |
| Map colours by name | Escalated | 1.1M | Bead `rpw`. |
| TextField colour/font | Numismatics | 1.6M | Bead `6fc`. Text fields themselves exist and are ported. |
| Vanilla recipe assemble replacement | Extended Wrenches | 1.1M | Dyeing Create's wrench can't convert it. Bead `57p`. |
| Belt covers | Alloyed | 1.3M | Bronze/steel casings covering a Create belt; needs a belt-cover API (roadmap item 16, more block internals). |

## Reading the tiers

- **By reach**, contraptions dwarf everything else (60.7M across 15 mods). PR4a (now landed as scoped) and
  basin/press follow at ~21M each, then trains, display links and goggles at 17–20M.
- **By severity on the affected mod**, the sharpest single-mod blockers are Steam 'n' Rails/PR10,
  Pattern Schematics/schematics, Extended Wrenches/wrench behaviour and Tweaked Controllers/
  Redstone Link — in each case the mod's main feature is the blocked one.
- Much of Tier C is one feature in one mod and now has a bead; the top of Tier C by weight
  (Jetpack's slot and backtank sharing, LTAB's early pack hook) is worth more than its tier
  suggests because each is a small, well-scoped engine/API addition.
