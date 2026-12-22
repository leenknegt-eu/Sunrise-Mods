# Create: Slice & Dice for Sunrise

- **Popularity:** 8.2M Modrinth downloads
- **Mod ID / Namespace:** `sliceanddice`
- **Modrinth:** https://modrinth.com/mod/slice-and-dice
- **Upstream Source:** https://github.com/pssbletrngle/sliceanddice (read at tag `4.3.4`)
- **Upstream Jar:** `4.3.4` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependencies:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`) and the [Farmer's Delight port](../farmersdelight-sunrise) (`ported_farmersdelight = "=3.6.31-sunrise.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass, and the mod loads and runs in a Sunrise client (26.3, the pinned SDK): its blocks, items and fluid register, the Slicer swaps and takes back its tool, the Sprinkler's wrench, comparator and the fertilizer and damage actions work, and the converted Farmer's Delight recipes and advancements load. The Slicer cuts on belts and depots (checked on a depot: a log was cut into its results and the tool wore). Cutting over a basin now runs through `create::api::basin`, but it has only been unit-tested and checked: it has not been run in game.

## What works

- The **Sprinkler** block and its block entity, in both forms (`type = ceiling` / `floor`, upstream's shapes):
  - a 300 mB fluid tank on its vertical faces, drawn as the fluid it holds in the ceiling form; pipes reach it, and its contents drive the actions and the comparator;
  - the `sliceanddice:sprinkler` data-pack registry, declared with upstream's fields (a fluid id or tag, an optional `rangeBonus`, an action with its type and parameters), and the six entries the jar ships (`burn`, `fertilize`, `potion`, `rain`, `experience`, `lead`);
  - upstream's action cycle: every 40 ticks, when the tank holds one use worth of fluid, find the matching definitions, drain one use, run the stopped definitions' stop actions, the started ones' start actions and every match's consume action, then run the matches' tick actions each tick while active. The running set is kept while the tank is dry, as upstream keeps it;
  - the `sliceanddice:damage` action (hurts living, non-fire-immune entities in the area), `sliceanddice:fertilizer` (bone meals every block in the area, with the blacklist tag and upstream's 4 in 30 chance), `sliceanddice:potion` (applies the fluid's `minecraft:potion_contents` `custom_effects` to living entities) and `sliceanddice:experience` (splits the fluid's amount times the factor between the players in the area, or drops orbs on the ground blocks);
  - the comparator output (the tank's fill fraction, upstream's `ComparatorUtil.levelOfSmartFluidTank`, checked in game), any wrench registered with Create (`create::api::wrench::is_wrench_stack`) cycling the two forms or, sneaking, picking the block up, and pick-block giving the floor item for the floor form;
  - the floor Sprinkler item, which places the floor form (`FloorSprinklerItem.getPlacementState`), and the two conversion recipes.
- The **Slicer** block and its block entity:
  - the tool slot: right-clicking with an item of `#sliceanddice:allowed_tools` swaps it with the one in the slot (the old one goes to the hand), an empty hand takes it back, and it is exposed as a one-slot item handler to hoppers and funnels;
  - the held tool drops at the block when it is broken, instead of the container scattering;
  - Create's kinetic part (a shaftless small cogwheel about Y, 4 stress units per RPM), so it joins Create's network and meshes with cogs;
  - the block's shapes: the processor outline, and the 14-pixel casing for a player (`AllShapes.CASING_14PX[DOWN]`, computed from Catnip's rotation);
  - it cannot be placed on a basin (`canSurvive`), is not pathfindable, and is mined with an axe or a pickaxe;
  - **cutting on belts and depots** (`create::api::processing`): an item arriving under the Slicer is taken when a `sliceanddice:cutting` recipe matches it and the held tool, held while the press runs, cut at the head's lowest point (its outputs rolled by chance, merged, with the input's crafting remainder), the tool worn by one (`slicer.consume_tool_durability`), and let go when the cycle ends. The press's timing is Create's: ticks advance with game time at the speed's tick rate, and the Slicer needs `SpeedLevel.MEDIUM` and the correct rotation direction (`slicer.ignore_rotation` turns that off).
- **Cutting over a basin** (`create::api::basin`; upstream's `SlicerBlockEntity` as a `BasinOperatingBlockEntity`, its press in `Mode.BASIN`). Not run in game: unit tests drive the decisions through a fake basin, and `cargo sunrise-mod check` builds the code against create-sunrise.
  - `sliceanddice:cutting` is registered through `basin::register_recipe_type`, so Create registers the recipe type and its raw serializer and loads the recipes into a basin book. It is not added to Create's own press. The belt and depot matching still reads the same files.
  - **Starting a cycle** (`updateBasin`, `getMatchingRecipes`). An idle Slicer turning in the correct direction at medium speed looks at the basin two blocks below. If nothing waits in the basin's spout buffers (`can_continue`) and the held item is in `#sliceanddice:allowed_tools`, it takes the first `matching_recipes` result whose tool ingredient the held item passes. Create's matching covers the basin's filter, heat, ingredients and output room.
  - **Cutting** (`tryProcessInBasin`). At the head's lowest point the Slicer applies the recipe (`apply_recipe`) and wears the tool (`slicer.consume_tool_durability`). The tool wears even when the basin no longer takes the recipe, as upstream's `consumeDurability` follows `applyBasinRecipe` unconditionally.
  - **Repeating** (`tryContinueWithPreviousRecipe`). The press goes back to tick 100 while `recipe_matches` still holds, nothing waits at the spout and the tool still fits.
  - **Ending a cycle** (`onPressingCompleted`). When a cycle ends, the Slicer looks at the basin again at once.
  - **A removed basin** (`onBasinRemoved`) stops the cycle.
  - Create does not wake another mod's block when a basin's contents change, so an idle Slicer polls every 10 game ticks.
  - The press's mode is saved in Create's `Mode` key: 1 for belt, 2 for basin. Older saves have no `Mode` key and read as belt.
  - Upstream keeps the running recipe only in memory. The port saves its id as `BasinRecipe`, so a cycle reloaded mid-way still cuts.
- **The Slicer's mechanical arm point** (`SlicerArmInteractionType`, through `create::api::arms::register_point`, #1055): any Slicer state is a point, an input and an output. An arm delivers a `#sliceanddice:allowed_tools` stack only while the tool slot is empty, and takes the whole held tool from it, as upstream's `SlicerItemHandler.insertItem`/`extractItem` do (the default `ArmInteractionPoint` uses that handler). Not tried in game.
- **The Sprinkler's goggle information** (`create::api::goggles::register_goggle_tooltip`, #1078): Create's `containedFluidTooltip` for its one tank, as upstream's `SprinklerBlockEntity.addToGoggleTooltip`: the "Fluid Container" header, then the fluid's name (its type's description id) and `amount / 300 mB`, or the capacity line when it is empty. It reads only the synced tank. Numbers use English grouping, where Create formats them for the client's locale. Not tried in game.
- **Liquid Fertilizer**: the `fertilizer` fluid (source and flowing), its block and its `fertilizer_bucket`, in the `sliceanddice:fertilizer` fluid tag.
- The mod's items in Create's base creative tab, in upstream's registration order.
- The jar's data in the mod's own namespace, converted to 26.3 by `tools/upgrade-jar-data`: the Slicer and Sprinkler recipes, the fertilizer mixing and filling recipes, the two loot tables, the block/fluid/item tags, and the sprinkler definitions. The jar's recipes in Create's and vanilla's namespaces are removed by `data/sliceanddice/recipe_filter/jar.json` and shipped converted as `sliceanddice:create/...` and `sliceanddice:minecraft/...`.
- Vanilla and convention tags: `minecraft:mineable/axe` and `mineable/pickaxe`, `c:buckets`, `c:foods/dough`, `c:foods/dough/wheat`.
- The recipe unlocks of the jar's own recipes (the Slicer and Sprinkler advancements, and the two Sprinkler conversion advancements), upgraded to 26.3's trigger fields. The two conversion advancements are in `src/overrides.json`, contributed through the `data_pack_files` hook, as a mod cannot ship files in vanilla's non-tag namespaces.
- **Farmer's Delight cooking conversion**: at every data load, the `farmersdelight:cooking` recipes in the pack are converted to Create mixing recipes, as upstream's `FarmersDelightCompat`/`MixingRecipeGenerator` do (the cooking time as duration, the result, the output container as an extra ingredient, the configured heat, and one variant per fluid a container ingredient can become through Create emptying recipes). The `basin_cooking.*` config keys drive it.
- **Farmer's Delight cutting conversion**: at every data load, the `farmersdelight:cutting` recipes in the pack are converted to `sliceanddice:cutting` recipes (`sliceanddice:cutting/<namespace>/<path>`, upstream's id), each ingredient, each result with its chance, and the tool. A tool written as Farmer's Delight's item ability becomes the item tag it checks (`#minecraft:axes` for an axe, `#c:tools/knife` for a knife), and `fabric:any` becomes the union of its alternatives.
- The server and client config files, with upstream's keys, defaults and ranges.

## What doesn't

- **The basin cutting's particles**: upstream adds the basin's input stacks to the press's particle items, which belong to the head animation. The head animation is not ported (see below).
- **The sequenced-assembly branch** of upstream's recipe lookup in `recipeFor`: Create's sequenced assembly recipes are not in `create::api`.
- **The Slicer's head animation and cutting sounds** while it cuts: they are Create's pressing behaviour, which the port drives its own state machine in place of (the head stays at its rest offset).
- **JEI's Slicer cutting category** (`slicer.jei_show_converted_recipes` does nothing): the cutting recipes run on belts now, but the category is not ported; the converted cooking recipes appear under Create's own mixing category.
- **`harvester.uses_knife`**: upstream swaps the tool Create's own harvester movement behaviour harvests with (`HarvesterMovementBehaviourMixin`). `create::api::contraptions` (#1061) registers movement behaviours for an addon's own blocks only; it has no hook into Create's harvester or the item it uses. The key is read but changes nothing.
- **The Sprinkler on contraptions** (`MovingSprinklerBehaviour`, its actor visual and the 80-tick cooldown there): `create::api::contraptions::register_movement_behaviour` (#1061) gives the actor's events, but upstream's moving Sprinkler drains the contraption's shared fluid storage (`contraption.storage.fluids`) and keeps per-actor state (`temporaryData`); the API exposes neither (no saved per-actor data, no mounted fluid storage), so it is left out.
- **The Sprinkler's pipe rim attachment** (`FluidTransportBehaviourMixin`): a client render detail with no API.
- **The `sliceanddice:weather` action** (`rain`): it needs the Atmosphere mod, which is not ported. Its definition loads and does nothing.
- **Potion effects by registry id, and instant potion effects**: only the fluid's `custom_effects` are applied, through `LivingEntity.addEffect`; the SDK has no potion-to-effects table and no `MobEffect.applyInstantenousEffect`.
- **Overweight Farming compat** (its waxing and peeling recipes): Overweight Farming is not ported.
- The **`experience` and `lead` sprinkler definitions**: their load conditions name Create Enchantment Industry and Oreganized, which are not ported, so they never load.
- **The Sprinkler's fluid capacity from config** (`sprinkler.fluid_capacity`): the capacity is part of the block's fluid declaration, made at registration, so the port fixes it at upstream's default 300 mB; a changed config value does not resize tanks.
- **The tank's face restriction**: upstream exposes the tank only on the face its `type` points at; a declaration's faces are fixed, so both vertical faces reach the port's tank.
- **The Sprinkler's client-side countdown**: the client follows the synced running flag and tank contents instead of draining its own copy; particles can lag a server update by up to a cooldown.
- **The Slicer's minimum speed requirement** (Create's `SpeedLevel.MEDIUM`) and its kinetic particle radii (`getParticleInitialRadius`, `getParticleTargetRadius`): `create::api`'s kinetic part has no such fields. Its stress impact (4 SU per RPM) is registered.
- **`AssemblyOperatorBlockItem`**: the Slicer item is a plain block item, so clicking a basin with it does not place the Slicer two above. The engine's item-use hook cannot redirect the placement.
- **Sable sub-level support** in the Sprinkler's context (`SprinkleContextImpl.execute`): Sable is not ported; the area is read in the block's own level.
- **Ponder scenes** and the Flywheel visuals: their renderers are Java, and there is no Ponder API; the port draws with the block entity submit hooks.
- **Automation's inserts into the Slicer's tool slot are not filtered**: the container's insert rules admit any item while the slot is empty, where upstream's item handler refuses anything outside `#sliceanddice:allowed_tools`. A tool inserted by a player or a mechanical arm still needs the tag.
- **No Slicer speed line in the goggles**: upstream's Slicer adds nothing to Create's kinetic goggle lines, so the port registers no tooltip for it; Create's own lines for its kinetic part show.
- **Filling the Sprinkler's tank with a bucket** could not be confirmed in game: the port calls the SDK's fluid-container helper from the block's use hook, as the API documents, but no fluid moved in the test, while pipes and the saved tank data reach it. The item-side fluid capability is the likely limit, and it is outside the block.
- **The Sprinkler's fluid grouping** in the cooking conversion groups by fluid id, where upstream groups by `FluidType` (a source and its flowing form are one type).
- **Item fluid handlers** in the cooking conversion: only Create emptying recipes are read, as the SDK exposes no item fluid-handler capability to ask a stack. A cooking ingredient that is a bucket with no emptying recipe stays an item.
- **The fertilizer bucket's icon**: its upstream item model is NeoForge's `neoforge:fluid_container`, which this game build has no loader for. The port ships its own one-line model instead (parenting vanilla's plain bucket), so the icon is a bucket without the fluid colour.
- **The `type` property the Sprinkler acts on**: upstream's behaviour captures the type when the block entity is built and keeps it through a wrench turn until the block entity reloads; the port reads the live property.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. Upstream's own files are split: its code and data are MIT, and everything under `assets/` is All Rights Reserved ([the jar's licence text](LICENSE)). The port's own code is GPL-3.0-or-later ([the text](../LICENSE)), as the repository's other ports; what was converted from upstream keeps its MIT terms. No upstream asset is copied: textures, models, sounds and translations are read from the player's own copy of the jar, which the `[[jar]]` entry names. The one model the port authors itself is the fertilizer bucket's fallback (`assets/sliceanddice/models/item/fertilizer_bucket.json`, parenting a vanilla model), for the missing `neoforge:fluid_container` loader.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with ../farmersdelight-sunrise --with /path/to/create-sunrise/create
```
