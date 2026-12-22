# Create: Dreams & Desires for Sunrise

- **Popularity Rank:** #16 (3.77M Modrinth downloads)
- **Mod ID / Namespace:** `dndesires`
- **Modrinth:** https://modrinth.com/mod/create-dreams-and-desires
- **Upstream Source:** https://github.com/LopyLuna/Create-Flavored
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- 80 blocks (with non-cube shapes on kinetic/machine blocks), 5 fluids, and 13 items (including all 5 drinkable bottled milkshakes with effects & glass bottle return), with recipes and loot tables.
- **Kinetics, `FLUIDS`, `ITEMS`, `CompiledFilter`, `basin`, `processing`, and `goggles`:**
  - `hydraulic_press` (`src/press.rs`): 3,000 mB fluid tank accessible on the two shaftless sides (`register_part` + `FLUIDS` capability filter), running `dndesires:hydraulic_compacting` recipes over a `create:basin` two blocks below (`create::api::basin`) and `create:pressing` on whole stacks via `create::api::processing::register_belt_processing` or lying under it. Each stroke consumes 1,000 mB of any non-`c:gaseous` fluid; animated head stroke and tank fluid window; goggle tooltip showing the tank (red when below 1,000 mB). Older presses' excess fluid and items are preserved and poured/dropped. Cannot be placed directly on a `create:basin`.
  - `gold_mixer` (`src/mixer.rs`): cog-only (`Cog::Small`, no top/bottom shafts) kinetic mixer running `create:mixing` recipes on a `create:basin` two blocks below via `create::api::basin` at 2.5× speed, with animated pole/head stroke and bubbling sound.
  - `smart_hopper` (`src/hopper.rs`): 5-slot filtered hopper using `create::api::filter::CompiledFilter` on all four side filter slots, redstone-disableable (`powered`), working every 8 ticks (staggered by position), wrench-rotatable from top/bottom only, drops filter items on break, syncs filter to clients and draws it.
  - `fluid_hatch` (`src/hatch.rs`): hangs on a tank side, empties matching fluid containers (held slot, or non-hotbar inventory when sneaking) into the tank behind it when allowed by its `create::api::filter::CompiledFilter` filter slot, opens for 10 ticks, drops filter item on break.
  - `fluid_gauge` (`src/gauge.rs`): hangs on a tank side, has a block entity (upgraded on chunk load for existing worlds via `src/old_blocks.rs`), syncs the attached tank's contents, draws the animated needle, and registers a `create::api::goggles::register_goggle_tooltip` showing the tank contents.
  - `omni_gearbox`: defaults north/south shafts enabled; wrench-click (`create::api::wrench::is_wrench_stack`) toggles any clicked face's `<dir>_shaft` boolean (sneak toggles opposite) and calls `create::api::kinetics::refresh`.
  - `omni_speed_controller`: configurable speed ratio (`0.5x`, `1.0x`, `1.5x`, `2.0x`, `-1.0x`, `-2.0x`) via bare-hand click + `refresh()`.
  - `stirling_engine`: checks heat source on its attached `face` (`floor`/`ceiling`/`wall` + `facing`) and rejects unlit `create:blaze_burner` (`blaze=none`).
  - `multimeter`: respects `facing` and `axis_along_first`, and reports live RPM & SU impact/capacity on click.
  - `industrial_fan`: pushes entities along `facing` scaled by RPM while checking solid block occlusion.
  - `roll_table` (1-slot depot), `spud_sentry` (potato turret attacking nearby hostile mobs), `asphalt` (`1.4x` movement speed boost across all 17 colors), and `handheld_drill` / `handheld_saw` / `gatling_breaker` with durability and unbreakable-block checks.
- **Client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. Cog cranks (with their handles), the creative gear motor's cog, the industrial fan's cog and propeller, the omni gearbox's shafts and panels, the powered flywheel, the gold mixer's cog, pole and animated head, the hydraulic press's shaft, animated head and fluid window, the fluid gauge's needle, the smart hopper and fluid hatch filter items, and the multimeter's shaft and split shafts are drawn. Not yet seen in game.

- **Fan sail processing types** (`create::api::fan`, `src/fan.rs`): `dndesires:freezing` (priority 1100), `dndesires:sanding` (1000), `dndesires:seething` (1200) and `dndesires:dragon_breathing` (1500), as upstream's `FreezingType`, `SandingType`, `SeethingType` and `DragonBreathingType`:
  - Catalysts: each reads its block and fluid tag `dndesires:fan_processing_catalysts/<type>` (freezing: freezing sail, powder snow; sanding: sanding sail, `#minecraft:sand`; seething: seething sail, Create's blaze burner, which must be `seething`; dragon breathing: dragon breathing sail, dragon egg, and a dragon wall head that is redstone-powered and hangs on an industrial fan (`#dndesires:fan_catalysts_dragon_support`) facing the same way). Upstream's `create:fan_transparent` entries (all eight sails and the four catalyst tags) are contributed through `data_pack_files`.
  - Items: the shipped `freezing`, `sanding`, `seething` and `dragon_breathing` recipes are read at each data load and applied as Create's `RecipeApplier` with `returnProcessingRemainder`: every item rolls each result's chance, equal results join up to their stack limit, and the input's crafting remainder comes back (a bucket from `powder_snow_bucket_from_water_bucket`).
  - Effects: freezing adds frozen ticks (up to 143), deals 8 freeze damage to endermen and blazes, and puts out burning entities with the extinguish sound; seething heals blazes by 2 and does `lavaHurt` (15 s of fire, 4 lava damage, the burn sound) to entities that are not fire immune; dragon breathing deals 1 dragon breath damage to living entities and teleports them up to 16 blocks away, with the teleport game event and the enderman teleport sounds.
  - Particles and colour: upstream's processing particles (dust in upstream's colours, snowflakes, crits, soul fire flames, dragon breath) in one call in eight; air flow colour mixed between upstream's two colours at full alpha.
  - **Not checked in game**: no game client was available. Unit tests cover ids, priorities, tags, catalyst rules, colours, particles, and entity-effect arithmetic; `cargo sunrise-mod check` covers the handler against the API.

## What doesn't

- Upstream's `morphAirFlow` also spawns extra particles in some air flow particles (snowflakes and poofs for freezing, crits and white ash for sanding, soul fire flames, dust, smoke and Create cube particles for seething, dragon breath and witch particles for dragon breathing). `create::api::fan::morph_air_flow` can only return a colour, so those extra particles are missing.
- Freezing's `entity.setIsInPowderSnow(true)` (which also slows the entity and shakes its model like powder snow) has no API, so it is skipped. Only living entities gain frozen ticks (`LivingEntity.canFreeze` is the only freeze check the API has); upstream also freezes other entities not in `freeze_immune_entity_types`.
- Dragon breathing's teleport goes through `LivingView::random_teleport`; upstream's own pre-check (the landing block must block motion and not be water or a cobweb) and NeoForge's `EntityTeleportEvent.EnderEntity` are not separately run. The API's teleport refuses liquid landings itself.
- The industrial fan does not drive these types: its own air current (`IndustrialAirCurrent`) is not ported (air current sources are not yet in `create::api`, #1318); the port's industrial fan only pushes entities.
- `hydraulic_press` does not read sequenced assembly recipes (no `create::api` reader for sequenced assembly).
- `fluid_gauge` cannot read Create boiler stats (no boiler read API in `create::api`); on a boiler it shows the boiler's water tank.
- `creative_gear_motor`, `omni_speed_controller` and `stirling_engine` keep bare-hand click cycling rather than Create scroll settings (`create::api::settings` refuses blocks with a kinetic part).
- `gold_mixer` runs `create:mixing` recipes returned by `create::api::basin` by type, which does not include Create's shapeless or brewing recipes.
- Not drawn: the Stirling engine's piston and linkage, and the multimeter's heads and dial.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
