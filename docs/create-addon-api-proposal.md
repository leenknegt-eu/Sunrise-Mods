# Proposal: an addon API for create-sunrise

> Drafted by an agent for the [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods) addon ports. A draft for
> discussion: names and signatures are sketches.

## Summary

Create's addons on NeoForge are written against Create itself: its public `com.simibubi.create.api` package (88 files,
13 built-in registries) and its kinetic classes (`KineticBlockEntity`, `GeneratingKineticBlockEntity`, `IRotate`),
which addons subclass. create-sunrise has no counterpart yet. Its root crate exports no `pub` items, so an addon can't
call into Create. Today an addon can only read Create's private saved data:

- 8 of our ports find a neighbouring shaft's speed by reading the `Theory` and `Speeds` keys of a `create:kinetic`
  block entity's NBT (any face, absolute value, no stress).
- Railways Navigator reads trains and schedules from the compound in Create's `create:railway` attachment.

That covers reading only. No addon block can pass rotation on, drive a shaft, put stress on a network, add a fan
processing type, ride a contraption as a seat, or join a train. Across our 25 ported addons, those are the most
common reasons a block does nothing (see [Evidence](#evidence)).

This proposal adds a `create::api` module to create-sunrise's root crate. It mirrors Create's own API names and
contracts, takes only `mod_api` types, and keeps the port's rules: glue on `mod_api` only, rules in
`create_engine`, no `[[native.mixin]]`. It **needs no change to Sunrise**. Everything below is built on what the mod
API already offers: native dependencies that export a root crate's `pub` items, a mod's own capabilities,
`Hooks::block_entity_type_add_blocks` (NeoForge's `BlockEntityTypeAddBlocksEvent`), and attachments.

We'd like to agree on the shape with you first, then send it as PRs, phase by phase, with one of our ports as the
first consumer of each phase.

## Evidence

From the *What doesn't* and *Waits on* sections of our ports' READMEs (25 ported, 25 more scaffolded):

| Missing in create-sunrise | Ports blocked | Create anchor |
|---|---|---|
| An addon block that carries, drives or loads rotation | Connected, Copycats+, Crafts & Additions, Diesel Generators, Dreams & Desires, Encased, New Age, Power Loader, Utilities; planned: Extended Cogwheels, Escalated | `IRotate`, `KineticBlockEntity`, `GeneratingKineticBlockEntity`, `BlockStressValues` |
| An addon block that *is* a Create block in another skin (encased shafts, gearboxes, presses, mixers, depots and pipes; copycat shafts and cogwheels; chairs as seats) | Encased, Copycats+, Interiors, Extended Cogwheels | subclassing `EncasedShaftBlock`, `CogWheelBlock`, `SeatBlock`, … |
| Addon fan processing types | Dragons Plus (ending, freezing), Dreams & Desires (freezing, sanding, seething, dragon breathing) | `FanProcessingType`, `CreateBuiltInRegistries.FAN_PROCESSING_TYPE` |
| Goggle lines from an addon block | Goggles, and every kinetic addon | `IHaveGoggleInformation`, `IHaveHoveringInformation` |
| Burner fuels and heaters | Crafts & Additions (liquid blaze burner); planned: Liquid Fuel | `BlazeBurnerFuel` data map, `BoilerHeater` |
| Display link sources and targets | Railways Navigator ("Create's port has a closed list of display link targets") | `DisplaySource`, `DisplayTarget` |
| Addon blocks on moving contraptions | Interiors (chairs), Bells & Whistles (doors, steps), Power Loader (loaders on trains); planned: Tweaked Controllers | `MovementBehaviour`, `MovingInteractionBehaviour`, `MountedItemStorageType`, `BlockMovementChecks` |
| Railway reads, schedules, track, bogeys, edge points | Railways Navigator, Steam 'n' Rails; planned: Blocks & Bogies | `GlobalRailwayManager`, `Schedule`, `EdgePointType`, `BogeyStyle`, `TrackMaterial` |

**Not needed:**

- **Items.** Funnels, chutes and arms already use Sunrise's `ITEMS`, and our blocks offer it.
- **Fluids.** Since #735 (Dec 3), Create's pumps reach other mods' `FLUIDS` handlers (`glue/fluids/reach.rs`). Our side
  is to move our pin and offer `FLUIDS`. Addon pipe *segments* (encased and copycat pipes) are covered by aliases (1a).

## Design rules

1. **Anchor every item to Create.** Each item names the Java class or registry it ports, as sunrise#3938 names
   NeoForge anchors. An addon port then maps 1:1 onto its upstream code.
2. **A narrow, stable surface.** `create::api` defines its own small value types and re-exports nothing from
   `create_engine`, so the engine stays free to change. Additive changes only within an `API_VERSION`.
3. **Engine ids open up; engine rules stay pure.** Where the engine has a closed set (`fan::Kind`, `actors::Kind`,
   the `Block` state run), it gains an addon variant that carries an index. The glue maps registered addon entries to
   those indices. `create-engine` still has no `mod_api` and stays unit-testable.
4. **Data where possible.** Stress values, aliases, simple fan types and fuels can be declared in an addon's data, so
   content-light addons need little or no code.
5. **Free for everything else.** Finding an addon entry costs one table check. Create's own blocks and vanilla blocks
   pay nothing on hot paths.
6. **Registration order is the dependency order.** An addon declares `create` under `[dependencies]`, so Create's
   `register` runs first and the API's registries freeze when the first world opens.

## Phase 1: kinetics

This phase unblocks the most ports: 11 ported (the 9 waiting on rotation, plus Interiors and Goggles) and 2 planned.

### 1a. Behaviour aliases: an addon block that *is* a Create block

Many addon blocks are Create blocks in another skin: Create Encased's encased shafts, gearboxes, presses, mixers,
depots and pipes; Copycats+'s shafts and cogwheels; Interiors' chairs (seats); Extended Cogwheels. Upstream they
subclass Create's block and block entity classes and inherit every behaviour. An alias gives the same result:

```rust,ignore
// addon register()
create::api::blocks::acts_as(r, "createcasing:copper_encased_shaft", "create:andesite_encased_shaft")?;
create::api::blocks::acts_as(r, "interiors:blue_chair", "create:blue_seat")?;
```

- The engine treats the addon block's states as the target block's states with the same property values. The glue
  adds an alias run to the state table (`glue/states.rs`), mapping each addon state to the target's `Block` and
  `StateInfo`. The target's properties have to be a subset of the addon block's, or the alias is refused.
- To get Create's block entity, Create adds the alias to `create:kinetic` (or the target's type) in
  `block_entity_type_add_blocks`. Sunrise requires the blocks to share the type's common vanilla superclass, so an
  addon declares its block with a compatible template.
- Drawing: by default Create draws the target's turning partials. An addon can name its own partials (a copper
  shaft) as an override.

### 1b. Kinetic parts: an addon block with its own behaviour

Motors, generators, clutches, brakes and stress consumers have rules of their own. The engine's `kinetics::Part`
already describes such a node in neutral terms (shaft faces, cog, rotation modifier, generated RPM, capacity, impact).
The API exposes that description:

```rust,ignore
/// One block state as Create's network sees it (`IRotate`, `ICogWheel`, `BlockStressValues`).
#[non_exhaustive]
pub struct KineticPart {
    pub axis: Axis,                 // IRotate.getRotationAxis
    pub shafts: Faces,              // IRotate.hasShaftTowards
    pub cog: Cog,                   // ICogWheel.isSmallCog / isLargeCog
    pub rotation: ShaftRotation,    // Straight | Gearbox | Split(modifier): SplitShaftBlockEntity.getRotationSpeedModifier
    pub generated_rpm: f32,         // GeneratingKineticBlockEntity.getGeneratedSpeed
    pub capacity: f32,              // BlockStressValues.CAPACITIES, SU per RPM
    pub impact: f32,                // BlockStressValues.IMPACTS, SU per RPM
}

/// Asked when a state of `block` enters a level or `refresh` is called. `None`: not kinetic in this state.
pub fn register_part(r: &mut dyn Registrar, block: &str, part: fn(&PartQuery<'_>) -> Option<KineticPart>) -> Result<(), ApiError>;

/// The part changed without a state change (a motor's speed setting, a clutch's signal):
/// KineticBlockEntity.detachKinetics/attachKinetics, GeneratingKineticBlockEntity.updateGeneratedRotation.
pub fn refresh(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]);

// Reads, either side where noted (KineticBlockEntity.getSpeed, getTheoreticalSpeed, isOverStressed):
pub fn speed(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<f32>;
pub fn theoretical_speed(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<f32>;
pub fn face_speed(host: &dyn Host, level: LevelRef, pos: [i32; 3], face: Direction) -> Option<f32>;
pub fn stress(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<NetworkStress>; // impact, capacity, overstressed
```

- `PartQuery` gives the state and, read-only, the addon block entity's data, so a motor's RPM setting can come
  from its own saved value.
- `face_speed` (the engine's `Kinetics::face_speed`) is the supported replacement for reading `Speeds` from a
  neighbour's NBT.
- Create keeps an addon node's kinetic state (`SavedKineticState`) in its per-column attachment (`glue/persist.rs`),
  as it does for superglue. The addon keeps its own fields in its own block entity.
- A speed-change callback (`KineticBlockEntity.onSpeedChanged`) is an optional hook on the registration.

### 1c. Stress values as data

`BlockStressValues.IMPACTS`, `CAPACITIES` and `RPM` are a data file per addon (`data/<ns>/create/stress/*.json`,
block → value), read when the API freezes. A Rust call overrides a value. Config-driven values (Create's
`CStress`) stay Create's.

### 1d. Client: turning in phase

```rust,ignore
/// KineticBlockEntityRenderer.getAngleForBe with getRotationOffsetForPosition: the angle Create draws
/// a part at this position at, so an addon's cogs mesh with Create's.
pub fn rotation_angle(host: &dyn ClientHost, pos: [i32; 3], axis: Axis, partial_tick: f32) -> f32;
/// Draws a Create partial (a shaft half, a cogwheel) turning at that angle.
pub fn draw_turning(ctx: &mut BlockEntityDrawContext<'_>, model: Partial, axis: Axis, angle: f32);
```

Clients need addon nodes' speeds. Create already sends speeds to clients for its own block entities (`Speeds`). For
addon block entities it can write the same synced key through the block entity's update tag, or send it on
`create:net`. See [Open questions](#open-questions).

### 1e. Goggles

```rust,ignore
// IHaveGoggleInformation.addToGoggleTooltip, IHaveHoveringInformation.addToTooltip
pub fn register_goggle_info(r: &mut dyn Registrar, block: &str, lines: fn(&GoggleQuery<'_>, &mut Vec<Text>) -> bool);
```

Create's kinetic lines (stress impact, capacity, overstressed) are added for every addon kinetic part
automatically, as `KineticBlockEntity.addToGoggleTooltip` does upstream.

**First consumers:** Create Encased (1a) and Create: New Age (1b, motors and generator coils).

## Phase 2: processing

### 2a. Fan processing types

The engine's `fan::Kind` becomes `Builtin(..) | Addon(u16)`, and the API registers an addon type:

```rust,ignore
/// FanProcessingType
pub trait FanProcessingType: Send + Sync {
    fn priority(&self) -> i32;                                            // getPriority
    fn is_valid_at(&self, level: &dyn LevelHost, pos: [i32; 3]) -> bool;  // isValidAt (catalysts)
    fn can_process(&self, item: &ItemStack, level: &dyn LevelHost) -> bool;
    fn process(&self, item: &ItemStack, level: &dyn LevelHost) -> Option<Vec<ItemStack>>;
    fn spawn_particles(&self, _: &mut dyn ServerHost, _: LevelRef, _: [f64; 3]) {}  // spawnProcessingParticles
    fn morph_air_flow(&self, _: &mut AirFlowParticle) {}                            // morphAirFlow
    fn affect_entity(&self, _: &mut dyn ServerHost, _: EntityRef) {}                 // affectEntity
}
pub fn register_fan_type(r: &mut dyn Registrar, id: &str, ty: Box<dyn FanProcessingType>) -> Result<(), ApiError>;
```

A data-only form covers most addons: an id, a priority, a recipe type, catalyst block and fluid tags, and a
particle. Dragons Plus's ending and freezing are exactly that.

### 2b. Fuels and heaters

- `BlazeBurnerFuel` as a data map: item → burn time, regular or special.
- `BoilerHeater` registry: block → heat level, for steam engines.
- `blaze_burner::try_add_fuel(host, level, pos, ticks, kind)` (`BlazeBurnerBlockEntity.tryUpdateFuel`), so an
  addon offering `FLUIDS` on a burner (Liquid Fuel, Crafts & Additions' liquid blaze burner) can feed it.

### 2c. Display links

`DisplaySource` and `DisplayTarget` registries (`CreateBuiltInRegistries.DISPLAY_SOURCE`, `DISPLAY_TARGET`): a source
gives lines of `Text`, a target accepts them for a size of board. This opens Create's closed list of display link
targets to Railways Navigator's boards and other addons' displays.

**Later, same pattern:** `BlockSpoutingBehaviour`, `OpenPipeEffectHandler`, `ArmInteractionPointType`,
`PotatoCannonProjectileType`, `ItemAttributeType`.

## Phase 3: contraptions

| API | Create anchor | For |
|---|---|---|
| `register_movement_behaviour(block, Box<dyn MovementBehaviour>)`: start and stop moving, `visit_new_position`, `tick`, disabled by contraption controls, client draw on the moving structure | `api.behaviour.movement.MovementBehaviour` | Power Loader (loaders on trains), Bells & Whistles (steps) |
| `register_moving_interaction(block, …)`: use on a moving block | `api.behaviour.interaction.MovingInteractionBehaviour` | Tweaked Controllers, doors |
| `MountedItemStorageType`, `MountedFluidStorageType` | `api.contraption.storage.*` | addon containers carried as contraption storage (item silos, shipping containers, the void chest) |
| `BlockMovementChecks`: attached towards, brittle, movement allowed or needed | `api.contraption.BlockMovementChecks` | chairs, lamps and decor attaching correctly |
| `ContraptionMovementSetting` | `api.contraption.ContraptionMovementSetting` | blocks that must not move |

The engine's `actors::Kind` gains `Addon(u16)` as `fan::Kind` does. Seats and sliding doors get much of this from
aliases (1a): a chair acting as `create:*_seat` already seats riders on a moving structure.

## Phase 4: trains

In order of cost:

1. **Railway reads**: stations, trains, carriages, current and next station, schedule, speed, and predicted
   arrivals as Create's display links compute them (`GlobalRailwayManager`, `Train`, `ScheduleRuntime`). This replaces
   reading the `create:railway` compound, so Create can change its saved format freely.
2. **Schedule entries**: instruction and wait-condition registries (`Schedule.INSTRUCTION_TYPES`, `CONDITION_TYPES`).
   Railways Navigator.
3. **Edge points**: `EdgePointType` with `TrackTargetingBehaviour`. Semaphores, couplers, penalty anchors.
4. **Bogeys**: `BogeyStyle`, `BogeySizes`, `AbstractBogeyBlock`. Steam 'n' Rails, Blocks & Bogies.
5. **Track materials and gauges**: `TrackMaterial`, `ITrackBlock`. Narrow, wide and monorail track. This needs its
   own design note.
6. `ConductorBlockInteractionBehavior`, `PortalTrackProvider`, `TrainHatInfoProvider`.

Item 1 is small and could land alongside Phase 1.

## Open questions

1. **One copy of Create.** Sunrise builds each native mod as its own library, and a dependent links against
   Create's root crate, so `create::api`'s registries should be the running Create's. A spike with one addon
   should confirm that a registration reaches the same statics before Phase 1 relies on it.
2. **Alias membership.** `block_entity_type_add_blocks` requires the shared vanilla superclass. Which templates do
   Create's kinetic blocks use, and what should an addon declare to be accepted?
3. **Addon nodes' state.** Is the per-column attachment the right home for `SavedKineticState` of addon block
   entities, or should the addon carry a Create-owned key in its own block entity data?
4. **Client speeds.** Should addon nodes' speeds reach clients through their block entities' update tags or through
   `create:net`?
5. **Versioning.** Addons pin `create = "=6.0.11-0.2.0"` today. Should `create::api` carry an `API_VERSION`, so the
   port can move without every addon re-pinning when the API hasn't changed?
6. **Parity.** create-fuzz measures Create's runtime. Can it also check an addon's kinetic parts (stress totals,
   speeds) against the Java addon running on NeoForge?

## What we'd contribute

- PRs for each phase, starting with a spike for open question 1, then 1b and 1a, each with engine tests.
- The first consumers, updated in Sunrise-Mods in the same week: Create Encased, Create: New Age, Create
  Connected.
- Removal of every NBT and attachment read of Create's private data from our ports once the reads land.
