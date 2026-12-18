# Create: Factory for Sunrise

- **Popularity Rank:** #36 (1.46M Modrinth downloads)
- **Mod ID / Namespace:** `create_factory`
- **Modrinth:** https://modrinth.com/mod/create-factory
- **Upstream Source:** https://github.com/Antop90fr1/CreateFactory/tree/1.21.1-dev
- **Upstream Jar:** `0.7b-1.21.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.3"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; smoke-tested in a game client (see below), not every feature exercised.

## What works

- **16 dyed jars** (`white_jar` to `black_jar`), blocks and items, each a 4,000 mB
  `FLUIDS` tank reachable from every face. The placed tank lives in the block
  entity's saved `fluids`; the item carries the same contents in
  `minecraft:custom_data` under `Tank`, and exposes `ITEM_FLUIDS` with upstream's
  1,000 mB drain cap.
- Dyeing a jar turns it into that colour's jar and keeps its contents; creative
  keeps the dye. Sneak-wrenching gives the jar back, contents and all, and a
  broken jar drops its contents. Buckets and other fluid containers fill and
  empty it, and a jar item transfers up to 1,000 mB to or from a jar (sneaking
  drains the block into the item, otherwise the item fills the block). The jar
  item's tooltip lists its contents while Shift is held.
- **Four fluids** with world blocks, flowing forms, buckets and tags: sweet
  berries jam, glow berries jam, chocolate walnut spread and nectar.
- Glow berries jam gives Glowing II (amplifier 1, as upstream) for 40 ticks to entities inside and draws
  `minecraft:wax_on` sparkles; jars holding it glisten too. The fluid declares
  `light_level` 7 as upstream's `GlowJam` does, but checked in game, Sunrise's
  liquid block does not emit it (the API has no liquid-block light).
- **15 food items** with upstream nutrition, saturation and effects as
  `minecraft:consumable` components, plus tooltip lines for the effect foods.
  The six effect foods are sweet berries jam roll/waffle, glow berries jam
  roll/waffle, nectar glazed berries and nectar apple.
- **66 recipes** converted to 26.3's ingredient and result forms (shaped and
  shapeless jar recipes, jar clearing, Create mixing/filling/pressing, smoking)
  and a **creative tab** with every ported item. Per-jar loot tables, the
  `create_factory:jars` item tag, the four fluid tags, and item definitions for
  every item.
- The jar block entity draws its fluid inside the jar (`fluid_box`), and lights
  the jar when it holds glow berries jam.
- **Goggles fluid information** (`create::api::goggles::register_goggle_tooltip`
  on all 16 jars): Create's `containedFluidTooltip` lines from the synced tank,
  the fluid name (`fluid.<mod>.<name>`) and `amount / 4,000mB`, or just the
  capacity when empty, in Create's colours. Not checked in game: the overlay
  layout and live updates.

## What doesn't

- The optional `create_confectionery` and `ecologics` items are absent, as
  those mods do not exist for Sunrise: caramel, ruby, white and dark chocolate
  rolls, apples and waffles, and the spread ones. Their 16 recipes are not
  shipped.
- Filling a held item by clicking a jar with it (upstream's
  `JarBlock.tryFillHeldItem`, using Create's `FillingBySpout` item filling and
  `create:filling` recipes); only the generic fluid-handler interaction is
  ported. Blocked on `create::api`: `create::api::spouting` (6.0.11-0.2.3)
  covers only a spout filling a *block* two below it, and says item filling
  (`FillingBySpout`/`GenericItemFilling`) stays Create's own, with no query for
  "can this item be filled, how much does it need, what does it become". The
  jar is not registered as a spouting target either: upstream's jar takes no
  fluid from a spout above it, so that would add behaviour upstream lacks.
- The jar item draws the jar's block model, not the fluid inside it
  (upstream's item model is `builtin/entity`), and there is no JEI jar-dipping
  category.
- Relighting when only the jar's tank changes (no block-state edit): the port
  calls `LevelRef::check_light`, but in the pinned build the light stayed as
  before after a tank change (checked in game), so the jar's light follows its
  tank only on chunk load and block-state changes.
- Not a full gameplay test: a game client was run on 2026-12-10 (content loads,
  jars place, a dye recolours a jar keeping its fluid, block light follows the
  tank on load and state changes), but not every feature was exercised.

## Licence

Manifest: MIT. Upstream Create: Factory is MIT. The port's own code follows
the repository's GPL-3.0-or-later ([the text](../LICENSE)).
Textures, models, sounds and translations are read from the player's own copy
of the jar (`[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)); converted data
files are committed here.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
