# `create::api`: other mods' kinetic parts on the client

> Drafted by an agent for the [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods) addon ports.

The third phase of the addon API from #814, the one suggested next there. After #PR2, another mod's motor turns
Create's shafts on the server, but on a client its block has no speeds, the goggles show nothing for it, and it can't
draw a part that meshes with Create's. This PR covers those three, for what a port needs today.

## What

`create::api::kinetics` gains:

| Item | Create anchor |
|---|---|
| `client::speed`, `theoretical_speed` and `overstressed` answer for a registered part too | `KineticBlockEntity.getSpeed`, `getTheoreticalSpeed`, `isOverStressed` |
| `client::rotation_offset(pos, axis, cog) -> f32` | `KineticBlockEntityVisual.rotationOffset` |
| `client::spin(draw, pos, axis, cog, rpm)` | `KineticBlockEntityRenderer.renderRotatingBuffer`: what is drawn next turns as Create turns its own parts |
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

And, with no call from the addon, the goggles show a registered part's lines as for Create's own: its stress impact
and capacity at the current speed, and the overstressed warning.

How it works:

- **Speeds on the client.** Create's part on the addon's block entity type now answers `block_entity_update_tag`
  with `Speeds`, `Theory`, `Over` and `create:source_face`, as Create's own kinetic block entities do. The SDK sends
  the first update tag a type's parts give, in the order they were attached. So a block entity that sends an update
  tag of its own attaches its part before calling `register_part`, and puts `synced_keys` in its tag. This is
  documented on `synced_keys`.
- **Reads.** `client::kinetic_at` also accepts a position where the registered block's part function gives a part
  for the state and data the client has.
- **Drawing.** `spin` sets the draw context turning about the axis through the block's centre, at `rpm * 0.3`
  degrees a tick, from the offset Create's shaft (or large cogwheel) at that position starts from. That's the call
  Create's own `draw_turning` makes, so the parts mesh. The engine is unchanged: the offset is the engine's
  `client::rotation_offset` for Create's shaft or large cogwheel.
- **Goggles.** `goggle_overlay` used to return when the client's table didn't know the block. Now, for a registered
  block, it asks the part function, the same way, for impact, capacity and generated speed. Lines that only Create's
  own blocks have (the speed requirement, bearings, piston poles) need Create's block, as before.

Not in this PR:
- goggle lines of the addon's own (`IHaveGoggleInformation`);
- drawing Create's partial models for an addon;
- instanced drawing (Flywheel).

## Checks

The branch is on #PR2. See the new section at the top of `VALIDATION.md`:

- `cargo sunrise-mod check`: pass, with the same warnings as main.
- `fmt --check` and `clippy --all-targets -D warnings`: pass.
- Glue tests: 555 pass, 2 of them new in `api::kinetics`. They check that an addon part starts where Create starts its
  shafts, cogwheels and large cogwheels, on every axis and at several positions, and that its update tag carries
  exactly Create's four speed keys (`absent` for one it doesn't hold).
- Engine tests: 1448 + 1 pass; the engine is unchanged.
- `build`, then `check create.smod --build 814d486…`: pass (`made for`).
- A dependent mod with its own update tag, a renderer calling `spin`, and client reads, checked with `--with` this
  branch: pass.

In game: see the probe below.

## Cost

Nothing for Create's own blocks:
- The client reads and the goggles ask the registry only when Create's client table misses, which it does only for
  another mod's block.
- With no part registered, that ask is one atomic load.
- The update tag answer runs only for an addon's block entity type.

## Open questions

1. Should goggle lines of an addon's own come next, as a callback on `register_part`?
2. `spin` takes Create's offsets for a shaft or large cogwheel. Should it also take a part's own offset, for blocks
   such as Create's powered shaft that start elsewhere?

Generated with AI
