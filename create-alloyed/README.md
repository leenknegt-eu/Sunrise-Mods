# Alloyed for Sunrise

- **Popularity Rank:** #43 (1.33M Modrinth downloads)
- **Mod ID / Namespace:** `alloyed`
- **Modrinth:** https://modrinth.com/mod/create-alloyed
- **Upstream Source:** https://github.com/cassiancc/Alloyed
- **Upstream Jar:** `3.0.12+1.21.1-neoforge`, referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; run in a client on 2026-12-10 (create-sunrise `main`, SDK `814d486`) for the items below.

## What works

- **61 blocks and 78 items**, the shipped jar's own registrations: bronze and steel ingots, nuggets and sheets; the steel tool set (sword, spear, pickaxe, axe, shovel, hoe, shears, fishing rod); steel armour (helmet, chestplate, leggings, boots, horse and nautilus armour) and the steel knife; the steel block, sheet metal, stairs, slab, bars, trapdoor, mesh fence, ladder, scaffolding and doors; the bronze and steel casings; and the bronze/steel encased shafts and cogwheels.
- **The weathering bronze family**: block, cut block, stairs, slab and pillar at all four oxidation stages plus their waxed forms. The oxidation and waxing chains are the jar's own `neoforge:oxidizables` / `neoforge:waxables` data maps, and the blocks are declared on vanilla's copper templates so a random tick, honeycomb, the axe and lightning move them exactly one stage.
- **The Alloy Forge** (`src/forge.rs`): 9 ingredient slots, a fuel slot and a result slot; shaped (`alloyed:forging_shaped`) and shapeless (`alloyed:forging`) recipes matched as upstream does (shaped patterns fit anywhere in the 3x3 grid in either orientation; shapeless ingredients each take one whole slot); fuel from any furnace fuel; progress, max progress, lit time and fuel amount saved in the block entity and synced to the menu as four data slots; the block lights when it works; a hopper feeds ingredients from above and fuel from the sides, and pulls whatever a face reaches (the result from below, fuel from the sides, ingredients from above, as upstream's `canTakeItemThroughFace`); breaking it drops its contents; its GUI draws the upstream forge texture with the progress arrow and flame.
- **The Bronze Bell** (`src/bell.rs`): rings on a side click, on a rising redstone edge and on a projectile hit; a wrench cycles its 25 notes; each note pitches the bell's own sound; the blockstate is the shipped `powered`/`note` one.
- **The Steel Door** (`src/door.rs`) opens by hand as upstream's `FLIMSY_STEEL` door does; the locked steel door keeps vanilla's iron-door rule (redstone only).
- **Steel tools** carry the steel tier: 1000 durability, enchantability 11, repair from `#c:ingots/steel`, mining speed 7.0 (iron's 6.0) and one more attack damage than iron, written as complete `minecraft:tool`/`attribute_modifiers` components from the game's 26.3 component data.
- **Steel Shears** (`src/tools.rs`) perform every shears action (mobs, beehives, pumpkins, cobwebs and leaves, tripwires, armour, plant tips), as upstream's mixins make them do.
- **In-world encasing** (`src/encasing.rs`): right-clicking Create's shaft, cogwheel or large cogwheel with a bronze or steel casing swaps it for the matching encased block (axis kept, one casing used, nothing in creative), as upstream's mixins do. An encased cogwheel keeps a shaft end toward each neighbour that has a shaft facing back (`face_speed`), as Create's `EncasedCogwheelBlock.handleEncasing` sets `top_shaft`/`bottom_shaft`.
- **Create behaviours of the encased kinetics**: the bronze/steel encased shafts and cogwheels act as Create's own encased forms (`create::api::blocks::acts_as`, PR4), so they join kinetic networks, follow Create's wrench rules and ride contraptions.
- **Belt casings** (`src/belt.rs`): a bronze or steel casing used on a Create belt cases the clicked segment and the belt keeps it (`create::api::blocks::register_belt_casing`, as upstream's `BeltBlockMixin`/`BeltBlockEntityMixin`/`BeltModelMixin`): Create's casing models draw the metal's `block/<metal>_belt_casing` sprite (`ModSpriteShifts`), and a covered horizontal belt takes the jar's own `belt_cover/<metal>_belt_cover_x`/`_z` model. As Create's, nothing is used up, and the wrench takes it off giving nothing back. `assets/minecraft/atlases/blocks.json` puts the two sprites (and the cover textures) in the block atlas, since no model of the jar uses them. Unlike upstream, Create's place sound plays and switching metals shows the old casing's particles (Sunrise's Create plays both for every casing); a schematicannon prints the segments uncased, as upstream does. **Not seen in a game yet**: casing a belt, the sprites and covers drawing, and a cased belt through a save and reload; only the unit tests and `cargo sunrise-mod check` ran.
- **Steel ladder and scaffolding** (`src/metal.rs`) restore Create's metal-ladder hang-from-above and non-falling, non-breaking scaffolding with its `bottom` update.
- **Honeycomb waxing and axe scraping** of the weathering bronze family come from the jar's own data maps, as does one-stage oxidation on a random tick.
- **Placement**: the Forge faces the player and the bronze pillars take the clicked axis or look direction.
- **Recipes, loot tables, tags and the four display advancements**, converted from the jar with `tools/upgrade-jar-data` (MIT). The recipe-unlock advancements are left out as that tool does everywhere (recipe book only).
- **Seen in a real client:** the 61 blocks and their items load and place; the Forge crafts a steel-ingot recipe (3 iron, coal, fire charge -> 3 steel ingots) and its GUI opens with its slots, flame and arrow data; the Bronze Bell takes redstone power and a Create wrench cycles its note; the Steel Door opens by hand on both halves; a bronze casing encases a Create shaft into `alloyed:bronze_encased_shaft` acting as Create's, and a steel casing encases cogwheels keeping `top_shaft`/`bottom_shaft` toward the neighbouring shafts on either axis; honeycomb waxes and an axe scrapes a weathering bronze block through the jar's data maps; `alloyed:steel_sword` is given.

## What doesn't

- **Connected textures**: the bronze pillar caps, the casings, the steel sheet metal and the scaffolding's connected spans are drawn by Create's connected-texture system, which the addon API doesn't expose. The blocks use their plain models.
- **Ponder scenes** for the Bronze Bell: Create's ponder system and the scenes are upstream client assets and Java scenes; the jar's ponder assets are not loaded by Sunrise.
- **Foxes sitting on a lit Forge**: upstream adds a fox AI goal. The API has no entity-goal registration.
- **Encased fluid pipes**: upstream registers no block for them either (its own TODO); the models in the jar are unused.
- **Create Deco compat** (steel catwalk, catwalk stairs, railing, vertical slab): upstream registers them only when Create Deco is installed, which is not a dependency here. The jar's stray blockstates for them are unused.
- **Farmer's Delight compat** (steel knife as a knife with its dispenser behaviour): Farmer's Delight is not ported. As upstream does without it, `steel_knife` is a plain one-per-slot repairable item.
- **Hopper insertion into the fuel slot** accepts anything: the admission rule that reads burn time needs a Host, which `can_place_item` has none of. The GUI's fuel slot is checked, and unburnable items simply never burn.
- **Custom shift-click routing**: the menu uses the standard container routing; upstream tries the fuel slot first from the inventory.
- **The `integrated_forges` resource pack / config option**: mod configs are not ported.
- **Bronze Bell note particle colour**: the particle is drawn plainly, without the note's colour field.
- **The metal ladder's extend-the-column placement helper** (clicking a ladder with a ladder item): only the hang-from-above survival is ported.
- Not seen in the client yet: steel shears on a mob or block, the steel fishing rod, hopper automation of the Forge, random-tick weathering, and a projectile ringing the bell.

## Licence

Manifest: `MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is MIT: what was converted from it keeps its terms ([LICENSE](LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
