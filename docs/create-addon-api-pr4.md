# `create::api`: blocks that act as one of Create's

> Plan for a later PR, not written yet. Needs PR1 only. Names and signatures are sketches until the code exists.

Many addon blocks are a Create block in another skin. Upstream they subclass Create's block and block entity classes
and inherit everything. Examples:
- Create Encased's encased shafts, gearboxes, presses, mixers, depots and pipes;
- Copycats+'s shafts and cogwheels;
- Interiors' chairs (seats);
- Extended Cogwheels.

An alias gives the same result with one call, and every rule Create has for that block applies: rotation, processing,
stress, seats on moving structures.

**Ports:** Encased, Copycats+, Interiors, Extended Cogwheels.

## What

| Item | Create anchor |
|---|---|
| `blocks::acts_as(r, block, create_block) -> Result<(), AliasError>` | subclassing `EncasedShaftBlock`, `CogWheelBlock`, `SeatBlock`, … |

```rust
create::api::blocks::acts_as(r, "createcasing:copper_encased_shaft", "create:andesite_encased_shaft")?;
create::api::blocks::acts_as(r, "interiors:blue_chair", "create:blue_seat")?;
```

Refused when Create's block has a property the addon block lacks, or a value it can't take.

## How

- **State table** (`glue/states.rs`). `States::read` gives each of Create's block keys a range of engine ids, and
  `id(state)` looks the key up in `base`. An alias adds the addon's key with a per-state map, from each addon state
  to the engine id of Create's state with the same property values. The engine then sees Create's block and needs
  no change.
- **Writing states back.** When the engine changes a state (a gearshift powered, a belt casing), the glue writes
  `state(id)`, which is Create's block. At an aliased position it has to write the addon's state with the same
  properties instead. `state(id)` gains a variant that takes the block already there.
- **Block entity.** Create adds the addon block to its block entity type for that block through
  `block_entity_type_add_blocks`. Sunrise accepts only a block whose template has the type's vanilla superclass, so
  `acts_as` checks that and says which template to use.
- **Drawing.** By default the addon block draws Create's turning parts. An addon can name its own partial models
  instead, such as a copper shaft.

## Cost

The alias keys go in the same `base` map as Create's own, so `id(state)` stays one lookup. Writing a state back
checks for an alias only when the block there isn't Create's.

## Checks

- Engine: none, because the engine sees Create's blocks.
- Glue unit tests: the alias map from addon states to Create's; refusal on a missing property; writing back keeps
  the addon block.
- In game, a probe: an aliased encased shaft carries rotation, an aliased seat seats a player on a moving bearing,
  and an aliased gearshift powered by redstone stays the addon's block.

## Open questions

1. Which vanilla templates do Create's kinetic and seat blocks use, so addons know what to declare?
2. Should an alias also be possible from data (`data/<ns>/create/aliases/*.json`), for addons with no code?
