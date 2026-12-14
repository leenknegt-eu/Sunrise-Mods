# `create::api`: other mods' blocks as kinetic parts

> Drafted by an agent for the [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods) addon ports.

The second phase agreed in #814, opened after #815 merged.

The second step of the addon API. Another mod's block can now carry, drive and load Create's rotation: a motor that
turns Create's shafts, a generator that loads them, a shaft or gearbox of its own. Until now only Create's own blocks
could be nodes in a network, so every addon motor, alternator and stress consumer we've ported is inert or reads
speed one-way.

## What

`create::api::kinetics` gains:

| Item | Create anchor |
|---|---|
| `KineticPart` (`#[non_exhaustive]`; built with `shaft`, `half`, `gearbox`, `with_cog`, `with_rotation`, `generating`, `with_impact`) | `IRotate.getRotationAxis` / `hasShaftTowards`, `ICogWheel`, `GeneratingKineticBlockEntity.getGeneratedSpeed`, `BlockStressValues` |
| `Axis`, `Cog`, `Rotation` (`Straight`, `Gearbox`, `Split(f32)`) | `RotationPropagator.getAxisModifier` |
| `PartQuery { state, properties, data }`, `PartFn` | what a part is asked from: the state and its block entity's data |
| `register_part(r, block, kind, part) -> Result<(), RegisterPartError>` | the block becomes `IRotate` with a kinetic block entity of type `kind` |
| `RegisterPartError` (`#[non_exhaustive]`: `InvalidId`, `ReservedNamespace`, `BlockEntityPart`) | refuses ids that aren't `namespace:path`, and `create:` and `minecraft:` |
| `FIGURE_LIMIT` (1,000,000) | the most a part's speed, capacity or impact counts as |
| `refresh(host, level, pos) -> bool` | `KineticBlockEntity.switchToBlockState`, `GeneratingKineticBlockEntity.updateGeneratedRotation`, or `updateCapacityFor` / `updateStressFor` |

```rust
// The addon's register():
let kind = r.block_entity_type("motor").blocks(&["motor"]).build();
create::api::kinetics::register_part(r, "mymod:motor", &kind, |q| {
    let face = facing(q.property("facing")?);
    Some(KineticPart::half(face).generating(rpm_from(q.data), 8.0))
})?;
// After its block entity's setting changes:
create::api::kinetics::refresh(host, level, pos);
```

How it works:

- **Engine:** `CreateWorld::set_addon_part(dim, pos, Option<Part>)`. A part that changes while it runs changes the
  way Create's own block entity does (`Kinetics::change_addon_part`):
  - A new shape (axis, shafts, cog, rotation) leaves the network first, as `switchToBlockState`, and joins again on
    its next tick.
  - A new generated speed alone goes through `update_generated_rotation`.
  - New stress figures alone update the network in place, as `updateCapacityFor` / `updateStressFor`, with no detach
    and no flicker.

  `None` removes the part, and also clears what a part the solver broke left. The position is listed once in its
  column, so `column_unloaded` drops it. It is also registered in the level's walk of its block entities, as a Create
  block entity is, so a part placed after that walk (by a command, or another mod's tick) still gets its first
  kinetic tick. The walk gives a position with a part but no Create state its kinetic turn. The solver is unchanged:
  an addon part is a `Part` like any other.

  Around a chunk load, an addon part loads as it was saved (`Kinetics::restore_addon_part`), and the part its mod
  gives now, or any change to it, waits while its network may still hold saved parts that haven't had their first
  tick: the part itself was loaded and hasn't ticked, or a saved part loaded since the last solve's walk. Their first
  tick (`initialize`, `addSilently`) takes their saved share out of the network's figures, so a change reaching them
  first would count it twice. The solve applies the change after its walk. A change made while nothing is loading
  applies at once.
- **Glue (`glue/addon_parts.rs`):**
  - `block_changed` places, changes or removes the part. Removal runs before Create's subsystems, placement after,
    so a Create block replacing an addon block (or the reverse) starts clean.
  - `register_part` attaches a Create `BlockEntityPart` to the addon's own block entity type, once a type, however
    many blocks share it. Its `block_entity_on_load` sets the part again on chunk load and restores the saved
    kinetic state.
  - A contraption that puts an addon block back with its data (`replace_data`) asks the addon's mod for the part
    again with that data, where Create's world holds a part and no Create block (two lookups for any other block
    entity).
  - A game with no registered block pays one atomic load per block change. With some registered, it pays a
    `state_block` lookup and a scan of the registered names.
- **Saving**, in the addon block entity's own data, as #814 asked:
  - Create's existing publication writes `KineticState`, and the speeds (`Speeds`, `Theory`, `Over`,
    `create:source_face`), into it, exactly as for its own block entities. Each save also writes `create:part`, the
    part as the network counted it (its shape and figures). On load, `restore_addon_state` reads them back.
  - An addon that rewrites its data and drops those keys loses nothing. Create's part on the addon's block entity
    type writes them again at every save (`block_entity_save_additional`, `KineticBlockEntity.write`), from the
    engine's live state, over anything stale. `refresh` also has them written again at the level's next
    publication.
  - A block entity loaded without the keys, or with ones Create can't read, doesn't panic. Its part joins its network
    afresh on Create's next tick, as a newly placed one does.
  - This is documented on `PartQuery::data` and `register_part`.
- Figures that aren't finite count as 0, huge ones as ±`FIGURE_LIMIT`, and negative capacity or impact as 0, so a bad
  addon can't poison a network.
- Additions only: `api::VERSION` stays 1.

Not in this PR (each is its own later step in the proposal):
- Client reads and drawing for addon blocks (`client::*` still answers only for Create's blocks; the addon draws its
  own block from the synced keys if it sends them).
- A speed-change callback.
- Behaviour aliases (an addon block that *is* a Create block).
- Stress values as data.

## After the review

The review found that a part changing while it runs went wrong in five ways. All are fixed in `79e4392`, with tests
that fail on the code before it:
- a running motor whose part changed but not its speed stopped for good;
- a load whose impact changed often was broken by the flicker tally;
- a shape and a speed changing together kept the old connections;
- a motor loaded at its saved speed, not its mod's;
- `register_part` took any id.

The changes are listed under **How it works** above. Testing them in game on the old code found a sixth: two
`register_part` calls with one block entity type (two blocks sharing a type, or a block registered twice) stopped the
game from starting, because the SDK refuses a part attached twice. Create's part is now attached once a type.

New tests:
- Engine, 11 in `world`:
  - a running motor turned to another face;
  - a running motor's stress figures changed;
  - a load's impact changed every tick for 400 ticks: never broken, flicker score 0;
  - a driven motor turned away, at −8 on the far face and at 4 facing up;
  - a large cog that loses its cog;
  - a motor loaded after its mod's speed changed;
  - a motor stopped and started in place;
  - a driven load that changes shape;
  - a column unloaded and loaded;
  - a state that isn't a part, and back;
  - a part the solver breaks five times, leaving no walk or column entry.
- API, 3 in `api::kinetics`: huge figures count as the limit; the refused ids; a motor saved at 16 loads at 64, 8 or
  −16 when its mod says so.
- Glue, 1: a block entity type takes Create's part once.

In game, single player on Dev `814d486`, one probe mod and one world. The same probe also ran on the commit before the
review (`7f688c2`), with a copy that skips the refused ids:

| Case | This branch | Before |
|---|---|---|
| `register_part` with `create:shaft`, `minecraft:furnace`, `motor`, `apiprobe:`, `:motor`, `Apiprobe:motor`, `apiprobe:mo tor` | Each refused | Each `Ok`; the game refused to start |
| `apiprobe:motor` twice and `apiprobe:motor2`, one block entity type | `Ok`; `motor2` turns a shaft at 32 | (part of the refusal above) |
| A lone 32 RPM motor `/setblock` from `facing=east` to `up` and back | Motor, east shaft, up shaft: `32, 32, 0` → `32, 0, 32` → `32, 32, 0` | `0, 0, 0` from the first turn on |
| A motor at 8 driven at 16 through a shaft, turned east at −8, then up at 4 | `16, 16, -8`, then `16, 16, 4` | Destroyed |
| A motor and a 512 SU load; `cap` 4, 32, 1, 8, 32 per RPM with `refresh` | Over, turning (512 of 1024), over, over, turning | Capacity 0 and everything at 0 from the first change |
| The load's impact between 1 and 2 every tick for 400 ticks | 32 RPM throughout, the load there at the end | Destroyed by t=350 |
| A 512 RPM motor placed on a creative motor's line, 9 times | Gone each time, the line at 16; a load placed there afterwards turns | The same |
| A line at x 4000, `forceload remove`, then `forceload add` | `None` while unloaded, then 48 RPM as before | The same |
| The same, its `rpm` set to 24 with no `refresh` just before the unload | Loaded at 24 | Loaded at 48, the saved speed |
| A motor at `rpm` 64 pushed by a mechanical piston | 64 | 64 too: this case doesn't show the contraption's `refresh` is needed |

## After the second review

The second review found that a network's stress and capacity could go wrong around a chunk load and stay wrong:
- a stress change between a part's load and Create's first tick counted the part twice;
- a motor loading at a new speed (the `EveryLoad` of the first round) left the old figures counted.

Both are fixed in `7e7149d`. An addon part now loads as it was saved, and the part its mod gives now waits until its
loaded network has had its first tick (see **How it works**). Saving only the generated speed wasn't enough: the
random test below found a motor whose shape and capacity both changed while unloaded keeping a stale capacity, so
Create saves the whole part (`create:part`). Also: `RegisterPartError` prints the SDK's error with `Display`, and the
contraption's refresh asks only where Create's world holds an addon part.

New tests, each checking the network's totals; all fail on `79e4392`:
- Engine, 4 in `world`:
  - a load whose impact changes every tick, the first change before Create's first tick after each of 3 loads, in
    both load orders;
  - a motor loaded at −16, 8, 32, 16 and −4 RPM in turn, in both orders, read after 20 ticks and after 200 more;
  - a motor whose capacity, shape and speed changed while unloaded;
  - 200 seeded random runs of 60 steps: shape, speed, capacity and impact changes, some while unloaded and loaded in
    either order, some in a load's tick. After each step the network counts each part's figure at its speed, once,
    on the parts and in the network's own sum. Run once at 3,000 runs: pass.
- API, 1: the same through the glue's save and load, with the part the motor turns saved too, in both orders, five
  loads in a row. Glue, 1: `create:part` round-trips, and bad values aren't read.

In game, single player on Dev `814d486`, a new probe with lines of a motor, Create's shaft and a load, unloaded and
loaded again every 100 ticks, five times, read every 10 ticks and on each of the first 5 ticks after each load:

| Case | This branch | `79e4392` |
|---|---|---|
| A load whose own block entity ticker changes its impact between 2 and 3 every tick | Stress its impact times 16, capacity 128, at every reading over about 10,600 ticks | The same |
| The same, changed from `level_tick_pre` instead, or by the motor's own ticker | As above | The `level_tick_pre` one a tick behind on each load's first tick, then right |
| Six lines whose motor's speed changes while unloaded (16, −16, 64, 16, 8, −32), the motor placed first or last and at either end | That speed from the first tick after each load, stress 6 and capacity 8 per RPM of it, never overstressed | The same |

5,334 readings on this branch, each as expected. In game the old code's totals didn't grow, so these probes didn't
reach the window the engine tests show. The fix is shown by those tests; the game shows the fixed branch right in
every case.

## Checks

The branch is on main at #815 (`32530f5`). It takes #815's review changes as they are: the server's `speed` and
`face_speed` take the host, and `Stress.impact` is `Stress.applied`. See the section on this branch in
`VALIDATION.md`:

- `cargo sunrise-mod check`: pass, with the same warnings as main.
- `fmt --check` and `clippy --all-targets -D warnings`: pass.
- Glue tests: 564 pass: 9 new in `api::kinetics`, 1 in `glue::addon_parts` and 1 in `glue::kinetics`, 6 of them from
  the reviews. The first round's cover:
  - each builder giving the engine part Create builds for its own block of that shape;
  - figures that aren't finite counting as 0;
  - an addon motor driving a Create part, with the reads answering for both;
  - a save after the addon dropped Create's keys or left them stale: the keys are written again from the live state,
    the addon's own key is kept, and the world loads from them turning as before;
  - a load with no keys, a `KineticState` that isn't a compound, or one with nothing readable in it: no panic, and the
    part turns again on the next solve.
- Engine tests: 1464 + 1 pass, 21 of them new, 15 from the reviews (above). The ones #814 asked for:
  - an addon source: `another_mods_part_turns_create_shafts`;
  - an overstressed network: `another_mods_part_can_overstress_a_network_and_free_it`. An addon load of 128 SU on an
    addon motor's 64 stops the network (overstressed, speed 0 on all three parts), and `set_addon_part` with a
    smaller impact frees it again;
  - removal: `another_mods_part_that_goes_stops_what_it_turned`;
  - worlds without addon parts solve exactly as before: `worlds_without_another_mods_part_solve_as_before`. It runs a
    build of Create's own blocks for 40 game ticks, with two lines of motors meeting head-on, a shaft broken and put
    back, and a motor taken away. It hashes every part's speed, network and overstress after each tick, and every
    event. The hash is the one main at #812 (`0df36eb`) gives for the same run. It also checks that a world where an
    addon part came and went gives the same hash.
  - Also: `…_changes_in_place_and_leaves_with_its_column` and `…_placed_after_the_level_walk_turns_on_its_next_turn`.
- The same comparison at scale: the 32,768-block build from **Cost** below, run for 200 ticks with a shaft broken or
  put back each tick, gives the same hash of every part and event on main and on this branch.
- The engine's own `fmt --check` and `clippy --all-targets -D warnings`: pass.
- `build`, then `check create.smod --build 814d486…`: pass (`made for`).
- `tools/create-data`: `registry --out ../../create --check` and its 65 tests pass (the tool is unchanged).
- Four dependent mods that declare blocks and call `register_part` and `refresh` (the last one also its own block
  entity tickers), checked with `--with` this branch: pass.
- Every check above was run again after each review's fixes: pass.
- In game, the probe below on a dedicated server of Dev `814d486`, and both probes again in single player on main at
  #815: pass.

The hooks themselves (`block_changed`, the on-load part, `refresh`) have no unit test, because the SDK's fake host
answers no block names. The probe below exercises all three in game. It ran on a dedicated server of Dev `814d486`,
exported by `sunrise-launcher 1.4.1` (`native-build --server-output`), with this branch's `create/` and the probe built
together:
- The motor placed by `/setblock`: 32 RPM on the motor and shaft, +32 and −32 on the gearbox's west and east faces,
  capacity 256.
- At t=200, `rpm` set to 64 and `refresh`: `true`, then 64 RPM and capacity 512 on the same tick.
- At t=300, the motor removed: the motor reads `None`, the shaft and gearbox 0, capacity 0.
- In a second run, the world saved with the motor at 64 RPM and the server started again: 64 RPM and capacity 512 from
  the block entity's load alone.
- PR1's read probe on this branch: as on PR1.

The first run found a bug: the placed motor sat at 0 RPM until `refresh`, because it was never in the level's walk of
block entities. The `set_addon_part` change above fixes it, and the last engine test above fails without it. Every
result listed is from the runs after the fix, which gave the same results before and after the rebase onto #812.

A second probe, after #814, ran on the same server build with this branch:
- The motor's data replaced without Create's keys and no `refresh`: the reads stayed at 32 RPM. After `refresh`, the
  keys were back by the next check.
- An addon load placed against the gearbox overstressed the network (impact 512 against capacity 256, everything at
  0). A smaller impact and `refresh` freed it (32 RPM, 128 against 256).
- The motor's data replaced again just before `stop`, so the save started from data without Create's keys. On the
  next start the keys were there and the network turned as it was saved.
- No panic or error in either log.

After #815's review, both probes ran again in single player on Dev `814d486`, and once more on main at #815, so the
server reads ran on the integrated server. The probes changed only to pass the host to `speed` and `face_speed`.
Every result was as above: 32 RPM and capacity 256, then 64 and 512 after `refresh`, everything at 0 once the motor
went; and the rewritten data, the overstress (`applied: 512.0, capacity: 256.0`), its release (`applied: 128.0`) and
the second start. The run with the motor kept and its world started again wasn't repeated; the second probe's second
start covers a load from the saved keys.

Not tried in game: a client (drawing and goggles on an addon part). That's the next phase.

<details><summary>Probe mod (<code>src/lib.rs</code>, plus <code>data/apiprobe/sunrise/block/motor.json</code>: an iron-block template with a six-way <code>facing</code>)</summary>

```rust
//! A throwaway probe: does a block of another mod join the running Create's network through
//! `create::api::kinetics::register_part`, turn Create's shafts, change with `refresh` and stop
//! them when it goes?
use create::api::kinetics::{self as k, KineticPart, PartQuery};
use mod_api::{
    Compound, DimensionKey, Direction, Hooks, HostSide, LevelTickPostEvent, Registrar,
    RegistrationContext, Tag,
};
use std::sync::atomic::{AtomicU32, Ordering};

const MOTOR: [i32; 3] = [0, 100, 0];
const SHAFT: [i32; 3] = [1, 100, 0];
const GEARBOX: [i32; 3] = [2, 100, 0];
static TICKS: AtomicU32 = AtomicU32::new(0);

/// The probe's motor: a shaft end on its facing, turning at its block entity's `rpm` (32 until
/// set), with 8 stress units of capacity per RPM.
fn motor(q: &PartQuery<'_>) -> Option<KineticPart> {
    let face = match q.property("facing")? {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        _ => Direction::East,
    };
    let rpm = match q.data.get(&"rpm".into()) {
        Some(Tag::Int(rpm)) => *rpm as f32,
        _ => 32.0,
    };
    let positive = matches!(face, Direction::Up | Direction::South | Direction::East);
    Some(KineticPart::half(face).generating(if positive { rpm } else { -rpm }, 8.0))
}

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let kind = r.block_entity_type("motor").blocks(&["motor"]).build();
        let done = k::register_part(r, "apiprobe:motor", &kind, motor);
        log::info!("[apiprobe] register_part -> {done:?}");
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        let level = event.level;
        if level.dimension() != DimensionKey::OVERWORLD {
            return;
        }
        let t = TICKS.fetch_add(1, Ordering::Relaxed);
        let run = |host: &mut dyn mod_api::ServerHost, cmd: &str| {
            let ok = host.commands().run_command(cmd);
            log::info!("[apiprobe] t={t} /{cmd} -> {ok}");
        };
        match t {
            40 => {
                run(host, "forceload add 0 0");
                run(host, "setblock 1 100 0 create:shaft[axis=x]");
                run(host, "setblock 2 100 0 create:gearbox[axis=y]");
                run(host, "setblock 0 100 0 apiprobe:motor[facing=east]");
            }
            // Expect 32 RPM along the shaft, opposite signs on the gearbox's west and east.
            200 => {
                let set = host.block_entity(level, MOTOR).map(|e| {
                    let data = Compound::from([("rpm".into(), Tag::Int(64))]);
                    e.merge_data(host, data)
                });
                log::info!("[apiprobe] t={t} rpm 64 set={set:?} refresh={}", k::refresh(host, level, MOTOR));
            }
            // Expect 64 RPM.
            300 => run(host, "setblock 0 100 0 minecraft:air"),
            // Expect the shaft at 0 and the motor's position reading None.
            420 => {
                log::info!("[apiprobe] done");
                host.commands().run_command("stop");
            }
            _ => {}
        }
        if t > 40 && t % 20 == 0 && t <= 400 {
            log::info!(
                "[apiprobe] t={t} motor={:?} shaft={:?} gearbox west={:?} east={:?} stress={:?}",
                k::speed(&*host, level, MOTOR),
                k::speed(&*host, level, SHAFT),
                k::face_speed(&*host, level, GEARBOX, Direction::West),
                k::face_speed(&*host, level, GEARBOX, Direction::East),
                k::stress(level, SHAFT),
            );
        }
    }
}
```

</details>

## Cost

A game with no addon part pays almost nothing for this:
- Each block change reads one flag twice.
- The level's block-entity walk looks for an addon part only at a position with no Create state, and only an addon
  part puts one there.

Timed in the engine alone, with 32,768 of Create's own kinetic blocks and one shaft broken or put back each tick, this
branch's game tick was within 0.6% of main's: 4.88 against 4.85 ms. Ten rounds alternated the two engines on one
pinned core, and the difference is smaller than the spread between rounds.

Timed in game on a dedicated server, with 16,384 kinetic blocks and 4,096 block changes a tick under `/tick sprint`:
- With a part registered, so that every block change takes the registered path, whole ticks were no slower than
  without one: 22.1 against 22.4 ms.
- Then main against this branch, five rounds each on a fixed world seed and pinned cores. This branch's median was
  inside main's range on every measure: 3.07 against 3.06 ms with the build turning, and 20.96 against 20.86 ms with
  the block changes. The largest gap was the block changes alone, 0.15 ms for 4,096 of them (under 1%).

`VALIDATION.md` has the numbers. They were taken before the rebase onto #815, whose changes don't touch the paths
timed: the block changes, the block-entity walk and the solve. Nor do the review's fixes, except one: Create's own
`update_generated_rotation` now calls the network update it shares with the addon path, unchanged. They weren't
timed again; `worlds_without_another_mods_part_solve_as_before` still gives the same hash. The second review's fix
costs Create's own parts a flag set per block entity load and an empty-list check per solve.

With an addon part registered, each block change also asks the game for the changed blocks' names, to see whether
they are registered.

## Open questions

1. `register_part` takes both the block and its block entity type, because the block entity hook is what hears a
   chunk load. Would you rather Create find addon blocks some other way?
2. Should `refresh` also run on the addon's own block entity data changes automatically, or stay explicit?

Generated with AI
