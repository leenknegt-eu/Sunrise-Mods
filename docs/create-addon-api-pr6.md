# `create::api`: fan processing types

> Plan for a later PR, not written yet. Needs PR1 only. Names and signatures are sketches until the code exists.

Create's fans process items with four types: splashing, haunting, smoking and blasting. Upstream, addons add their own
to `CreateBuiltInRegistries.FAN_PROCESSING_TYPE`. In the port the list is closed: `engine/src/fan.rs` has
`enum Kind { Splashing, Haunting, Smoking, Blasting }`, and `kind_at` picks one from the catalyst in front of the fan.

**Ports:** Dragons Plus (ending, freezing), Dreams & Desires (freezing, sanding, seething, dragon breathing).

## What

A data form covers both ports. Each type is an id, a priority, a recipe type, catalyst block and fluid tags, and a
particle:

```json
// data/<ns>/create/fan_processing_types/freezing.json
{
  "priority": 350,
  "recipe_type": "create_dragons_plus:freezing",
  "catalyst_blocks": "#create_dragons_plus:fan_processing_catalysts/freezing",
  "catalyst_fluids": "#create_dragons_plus:fan_processing_catalysts/freezing",
  "particle": "minecraft:snowflake"
}
```

A code form, `register_fan_type(r, id, Box<dyn FanProcessingType>)`, for types with entity effects or custom air-flow
particles. It mirrors `FanProcessingType`'s `isValidAt`, `canProcess`, `process`, `spawnProcessingParticles`,
`morphAirFlow` and `affectEntity`.

## How

- **Engine:** `Kind` becomes `Builtin(..) | Addon(u16)`. `Catalyst` gains a short list of the addon types whose tags
  the block or fluid is in. `kind_at` keeps Create's order and then tries addon types by priority, as
  `FanProcessingType.parseAt` sorts by `getPriority`.
- **Recipes:** `fan.rs`' `Books` holds Create's splashing and haunting books and vanilla's smoking and blasting. It
  gains one book per addon type, read from the addon's recipe type the same way.
- **Glue:** the catalyst check already asks the block and fluid tags. It also asks the addon types' tags.

## Cost

A fan with one of Create's catalysts in front of it pays nothing. A fan in front of something else checks a few
more tags each time its air flow is rebuilt, not every tick.

## Checks

- Engine tests: an addon type's catalyst wins only when no Create type matches, or matches with a lower priority;
  an item with a recipe in the addon book is processed; one without isn't.
- In game, a probe: powder snow in front of a fan freezes an item with Dragons Plus' freezing recipe.

## Open questions

1. Upstream ranks addon types and Create's in one list by priority. Should the port do the same, or keep Create's
   first?
