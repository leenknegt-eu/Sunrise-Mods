# Create: Dreams & Desires for Sunrise

- **Popularity Rank:** #16 (3.77M Modrinth downloads)
- **Mod ID / Namespace:** `dndesires`
- **Modrinth:** https://modrinth.com/mod/create-dreams-and-desires
- **Upstream Source:** https://github.com/LopyLuna/Create-Flavored
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.3"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 80 blocks (with non-cube shapes on kinetic/machine blocks), 5 fluids, and 13 items (including all 5 drinkable bottled milkshakes with effects & glass bottle return), with recipes and loot tables.
- **PR1+PR2 kinetics + `FLUIDS` + `ITEMS`:**
  - `hydraulic_press`: 4 input + 9 output slots + 2 × 4,000 mB `FLUIDS` input tanks running multi-ingredient, fluid, heated/superheated, and chance-output `dndesires:hydraulic_compacting` & `create:pressing` recipes.
  - `gold_mixer`: cog-only (`Cog::Small`, no top/bottom shafts) kinetic mixer executing `create:mixing` recipes on a `create:basin` below.
  - `omni_gearbox`: defaults north/south shafts enabled; wrench-click toggles any clicked face's `<dir>_shaft` boolean (sneak toggles opposite) and calls `create::api::kinetics::refresh`.
  - `omni_speed_controller`: configurable speed ratio (`0.5x`, `1.0x`, `1.5x`, `2.0x`, `-1.0x`, `-2.0x`) via bare-hand click + `refresh()`.
  - `stirling_engine`: checks heat source on its attached `face` (`floor`/`ceiling`/`wall` + `facing`) and rejects unlit `create:blaze_burner` (`blaze=none`).
  - `multimeter`: respects `facing` and `axis_along_first`, and reports live RPM & SU impact/capacity on click.
  - `industrial_fan`: pushes entities along `facing` scaled by RPM while checking solid block occlusion.
  - `smart_hopper`: redstone-disableable (`powered`), places facing down cleanly, and supports partial stack transfers when destinations have partial room.
  - `fluid_hatch` & `fluid_gauge`: bucket interaction, active fluid transfer into neighbor tanks, and live fluid tank readout.
  - `roll_table` (1-slot depot), `spud_sentry` (potato turret attacking nearby hostile mobs), `asphalt` (`1.4x` movement speed boost across all 17 colors), and `handheld_drill` / `handheld_saw` / `gatling_breaker` with durability and unbreakable-block checks.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. Cog cranks (with their handles), the creative gear motor's cog, the industrial fan's cog and propeller, the omni gearbox's shafts and panels, the powered flywheel, the gold mixer's cog and head, the hydraulic press's and multimeter's shafts and the split shafts are drawn turning. Not yet seen in game.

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
- The industrial fan does not drive these types: its own air current (`IndustrialAirCurrent`) is not ported; the port's industrial fan only pushes entities.
- Not drawn: the Stirling engine's piston and linkage, and the multimeter's heads and dial. The gold mixer's pole and head and the hydraulic press's head are drawn at rest height, without their working strokes.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
