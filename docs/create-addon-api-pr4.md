# `create::api`: other mods' blocks acting as Create's

> Drafted by an agent for the [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods) addon ports.

The fourth phase of the addon API from #814. Many addon blocks are a Create block in another skin. Upstream, they
extend Create's block and block entity classes and inherit everything Create does with them. Examples:
- Create Encased's encased shafts, gearboxes and clutches;
- Copycats+'s shafts and cogwheels;
- Extended Cogwheels.

This PR gives a port the same with one call. It needs only #815.

## What

`create::api` gains `blocks`:

| Item | Create anchor |
|---|---|
| `blocks::acts_as(r, block, kind, create_block) -> Result<(), ActsAsError>` | an addon block class extending Create's (`ShaftBlock`, `EncasedShaftBlock`, `ClutchBlock`, …) with a block entity extending `KineticBlockEntity` |
| `ActsAsError`: `InvalidId`, `ReservedNamespace`, `UnknownCreateBlock`, `Unsupported`, `AlreadyRegistered`, `NoCreate` | |

`kinetics::RegisterPartError` gains `ActsAsCreate`. A block, or a block entity type, takes either `acts_as` or
`register_part`, not both: `acts_as` refuses a block registered with `register_part` or of its block entity type
(`AlreadyRegistered`), and `register_part` refuses the same the other way round. Both attach parts to the type, and
the registrar stops the game's start when a part is attached to a type twice.

```rust
let kind = r.block_entity_type("copper_shaft").blocks(&["copper_shaft"]).build();
create::api::blocks::acts_as(r, "mymod:copper_shaft", &kind, "create:shaft")?;
```

`kind` must list `block`. The SDK can't read a block entity type's blocks at registration, so `acts_as` can't check
this. If the block's block entity is of another type, or it has none, the block turns, but its kinetic state isn't
saved or drawn, and the game's log warns once per block.

This first version takes the shafts, cogwheels, large cogwheels, their andesite and brass encased forms, gearboxes,
clutches and gearshifts. It refuses others with `Unsupported`; seats, presses, depots, pipes and the rest come later.

What the block gets:
- **Its states read as Create's.** Each state reads as Create's state with the same value of each of Create's
  properties, so it turns, takes stress, and Create's rules for that block apply. The block may have properties of
  its own. It must have all of Create's properties and take all their values, since Create writes them. This is
  checked when a world opens; a block that fails acts as nothing, and the game's log warns why.
- **It stays itself.** A clutch powered by redstone, or a shaft turned by the wrench, keeps the addon's block and
  its own properties. Where the glue writes a state of Create's block, `ServerLevel::set_state` writes the addon's
  state with the same properties instead. A structure (bearing, pulley, piston) puts the block back as it was, also
  across a save.
- **Create's behaviour.** The block gets every part Create attaches to the Create block it acts as. Its block
  entity type gets every part and capability Create attaches to `create:kinetic`: the kinetic state saved and
  synced, its turning parts drawn, brackets, overstress effects, the goggles, and the rest.
- **Its own look.** Its model, shape and sounds are its own. A bare shaft, cogwheel or large cogwheel draws its own
  block model turning (the block sets `"render_shape": "ENTITYBLOCK_ANIMATED"`). An encased block, gearbox, clutch or
  gearshift draws its own casing with Create's turning shafts and cogs inside.

  Upstream differs here on purpose. Its default visual (`BracketedKineticBlockEntityVisual`) draws Create's shaft
  partial for a subclass of the shaft or cogwheel, and Create's large-cog partials for any large cog. Its fallback
  renderer draws a subclass's own state. Addons that want their own look register a renderer for their block entity
  type. Here Create's drawing is attached to the addon's type and the addon can't replace it, so the block's own model
  is the useful default: a copper shaft turns copper.
- **Its own data.** A contraption carries its block entity's own keys with it and puts them back. Create's derived
  kinetic keys are worked out again, as for Create's blocks.

What upstream does differently for a subclass, and this port follows:
- A casing doesn't encase it: `EncasingRegistry` holds only Create's own blocks.
- A belt connector refuses it as a shaft end: `ShaftBlock.isShaft` is `AllBlocks.SHAFT.has`.
- A steam engine doesn't drive it. An engine placed facing it, or the block placed in front of an engine, leaves it
  itself and unpowered: `SteamEngineBlock.isShaftValid` takes only Create's shaft and powered shaft. A structure
  landing it in front of an engine puts it back as itself, while Create's own shaft lands as a powered shaft, as in
  `Contraption.addBlocksToWorld`. The port didn't do this for Create's shaft before; it does now.
- The shaft line's placement helper takes its item, as upstream's `getItemPredicate` takes any
  `AbstractSimpleShaftBlock` item, and places the block itself. The line it walks counts cogwheels (`attachedPoles`),
  and its preview shows only on Create's own shafts (`getStatePredicate`).
- A rule that turns it into another block gives Create's block: sneaking with the wrench on an encased shaft leaves
  `create:shaft`.
- Picking it with the middle mouse button gives its own block: Create's horizontal gearbox gives
  `create:vertical_gearbox` only for itself.
- A tool that places a chosen block (schematicannon, worldshaper, symmetry wand) places that block, as upstream's
  plain `setBlock` does: `ServerLevel::replace_state` writes without the alias mapping that `set_state` does.

How it works:
- **Registration.** Create's subsystems attach their parts and capabilities through two recording helpers.
  `states::block_part(r, block, part)` (63 sites) and `kinetics::on_kind(r, |r, kind| …)` (26 sites) attach as
  before, and keep what they attached. `acts_as` then attaches the same to the addon's block and block entity type,
  in the same order. A type shared by several blocks gets them once. `docs/architecture.md` now says to attach this
  way.
- **Ids.** `States::read` gives an accepted block a run of engine ids after Create's, one per state. The engine's
  table entry for each is Create's state with the same properties, so the engine needs no change. `states::state`
  maps the id back to the addon's own state. That is what keeps the block through a structure or a save. `id(state)`
  is still one lookup.
- **Writes.** `ServerLevel::set_state` checks for an alias only when one exists in the game: one atomic load
  otherwise. A change made by property on the state already there (`set_property`, the wrench, redstone) keeps the
  block by itself.
- **Names.** `states::level_block`, used by the placement and survival callbacks, falls back to the alias table for
  a block outside `create:`. `trains::structure` and the contraptions count an alias's block entity as Create's when
  its block acts as one; a block of the same type that failed to act as Create's rides as another mod's block.
- **Swaps.** Replacing a block with a different block acting as the same Create block (an alias and Create's own) gives
  a new block entity in the game, so the engine sees a removal and a placement, and the new block entity gets its
  speeds.
- **Refusals.** `acts_as` and `register_part` also refuse `create:kinetic` itself as the block entity type.

`docs/addon-api.md` is new: a guide to `create::api` for addon authors, PRs 1 to 4. For what comes next it links
#814. The README and `docs/architecture.md` link it.

Not in this PR:
- blocks other than the transmission ones above;
- an addon's own partial models for the turning parts of encased blocks, gearboxes, clutches and gearshifts;
- aliases declared from data with no code (`data/<ns>/create/aliases/*.json`);
- per-block containers (`block_container`), which none of the supported blocks have.

## Checks

### After the first review

The review found that a steam engine rewrote a shaft acting as Create's into Create's powered shaft, and back into
`create:shaft` when the engine went. The fixes are above. See "Round 1: the review of #818" in `VALIDATION.md`.
`API_GAPS.md` gains the missing registration-time read of a block entity type's blocks, behind the new warning.

- `cargo sunrise-mod check`: pass, with the same 544 warnings as main. `build`, and the `.smod` checked against
  `814d486`: `made for`. The seven probes with `--with` this branch: pass. `tools/create-data`: pass.
- `fmt --check` and `clippy --all-targets -D warnings`: pass.
- Glue tests: 583 pass, 4 of them new:
  - an engine facing a shaft acting as Create's leaves it itself, and so does the engine's removal;
  - a structure lands Create's shaft in front of an engine as a powered shaft, and another mod's as itself;
  - the placement helper takes another mod's shaft item, and only Create's shaft in front of an engine is powered;
  - Create's speed fields go only into a block entity of the type given to `acts_as`.

  Each failed against the code without its fix.

In game, in single player and on a dedicated server with a remote client, each next to Create's own:

| Check | Probe's shaft | Create's shaft |
|---|---|---|
| An engine placed facing it | Stays itself | Becomes `create:powered_shaft` |
| That engine removed | Still itself | `create:shaft` again |
| Placed by a player in front of an engine | Placed as itself | Placed as `create:powered_shaft` |
| Lowered in front of an engine by a rope pulley | Lands as itself | Lands as `create:powered_shaft` |

Also:
- Broken with a pickaxe, the probe's shaft dropped its item. In single player it first dropped nothing: its block
  uses the iron chain template, which needs a tool, and the probe hadn't tagged it `mineable/pickaxe`. With the tag
  it dropped on the dedicated server.
- In single player:
  - the probe's shaft item on Create's shaft line placed the probe's shaft at its end, and Create's item on the probe's
    shaft placed Create's shaft;
  - middle-click picked the probe's shaft.
- In single player, a copper encased cogwheel acting as `create:andesite_encased_cogwheel` turned and drew as
  Create's. With `top_shaft` and `bottom_shaft` false, it passed nothing to the shaft after it, as Create's; with both
  true, 16 RPM.
- A shaft whose block entity type doesn't list it warned once, turned, and wasn't drawn. Both runs.

### Before the review

The branch is on main after #817 (`30e54a1e`). Everything below was run after that rebase; see the section after
the review's in `VALIDATION.md`.

- `cargo sunrise-mod check`: pass, with the same warnings as main. `cargo sunrise-mod build`, and the `.smod`
  checked against `814d486`: `made for`.
- `fmt --check` and `clippy --all-targets -D warnings`, for `create/` and the engine: pass.
- Glue tests: 579 pass, 11 of them new. They check:
  - the map from an addon block's states to Create's, with a property of its own and another order;
  - refusal for a missing property, a missing value, or an extra value;
  - in the fake server, a copper clutch acting as Create's clutch:
    - its own ids, which map back to its state and carry the clutch's facts;
    - a structure's numbering keeps it;
    - the network gets a clutch when it is placed;
    - Create's powered state written onto it keeps the copper block and its property;
    - `replace_state` puts Create's own block there instead;
    - another block replaces it;
  - `acts_as`'s refusals, `create:kinetic` among them, and the refusals between `acts_as` and `register_part` both
    ways;
  - a copper shaft replaced by Create's shaft is taken out of the network and put in again, so the new block entity
    gets its speed;
  - a copper shaft and a copper large cogwheel are drawn with their own models;
  - brackets stay on through a change of the block's own property, and come off when its axis changes;
  - middle-click on a block acting as Create's gearbox doesn't give `create:vertical_gearbox`;
  - Create's saved fields aren't written onto other blocks of a shared type;
  - a structure carries the block's own block entity data, also for a block that failed to act as Create's.

  Before the rebase, with the write-back disabled, the clutch test failed.
- Engine tests: 1466 + 1 pass. The engine is unchanged.
- The probe below, and `client3`, `client2`, `kinetic-parts`, `edge`, `reload` and `rewrite` from #815 to #817,
  checked with `--with` this branch: pass.

In game, a test mod declared seven blocks acting as Create's, each with an `oxidation` property Create's lack:
- a copper shaft, clutch and encased shaft;
- a copper cogwheel, large cogwheel, gearbox and gearshift.

It also declared a bad clutch with no `axis`. Each rig of the probe's blocks had a twin of Create's own, each turned
by a creative motor. It ran in single player and on a dedicated server (`sunrise-server`, offline on 127.0.0.1) with a
remote client.
- The bad clutch was refused, with a warning in the game's log on both sides. `register_part` on a block acting as
  Create's, or on another block of its type, was refused.
- Speeds matched Create's rigs at every position, on the server and the client, in both runs. That covers the shafts,
  the clutch, and the cogwheel meshed with a cogwheel (−16). It also covers the gearbox and its side shaft, the
  gearshift, and the large cogwheel with its meshed cogwheel (32).
- A redstone block powered the copper clutch and the copper gearshift. Each stayed the probe's block with
  `oxidation=weathered,powered=true`. The clutch stopped what was behind it, and the gearshift reversed it, as
  Create's did.
- The belt connector took neither copper shaft: no first shaft was recorded and no belt placed. On Create's shafts
  it placed a belt. Both runs.
- A bearing carried a copper shaft, drawn turning on the contraption. It put the shaft back as
  `apiprobe:copper_shaft[axis=x,oxidation=weathered]`. Both runs. A bearing started by its motor with a copper
  shaft on it took it by itself, as it does Create's shaft.
- Breaking and replacing the first shaft gave the same results on both lines.

After the fixes that came from a last review against #815 to #817's notes, in single player (and on the dedicated
server where it says so):
- Each copper block was drawn with its own model, turning; the image changed between frames at every copper shaft
  and gear, and not at the still blocks. The same on the remote client.
- `/setblock` of Create's shaft over a copper shaft, and back, gave the new block 16 RPM, on the server and the
  client. Both runs.
- On the server, registration, turning, the gears, the redstone and the client's reads gave the same results as
  before the fixes.
- A wooden bracket stayed on a copper shaft through an `oxidation` change and came off when its axis changed.
- A bearing carried a copper shaft holding `Custom: 42` and put it back with it.
- Middle-click on the copper gearbox picked nothing (the probe's block has no item); on Create's gearbox it picked
  `create:vertical_gearbox`, as upstream.

Before the rebase (same code paths), in single player:
- The wrench turned the copper shaft and kept it the probe's block.
- Sneaking with the wrench on the encased shaft left `create:shaft` on both lines.
- A casing didn't encase the copper shaft, and did encase Create's.
- Create's shaft model was drawn turning at the copper shafts. The fixes changed this to the block's own model.
- After a save and reload, everything was as before.
- A rope pulley carried a copper shaft down and put it back as the probe's block, also when the world was saved and
  reopened mid-move.

  On this branch's first build, where the block read with Create's state's ids, the pulley put back `create:shaft`.
  That is why each state now has an id of its own.

Not tried in game:
- goggles and overstress effects on a block acting as Create's (they come from the same attachments as the turning);
- the brass encased forms;
- a belt from Create's shaft to a block acting as one.

Two things on the first runs looked wrong, but both are Create's behaviour, the same with Create's own shaft:
- The shaft placed on the bearing at setup was gone a tick later. The probe placed the motor, the bearing and the
  shaft in one tick, and Create's bearing assembles when it starts turning, so it took the shaft at once.
- The test then put a new shaft into the turning structure's space with `/setblock`. So the first click took that
  structure apart and put its shaft back over the new one, turned to the nearest quarter.

Both were then made on purpose with fresh bearings, side by side, one with the probe's shaft and one with Create's.
Both behaved the same, and the placed Create shaft dropped as an item, as upstream's `addBlocksToWorld` does.

## Cost

For a game with no alias, nothing changes:
- The recording helpers run once, at registration.
- `id(state)` is the same lookup.
- `set_state` and `level_block` add one atomic load.

With an alias, a write to a position also reads the state there.

## Open questions

1. A bare shaft or cog acting as Create's draws its own model turning, where upstream's default visual draws Create's
   partials (see above). Is that the right default, or should an addon choose, or name partial models of its own?
2. Which vanilla templates should an addon use for each Create block, so its shape and placement match? The probe
   used `iron_chain` for the shaft and cogwheels and `quartz_pillar` for the rest, as Create's own data does.
3. Should an alias also be possible from data, for addons with no code?

Create's machines come next for `acts_as`, in families, as the roadmap on #814 lists.

Generated with AI
