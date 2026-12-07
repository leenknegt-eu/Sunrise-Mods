# Add `create::api`: kinetic reads for other mods

> Drafted by an agent for the [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods) addon ports.

The first phase of the addon API agreed in #814: `create::api` under the issue's three rules, kept to what a port
needs today, with `api::VERSION` raised only on a breaking change. It lets another mod read Create's rotation through
a supported interface instead of Create's private block entity data. Create's own behaviour is unchanged.

## Why

An addon that declares `create` under `[dependencies]` gets Create's root crate, but that crate exports no `pub`
items. Eight of our ports therefore read a neighbouring shaft's speed from the `Theory` and `Speeds` keys of a
`create:kinetic` block entity's NBT. That ties them to Create's saved format, and it can't tell an overstressed network
from a turning one or a gearbox's reversed face from its source face. This PR gives them one supported read. The
later phases are listed in #814; this PR stands on its own and commits to none of them.

## What

`create/src/api/` (`pub mod api` in `lib.rs`):

| Item | Create anchor |
|---|---|
| `api::VERSION` (1) | |
| `kinetics::speed(level, pos) -> Option<f32>` | `KineticBlockEntity.getSpeed` (0 while overstressed) |
| `kinetics::theoretical_speed(level, pos) -> Option<f32>` | `KineticBlockEntity.getTheoreticalSpeed` |
| `kinetics::face_speed(level, pos, face) -> Option<f32>` | speed with the block's ratio for that face (`RotationPropagator.getAxisModifier`) |
| `kinetics::stress(level, pos) -> Option<Stress>` | the network's stress, capacity and `isOverStressed`, as a stressometer reads them |
| `kinetics::client::{speed, theoretical_speed, overstressed}(host, level, pos)` | the same, on a client, from what the block entity last sent (as goggles read it) |

- The server reads go through `try_with_world`. A read from inside one of Create's own writes, from another
  thread, or in a level Create hasn't opened answers `None` instead of panicking.
- The API takes and returns `mod_api` types and its own (`Stress` is `#[non_exhaustive]`), never `create_engine`'s,
  so the engine stays free to change. `docs/architecture.md` gets a layout row and a rule saying so.
- No engine change. No new hooks. Nothing on any hot path.

## Does an addon reach the running Create?

`create`'s glue keeps its world in a thread-local, so this only works if an addon calls into the same copy of Create
that the game runs. The build says it does: `cargo sunrise-mod` compiles `create` as a Rust `dylib` and the dependent
mod as a second `dylib` linked against it. `create_engine` and the thread-local exist once, in Create's library.

It does in game. The probe below ran on a dedicated server of Dev `814d486`, before and after the rebase onto #812,
exported by `sunrise-launcher 1.4.1
native-build --server-output` with this branch's `create/` and the probe built together. From tick 60 to 400 it logged
`Some(16.0)` for the shaft's speed and theoretical speed, `Some(16.0)` and `Some(-16.0)` for the gearbox's west and
east faces, `capacity: 262144.0, overstressed: false` for the network, and `None` for the empty cell.

<details><summary>Probe mod (<code>src/lib.rs</code>; its manifest declares <code>create = "=6.0.11-0.2.0"</code> and pins 814d486)</summary>

```rust
//! A throwaway probe: does a mod that depends on Create read the running Create's network
//! through `create::api`?
use mod_api::{self, DimensionKey, Direction, Hooks, HostSide, LevelTickPostEvent};
use std::sync::atomic::{AtomicU32, Ordering};

const MOTOR: [i32; 3] = [0, 100, 0];
const SHAFT: [i32; 3] = [1, 100, 0];
static TICKS: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        if event.level.dimension() != DimensionKey::OVERWORLD {
            return;
        }
        let t = TICKS.fetch_add(1, Ordering::Relaxed);
        if t == 40 {
            for cmd in [
                "forceload add 0 0",
                "setblock 0 100 0 create:creative_motor[facing=east]",
                "setblock 1 100 0 create:shaft[axis=x]",
                "setblock 2 100 0 create:gearbox[axis=y]",
            ] {
                let ok = host.commands().run_command(cmd);
                log::info!("[apiprobe] /{cmd} -> {ok}");
            }
        }
        if t > 40 && t % 20 == 0 && t <= 400 {
            use create::api::kinetics as k;
            let level = event.level;
            log::info!(
                "[apiprobe] t={t} api v{} shaft speed={:?} theoretical={:?} gearbox west={:?} east={:?} stress={:?} empty={:?}",
                create::api::VERSION,
                k::speed(level, SHAFT),
                k::theoretical_speed(level, SHAFT),
                k::face_speed(level, [2, 100, 0], Direction::West),
                k::face_speed(level, [2, 100, 0], Direction::East),
                k::stress(level, MOTOR),
                k::speed(level, [5, 100, 5]),
            );
        }
        if t == 420 {
            log::info!("[apiprobe] done");
            host.commands().run_command("stop");
        }
    }
}

#[allow(dead_code)]
fn client_reads(host: &dyn mod_api::ClientHost, level: mod_api::LevelRef) {
    use create::api::kinetics::client as c;
    log::info!(
        "[apiprobe] client speed={:?} theoretical={:?} overstressed={:?}",
        c::speed(host, level, SHAFT),
        c::theoretical_speed(host, level, SHAFT),
        c::overstressed(host, level, SHAFT),
    );
}
```

</details>

## A first consumer

Our port of Create Crafts & Additions (not yet published): its alternators read `face_speed` of the shaft end facing
them instead of the `Theory` / `Speeds` NBT keys, and the port moves to this repository's pin. It passes
`cargo sunrise-mod check --with` this branch.

One thing for addon authors that this PR can't fix: `cargo sunrise-mod` links a native dependency, but plain
`cargo test` doesn't, so an addon that names `create::` must keep that call out of its unit tests (`cfg(test)`) and
run `cargo test --lib`, since doctests build the library without the dependency.

## Checks

The branch is on main at #812 (`0df36eb`). See the new section at the top of `VALIDATION.md`:

- `cargo sunrise-mod check`: pass, with the same warnings as main.
- `fmt --check` and `clippy --all-targets -D warnings`: pass.
- Glue tests: 548 pass, 6 of them new in `api::kinetics`.
- Engine tests: 1442 + 1 pass; the engine is unchanged.
- `build`, then `check create.smod --build 814d486…`: pass (`made for`).
- A dependent mod calling every `api` function, checked with `--with` this branch: pass.
- In game, the probe above on a dedicated server of Dev `814d486`: pass.

Not tried in game: the `client` reads, an overstressed network, and a read from inside one of Create's own
callbacks (the unit tests cover the last two).

## Open question

`client::*` reads Create's synced block entity keys. Should those stay the client's only source, or should the client
phase you suggested next read speeds from `create:net`?

Generated with AI
