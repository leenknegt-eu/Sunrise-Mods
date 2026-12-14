# `create::api`: other mods' kinetic parts on the client

> Drafted by an agent for the [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods) addon ports.

The third phase of the addon API from #814, the one suggested next there. After #816, another mod's motor turns
Create's shafts on the server, but on a client its block has no speeds, the goggles show nothing for it, and it can't
draw a part that meshes with Create's. This PR covers those three, for what a port needs today.

## What

`create::api::kinetics` gains:

| Item | Create anchor |
|---|---|
| `client::speed`, `theoretical_speed` and `overstressed` answer for a registered part too | `KineticBlockEntity.getSpeed`, `getTheoreticalSpeed`, `isOverStressed` |
| `client::face_speed(host, level, pos, face)`: the server's `face_speed` on a client | `GearboxRenderer`, `RotationPropagator.getAxisModifier` |
| `client::rotation_offset(pos, axis, cog) -> f32` | `KineticBlockEntityVisual.rotationOffset` |
| `client::spin(draw, pos, axis, cog, rpm)` | `KineticBlockEntityRenderer.renderRotatingBuffer`: what is drawn next turns as Create turns its own parts |
| `client::flash_color(pos) -> Option<u32>` | `KineticBlockEntityRenderer.kineticRotationTransform`'s overstress colour |
| `synced_keys(data) -> Compound` | Create's keys a registered block's update tag carries (`KineticBlockEntity.getUpdateTag`) |

```rust
// The addon's block entity part, on a client:
fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let level = host.level(host.dimension()).unwrap();
    let rpm = create::api::kinetics::client::speed(host, level, event.pos).unwrap_or(0.0);
    create::api::kinetics::client::spin(event.draw, event.pos, Axis::X, Cog::None, rpm);
    event.draw.block(my_shaft_model);
    event.draw.still();
}
```

And, with no call from the addon:
- the goggles show a registered part's lines as for Create's own: its stress impact and capacity at the current
  speed, and the overstressed warning;
- an overstress puffs smoke and flashes red, and a recovery a cloud and green, as for Create's own
  (`KineticEffectHandler`).

How it works:

- **Speeds on the client.** Create's part on the addon's block entity type now answers `block_entity_update_tag`
  with `Speeds`, `Theory`, `Over` and `create:source_face`, as Create's own kinetic block entities do. The SDK sends
  the first update tag a type's parts give, in the order they were attached. So a block entity that sends an update
  tag of its own attaches its part before calling `register_part`, and puts `synced_keys` in its tag. This is
  documented on `synced_keys`.
- **Reads.** The client reads also answer where the registered block's part function gives a part for the state and
  the data the client has. On a client that data is what the block entity was sent: Create's keys and what its own
  update tag holds. `face_speed` applies the part's ratio for the face to its speed, from the source face Create
  sends (`create:source_face`).
- **Drawing.** `spin` sets the draw context turning about the axis through the block's centre, at `rpm * 0.3`
  degrees a tick, from the offset Create's shaft (or large cogwheel) at that position starts from. That's the call
  Create's own `draw_turning` makes, so the parts mesh: the offset is the engine's `client::rotation_offset` for
  Create's shaft or large cogwheel.
- **Goggles.** `goggle_overlay` used to return when the client's table didn't know the block. Now, for a registered
  block, it asks the part function, the same way, for impact and capacity. A generating part sends the speed it
  generates as `Gen`, as Create's sources do, and the goggles count its capacity at that. The engine queues `Gen`
  whenever an addon part's generated speed changes, including a change that waited for the solve after a chunk load
  (#816). Lines that only Create's own blocks have (the speed requirement, bearings, piston poles) need Create's block,
  as before.
- **Overstress effects.** Create's part that plays them is attached to the addon's block entity type with the kinetic
  part. `flash_color` gives the colour for the addon's own draws.

Not in this PR:
- turning machinery's ambient sound (`KineticBlockEntity.tickAudio`) for a registered part;
- goggle lines of the addon's own (`IHaveGoggleInformation`);
- a registered part on a moving contraption;
- drawing Create's partial models for an addon;
- instanced drawing (Flywheel).

## Checks

The branch is on main after #816. See the new section at the top of `VALIDATION.md`:

- `cargo sunrise-mod check`: pass, with the same warnings as main.
- `fmt --check` and `clippy --all-targets -D warnings`, for `create/` and the engine: pass.
- Glue tests: 567 pass, 3 of them new in `api::kinetics`. They check:
  - that an addon part starts where Create starts its shafts, cogwheels and large cogwheels, on every axis and at
    several positions;
  - that its update tag carries exactly Create's speed keys and `Gen` (`absent` for one it doesn't hold);
  - that `client::face_speed` gives each face what the server's `face_speed` gives, for a gearbox, a gearshift and a
    half shaft, from each source face and from none.
- Engine tests: 1465 + 1 pass. The new one checks that an addon generator's clients are told its speed when it is
  placed, changes, stops, and when a change that waited for the solve after a chunk load applies; and not for a new
  capacity alone or the same part again.
- `build`, then `check create.smod --build 814d486…`: pass (`made for`).
- A dependent mod with its own update tag, a renderer calling `spin` and `flash_color`, and the client reads,
  checked with `--with` this branch: pass.

In game, a test mod had a motor, Create's shaft and its own gearbox with Create's shafts on its sides. It changed the
motor's speed with `refresh`, then again while the chunk was unloaded, and overstressed the network and let it
recover; `/tick freeze` was sent from outside.
- The client reads matched the server's at 32, 64 and -16 RPM after the reload.
- `client::face_speed` matched the server's on every face.
- The goggles read `256su`, `512su`, then `128su` after the reload.
- `flash_color` went red, then green, on both addon blocks.
- The drawn shaft stayed in step with Create's, and stopped and restarted with it at `/tick freeze`.

## Cost

Nothing for Create's own blocks:
- The client reads and the goggles ask the registry only when Create's client table misses, which it does only for
  another mod's block.
- With no part registered, that ask is one atomic load.
- The update tag and the overstress effects run only on an addon's block entity type.
- The engine's `Gen` queue gets an entry only when an addon part's generated speed changes.

## Open questions

1. Should a registered part hum and click as Create's do (`tickAudio`, `isNoisy`), with an opt-out?
2. Should goggle lines of an addon's own come next, as a callback on `register_part`?
3. `spin` takes Create's offsets for a shaft or large cogwheel. Should it also take a part's own offset, for blocks
   such as Create's powered shaft that start elsewhere?

Generated with AI
