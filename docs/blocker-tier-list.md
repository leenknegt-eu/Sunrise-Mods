# Blocker tier list

What stands between the ports and full parity, ranked. Written 2026-12-14; re-ranked 2026-12-22, after
the ports adopted `create::api` up to #1287.

**Method.** Each port README's "What doesn't" (or "Not ported") section was searched for each blocker.
The weight is the sum of Modrinth downloads of the ports listing it, in millions: a measure of reach,
not severity, so the tiers also weigh whether a core feature is missing. A blocker can appear under
several headings and is counted in each. Downloads are the root README's (2026-12-09/10). TFMG, Misc &
Things, Radars and Structures are left out.

**Since the 2026-12-18 ranking** these left the list: display links (#1196), filters (#1200), schematic
requirements (#1206), basin and spout extras (#1210, #1211, #1287) apart from pressing over an addon's
basin, wrench items (#1179), girders, rope pulleys and piston poles (#1146, #1152, #1186), and the train
rounds for bogeys, tracks, edge points and wait conditions (#1223, #1229, #1241, #1268). Adopting them
showed new, narrower gaps, which now lead the list.

## Tier S: broad, or a mod's core feature

| Blocker | Ports | Weight | What it removes |
|---|---|---:|---|
| Settings on kinetic blocks | Crafts & Additions, Connected, Diesel Generators, New Age, Dreams & Desires, Power Loader, Encased, Power Grid | 42.4M | `register_scroll_value` refuses a block with a kinetic part (`ConflictingRole`), and most blocks with a scroll setting are kinetic: motor speeds, clutch thresholds, engine direction, loader range. Several ports use a sneaking wrench or a menu instead, or keep the default. |
| Mounted fluid and energy storage | Steam 'n' Rails, Slice & Dice, Connected, Diesel Generators, Enchantment Industry (fluid); Crafts & Additions (energy) | 54.4M | Tanks, barrels, vessels, the lantern and the moving Sprinkler do nothing on a contraption; accumulators can't be used there. Only simple item storage can be mounted. |
| Carried kinetic parts and bearings (PR9b) | Crafts & Additions, Big Cannons, Diesel Generators, Bits 'n' Bobs | 29.0M | The servo bearing, aiming a mounted cannon, the swinging pumpjack, the flywheel bearing and the chain carriage. |
| Trains, what is left | Steam 'n' Rails, Railways Navigator, Blocks & Bogies | 17.2M | Track gauges other than standard, bogey renderers, couplers, buffers and switches acting on trains, addon schedule instructions, and editor rows for addon conditions. |

## Tier A: secondary features

| Blocker | Ports | Weight | What it removes |
|---|---|---:|---|
| Sequenced assembly reads | Crafts & Additions, Slice & Dice, Enchantment Industry, Dreams & Desires, Factory, Delightful Creators, Extended Wrenches, Ratatouille | 34.6M | A narrow branch of each port's machine despite the weight. |
| Drawing or changing a mounted block | Copycats+, Bells & Whistles, Framed, Encased | 22.3M | Doors, steps and turning parts don't animate on a moving structure. |
| Display source options | Crafts & Additions, Connected, Encased | 22.1M | Each mode is its own source, and there are no progress bars. |
| Package unpacking handlers | Connected, Diesel Generators, Central Kitchen | 20.1M | Packages aren't unpacked into addon inventories. |
| Information without goggles | Big Cannons, Diesel Generators, Numismatics, Hypertubes | 17.9M | Hints upstream shows to every player. |
| Filter value box on addon blocks | Enchantment Industry, Dreams & Desires, Trading Floor | 12.1M | Filters work, but each port draws and clicks its own slot, or has none. |
| Air current sources and catalyst direction ([#1318](https://github.com/OlaHulleberg/create-sunrise/pull/1318), in review) | Dragons Plus, Dreams & Desires, Power Grid, Ratatouille | 9.4M | The electric and industrial fans, the spreader, and dragon heads as catalysts. |
| Direct belt input for addon blocks | Enchantment Industry, Trading Floor | 8.3M | Belts don't feed the enchanter, the drain or the trading depot. |
| Addon recipe types in the saw and deployer | Central Kitchen | 5.9M | Its automation glue; it also wants an arm claw offset. |
| Changing Create's blaze burner | Dragons Plus, Liquid Fuel | 5.6M | All that Liquid Fuel does: liquids as burn time and heat. |

## Tier B: one port's feature

| Blocker | Port | Notes |
|---|---|---|
| Pattern schematics on contraptions | Pattern Schematics | Its main feature: repeating prints, the clone tool and pattern deployers. |
| Press over an addon's basin | Ratatouille | The Squeeze Basin. |
| Wrench radial menu (#893) | Extended Wrenches | The wrench itself works. |
| Gamepad input | Tweaked Controllers | An SDK gap; the server side is done. |
| Custom minecart entities | Steam 'n' Rails | An SDK gap. |

## Tier C: the long tail

Single-mod gaps, each one feature of one port: Hypertubes' detached camera and in-tube pose (1.34M);
Escalated's max shape size, map colours by name and client renderer bits (1.11M); Factory's fluid
light and dynamic relight (1.46M); Nuclear's blockless menu quick move and declared effects (1.21M);
Power Grid's inventory writes in item-use hooks and biome lookup (1.36M); Let the Adventure Begin's
early content-source pack hook and `.mcfunction` delivery (1.43M); Jetpack's fixed server config; and the per-port renderer and menu items each
README lists.

## Not `create::api` (Sunrise engine, SDK, or Java-only)

Connected textures (Deco, Crystal Clear, Prismatic Shine, Framed, many others; cosmetic); ponder
scenes and JEI categories (Java-only); custom armor models and player poses; the accessory slot
(Jetpack); gamepad input (Tweaked Controllers); custom minecart entities (Steam 'n' Rails); item
renderers in the inventory; and the detached camera (Hypertubes). These wait on Sunrise or the SDK,
not on `create`, and are listed per port in their READMEs.

## Reading the tiers

- **By reach**, settings on kinetic blocks and mounted storage lead. Both are narrower than the items they
  replace: the blocks work, but can't be set or used while moving.
- **By severity**, Liquid Fuel and Pattern Schematics are the ports whose main feature is still missing.
