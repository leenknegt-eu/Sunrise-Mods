# Create Nuclear for Sunrise

- **Popularity Rank:** #44 (1.21M Modrinth downloads)
- **Mod ID / Namespace:** `createnuclear`
- **Modrinth:** https://modrinth.com/mod/createnuclear
- **Upstream Source:** https://github.com/Create-Nuclear-Team/CreateNuclearNeoForge (the 2.0.2 release commit)
- **Upstream Jar:** `2.0.2` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: the lead, nitrate, thorium and uranium ores generate. The reactor, the fan types and the rest have not been tried.

## What works

- **Content.** All 49 of the jar's blocks are declared: the autunite family (base, pillar, layered, cut, polished, small bricks, and their slabs/stairs/walls), the four ores in stone and deepslate, the raw and storage blocks, enriched soul soil, the enriching campfire and fire, reinforced glass, and the nine reactor blocks. 92 of the 95 items are declared; the three irradiated spawn eggs are not (their mobs are not ported). Models, textures, sounds and lang come from the player's jar.
- **Fluids.** Liquid uranium, liquid thorium and liquid nitrogen are declared as world fluids, with their liquid blocks and buckets, at upstream's flow figures (uranium and thorium tick every 15 with a drop-off of 2, nitrogen every 10 with a drop-off of 5, all spreading 6).
- **The reactor multiblock** (`reactor_assembly` + `controller`):
  - Assembly of the 5x5, 7x7 and 9x9 reactors from the exact aisle patterns, tried in upstream's direction order (north, west, east, south) and tier order, with the controller's facing stored as the matched direction counter-clockwise. Placing any shell block rescans for the controller, as upstream's `onPlace` does; the controller persists size, facing, bounds and the IO blocks on its shell; breaking it disassembles (immediately for a neighbour, within a second otherwise), which stops the outputs and the alarms.
  - The controller's blueprint slot (blueprint only), inserting with a right click and taking back with an empty hand, with upstream's activation/shut-off sounds. A controller that holds a blueprint passes any other item, so a display link can be put on it.
  - The heat simulation: rod base heat and orthogonal proximity bonuses on the blueprint's 9x9 grid, the graphite cooler interaction, the heat balance and its 6:1 equilibrium, the malus/overheat controller, reactor-size heat levels (256/1024/4096 danger lines), the danger flag, the 300-tick meltdown countdown and an explosion scaled as upstream's `computeExplosionSize`.
  - Coolant consumption at upstream's per-size rates, rod lifetimes shared across the pattern and a saved consumption cycle, and kinetic output speeds split across the output blocks (heat / 32 RPM).
  - Kinetic outputs register as Create generating parts (`create::api::kinetics`), 64000 SU/RPM; rod/fluid inputs expose `ITEMS`/`FLUIDS`; the alarm follows the danger flag through its `powered` state.
- **Display link sources** (`create::api::display`, `src/reactor/display.rs`) on the controller and on any casing of its reactor: heat, coolant level, fuel rods, cooler rods, reactor size, and the six-line summary. Each comes as a value, in percent and as a bar. Upstream has one source for each with a mode chosen in the link's screen; the API has no such choice, so each mode is a source of its own. The texts are in English, as the API takes plain text.
- **Goggle information** (`create::api::goggles`): the controller with a blueprint shows its heat level, the rods in its inputs and its coolant; the coolant input shows its tank. The controller takes these figures twice a second and sends them when they changed.
- **The blueprint grid screen** (`ReactorBluePrintMenu`/`ReactorBluePrintItemScreen`): right-clicking the blueprint opens a 57-slot ghost grid laid out on upstream's diamond `POSITIONS`, with the player inventory below. Pattern slots hold copies (a click puts one of the cursor's item in, never taking it), throwing does nothing, a creative middle click copies the slot to the cursor, and closing saves the grid into the blueprint's `createnuclear:reactor_blue_print_data` component, counting fuel and cooler rods as upstream does. The menu closes when the blueprint leaves the hand.
- **The rod input menu** (`ReactorRodInputMenu`/`ReactorRodInputScreen`): using the reactor rod input block opens its 1-slot storage menu with the player inventory, over the jar's storage-slot background; the slot accepts only fuel or cooler rods.
- **The blueprint's data and item behaviour.** Its 57-slot pattern and stored heat are the `createnuclear:reactor_blue_print_data` and `createnuclear:heat` item components, read and written typed. Its tooltip hint lines show, and shift-right-clicking it posts Create Nuclear's wiki link as a clickable chat component.
- **Radiation** (`RadiationCapability`): the `createnuclear:radiation` entity attachment (saved and synced) with item doses (yellowcake 4, raw uranium 3, uranium powder 2, uranium rod 100, uranium bucket 20, uranium ore items 3/3/27, Create's crushed uranium 0.5), the irradiated biome's 25, contagion spread (15 for 300 ticks) by a radiating entity to nearby living entities with the 100-tick per-target cooldown, resistance from the `createnuclear:generic.irradiated_resistance` attribute (0.25 per anti-radiation armour piece), and the dose-based damage every 5 ticks. `/cn radiationinfo <targets>` (all lowercase here: Sunrise refuses a capital letter in a command) prints a target's dose, last biome and contagion.
- **The jar's recipes** are read from the player's own copy of the jar and converted in memory (`src/jar_recipes.rs`): 1.21.1 ingredients become 26.3's `"id"`/`"#tag"`, nested results are flattened, and load conditions are evaluated for this port's mod set. The mod's own fan processing recipes (`createnuclear:enriched`, `createnuclear:snow_powder`) are converted too, for the fan types below. Nothing converted is committed; `data/createnuclear/recipe_filter/jar.json` removes the jar's originals from every load.
- **The creative tab** (`createnuclear:main`) with every declared item.

- **Fan processing** (`create::api::fan`, `src/fan.rs`): `createnuclear:enriched` and `createnuclear:snow_powder` (both priority 301, just above haunting; enriched registered first, as upstream), as upstream's `CNFanProcessingTypes`:
  - Catalysts: the jar's block tags `createnuclear:fan_processing_catalysts/enriched` (the enriching fire and the enriching campfire, which counts only while `lit`) and `.../snow_powder` (powder snow). The port names the tags and ships nothing of them.
  - Items: the jar's `enriched` and `snow_powder` recipes, converted at load, are applied as Create's `RecipeApplier` with `returnProcessingRemainder`: every item rolls each result's chance, equal results join up to their stack limit, and the input's crafting remainder comes back.
  - Effects: enriched sets the radiation contagion (dose 5 for 10 ticks, `RadiationCapability.applyContagion`) on living entities and deals 1 `createnuclear:fan_radiation` damage; snow powder gives living entities Slowness I for 10 ticks (ambient).
  - Particles and colour: one call in eight puts an angry villager particle (enriched) or a snowflake (snow powder) 0.15 blocks off the item, and half of those add a firework spark or sneeze; air flow colour mixed from black to `0x126568` (enriched) or `0x49FFFB` (snow powder) at full alpha.
  - **Not checked in game**. Unit tests cover ids, priorities, tags, the campfire's lit rule, particles, colours and the recipe rolls; `cargo sunrise-mod check` covers the handler against the API.

## What doesn't

- The enriching campfire's only behaviour besides its fan-catalyst role is its animation (its crackle and lava specks are ported; the block entity's smoke tick is not, as the campfire has no block entity here). Its contact radiation is also unported (the `entity_inside` hook has no player UUID for the radiation attachment).
- Upstream's `morphAirFlow` also spawns extra particles in some air flow particles (ash and irradiated particles for enriched; snowflakes and sneezes for snow powder). `create::api::fan::morph_air_flow` can only return a colour, so those extra particles are missing.
- `SnowPowderFreezingCompat` (Create: Dragons Plus's bulk freezing also running snow powder recipes on powder snow, where its freezing type outranks snow powder) is not ported: the Dragons Plus port has no compat hook for another mod's recipes. With both ports installed, powder snow gives Dragons Plus freezing, and the snow powder recipes need another catalyst in `#createnuclear:fan_processing_catalysts/snow_powder`.
- **The irradiated animals** (`irradiated_cat/chicken/cow/wolf`), their spawn eggs, loot and models: porting vanilla mob subclasses with their AI goals is entity work this pass did not do.
- **The nuclear explosion entity**, its staged block carving, mushroom cloud and explosion particles/sounds: the meltdown uses the SDK's vanilla explosion at upstream's radius instead. The reactor running/alarm sound loops and the HUD radiation hearts, helmet overlay and geiger sounds are client work not ported.
- **World generation**: the irradiated wasteland is a plain biome of this port's own, because the game refuses the jar's 1.21.1 file; nothing generates it yet. The four ores and autunite generate from this port's own ore and placement files, with vein sizes of its own and the heights and counts of the original. Its config switch for turning them off is not carried over. Autunite is a plain vein, not upstream's layered one. The surface rules are not re-authored yet.
- **The radiation and iodine mob effects**: the SDK resolves effect keys against the game's registry but has no content-file format to declare a mod's new effect, so the port applies the dose damage directly and the effect's attribute modifiers, HUD icon and contagion-on-effect are modelled in the radiation tick instead. Iodine's resistance is only available through the attribute.
- **Reactor fluid-input capacity scaling.** Upstream's `ReactorFluidInputEntity.applyCapacity` resizes each input's `SmartFluidTank` when the reactor assembles (144000/448000/848000 mB, split across the inputs). In this port the tank is the engine's handler declared by `Registrar::block_fluids` with a `ModFluidTanks` capacity fixed at registration; the SDK exposes no way to change a registered tank's capacity at runtime (its capacity read takes a `host` but is a query, and there is no setter), so each input keeps upstream's unattached default of 16000 mB, which goggles show too. The controller's coolant draw works at any capacity; only the buffer size differs.
- **Advancements** (their custom criteria triggers have no registration API), **ponder scenes**, **JEI**, **KubeJS** and **telemetry**.
- **Shift-click copying into blueprint grid slots**: the `menu_quick_move` hook is a block-entity hook, so a blockless menu has no part to answer it; a normal click fills the ghost slots.

## What depends on the player's jar

Nothing upstream is shipped, so these come from the player's own copy at runtime:

- Models, textures, sounds and language files.
- The jar's recipes, which the port reads and converts in memory.
- The jar's tags (`c:ingots/lead`, `createnuclear:cloth`, ...), used by the converted recipes.
- The `createnuclear:radiation` damage type (and its `minecraft:no_knockback` tag), used by the radiation damage and the meltdown explosion.
- The jar's block loot tables. They are 1.21.1-format and 26.3 may not load them; no loot is shipped or converted (licence), and a Rust fallback cannot both drop the block and honour the `block_drops` game rule (the `block_drops` hook's level host exposes no game-rule read). If they don't load, blocks drop nothing.

## Licence

Manifest: `LicenseRef-All-Rights-Reserved`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence statements disagree (the jar says All Rights Reserved; see the repository README's Asset Policy), so by the repository's rule none of its material is here, converted or not. Textures, models, sounds, translations, recipes and loot are read from the player's own copy of the jar at runtime. The block and item declarations under `data/createnuclear/sunrise/` are the port's own description of behaviour, pointing at that jar's models.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
