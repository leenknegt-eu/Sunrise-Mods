# Create: Dragons Plus for Sunrise

- **Popularity Rank:** #15 (3.78M Modrinth downloads)
- **Mod ID / Namespace:** `create_dragons_plus`
- **Modrinth:** https://modrinth.com/mod/create-dragons-plus
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateDragonsPlus
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 4 blocks, 52 fluids and 1 item, with recipes (Fluid Hatch crafting; dye mixing, filling and emptying) and loot tables (the Dragon Breath Cauldron drops a plain cauldron, as upstream).
- **FLUIDS (`0.2.0`):** Fluid Hatch (4,000 mB), Fragile Fluid Tank (8,000 mB), and Levitite Fragile Fluid Tank (8,000 mB) expose Sunrise `FLUIDS` for Create fluid pipes/pumps, using Sunrise `fluid_util` for valid fluid container interactions and bare-hand inspection.
- **Fluid Hatch:** Attaches to the clicked tank/basin face, transfers buffered fluid into the adjacent `FLUIDS` block behind it on tick, and forwards direct bucket clicks to the attached block when needed.
- **Dragon Breath Cauldron:** Right-clicking a vanilla `minecraft:cauldron` with `minecraft:dragon_breath` or `create_dragons_plus:dragon_breath_bucket` converts it into a `dragon_breath_cauldron`; bottling level 1 (or bucketing level 4) converts it back to `minecraft:cauldron`. Registered with `register_cauldron_fluid_content` for `FLUIDS` compatibility, with cauldron and hatch non-cube VoxelShapes.
- **Bulk ending and bulk freezing fans** (`create::api::fan`, `src/fan.rs`): `create_dragons_plus:ending` (priority 350, between haunting and splashing) and `create_dragons_plus:freezing` (priority 600), as upstream's `EndingFanProcessingType` and `FreezingFanProcessingType`:
  - Catalysts: ending reads the `create_dragons_plus:fan_processing_catalysts/ending` fluid tag (dragon breath, still and flowing) and block tag (empty, as upstream). Freezing reads the block freezers (`processing/freeze`): upstream's only `BlockFreezer` is the passive one for `#create_dragons_plus:passive_block_freezers` (snow block, powder snow, frosted/packed/blue ice, ice). As in Create, a full block stops the current before it, so of those only powder snow can sit in the air; this matches upstream.
  - Items: the shipped `ending` and `freezing` recipes are read at each data load and applied as Create's `RecipeApplier` does: every item of the stack rolls each result's chance, equal results join, and outputs are split to their stack limits (no crafting remainder, as upstream passes `false`).
  - Effects: ending gives living entities instant damage II for one tick every fifth tick of their life (when the effect can land on them); freezing adds 3 frozen ticks (capped as `getTicksRequiredToFreeze`) to living entities that can freeze, and puts out burning entities.
  - Particles and colour: one dragon breath / snowflake particle in eight processing calls, half a block above the item; air flow colour mixed between upstream's two colours (`0xB700D2`-`0xDF00F9` for ending, white-`0x8ADCE8` for freezing) at full alpha.
  - Dragon heads are added to `create:fan_transparent` (upstream's tag datagen).
  - **Not checked in game**: no game client was available. Unit tests cover the ids, priorities, tags, colours, particle offsets and entity-effect rules; `cargo sunrise-mod check` covers the handler against the API.

## What doesn't

- **Dragon heads as ending catalysts.** Upstream's `AirCurrentMixin` makes a dragon head (or wall head) facing along the air flow an ending catalyst. `create::api::fan::Catalyst` does not carry the current's direction, so the port cannot check the head's facing and does not treat dragon heads as catalysts. They are still added to `create:fan_transparent`, as upstream does, so air passes them.
- Upstream's ending/freezing `morphAirFlow` also spawns an extra dragon breath or snowflake particle in 1 of 32 air flow particles. `morph_air_flow` can only return a colour, so those extra particles are missing.
- The other fan types of upstream 1.11.9 (bulk coloring with dye fluids, bulk sanding) were not part of this adoption.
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
