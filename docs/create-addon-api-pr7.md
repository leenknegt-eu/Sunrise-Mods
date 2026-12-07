# `create::api`: feeding a blaze burner, and boiler heaters

> Plan for a later PR, not written yet. Needs PR1 only. Names and signatures are sketches until the code exists.

Two parts of this already work through data, with no API:
- **Fuel items.** Create reads the item tags `create:blaze_burner_fuel/regular` and `.../special`
  (`glue/processing/basin.rs`), so an addon's fuel item only needs to be in the tag.
- **Passive heaters.** A block in `create:passive_boiler_heaters` heats a boiler passively (`engine/src/steam.rs`).

What's missing is any way for another mod's block to feed a burner, or to heat a boiler by a level of its own.

**Ports:** Crafts & Additions (liquid blaze burner), Liquid Fuel (planned).

## What

| Item | Create anchor |
|---|---|
| `burner::try_add_fuel(host, level, pos, ticks, Fuel) -> bool` | `BlazeBurnerBlockEntity.tryUpdateFuel` |
| `burner::heat(level, pos) -> Option<Heat>` | `BlazeBurnerBlock.getHeatLevelOf` |
| `register_boiler_heater(r, block, fn(&HeaterQuery) -> f32)` | `BoilerHeater.REGISTRY` |

## How

- **Feeding.** `engine/src/burner.rs` already keeps `Fuel`, `remaining` and the insertion threshold for Create's own
  item feeding. `try_add_fuel` calls the same rule with ticks the caller gives, so a liquid burner decides how many
  ticks a bucket is worth and Create decides whether the burner takes it.
- **Heaters.** `steam.rs`' `updateTemperature` asks each block under the boiler for its heat (`BoilerHeater.findHeat`).
  It also asks the registered addon heaters, keyed by block, before the passive tag.

## Cost

Feeding runs only when an addon calls it. Asking heaters happens when a boiler updates its temperature, not every
tick, and adds one map lookup per block under the boiler.

## Checks

- Engine tests: `try_add_fuel` refuses above the threshold as an item would; an addon heater's level counts as
  Create's would.
- In game, a probe: a block that feeds the burner under a basin each second, and a heater under a boiler. The basin
  should heat and the boiler's goggle line should count the addon heater.

## Open questions

1. Should `try_add_fuel` take a fluid amount instead of ticks, with burn times as data?
