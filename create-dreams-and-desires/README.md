# Create: Dreams & Desires for Sunrise

- **Popularity Rank:** #16 (3.77M Modrinth downloads)
- **Mod ID / Namespace:** `dndesires`
- **Modrinth:** https://modrinth.com/mod/create-dreams-and-desires
- **Upstream Source:** https://github.com/LopyLuna/Create-Flavored
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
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

## What doesn't

- Custom fan sail processing types (`freezing`, `sanding`, `seething`, `dragon_breathing`) wait on `create::api` PR6.
- Not drawn: the Stirling engine's piston and linkage, and the multimeter's heads and dial. The gold mixer's pole and head and the hydraulic press's head are drawn at rest height, without their working strokes.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code is MIT; its art is All Rights Reserved and is read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
