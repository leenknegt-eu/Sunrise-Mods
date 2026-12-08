# `create::api`: blocks that act as one of Create's

> Plan for a later PR, not written yet. Needs #815 only. Names and signatures are sketches until the code exists.
> Looked into while drafting PR3: larger than the roadmap said, because of the block entity (below).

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
| `blocks::acts_as(r, block, kind, create_block) -> Result<(), AliasError>` | subclassing `EncasedShaftBlock`, `CogWheelBlock`, `SeatBlock`, … |

```rust
let kind = r.block_entity_type("copper_encased_shaft").blocks(&["copper_encased_shaft"]).build();
create::api::blocks::acts_as(r, "createcasing:copper_encased_shaft", &kind, "create:andesite_encased_shaft")?;
```

Refused when Create's block has a property the addon block lacks, or a value it can't take.

## How

- **State table** (`glue/states.rs`). `States::read` gives each of Create's block keys a range of engine ids, and
  `id(state)` looks the key up in `base`. An alias adds the addon's key with a per-state map, from each addon state
  to the engine id of Create's state with the same property values. The engine then sees Create's block and needs
  no change.
- **Writing states back.** Every state the glue writes goes through one place, `ServerLevel::set_state`. When the
  state is Create's and the block there is an alias of it, it writes the addon's state with the same properties
  instead. Checked only when an alias exists.
- **Names.** `level_block` (28 call sites) recognises Create's blocks by their `create:` name. It also looks up the
  alias names. Sixteen other places strip the `create:` prefix; each needs a look.
- **Block entity.** Found while drafting PR3: `block_entity_type_add_blocks` lets a block keep an entity of
  another type, but doesn't make the block create one. So the addon declares its own block entity type, as with
  `register_part`, and `acts_as` attaches to it every part Create attaches to the type of `create_block`. Most of
  Create's blocks share `create:kinetic`, which about 20 subsystems attach parts to; 34 attach sites in all. Each
  site would record its part, so that `acts_as` can attach it again. That is the bulk of this PR.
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
