# Create: Power Grid for Sunrise

- **Popularity Rank:** #41 (1.36M Modrinth downloads)
- **Mod ID / Namespace:** `powergrid`
- **Modrinth:** https://modrinth.com/mod/power-grid
- **Upstream Source:** https://github.com/patryk3211/PowerGrid
- **Upstream Jar:** `0.6.2` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.3"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- **The electric simulation engine** (`src/sim/`), ported from upstream's `electricity.sim` package:
  - `ElectricalNetwork`: nodes and wires in stable-handle arenas, matrix ordering, incremental
    conductance updates, source counting, ground-reference tracking, leaf elimination, network
    merging, and the solve cycle (`prepare` / `singleTick` / `calculate` with micro ticks).
  - `JavaMNA`: the Newton MNA loop with row/column scaling, the solution-fitting line search, and
    upstream's stopping criteria (`1e-7` absolute, `1e-14` relative, `1e-6` minimum precision).
    The Jacobian is solved with a dense LU decomposition with partial pivoting.
  - Nodes: floating nodes, current-source nodes, voltage-source couplings (with internal
    resistance), and transformer couplings (1 primary/1 secondary, 1/2, and 2/2).
  - Wires: resistor, switched, fuse, relay, current source, capacitor, inductor, LR series,
    CR series, varistor, neon bulb, PN-junction diode (with upstream's Wright omega
    approximation), and barretter. Time-aware wires use upstream's backward-Euler
    discretisation and 0.99999 state leakage.
  - `NetworkGraph`, the connectivity graph (ground as a node, wires in both directions,
    couplings, kept nodes across splits).
  - Island splitting (`components` / `extract`), used when a wire is removed.
  - Unit tests, including circuits with known answers: a voltage divider, parallel
    resistors, a charging capacitor and inductor, a transformer, a floating circuit's Gmin
    anchor, a blowing fuse, a switched wire, a diode's forward drop, an NPN transistor's
    current gain, a barretter holding its current, leaf tracking, network merging and
    splitting.
- **The in-world wire grid** (`src/grid.rs`, `src/device.rs`), the server half of upstream's
  `WorldNetworks` and `ElectricBehaviour`:
  - Per-dimension grids with subnetworks; connecting two terminals merges their networks,
    removing a wire splits the network into its connected pieces again (state kept).
  - Devices with circuits built from external terminal nodes and internal wires. 18 blocks
    have a circuit: the wire connector, grounding rod, power resistor, creative voltage
    source, LV and MV switches, fuse holder, current/voltage/power/energy meters (with
    upstream's meter resistances), the heating coil, the acid battery, the electric and
    constant speed motors, the horizontal and vertical commutators and the winding. The battery is a
    voltage source whose
    voltage (1.2 × charge + 11.5 V) and internal resistance follow its charge, discharging
    and recharging from the power it delivers, with `Energy` saved in its data (upstream's
    `SimpleBatterySpec.ACID_BATTERY` and `BatteryBlockEntity.electricalTick`). The grounding rod scans the ground below it (solid blocks
    and the `powergrid:conductive_ground` tag within ten blocks, upstream's thresholds of 10
    and 64) and arms a switched wire with the interpolated 5000-1 ohm resistance; its
    resistance is saved and restored.
  - Wires from the six upstream wire types (`wire`, `insulated_copper_wire`, `copper_cord`,
    `golden_wire`, `iron_wire`, `string_light_cord`) with upstream's item count, resistance
    and length limits. Right-click a terminal with a wire item to start, another to finish;
    the wire cutter removes the wires at a block. A wire to an unloaded endpoint is kept as
    a placeholder node and migrated when that block loads, as upstream's
    `globalExternalNodes` does.
  - Wire thermal behaviour: Joule heat `I^2 R / 20` against ambient dissipation, the 175 °C
    overheat temperature and burnout after 2 ticks, ported from `BaseWireEntity`. Ambient
    temperature uses the documented plains default (0.8 base temperature) because the pinned
    SDK does not expose `LevelRef::biome_at` to mods.
  - Terminal placement is ported from upstream's `TerminalBoundingBox` for the wire
    connector, grounding rod, power resistor, fuse holder, LV/MV switches, the gauges, the
    energy meter and the creative source: a click
    attaches to the terminal box containing the hit point, with `facing`, `axis_along_first`
    and the switches' `rotation` turning the boxes as upstream does. Other devices map
    terminals by clicked face.
  - Wires are records in the connectors' saved data rather than entities (each endpoint
    saves the wires that reach it, and either end rebuilds them on load).
- **Device menus** (`src/menu.rs`, `src/settings.rs`), the settings upstream edits through
  Create's value boxes and the energy meter's menu:
  - The power resistor's resistance, on upstream's exponential board (0.1 Ω to 10 kΩ).
  - The creative voltage source's voltage, upstream's -500..500 scroll with the ×100 ends.
  - The current, voltage and power gauge ranges, with upstream's range resistances
    (20 kΩ..20 MΩ for the voltage gauge, 200 kΩ..20 MΩ shunts for the power gauge; the
    current gauge stays at 0.05 Ω).
  - The fuse rating (1-100 A, default 10 A) and a reset.
  - The energy meter's counter: Wh/kWh display, zero, and upstream's series/shunt circuit
    (0.025 Ω and 2 MΩ) counting the series current times the shunt voltage.
  - A wrench opens a device's menu, as upstream's value box does; the energy meter opens on
    any other item or an empty hand, as its block does. The LV/MV switch and the battery
    also have a menu for their state (upstream has no GUI for either).
  - The value screens draw the value board's brass frame from Create's
    `create:gui/value_settings` texture; the energy meter screen draws upstream's
    `powergrid:gui/energy_meter` background and its four buttons. Menus are declared in
    `data/powergrid/sunrise/menu/` and bound to their blocks as zero-slot containers.
- The engineering-unit formatting and the hanging-wire catenary math, also ported and tested.
- **Content declarations** in `data/powergrid/sunrise/`: 76 blocks (every upstream block
  except the acid liquid block), 55 items, the `acid` fluid (with its bucket), and the
  Power Grid creative tab (`itemGroup.powergrid.main`). Each block copies a vanilla
  template and declares the state properties its upstream blockstate uses, with the default
  variant's outline as its shape. Stairs and slabs use vanilla's stairs and slab templates.
- **Converted data** from the jar: 187 files (113 recipes of Create, Create Additions-style
  and vanilla types, and 74 loot tables), converted to 26.3's format with
  `tools/upgrade-jar-data`.
  One recipe that lives in `data/create` upstream is shipped as
  `powergrid:create/crafting/light_cord_patterning` with `recipe_filter/jar.json` removing the
  original. Upstream's 93 advancements are overridden with a never-holding condition, as
  `create-sunrise` does with recipe unlocks, because they reference unported triggers.
- The string light cord patterning recipe is a native crafting recipe kind
  (`powergrid:crafting_special_string_light_cord`, upstream `StringLightCordRecipe`): one
  cord plus any dyes, with the pattern stored in `minecraft:custom_data` (the port has no
  custom component registry).
- **Generators and motors** (`src/generator.rs`, the rotor machinery in `src/grid.rs` and
  `src/device.rs`), the core energy conversion:
  - `GeneratorCoupling` in the sim: a voltage source coupling that also drives a rotor.
    It keeps upstream's equations: the back-EMF term `field² · Δt / inertia` added to the
    winding resistance, the generated voltage `field · ω · π/30`, the EMF state
    `-backEmf · I` added to the source voltage when its sign matches, and the
    electromagnetic force `field · I / multiTick` pushed back on the rotor in the
    post-upper-solve hook.
  - The rotor assembly: rotor, induction rotor, large induction rotor, commutator and
    clutch blocks join the contiguous assembly along their axis (up to upstream's 8
    segments); inertia and winding resistance sum. A winding is an LR series coil, and its
    field follows upstream's saturating curve (`tanh(1.5·I/sat) · sat + 0.05·I`, times the
    coil constant 5). An induction rotor averages the winding fields beside it (a large
    one samples twelve windings, ×4 field), and the commutator sums the assembly's field
    into its generator coupling.
  - The commutator's rotor is driven by Create's kinetic network when its block is on
    one (the port's stand-in for the clutch and segmented rotor behaviour), and the
    electromagnetic force it feels is given back to the network as stress. Off a network
    it integrates with upstream's friction and overspeed limit, and its rotor speed, EMF
    state and resistance are saved.
  - Electric and constant speed motors: the coil resistor, the averaged speed
    `V²/R/torque · 30π` (over four ticks), the generated speed and stress, the dynamic
    coil resistance from the network load, and the constant speed motor's 0-256 RPM
    setting menu.
  - The motors and commutators are Create kinetic parts through `create::api::kinetics`
    (PR2): the motors generate their speed, the commutators load theirs with the
    generator's stress.
- **Goggle information** (`create::api::goggles`, `src/goggles.rs`) for the ported devices that
  have it upstream:
  - The creative voltage source (`CreativeSourceBlockEntity.addToGoggleTooltip`): its header,
    the source voltage (positive minus negative terminal) in blue and the source current
    (`-getCurrent()` of its coupling) in green, both to two decimals with the unit.
  - The current, voltage and power gauges (`GaugeBlockEntity` and subclasses): Create's
    `gui.gauge.info_header`, the meter's title, and the reading as `CustomDisplayBehaviour.format`
    gives it with the default equation: clamped to the range with `> `/`< ` on the current and
    voltage gauges, SI prefixes on the current gauge only, two decimals, coloured by
    `measurementColor` against the selected range.
  - The server sends each reading as one-shot block entity update fields (`GoggleValue`,
    `GoggleCurrent`, `GoggleMax`) every 10 ticks when it changed, and every 40 ticks anyway so a
    client that just loaded the block gets it; nothing is saved. The tooltip reads only that
    client data.
  - **Not checked in game**: no game client was available. Unit tests cover the text, colours,
    clamping, prefixes, line layout and the client-data round trip; `cargo sunrise-mod check`
    covers the registration and the sync calls against the API.
- The upstream tags, damage types and models/textures/sounds/lang load from the player's jar
  through `[[jar]]`.

## What doesn't

Power Grid is a large mod (745 Java source files at 1.21.1): the simulation engine, the
server half of the wire grid and the device menus are the parts of it this port
implements. Registered but
**inert** content is listed first.

- **Most block entity behaviour (61 block entity types upstream).** Only the 18 devices
  listed above have a circuit. Every other machine, battery, light, transformer,
  CRT, circuit table, solar panel and display is still a plain block: no GUI, no stored
  state, no electric network.
- **Wire entities and their rendering (5 entities upstream).** Wires are invisible
  server-side records: there is no hanging wire entity, no sag, colour, segment extension
  or merging, and at most one wire between two terminals. Wire items are not consumed, as
  the SDK has no player-inventory write in item-use hooks.
- **Client synchronization** of voltages, currents and wire shapes; no gauge or display draws.
- **The other upstream menus** (the circuit design table, its edit and load screens, the
  circuit board editor, the punch card and the custom display) and every ponder scene.
  The value-box screens are replaced by the port's own menus, and the energy meter's
  rotating dials are not drawn (its menu shows the numbers).
- **Client renderers**, including every wire renderer, the rotating generator parts and the
  display boards.
- **Goggle lines of unported or simplified devices.** Upstream also has goggle lines on the
  heating coil (its temperature: the port's heating coil is a plain 25 Ω resistor with no
  thermal model) and on the LV/MV switch (only once overvolted, which the port does not model),
  and on unported blocks (transformers, HV breaker, carbon pile coil, creative resistor and
  current source, electric pump, rheostat, variac, thermometer, plotter, device connector,
  circuit board). The gauges' custom display equation (set with a name tag) is not ported, so
  their goggle reading always uses the default equation.
- **Integration with Create's systems** beyond what a block template gives:
  - **The electric fan** (`ElectricFanBlockEntity`) is blocked. It is not a fan processing type
    but its own `IAirCurrentSource`: an electrically driven fan whose speed is the motor wire's
    current × 64, running Create's `AirCurrent` (push/pull, processing, chute updates).
    `create::api::fan` (#1068) only registers processing types for Create's own currents. The
    only other way, `blocks::acts_as(.., "create:encased_fan")`, makes the block take its speed
    from a shaft network and cannot be combined with an electric speed source.
  - The generator clutch's kinetic exchange and the segmented rotor assembly: the port
    registers the commutator itself as the kinetic part, and each rotor block keeps its own
    state instead of a shared segmented controller.
  - Display link sources (`ModdedDisplaySources`): wait on `create::api` PR8.
  - Electromagnet `magnetization` recipe: a Create processing recipe type with no API plan.
  - Belt/depot interactions: `create::api::processing` now exists, but the only upstream block with `BeltProcessingBehaviour` is the electromagnet, which is unported with its magnetization recipes.
- **Circuit board**: components, schematic, editor, thermal simulation and the circuit
  design table are not ported.
- **Equipment**: multimeter, thermometer, drill, saw, electrobaton, electrozapper, portable
  battery, thunder/zapper behaviour and their damage types.
- **Acid's effect**: the fluid is declared and its bucket exists, but acid does not damage
  living entities (upstream's `AcidFluidType.move`).
- **Recipes of unported systems**: the electromagnet's `powergrid:magnetization` recipes and
  the equipment-boosting deploying recipes are overridden as never-loading, since the
  electromagnet and equipment boosting are not ported.
- **Commands** (`/powergrid` debug commands), **configs**, and **compat** with CC:Tweaked,
  JEI/REI, Sable, Simulated, TFMG, Cold Sweat and TIS-3D.
- **Architectury**: upstream registers content through Architectury's cross-loader
  abstraction. It is not ported and not needed here: this port registers directly through the
  Sunrise mod API (`Hooks::register`), which is what the abstraction existed for. The jar's
  bundled platform classes are never loaded.
- **Custom datapack registries**: upstream's `wire_types`, `component_items` and
  `solar_biome_override` are not registered, so those JSON files in the jar are unread.

The inert blocks are placeable and breakable with the template's drops from the converted
loot tables; their outlines are the default variant's shape, so a rotated state shares the
default state's outline. The stairs and slab use vanilla's templates, which have a
`waterlogged` state upstream's blockstates have no models for; their dry states draw.
Item stats beyond a plain stackable item are not ported: every
standalone item uses a plain vanilla item template, so tools have no durability and no use
action.


### Block entity types

Upstream registers 60 block entity types. Each one is either ported or has the reason it is
not, in this pass.

| Upstream block entity | Verdict |
|---|---|
| `wire_connector` | ported |
| `grounding_rod` | ported (ground scan, switched wire, saved resistance) |
| `resistor` | ported (resistance menu, upstream's exponential board) |
| `switch` | ported for the LV and MV switches (block-state toggle; a menu mirrors the state) |
| `fuse_holder` | ported (rating menu, reset, open/closed/blown states) |
| `current_meter`, `voltage_meter`, `power_meter` | ported as meters with range menus; their dials are not drawn |
| `energy_meter` | ported (three-terminal series/shunt circuit, counter menu with Wh/kWh and zero) |
| `heating_coil` | ported as a 25 Ω resistor |
| `creative_source` | ported (voltage menu) |
| `battery` | ported (charge/discharge, saved energy, info menu; upstream's multi-block form is not) |
| `potato_battery` | not ported: a multi-block battery with item state and a GUI |
| `generator_rotor`, `generator_induction_rotor`, `generator_large_induction_rotor`, `generator_commutator`, `winding` | ported in simplified form: `GeneratorCoupling` in the sim, the rotor assembly map, the winding field and the induction rotors' field chain feed the commutator's circuit. The segmented rotor controller, brush sparks, damage radius and thermal behaviour are not ported |
| `generator_clutch` | not ported as a machine: it joins the rotor assembly as a segment, but its force source, modes, redstone output and kinetic stress exchange are not. The port drives the rotor from the commutator's own kinetic part instead |
| `solar_panel_bearing` | not ported: the solar panel's PN junction is not in the sim |
| `electric_motor`, `constant_speed_motor` | ported: the coil, the speed calculation, the dynamic resistance, the kinetic part and the constant speed motor's speed menu. Thermal behaviour is not ported |
| `electric_pump`, `electric_fan` | not ported: the fan needs an air current source API that `create::api::fan` (#1068) does not have (see above) |
| `transformer_small`, `transformer_medium`, `nether_transformer` | not ported: the transformer coupling is in the sim, but the multi-block's terminal layout and assembly are not |
| `hv_switch`, `hv_breaker`, `contactor` | not ported: multi-part states, relay contacts and GUIs |
| `variac`, `servo`, `rheostat`, `carbon_pile`, `carbon_pile_coil`, `creative_resistor` | not ported: adjustable resistors with GUIs |
| `spark_gap` | not ported: upstream's arc model is a sim special wire this port lacks |
| `basin_heater` | ported: a two-terminal heating coil whose temperature sets the heat level, registered as a Create boiler heater through `create::api::boiler` (upstream `BasinHeaterBlockEntity`); the thermal mass and dissipation are the port's documented defaults, not upstream's config values |
| `electromagnet` | not ported: needs Create's magnetization recipe type |
| `light_fixture`, `factory_light`, `ceiling_tile_lamp`, `light_light` | not ported: they need dynamic light and client updates |
| `solar_panel`, `ceiling_tile_solar` | not ported: the solar PN junction (`PNJunctionWireSolar`) is not in the sim |
| `crt`, `plotter`, `punch_card_reader`, `circuit_board`, `circuit_design_table`, `device_connector`, `socket`, `cord_junction`, `ceiling_tile_connector`, `ceiling_tile_junction`, `alarm_bell`, `thermometer`, `redstone_converter`, `fe_inverter`, `portable_battery` | not ported: each needs a subsystem this pass did not reach (menus and displays, the circuit board system, cord endpoints, FE/redstone bridging, sounds, equipment) |

Menus for the remaining upstream GUI blocks (the circuit design table, the circuit board editor,
the punch card and the custom display) are not ported: the SDK supports menus, so this is scope,
not an API gap.

## Licence

Manifest: `Apache-2.0`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)).
Upstream is Apache-2.0: what was converted from it keeps its terms
([LICENSE](LICENSE), [NOTICE](NOTICE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
