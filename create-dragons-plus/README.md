# Create: Dragons Plus for Sunrise

- **Popularity Rank:** #15 (3.78M Modrinth downloads)
- **Mod ID / Namespace:** `create_dragons_plus`
- **Modrinth:** https://modrinth.com/mod/create-dragons-plus
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateDragonsPlus
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- 4 blocks, 52 fluids and 1 item, with recipes (Fluid Hatch crafting; dye mixing, filling and emptying) and loot tables (the Dragon Breath Cauldron drops a plain cauldron, as upstream).
- **Fluid Hatch:** Attaches to a tank/basin side, forwards container emptying/filling (including `create:filling` / `create:emptying` recipes and potion/water bottles) to the block behind it past its `CompiledFilter` slot (`create::api::filter`), drops filter items on break, syncs `Filter` to clients for lid rendering, and drains any leftover `fluids` data from hatches placed in older versions.
- **Fragile Fluid Tank / Levitite Fragile Fluid Tank:** Expose Sunrise `FLUIDS` with 1,000 mB capacity (tanks filled further by an older version keep what they hold and clamp comparator output to 15), comparator output, fluid box rendering, throttled client sync (every 8 ticks), and Create goggles tooltips (`create::api::goggles`).
- **Dragon Breath Cauldron:** Right-clicking a vanilla `minecraft:cauldron` with `minecraft:dragon_breath` or `create_dragons_plus:dragon_breath_bucket` converts it into a `dragon_breath_cauldron`; bottling level 1 (or bucketing level 4) converts it back to `minecraft:cauldron`. Registered with `register_cauldron_fluid_content` for `FLUIDS` compatibility, with cauldron and hatch non-cube VoxelShapes.
- **Fan processing types** (`create::api::fan`, `src/fan.rs`, `src/coloring.rs`, `src/fan_recipes.rs`):
  - `create_dragons_plus:ending` (priority 350, between haunting and splashing) and `create_dragons_plus:freezing` (priority 600), with catalysts, recipes, particles, entity effects, and dragon breath liquid contact harm.
  - `create_dragons_plus:sanding` (priority 700), running `create_dragons_plus:sanding` and non-manual `create:sandpaper_polishing` recipes with dust particles and sound.
  - 16 dye bulk coloring types (`create_dragons_plus:coloring_<dye>`, priority 500), reading `create_dragons_plus:fan_processing_catalysts/coloring` data maps, `coloring` recipes and crafting-grid dyeing, coloring living entities (wool, shell, collar, equipment) after fan time or on dye source contact (10-tick cooldown).
  - Dragon heads are added to `create:fan_transparent` (upstream's tag datagen).
  - Wrench checks use `create::api::wrench::is_wrench_stack`.

## What doesn't

- **Dragon heads as ending catalysts.** Waiting on air current catalyst direction in `create::api::fan` (Create Sunrise PR #1318). They are still added to `create:fan_transparent` so air passes them.
- Upstream's ending/freezing `morphAirFlow` also spawns an extra dragon breath or snowflake particle in 1 of 32 air flow particles. `morph_air_flow` can only return a colour, so those extra particles are missing.
- **Sandpaper polishing recipes for other mods' blocks:** the mod API cannot list all blocks, so only vanilla stone and copper blocks get the recipes that upstream makes for every block.
- Fragile Fluid Tank and Levitite Fragile Fluid Tank crafting stays disabled. Upstream gates those recipes on the Create Simulated mod (and on Aeronautics' levitite blend bucket for the levitite tank); neither exists on Sunrise, so the tanks are creative-tab only.
- `blaze_upgrade_smithing_template` duplication stays disabled: the template does nothing until the upstream blaze burner upgrade processing (`processing/blaze`) is ported, and `create::api` has no blaze burner hooks yet.

## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
