# Create: Central Kitchen for Sunrise

- **Popularity:** 5.9M Modrinth downloads
- **Mod ID / Namespace:** `create_central_kitchen`
- **Modrinth:** https://modrinth.com/mod/create-central-kitchen
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateCentralKitchen
- **Upstream Jar:** `2.6.2b` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependencies:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`) and the [Farmer's Delight port](../farmersdelight-sunrise) (`ported_farmersdelight = "=3.6.31-sunrise.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6). Its features have not been tried in game. Central Kitchen adds no blocks or items: it is Create automation glue for Farmer's Delight, and most of that glue needs Create features the add-on API does not expose yet.

## What works

- The tag entries Central Kitchen adds to the two base mods, contributed as data-pack files at load (`src/tags.rs`, the `data_pack_files` hook):
  - `create:passive_boiler_heaters` gains `#farmersdelight:heat_sources` (optional), so a Farmer's Delight heat source can heat a Create boiler.
  - `farmersdelight:heat_conductors` gains Create's `chute`, `smart_chute`, `packager` and `repackager` (`chute` is already in the tag), so they conduct heat to a cooking pot or skillet.
  - `farmersdelight:tray_heat_sources` gains `create:blaze_burner` and `create:lit_blaze_burner`, so blaze burners heat cooking pots, skillets and trays (faster by heat level, below).
  - `create:upright_on_belt` gains `#c:foods/edible_when_placed`, `minecraft:pumpkin_pie` and optional Brewin' and Chewin / Trail & Tales Delight entries, so those items stand upright on belts.
  - `create:handheld_in_deployer_use` gains `#c:tools` and removes bows, crossbows and shields. The tag is present, but its only consumer upstream is the blocked deployer renderer, so it has no visible effect yet.
- Farmer's Delight's stove as a Create boiler heater (`src/boiler.rs`, `create::api::boiler` from create-sunrise #837): passive heat while lit, no heat while unlit. This ports upstream's `BlockHelperMixin` for the stove, the only Farmer's Delight heat source with a `lit` property; the tag alone would leave an unlit stove heating.
- **Heat-level cooking speed-up** (`src/heat.rs`), upstream's `CookingPotBlockEntityMixin`, `SkilletBlockEntityMixin` and `HeatableBlockEntityMixin`: a heat reader registered with the Farmer's Delight port's `api::heat` (added to the vendored port for this) reads Create's heat with `create::api::boiler::find_heat` (create-sunrise #1077). The port's own cooking pot and skillet ticks ask it, so there is no second tick racing their cook-time writes:
  - A cooking pot or skillet over a kindled blaze burner cooks 2 ticks of progress per tick, over a seething one 3 (upstream adds `(int) heat` to `++cookTime`); a smouldering burner, campfire or stove (passive heat) cooks at normal speed. The heater may sit two blocks below under a heat conductor (a hopper, chute, smart chute, packager or repackager), as upstream, unless the utensil requires direct heat (neither Farmer's Delight utensil does). The pot counts the bonus only from a block in `#farmersdelight:heat_sources`; the skillet from any Create heater.
  - A heat source with a Create heater is heated while its heat is at least 0, in place of Farmer's Delight's `lit` rule: a blaze burner with no blaze level does not heat a pot or skillet.
  - `find_heat` answers "no heat" both for a heater that gives none and for a block without one, where upstream tells them apart; the reader counts a block as having a heater when it is the blaze burner or in `create:passive_boiler_heaters` (which holds `#farmersdelight:heat_sources` through this mod), so a conductor below is still looked through.
  - The rules run on the server only: the cooking pot screen's heat icon and the boiling and sizzling sounds on the client keep Farmer's Delight's tag rule, so a blaze burner with no blaze level shows as heated there while nothing cooks.
  Not checked in game: the faster cooking, the conductor path, and the no-blaze-level case were not run on a client or server; only unit tests (the port's rules and this reader's answers) and `cargo sunrise-mod check` cover them. It needs the vendored Farmer's Delight port (`../farmersdelight-sunrise`) with `api::heat`: a copy of the port without it does not compile this mod.
- **Mechanical arm points** for Farmer's Delight's blocks (`src/arms.rs`, `create::api::arms::register_point`, create-sunrise #1055), upstream's five `FDArmInteractionPointTypes`:
  - Cooking pot (`farmersdelight:cooking_pot`): an input and an output. The arm inserts into the container slot 7 (up to the item's stack size, stacking with what is there) and takes from the result slot 8.
  - Cutting board: deposit-only. The arm adds an item only when the board is empty and not carved and a `farmersdelight:cutting` recipe's first ingredient matches it, through the board's item handler.
  - Skillet: deposit-only. The arm adds up to a stack when the skillet is empty and not waterlogged and a campfire recipe matches, and starts the cooking time as `SkilletBlock.getSkilletCookingTime` does (with the skillet's Fire Aspect level).
  - Stove: deposit-only, claw at the top face. The arm places one item in the first empty slot when the top is not covered and a campfire recipe matches, with the stove's swapped timer keys.
  - Feasts and pies (the six feasts and four pies): an input and an output. The arm takes one serving or slice at a time (a feast down to its last serving, a pie down to its last slice), and delivers a fresh whole one only when one serving or slice is left, getting that last portion back. The restock needs the block's own item, a single one, as upstream's `BlockItem` check: vanilla's pumpkin pie is not accepted for Farmer's Delight's pumpkin pie.
  Not tried in game. The cutting board's and skillet's claw aims at the block's centre: upstream aims 1/16 above the bottom, and the API offers only the centre or the top face.
- [`tools/addon_overlays/central_kitchen.json`](tools/addon_overlays/central_kitchen.json): the Farmer's Delight add-on tag overlay for the base's build (`heat_conductors`, `tray_heat_sources`). Copy it into the base's `tools/addon_overlays/` when rebuilding `ported_farmersdelight` with this add-on; the runtime hook above makes the same entries apply to the released base without a rebuild.

## What doesn't

Every entry names what upstream does and why this port cannot do it. "Not on the roadmap" means `docs/create-addon-api-roadmap.md` lists no PR for it.

**Mechanical arm points of the other food mods** (one type per mod upstream): see "Other food mods" below; none of those mods is ported.

**Packaging** (the package unpacking handler):

- The cooking pot accepts a package containing exactly one complete, balanced cooking recipe (slots 0-5), atomically and only when the pot's inventory fits, honouring a package order context.
- Reason: `create::api` has no packager/unpacking-handler registry. Not on the roadmap.

**Recipe conversion** (the saw and deployer recipes):

- Cutting board recipes with a knife tool become Create sawing recipes (50 ticks, first ingredient, rollable outputs with chances).
- Cutting board recipes become deploying recipes (ingredient plus tool, tool not consumed, but a damageable held tool is consumed).
- Tree bark (or straw for bamboo-like blocks) is added to Create's autogenerated stripping saw recipes.
- Reason: `create::api` exposes no recipe registration or `DeployerRecipeSearchEvent`; Create's saw and deployer recipe books and its runtime data generator are Create-internal. Not on the roadmap. The tree-bark recipes also cannot be generated as extra files: Create's own stripping recipe would still match, and the saw would pick between two recipes.

**Client rendering and tutorials:**

- The blaze burner chef hats: a hat when a burner sits below a Farmer's Delight heatable block, or below a heat conductor with one two blocks above that does not require direct heat (with special hats for Dungeons Delight, Twilight Delight and Trail & Tales Delight), including the particles and the "block above" animation check.
- The deployer held-item transform for `create:handheld_in_deployer_use` items in Use mode.
- The Ponder scenes for every integration.
- Reason: `create::api` exposes no Create block-entity renderer or Ponder registration, and the blaze burner renderer/visual internals are Create-internal. All models, textures and sounds stay in the player's jar.

**Belt remainder display:**

- Items whose crafting remainder (or food `usingConvertsTo`) stands upright should stand upright on a belt too.
- Reason: it patches Create's `BeltHelper.isItemUpright` internals; no API. (The `create:upright_on_belt` tag itself is contributed.)

**Other food mods** (all optional upstream and not ported to Sunrise, so skipped):

- Brewin' and Chewin' (keg arm point, keg unpacking, pouring/filling recipe conversion, freezers), Cultural Delights (eggplant parmesan feast), Dungeons Delight (monster pot arm point and unpacking, burner rendering, tags), Ends Delight (dragon leg), Extra Delight (oven, chiller, drying rack and evaporator arm points; oven/chiller unpacking; mortar, juicer, melting pot and tool recipe conversion), Festive Delight (festive chicken), Hearth and Harvest (cask arm point, recipe selection and unpacking), Miner's Delight (copper pot arm point and unpacking), My Nether's Delight (blazier), Rustic Delight (pancakes), Twilight Delight and Trail & Tales Delight (burner hats only).
- Reason: those mods are not ported. Upstream already guards each with a load condition, so nothing changes when they are absent.

**JEI:**

- Recipe category displays for the converted recipes.
- Reason: JEI is not part of Sunrise.

**Configuration:**

- Upstream's client, common and recipes config keys (recipe conversion toggles, deployer item transform).
- Reason: every feature they switch is blocked above, so the port reads no config.

Upstream also requires Create: Dragons Plus. Its Sunrise port is available, but Central Kitchen only uses Dragons Plus utility classes (registration, runtime pack, recipe converter helpers) in Java; no content of it is referenced, so this port declares no dependency on it.

## Licence

Manifest: `LGPL-3.0-or-later`, as upstream. The port's own code is LGPL-3.0-or-later; [`LICENSE`](LICENSE) is upstream's licence file. Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with ../farmersdelight-sunrise --with /path/to/create-sunrise/create
```

Not checked in game: that the contributed tag files merge with the base mods' own tags (vanilla tag semantics), and every in-game effect listed above.
