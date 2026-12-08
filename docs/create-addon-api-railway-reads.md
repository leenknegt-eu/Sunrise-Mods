# `create::api`: railway reads

> Drafted by an agent for the [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods) addon ports.

The train area from #814, its first and smallest step: reads of Create's railway for another mod, needing only #815.
Our port of Railways Navigator reads Create's trains today by decoding the `create:railway` attachment's compound.
That ties it to Create's saved format and to when Create last saved it. This PR gives it a supported read of the live
railway instead.

## What

`create::api::trains`, server side:

| Item | Create anchor |
|---|---|
| `stations() -> Vec<Station>`: level, position, name | `GlobalRailwayManager.stations`, `GlobalStation` |
| `trains() -> Vec<Train>`: id, name, derailed, speed, schedule, the station it stands at, the station it drives to | `GlobalRailwayManager.trains`, `Train.getCurrentStation`, `navigation.destination` |
| `Schedule`: entries, cyclic, current entry, phase, paused, title | `Schedule`, `ScheduleRuntime` |
| `Entry`: instruction, last transit time, dwell | `ScheduleRuntime.predictionTicks`, `estimateStayDuration` |
| `Instruction`, `Phase` (`#[non_exhaustive]`) | `ScheduleInstruction`'s five kinds, `ScheduleRuntime.State` |

```rust
for t in create::api::trains::trains() {
    let next = t.destination.map(|s| s.name);
    // ...
}
```

- Each read copies the railway as it stands now, through `try_with_world`. It's empty while no world is open, or when
  called from inside one of Create's own callbacks.
- The types are the API's own, `#[non_exhaustive]`, never the engine's.
- Additions only: `api::VERSION` stays 1.
- No engine change. No new hooks. Nothing on any hot path.

Not in this PR (later steps of the train area in #814): schedule instructions and conditions of other mods, edge
points, bogeys, track materials. The arrivals Create's display links show (`GlobalTrainDisplayData`) are left out too,
because the Navigator computes its own from the transit and dwell times.

## Checks

The branch is on #815. See the new section at the top of `VALIDATION.md`:

- `cargo sunrise-mod check`: pass, with the same warnings as main.
- `fmt --check` and `clippy --all-targets -D warnings`: pass.
- Glue tests: 551 pass, 3 of them new in `api::trains`:
  - stations read with their level, position and name;
  - trains read with their schedule, their phase, the station they stand at and the one they drive to, and each
    entry's transit and dwell. The dwell counts the first condition group made only of delays, and is `None` when
    there's none;
  - no world, or a read from inside one of Create's writes, reads an empty railway.
- Engine tests: 1442 + 1 pass; the engine is unchanged.
- `build`, then `check create.smod --build 814d486…`: pass (`made for`).
- A dependent mod logging both reads, checked with `--with` this branch: pass.

In game: see the probe below.

## Open questions

1. Should `trains()` also give each carriage's position, for maps?
2. Should the arrivals Create's display links compute be a read too, so every addon shows the same times?

Generated with AI
