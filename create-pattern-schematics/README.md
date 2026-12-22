# Create: Pattern Schematics for Sunrise

- **Popularity Rank:** #27 (2.22M Modrinth downloads)
- **Mod ID / Namespace:** `create_pattern_schematics`
- **Modrinth:** https://modrinth.com/mod/create-pattern-schematics
- **Upstream Source:** https://github.com/cakeGit/Pattern-Schematics-Multiloader
- **Upstream Jar:** `2.0.10` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial (content only). The items, their recipes and their tooltips work; the repeating print does not. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6). Its features have not been tried in game.

## Overview

Build with repeating schematics!

## What works

- The three items: `empty_pattern_schematic`, `pattern_schematic` and `pattern_schematic_and_quill`, all stacking to one as upstream's `Item.Properties.stacksTo(1)` does.
- Their placement in Create's base creative tab: `empty_pattern_schematic` right before `create:empty_schematic`, and `pattern_schematic_and_quill` right before `create:schematic_and_quill`, matching `PatternSchematicsTabInsertions` (upstream's mixin accepts the inserted stack before the anchor, with `PARENT_TAB_ONLY`). `pattern_schematic` has no creative entry, upstream or here: upstream only makes it at the schematic table.
- The four crafting recipes, converted in memory from the player's own copy of the jar at world load (`src/jar_recipes.rs`), because the jar's licence statements disagree and nothing upstream may be committed: `pattern_schematic`, `pattern_schematic_and_quill`, `pattern_schematic_from_substitute` and `schematic_from_substitute` (the last turns a pattern schematic back into Create's empty schematic).
- The jar's own item tags (`pattern_schematic_paper_substitutes`, `schematic_paper_substitutes`) load from the jar; the port declares none of its own.
- Create-style item descriptions (`src/tooltip.rs`): the summary under Shift, behaviours under their gray condition lines, and the "Hold [Shift] for Summary" hint, in Create's `ItemDescription` format (wrapped at 200 px, `_underscores_` toggling the two palette colours), reading the jar's lang entries.
- Item definitions under `assets/create_pattern_schematics/items/` are the port's own; models, textures and translations come from the jar.

## What doesn't

The repeating print, upstream's whole point, extends Create's schematic internals. `create::api::schematics` lets a mod say what its blocks cost to print (`register_item_requirement`); this mod has no blocks. Nothing in `create::api` reads or changes the blueprint, the printer or the table:

- Repeating prints from a pattern schematic, in the schematicannon, in the schematic table or on contraption deployers. Upstream mixes into Create's `SchematicPrinter`, `SchematicannonBlockEntity`, `SchematicTableBlockEntity`, `DeployerMovementBehaviour`, `SchematicInstances` and `StructureTemplate`; create-sunrise keeps the same system internal (`SchematicPrinter`, `Schematicannon`), so a port cannot read or repeat its blueprint.
- The schematic table's extra input slot for pattern schematics and its `SchematicSource` tracking (upstream's `SchematicTableMenuMixin`). Create's table menu and block entity inventory are not exposed.
- The clone tool, its selection screen, clone grid outline and hotbar slot overlay, and the sync packet that carries the clone region to the item (`PatternSchematicHandler`, `PatternSchematicsToolType`, `CloneTool`, `PatternSchematicSyncPacket`). These are a copy of Create's client `SchematicHandler` and its tool screen, which the API does not expose.
- The pattern schematic and quill counting as Create's quill for the client handler and for instant uploads (`SchematicAndQuillHandlerMixin`, `ServerSchematicLoaderMixin`). Create's quill behaviour is keyed to `create:schematic_and_quill` itself.
- The three data components (`schematic_clone_scale_min`, `schematic_clone_scale_max`, `schematic_clone_offset`). Sunrise can register component types (`Hooks::component_types`), but only the clone tool writes them and only the print reads them, so the port leaves them out until one of those exists.
- Contraption deployers repeating a pattern as they move (`DeployerMovementBehaviorMixin`), and bulk-applying a pattern schematic to connected deployers on an assembled contraption (`AbstractContraptionEntityMixin`). `create::api::contraptions` registers movement behaviours and interactions for a mod's own blocks; it can't change or extend those of `create:deployer`, nor read a mounted deployer's filter and blueprint.
- Ponder scenes (`PonderIndex.addPlugin`, the scene `.nbt`s): Create's ponder system, and the scenes are upstream assets.
- The items are plain items, not Create's schematic items: upstream's `PatternSchematicItem extends SchematicItem` and its quill is `SchematicAndQuillItem`. Create's schematic item behaviour (deploying, editing, saving) lives in create-sunrise's own client tools, keyed to Create's item ids.

## Licence

Jar manifest and `gradle.properties`: All Rights Reserved. The source repository and Modrinth: MIT. They disagree, so this port follows the stricter one (the repository's asset policy). The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). None of the upstream's files are here, neither the jar nor its assets, recipes or tags: its recipes are read from the player's own copy of the jar at runtime and converted in memory, and its textures, models, sounds and translations are read from that jar too.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
