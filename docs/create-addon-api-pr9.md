# `create::api`: other mods' blocks on moving contraptions

> Plan for a later PR, likely two, not written yet. Needs PR1, and PR4 for seats and doors that are aliases. Names
> and signatures are sketches until the code exists.

Some of this already works through Create's tags, with no API:
- `create:brittle`, `create:non_movable` and `create:movable_empty_collider` decide whether a block moves and how
  (`engine/src/movement_checks.rs`).
- `create:chest_mounted_storage` and `create:simple_mounted_storage` let a container ride as carried storage
  (`engine/src/mounted_menu.rs`).

Still to check: whether an addon container in `create:simple_mounted_storage` keeps its contents when it moves. Its
inventory is Sunrise's item storage, not a vanilla container's.

What's missing is behaviour while moving. `engine/src/actors.rs`' `Kind::of(block)` matches only Create's blocks:
drill, saw, harvester, plough, roller, deployer, contact and portable interfaces.

**Ports:** Interiors (chairs), Bells & Whistles (doors, steps), Power Loader (loaders on trains), Tweaked Controllers
(planned).

## What

| Item | Create anchor |
|---|---|
| `register_movement_behaviour(r, block, Box<dyn MovementBehaviour>)`: `start_moving`, `visit_new_position`, `tick`, `stop_moving`, disabled by contraption controls | `api.behaviour.movement.MovementBehaviour` |
| `register_moving_interaction(r, block, fn(...) -> bool)`: a player uses the block while it moves | `api.behaviour.interaction.MovingInteractionBehaviour` |
| `register_attachment(r, block, fn(&Query) -> Faces)`: which faces it hangs from | `BlockMovementChecks.isBlockAttachedTowards` |
| Client: draw the block's moving parts on the contraption | `MovementBehaviour.renderInContraption` |

## How

- **Engine:** `actors::Kind` gains `Addon(u16)`. The actor's context (position, motion, its saved data, the
  contraption's storage) is the same `MovementContext` Create's actors get. The addon's behaviour runs from the glue
  with plain values, never inside `with_world`.
- **Attachment:** `movement_checks::attached` and `unsupportive` take a name and properties. They also ask the
  registered attachment functions, after Create's own rules and before the tags.
- **Interaction:** `glue/interaction` already routes a use on a moving block to Create's seats and controls. It
  tries the registered interactions too.

## Cost

Assembly asks one more map per block it gathers. A moving contraption with no addon actors does no extra work each
tick.

## Checks

- Engine tests: an addon actor gets `visit_new_position` for each block it passes, and stops when contraption
  controls disable it.
- In game, a probe: an addon block on a moving bearing logs each new position and drops an item at each.

## Open questions

1. Should the first PR be movement behaviours only, with interactions and attachment in a second?
