# `create::api`: railway reads, then trains

> The railway reads landed as #829 (PR10a); the later train rounds (schedule entries, bogeys, track) are still
> plans. The text below is the plan they are built from.

Railways Navigator reads Create's trains today by decoding the compound in the `create:railway` attachment
(`create-railways-navigator/src/railway.rs`). That ties it to Create's saved format, which may change. Steam 'n' Rails
and Blocks & Bogies need far more: their own track, bogeys and edge points.

**Ports:** Railways Navigator (reads, schedules, display targets in PR8), Steam 'n' Rails and Blocks & Bogies
(bogeys, track).

## Round 1: railway reads (small)

| Item | Create anchor |
|---|---|
| `trains::stations(level) -> Vec<Station>`: id, name, position | `GlobalRailwayManager.stations` |
| `trains::trains() -> Vec<TrainInfo>`: id, name, speed, current and next station, carriages | `GlobalRailwayManager.trains`, `Train` |
| `trains::schedule(train) -> Option<ScheduleInfo>`: entries, current entry | `ScheduleRuntime` |
| `trains::arrivals(station) -> Vec<Arrival>`: predicted trains and times, as Create's display links compute them | `GlobalTrainDisplayData.prepare` |

All of them are server-side reads made through the glue's world, like PR1. Railways Navigator then drops its own
decoder.

## Round 2: schedule entries

`register_instruction` and `register_condition`, as `Schedule.INSTRUCTION_TYPES` and `CONDITION_TYPES`.
`engine/src/schedule.rs`' `Instruction` and `Condition` enums gain `Addon(u16)` with a saved compound. Create's
schedule screen draws an addon entry from data: an icon and a list of fields.

## Round 3 onwards: edge points, bogeys, track

Each is large and needs its own design note first:
- **Edge points:** `EdgePointType` with `TrackTargetingBehaviour`.
- **Bogeys:** `BogeyStyle`, `BogeySizes`, `AbstractBogeyBlock`.
- **Track materials and gauges:** `TrackMaterial`, `ITrackBlock`.

## Cost

Reads cost only when called. The later rounds add an `Addon` arm to matches that run per train per tick. That is one
branch, which the same kind of engine timing as PR2's should confirm.

## Checks

- Round 1: unit tests on a test railway (`glue/trains/test_server.rs`); in game, a probe that logs a train's next
  station and arrival time beside a Create display board showing the same.
