# Create: Extended Wrenches for Sunrise

- **Popularity Rank:** #50 (1.09M Modrinth downloads)
- **Mod ID / Namespace:** `extendedwrenches`
- **Modrinth:** https://modrinth.com/mod/extended-wrenches
- **Upstream Source:** https://github.com/vercte/extended-wrenches/
- **Upstream Jar:** `2.0.2` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6). Its features have not been tried in game.

## What works

- The six items `extended_wrench`, `wrench_head_augment`, `wrench_handle_augment`, `wrench_cog_augment`, `wrench_axis_augment` and `incomplete_wrench_head_augment`, with the jar's own models and textures, the `c:tools/wrench` and `minecraft:dyeable` tags, and the four augments in the Ingredients creative tab after the bolt armor trim template, as upstream inserts them. The extended wrench also sits in Create's base tab beside Create's wrench: upstream puts it in no tab (players get it by dyeing or smithing), so this is a deliberate convenience addition.
- The datapack registry `extendedwrenches:wrench_material` (synced, declared in `src/lib.rs`) with all 65 upstream entries, each `{"part": ..., "texture": ...}`, committed under `data/extendedwrenches/extendedwrenches/wrench_material/`.
- The data component `extendedwrenches:wrench_material`, upstream's id and NBT shape (`{"parts": {"head": "extendedwrenches:iron_head", ...}}`), registered as a custom component type. `src/material.rs` is `ExtendedWrenchItem`'s helpers: `hasMaterial` (including the shipped default look: gold head, dark oak handle, spruce cog, andesite axis), `getMaterialHolder`/texture, `withChangedMaterial`, and `convertWrench` (Create's wrench becomes a fresh extended wrench and loses its components, as upstream).
- The smithing-table material swap: the smithing slots accept the augments, both wrenches and the material additions (`menu_slot_rules`, plus the template/base recipe property sets), and when the vanilla result is empty `prepare_smithing` reads the menu's template, base and addition, matches the loaded `extendedwrenches:wrench_material_swap` recipes (template, addition, part, and not already applied), checks the material registry entry, and proposes the swapped wrench. Taking it consumes the three inputs through vanilla's own `SmithingMenu.onTake`, as upstream's `SmithingRecipe` does. Both Create's wrench and the extended wrench are accepted as the base.
- The extended wrench is registered with `create::api::wrench::register_wrench` and listed in the `c:tools/wrench` item tag, so Create treats it as its wrench (rotating, dismantling, picking up `create:wrench_pickup` blocks, instant minecart pickup, held-wrench checks, and chain conveyor riding/removal via the tag).
- Dyeing: the extended wrench is in `minecraft:dyeable`, both `dye_extended_wrench.json` and `dye_create_wrench.json` (`minecraft:crafting_dye`) convert into a dyed extended wrench, and a water cauldron cleans it as vanilla's `dyedItemIteration` does (remove `minecraft:dyed_color`, award `minecraft:clean_armor`, lower the cauldron level).
- The client look: the grip is tinted with the dyed colour (upstream's `DEFAULT_GRIP_COLOR`, `0xFFC74F47`, when undyed), and a custom item model type draws one layer per part, each layer inheriting the jar's wrench model (or gear model for the cog) and overriding that part's texture with the material chosen on the stack.
- The data converted from the jar: 65 material-swap recipes, 4 augment recipes, the head augment's sequenced assembly, the `wrench_dye` recipe (loaded read-only; upstream registers no serializer for it, so it does nothing there too), and the blocked recipe-unlock advancements.

## What doesn't

- The radial wrench menu (`RadialWrenchHandler`/`RadialWrenchMenu`) is not in `create-sunrise` yet (#893), including for `create:wrench`.
- The cog does not turn with the scroll value: that is the custom item renderer, and the item model API has no scroll value.
- JEI's wrench-smithing category (`WrenchSmithingCategory`): JEI is a Java client mod, and there is no JEI for Sunrise.
- Every Compat / WoodGood support: it needs the optional Every Compat mod, and only adds wood materials for other mods' woods.
- Datapack-added materials beyond the 65 shipped ones draw the default part model: the item definition enumerates its child models at load.
- The `incomplete_wrench_head_augment` is a plain item, not Create's `SequencedAssemblyItem`; the sequenced assembly recipe is converted but its run is not verified without a game.
- Advancements are not ported; the converted files are `neoforge:never` overrides, as the data upgrade tool writes them (they only unlock recipes).
- Not yet run in a game client: the layered item model, the tint, the smithing slots and the cauldron are built against the API and checked by `cargo sunrise-mod check`, but no one has seen them in game.

## Licence

Manifest: `MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is MIT: the converted recipes, tags and registry entries keep its terms ([LICENSE](LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar; the item definitions and the small layered models in `assets/` are this port's own and reference the jar's models and textures.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
