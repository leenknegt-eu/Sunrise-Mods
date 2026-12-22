# Create: Food for Sunrise

- **Popularity Rank:** #46 (1.16M Modrinth downloads)
- **Mod ID / Namespace:** `createfood`
- **Modrinth:** https://modrinth.com/mod/create-food
- **Upstream Source:** https://github.com/AverageAnime/create-food-multiloader
- **Upstream Jar:** `3.2.0` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Run in a Sunrise 26.3 client on
  2026-12-10: the world opens with the whole data set loaded (1,987 block states, 2,854 items). Verified
  in game: the display and bite interactions below, a pie and a candle cake breaking to air when their
  floor is replaced by a torch, the shadowed vanilla recipes being available under the port's namespace,
  a broken sack keeping its contents on the item and restoring them on placement, eating from a held
  ration box, and handcrafting an ender eye from a pearl and blaze powder. The storage screens, generic
  display rendering, bottle shape cycling, large-bowl fluid interactions and the crafting remainders are
  not yet verified in game.

## What works

- **Blocks on moving contraptions:** every block rides on a contraption as a plain block, which Create puts back with the block entity data it carried, as upstream: upstream registers no movement, moving-interaction or mounted-storage behaviour with Create, and its sack and box expose no item-handler capability, so Create's fallback mounted storage doesn't take them either. So there is nothing of `create::api::contraptions` (#1061) to register. Not checked in game, including whether a cloth sack or ration box keeps its contents across a ride.

- **Every item the upstream registers** (1,252 in `ItemRegistry`, plus the 79 items of the default-enabled
  `createfoodplus` addon): its stack size, food nutrition and saturation, fast eating (0.8s), bowl and stick
  remainders, bottle and piping-bag remainders, crafting remainders, the rolling pin's durability, and its
  consume effects. Effects are the upstream's `fx(...)` entries resolved to the first candidate that exists
  without the optional compat mods: vanilla's fallback where a category has one (`nourishment` →
  `minecraft:saturation`, `animal_charm` → `minecraft:luck`, ...), and no effect where it does not.
- **Every block the upstream and its jar declare** (1,858 declarations): the 119 `BlockRegistry` food blocks,
  the 459 candle cakes, the 1,268 auto and custom display blocks, the five empty containers, the two generic
  display blocks, the cloth sack and the ration box. Ids, `facing`/`bites`/`stack_size`/`lit`/`open`/`vessel`
  state properties, default states and outline/collision shapes come from the Java block classes, so the
  shipped blockstates and models in the player's jar apply unchanged.
- **Every fluid** (125 from `FluidRegistry`, 4 from the addon), with its flowing/source form, source block and
  bucket item, at the upstream's density, viscosity and per-fluid flow (slope find distance and level
  decrease).
- **All converted data**: 3,159 recipes, 1,395 loot tables and the recipe filters, in 26.3 form, converted
  from the jar with `tools/upgrade-jar-data`. Recipes needing a mod that is not installed carry a never
  condition or a `mod_loaded` condition, as upstream's own conditions say. The jar's own
  `createfood:enabled` load condition (answered from the declared content and the addon `hide_items`) and
  NeoForge's `neoforge:false` are registered, so the jar's data files that use them evaluate as upstream
  intends. Twelve recipes whose ingredients need item tags or item-component ingredients from unported
  mods are shipped disabled rather than failing the world load. A hidden, always-active bundled data
  pack also carries disabled stubs for the jar's recipes outside its namespace, which are written in an
  older loader's ingredient form.
- **Vanilla recipes the jar shadows**: the jar overrides nine vanilla recipes. `golden_apple` is a
  deliberate replacement (its jar recipe is enabled, and the port ships the converted copy). The other
  eight (`golden_carrot`, `glistering_melon_slice`, `cake`, `pumpkin_pie`, `beetroot_soup`,
  `mushroom_stew` and both rabbit stews) are dead `neoforge:false` files or tag-dependent recipes
  upstream, and a higher pack's file shadows a lower one, so the `minecraft` ids are gone even upstream.
  A port may not write the `minecraft` namespace, so the ids stay gone, but the port re-declares the
  same vanilla recipes under its own namespace (`createfood:minecraft/<name>`) so none is lost.
- **The three creative tabs** (`createfood`, `createfood_fluid`, `createfood_display`) with upstream's items,
  order and icons, leaving out the hidden addon items and the empty containers as upstream does.
- **Ingredient tooltips**: the blue compat line and the gold "Ingredients" header with one gray line per key,
  from the jar's own `tooltip.createfood.*` translations. Display blocks show the tooltip of the food they
  display, as `DisplayBlockItem` does.
- **The display blocks' interactions**: a placed serving holds `stack_size` servings of its item; using the
  same item adds one, using a wrench on a full block picks it up, an empty hand takes one back (shift: all),
  and the block reverts to its empty container (plate, small plate, bowl, large bowl, bottle with the drink's
  glass shape) or disappears when the last serving goes. A comparator reads the servings. Display blocks
  with particles (hot drinks, soups, ice cream) smoke.
- **The bite blocks' interactions**: cakes (7 servings), pies, pizzas, waffles, cheese and gyro meat
  (4 or 7) are eaten with an empty hand, feeding the slice item's own food and effects, and a knife
  (`c:tools/knife`) takes a slice without eating it. A comparator reads the servings left. A plain cake
  takes a candle, and a candle cake lights with flint and steel or a fire charge, and is eaten into its
  cake at bite 1, dropping the candle.
- **The empty containers**: shift-click cycles plate → small plate → bowl → large bowl → plate (and the
  bottle cycles its six glass shapes); using a matching food swaps in its display block; an empty hand
  gives back the bowls (or the bottle's glass) and empties the block.
- **The cloth sack and ration box**: four and five slots with the player inventory beneath, the jar's GUI
  texture as their screen, a sack refusing sacks and a box taking only food, one item per box slot, and
  the sack's lid opening and closing with its menu.
- **The storage item forms**: a broken sack or box keeps its contents on the dropped item (saved in
  `minecraft:block_entity_data`, as upstream's `BlockItem.setBlockEntityData` does), and placing it again
  restores them. The ration box can be eaten from while held: right-click starts eating its first stored
  food with that food's own use time and animation, and finishing eats it and saves the reduced contents
  back to the item.
- **Handcrafting**: right-clicking in the air with a two-item crafting recipe across the main hand and
  offhand crafts it, with upstream's default filter rules, remainder handling and the crafter sound.
- **Crafting remainders**: the default config's egg → eggshell and stews → bowl remainders, through
  NeoForge's crafting-remainder hook (crafting, furnace fuel and brewing).
- **The generic display blocks** (`generic_display_plate_block`, `generic_display_bowl_block`): their block
  entity stores one item (right-click with an item, empty hand or right-click again to take it back), draws
  it at half size, and reverts to an empty plate or bowl when it goes.
- **Working on placed food, dipping, cutting and large bowls** (`convert.rs`, `recipes.rs`, `large_bowl.rs`):
  transforming display blocks and whole food blocks (`create:filling`, `create:emptying`, `create:deploying`
  and crafting recipes read at data load), working food on a plate with a cutting-board tool or a rolling pin
  (single unheated pressing/compacting recipes), emptying drinks into or dipping items from a large bowl or
  Create's basin, and syncing/rendering the fluid standing in a lone large bowl. Not checked in game.
- **Cloth filter squeezing and thrown egg remainders** (`filter.rs`, `lib.rs`): right-clicking in the air with
  a cloth filter in the main hand and its container in the offhand (or empty offhand for solids) squeezes egg
  whites/yolks and cacao butter/pressed cocoa; throwing an egg spawns an eggshell where it breaks. Not checked
  in game.
- **Placement facing** for every block with a `facing` property, taken from the placer's yaw as
  `Direction.fromYRot`, reversed for the storage blocks.

## What doesn't

- **Eating a placed serving with shift-left-click.** `FoodBlock.tryEat` is reached from a left-click
  handler, but `left_click_block` in the Sunrise SDK gives no player (only position, face and state), so the
  eater, their hunger and their inventory cannot be read. The slice can still be taken by a knife.
- **Adapted recipes and component-typed fluid recipes**: the adapted-recipe system that copies other mods'
  recipes onto `createfood:adapted_*` types is not ported, and fluid recipes requiring components (such as
  potions) are skipped when reading `create:filling`/`create:emptying` recipes for placed-food conversions.
- **The storage items' own menu**: right-clicking a cloth sack *item* with an inventory open does not
  open its four-slot menu (the placed block's menu works); an item's menu would need a blockless owned
  menu whose slots are read from and written back to the carried stack.
- **Campfire cooking near heat sources** (off by default upstream). Crafting remainders reach crafting,
  fuel and brewing but not a furnace's or campfire's output (no hook changes a cooking result).
- **The config system** (`createfood-client/common/server.toml`) and the custom content it can register.
  The port uses the upstream defaults; nothing is configurable.
- **Addon packs beyond the defaults**: `createfoodplus` items are declared but hidden as upstream hides
  them, and `createfoodrebalance`'s config patches are not applied.
- **Compat with other mods** (Farmer's Delight, Brewin' And Chewin', Ube's Delight, Display Delight, ...):
  their recipes are conditioned on those mods and load only if they are ever ported. Their effects'
  categories resolve to vanilla fallbacks here.
- **Jade compat, Ponder scenes, JEI plugin and the client screens' item forms**: cosmetic or
  integration-only, and not ported.

## Licence

Manifest: `GPL-3.0-only`. The port's own code is GPL-3.0-only, as upstream is GPL-3.0; upstream's licence
text is in [LICENSE](LICENSE). What was converted from the jar keeps the upstream's terms.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
