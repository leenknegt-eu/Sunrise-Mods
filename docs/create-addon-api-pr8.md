# `create::api`: display link sources and targets

> Plan for a later PR, not written yet. Needs PR1 only. Names and signatures are sketches until the code exists.

A display link reads a source block and writes lines to a target block. Upstream, addons add both through
`CreateBuiltInRegistries.DISPLAY_SOURCE` and `DISPLAY_TARGET`. In the port both lists are closed:
- `engine/src/display.rs` has `enum Source` (kinetic speed, stress, redstone power, time of day, and so on) and
  `enum Target` (nixie tubes, signs, display boards, lecterns).
- `glue/display/mod.rs`' `target_at` matches on Create's blocks and a few vanilla ones.

**Ports:** Railways Navigator. Its README says "Create's port has a closed list of display link targets".

## What

| Item | Create anchor |
|---|---|
| `register_display_target(r, block, Box<dyn DisplayTarget>)`: its size in lines and characters, and `accept(lines)` | `DisplayTarget.acceptText`, `provideSize` |
| `register_display_source(r, block, Box<dyn DisplaySource>)`: lines for a target of a given size, and its settings | `DisplaySource.provideText`, `initConfigurationWidgets` |

## How

- **Engine:** `Source` and `Target` gain `Addon(u16)`. The rules that lay out lines, flapping boards and the link's
  refresh stay Create's. An addon target only receives the final lines.
- **Glue:** `target_at` and the source lookup try the registered blocks after Create's own. Each addon call happens
  on the server thread outside `with_world`, as PR1's reads must.
- **Settings screen.** Create's link screen draws its settings from the source. An addon source declares its
  settings as data (a list of options) rather than drawing widgets.

## Cost

Only when a display link refreshes, which is every few ticks per link, and only for a source or target Create doesn't
already know.

## Checks

- Engine tests: an addon target of 2×16 gets the same lines a nixie pair would.
- In game, a probe: a link from a Create speedometer to an addon target logs the lines it receives.

## Open questions

1. Is a fixed list of setting options enough for addon sources, or do they need their own widgets?
