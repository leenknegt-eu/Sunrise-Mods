# Farmer's Delight port: unresolved Sunrise gaps (hand-off)

Written 2026-12-11 for an agent contributing upstream to [sunrise-org/sunrise](https://github.com/sunrise-org/sunrise).
Source: the audit of [play-go/farmersdelight-sunrise](https://github.com/play-go/farmersdelight-sunrise) and its
`PROGRESS.md`, re-checked against the Sunrise SDK `814d486a73389a36d02a4e5b1e04e43edd13a439` (the pin the Create
ports and now the FD port build against) and against Sunrise's issue/PR tracker.

The `E-nn` ids are the **FD port's own numbering**, not Sunrise's. Each one is a capability the Java mod
(Farmer's Delight Refabricated 3.6.31) relies on that the Sunrise mod API cannot express or deliver, with the
port's workaround and the accepted delta (`A-nn`) it leaves.

How to probe the current SDK without building anything:

```sh
cd <the FD port checkout>
cargo sunrise-mod hooks <text> --all    # searches every item of the pinned build's API, offline
```

Do not re-open these: they were re-verified as already fixed upstream at `814d486` (the port has not caught up
yet, but no Sunrise work is needed). E-06 animate tick (#2645, PR #2656), E-14 client asks mods for
placement/survival (#2138, PR #2410), E-24 worldgen double plant (#1586, PRs #1595/#1669), E-15 mod damage types (#2907/#2922, #6120/#6152), E-22 trample host (#3458, PR #3514), E-30
block drops block entity (PR #4040), E-39 creative tab hover (#2646, PR #3132), E-45 add-on packaging (#4323, PRs
#4401/#4437), E-16's special model renderer core (#965, PRs #1419/#1476).

Umbrella issue: **#932 "Farmer's Delight on the mod API: what's still missing"** (open; written against
3.6.30 on the old catalog, so it predates this list).

Re-evaluated 2026-12-14 against `refactor/core-triad` (`5d3ce06c1b2`, 750 commits ahead of `main`, which it
contains). E-17, E-23, E-26, E-27 and E-46 are already solved there, so their drafted Sunrise PRs, branches,
worktrees and PR bodies were scrapped completely. The E-49 remainder that was noted inside E-46 is kept below.
The remaining entries were re-checked against that branch (source only, no client testing).

Draft PRs for the remaining gaps (E-13, E-19, E-20, E-25, E-28, E-29, E-31, E-32, E-33, E-35, E-37, E-47,
E-48) were then rebased onto `refactor/core-triad` the same day: one commit each, in `/work/GitHub/sunrise`
branches `fd-gap/*` with worktrees under `/work/.tmp/opencode/wt-e*`, bodies in [docs/fd-prs/](fd-prs/).
Verified on that base with `cargo check --tests` on the touched crates plus targeted unit tests where they
are not `#[ignore = "daily"]` (see each body file's header). No client testing was done (resource limits),
and nothing was pushed.

Summary:

| Gap | Need | Upstream |
|---|---|---|
| E-13 | Waterlogged removal on destroy paths | #2524, #2507 (open) |
| E-19 | `item_name` default-component override | none exact (#4130/#3361 closed) |
| E-20 | Gate sound predicted by the clicking client | #5284 (open; gates done) |
| E-25 | Block survival Parts during worldgen | #4591 (open) |
| E-28 | Remote client prediction of a native mod block's use | #871 (open) |
| E-29 | A title for a mod menu opened on a block entity | none |
| E-31 | Stop a sign item opening the editor on placement | #1303 (open) |
| E-32 | Straw-bed sleep height by template | #389 (open) |
| E-33 | Advancement triggers from mod-driven actions | #975, #5952 (open) |
| E-35 | Configs readable before item default components | none |
| E-37 | `recipe_property_sets` can read the load's recipes/tags | none |
| E-49 | Drop-capable block removal from a block hook (`LevelWriteHost`) | none (remainder of solved E-46) |
| E-47 | Item NBT to `ItemStack` in host-less callbacks | #5019 (open, tooltip half) |
| E-48 | Registry aliases | #1209 (open, design) |

---

## Worldgen

### E-25 - block survival Parts during world generation

- **Need:** `generator_decoration`'s `block_survives` check must consult a mod block's own survival rules
  (`canSurvive` / `mayPlaceOn` Parts), not only the template's static rule table (`survival-rules.json`).
- **FD reference:** every FD wild crop and the mushroom colonies place through `WildCropGeneration` and survive on
  their own grounds (`WildCropBlock#mayPlaceOn`, `#canSurvive`).
- **Port today (delta A24/A25):** wild cabbages, beetroots and the sandy shrub use the `short_dry_grass` template
  because short grass refuses sand; generated wild rice is checked by the tall grass rule, so flowing water can
  pass where FD needs a source.
- **Upstream:** #4591 (open) "Mod API: Apply block survival Parts during world generation".
- **Suggested PR scope:** make the worldgen decoration survival query ask registered block Parts (the
  `can_survive`/`may_place_on` hooks) with the feature's placement context instead of the static rules; keep the
  static table as the fallback for vanilla blocks. Verify with a mod block that survives on sand only.

### E-32 - straw-bed sleep geometry is keyed to a vanilla id

- **Need:** the sleep-height rule for a straw bed should follow the block's template/shape, not the literal id
  `minecraft:straw_bed`.
- **FD reference:** `StrawBedBlock#getSleepHeight` (lie on the foot's shape).
- **Port today (delta A37):** the sleeper lies at the head's height (+0.4375 instead of +0.375) and can sleep in a
  head whose foot is gone.
- **Upstream:** #389 (open) "Beds use different obstruction, safety, wake-up and straw-bed rules".
- **Suggested PR scope:** key the straw-bed rule to the bed's shape/template facts shared with vanilla, and apply
  the foot/head validity check to mod beds. Probe: sleep in a placed straw bed, remove the foot, sleep again.

## Block behaviour and client prediction

### E-13 - removal reads the template's fluid, not the declared waterlogged state

- **Need:** when a mod block with a declared `waterlogged` property is removed (including `destroyBlock` paths:
  explosions, `/setblock ... destroy`), the engine should place water as the block's own state says, and the
  client prediction should agree (currently water disappears for one tick on the client).
- **FD reference:** `CuttingBoardBlock` and the other waterlogged FD blocks (`getFluidState`).
- **Port today:** `remove_block` and `update_shape` answer water for the board (engine path fixed in-mod); the
  `destroyBlock` paths are not covered and are still template-driven.
- **Upstream:** #2524 (open) "Preserve template swimming rules for declared waterlogging", #2507 (open) "preserve
  custom waterlogged-fluid identity and expose bounded flow/mesh behavior".
- **Suggested PR scope:** the two issues above.

### E-20 - the clicking player hears no gate sound

- **Need:** the declared `open_sound`/`close_sound` of a fence-gate block should be what the clicking player's
  client predicts, not the template's.
- **FD reference:** `FenceGateBlockMixin` swaps the wood-type sounds for the rope gate.
- **Port today:** the sounds are declared and shipped (`open_sound`/`close_sound` in the block
  declaration); other players hear them, the clicker does not (client prediction plays the template's).
- **Upstream:** the gate half is done (#2559, PR #2769). #5284 (open) covers door and trapdoor declarations.
- **Suggested PR scope:** extend the fixed per-site override to the client prediction path for gates; then
  #5284 for doors/trapdoors.

### E-28 - remote client predicts a mod block's use from its template

- **Need:** a remote client should predict a native mod block's interaction from the mod's own `use_item_on`
  answer (which now runs on both sides), not only from the template's behaviour.
- **FD reference:** `FeastBlock#useItemOn`/`useWithoutItem` on the client (`takeServing` runs client-side).
- **Port today:** the feast answers its own prediction in `use_item_on_block` (client side only);
  other template-backed blocks are unaffected only because they answer every main-hand click.
- **Upstream:** #871 (open) "Official client predicts placement for block clicks consumed by native mods".
- **Suggested PR scope:** #871.

### E-31 - a sign item always opens the editor on placement

- **Need:** player placement of a standing/wall sign block item should not open the sign editor when the mod's
  item says so (FD's `StandingAndWallBlockItem` never opens it on placement; the sign is edited by using it).
- **FD reference:** `StandingCanvasSignBlock`/`WallCanvasSignBlock` with `StandingAndWallBlockItem`.
- **Port today (delta A34):** standing canvas signs open the editor when placed; `player_open_sign` is a notice
  (no return, no cancel) and cannot stop it.
- **Upstream:** #1303 (open) "Api-gaps" (closest); #932 mentions the sign editor texture separately.
- **Suggested PR scope:** make `player_open_sign` cancellable or let a sign block item opt out of the editor on
  placement; probe by placing a canvas sign.

### E-35 - configs load after item default components

- **Need:** mod config files should be loaded before item default components are built (or the default-component hook
  should be able to read config files), so item defaults that depend on config keys work.
- **FD reference:** `Configuration` keys read in `ModItems` defaults (`enableStackableSoupItems`, soup list,
  `enableRabbitStewBuff`, `enableVanillaSoupExtraEffects`, `enableVanillaStrawBedRename`).
- **Port today (delta A47):** those keys are always at their defaults for item defaults; the rest of the config
  works.
- **Upstream:** none found.
- **Suggested PR scope:** order config loading before the item-defaults boundary, or lend the loaded config text to
  `modify_default_components`; `default_components_bound` already exists as a later notification.

## Items, menus and loot

### E-19 - `item_name` default-component override is ignored

- **Need:** an `item_name` default-component override declared on an item should be honoured (an explicit
  `item_name` patch already displays).
- **FD reference:** the straw bed's configurable rename ("Hay Bed").
- **Port today (delta A17):** the rename is not applied.
- **Upstream:** no exact item. #4130 ("an item's name from its stack") and #3361 ("set a stack's custom name and
  lore") are closed but are about runtime names, not default-component overrides.
- **Suggested PR scope:** apply `item_name` from default components when the item's display name is resolved.
  Probe: declare an item with an `item_name` default and `/give` it.

### E-29 - `open_menu` takes no title

- **Need:** a title for a mod menu opened on a block entity (FD titles both baskets "Basket", not "Bamboo
  Basket").
- **FD reference:** `BasketBlockEntity`'s `MenuProvider` with `container.farmersdelight.basket`.
- **Port today (delta A30):** the menu shows the block's name.
- **Upstream:** none found. Note: a chest-menu opener with a title now exists for generic menus; `open_menu`
  (block-entity-backed) still has no title argument.
- **Suggested PR scope:** add an optional title to `open_menu`, or let the menu part supply a title. Probe: open a
  bamboo basket.

## Registration and data load

### E-37 - `recipe_property_sets` cannot read the load's recipes or item tags

- **Need:** the `recipe_property_sets` callback's `DataLoadContext` should be able to read the recipes being loaded
  and item tags, so a mod can derive its property sets from its recipes.
- **FD reference:** the 9 sets (`cooking_pot_input_one…six`, `cooking_pot_container`, `cutting_board_input`,
  `cutting_board_tool`) built from FD's cooking and cutting recipes.
- **Port today (delta A52):** the 9 sets are not provided. FD's only reader is the client's knife-on-board
  prediction (swing or not); the server result is unchanged.
- **Upstream:** none found.
- **Suggested PR scope:** extend `DataLoadContext` for this hook with item tags and the in-load recipe tables (or
  move the callback after recipes are resolved, as NeoForge's `RegisterRecipePropertiesEvent` runs in the recipe
  manager). Probe: a set filled from a recipe's ingredients.

### E-48 - registry aliases

- **Need:** a registrar to add registry aliases (old id to new id) for blocks, items, block entity types, etc.
- **FD reference:** `RegistryAliases`: `farmersdelight:basket` -> `bamboo_basket` (block and item),
  `farmersdelight:canvas_sign` / `hanging_canvas_sign` block entity types -> `minecraft:sign` /
  `hanging_sign`.
- **Port today:** not registered (no API). Matters only to worlds and data packs written before the renames.
- **Upstream:** #1209 (open) "Design: registry aliases, so a renamed block, item or entity keeps loading from old
  saves" - a design issue, no PR.
- **Suggested PR scope:** implement #1209's design for block, item and block entity type registries. Probe: load a
  world saved with the old id.

## Block entities and ticks

### E-49 - no drop-capable removal from a block hook (remainder of solved E-46)

- **Need:** from `tick_block` (or `random_tick`) the in-line `LevelWriteHost` should offer a drop-capable
  removal (`destroyBlock(pos, true)` with loot), not only `set_block`, `remove_block` and `set_block_property`.
- **FD reference:** `TomatoBlock#updateShape` (3.6.31) schedules a tick when the vine cannot survive;
  `HangingTomatoBlock#tick` then destroys the vine with drops and places the rope.
- **Port today (delta A20):** the rope is placed directly in the shape update, so the ripe vine's tomatoes are not
  dropped.
- **Upstream:** E-46 itself is solved on `refactor/core-triad`: `BlockPart::tick_block` exists
  (`crates/sunrise-mod-vocab/src/hooks/tick_block.rs:29`). The rest is #7560 (open) "cancel or reschedule a
  scheduled block tick, and reach `schedule_task` from block hooks" and open PR #8310. No `LevelWriteHost`
  drop-capable removal was found on that branch (`crates/sunrise-mod-vocab/src/world/types.rs`).
- **Suggested PR scope:** a drop-capable removal on `LevelWriteHost` (loot rolled, block entity notified) usable
  from `tick_block`/`random_tick`. Probe: schedule a tick from `update_shape` for a vine that cannot survive and
  check the tomatoes drop.

### E-47 - item NBT cannot become an `ItemStack` in host-less callbacks

- **Need:** callbacks that receive no `Host` (`LoopContext` in crafting kinds, `tooltip_image`) should be able to
  resolve an item id (from NBT) to an `ItemKey`/`ItemStack`, as `ItemStack::from_nbt` needs a `Host`.
- **FD reference:** `FoodServingRecipe#assemble` (meal from the pot item's NBT) and
  `CookingPotItem#getTooltipImage` (meal preview).
- **Port today:** `DoughRecipe` is ported; `FoodServingRecipe` stays an inert raw recipe, and the pot item has no
  meal-preview tooltip (its serving bar is ported).
- **Upstream:** #5019 (open) "a tooltip image drawn by a mod's own hook, for any stack with a component" covers the
  tooltip half; no item found for the `LoopContext` half.
- **Suggested PR scope:** a registry-backed item-key lookup on `LoopContext` (or `ItemStack::from_nbt` taking
  `&dyn LoopContext`), and #5019 for the tooltip. Probe: the serving recipe: a pot with a meal plus a bowl in the
  grid.

## Notes for the contributing agent

- The FD port is MIT; these gaps are about the Sunrise engine, so contributions go to sunrise-org/sunrise under its
  own rules (read `AGENTS.md` and `CONTRIBUTING.md` there; claims are made with `/claim` on the issue).
- Each entry names the port's workaround. When a gap closes upstream, the port removes the workaround and retires
  the delta - so a PR that closes one should say in its description which workaround it lets a port drop.
- The port's `PROGRESS.md` has the full evidence trail (in-game probes, screenshots) for every entry above if more
  context is needed.
