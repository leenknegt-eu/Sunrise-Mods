# Create: Dragons Plus for Sunrise

- **Popularity Rank:** #15 (3.78M Modrinth downloads)
- **Mod ID / Namespace:** `create_dragons_plus`
- **Modrinth:** https://modrinth.com/mod/create-dragons-plus
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateDragonsPlus
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 4 blocks, 52 fluids and 1 item, with recipes (Fluid Hatch crafting; dye mixing, filling and emptying) and loot tables (the Dragon Breath Cauldron drops a plain cauldron, as upstream).
- **FLUIDS (`0.2.0`):** Fluid Hatch (4,000 mB), Fragile Fluid Tank (8,000 mB), and Levitite Fragile Fluid Tank (8,000 mB) expose Sunrise `FLUIDS` for Create fluid pipes/pumps, using Sunrise `fluid_util` for valid fluid container interactions and bare-hand inspection.
- **Fluid Hatch:** Attaches to the clicked tank/basin face, transfers buffered fluid into the adjacent `FLUIDS` block behind it on tick, and forwards direct bucket clicks to the attached block when needed.
- **Dragon Breath Cauldron:** Right-clicking a vanilla `minecraft:cauldron` with `minecraft:dragon_breath` or `create_dragons_plus:dragon_breath_bucket` converts it into a `dragon_breath_cauldron`; bottling level 1 (or bucketing level 4) converts it back to `minecraft:cauldron`. Registered with `register_cauldron_fluid_content` for `FLUIDS` compatibility, with cauldron and hatch non-cube VoxelShapes.

## What doesn't

- Ending and freezing fan recipes wait on `create::api` fan processing types (PR6).
- Fragile Fluid Tank and Levitite Fragile Fluid Tank crafting stays disabled. Upstream gates those recipes on the Create Simulated mod (and on Aeronautics' levitite blend bucket for the levitite tank); neither exists on Sunrise, so the tanks are creative-tab only.
- `blaze_upgrade_smithing_template` duplication stays disabled: the template does nothing until the upstream blaze burner upgrade processing (`processing/blaze`) is ported, and `create::api` has no blaze burner hooks yet.
- Block freezing fans (`processing/freeze`) also wait on the fan processing types in PR6.

## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
