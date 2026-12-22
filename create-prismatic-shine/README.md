# Create: Prismatic Shine for Sunrise

- **Popularity Rank:** #48 (1.11M Modrinth downloads)
- **Mod ID / Namespace:** `createprism`
- **Modrinth:** https://modrinth.com/mod/create-prismatic-shine
- **Upstream Source:** none published (the README says "See Modrinth page"); ported from the jar
- **Upstream Jar:** `1.2.2` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: a sneaking wrench picks up the scaffolding. Its other features have not been tried in game.

## What works

- All 45 blocks of the jar, with their block items:
  - 4 glass casings, 4 clear glass casings (andesite, brass, copper, train) and 4 illumination casings (light 15), as plain decorative blocks.
  - 9 glass encased shafts (6 glass/clear, 3 illumination), 12 glass encased cogwheels and large cogwheels (glass/clear), and 6 illumination ones, with the `axis` / `top_shaft` / `bottom_shaft` state properties the jar's blockstates use.
  - 6 metal glass scaffoldings (andesite, brass, copper; glass and clear), climbable and waterloggable.
- The mod's own creative tab, as upstream's: the 12 casings and the 6 scaffoldings (the encased forms are made in world), titled by the jar's `itemGroup.createprism.main` with the brass illumination casing as its icon.
- The encased shafts and cogwheels **act as Create's own encased forms** (`create::api::blocks::acts_as`, `create::api` #818): they join Create's kinetic network, take stress, follow Create's wrench rules (turning the axis, toggling the shaft ends, taking the casing off), and Create draws their turning shafts and cogs inside the port's casing models. On contraptions they are carried and put back as themselves.
- **In-world encasing** (upstream's `EncasingRegistry` variants): right-clicking a Create shaft, cogwheel or large cogwheel with a matching casing item replaces it with the port's encased block, keeping the axis (and, for cogs, a shaft end toward each neighbour with a shaft facing back). As in Create 6.0.11 nothing is used up, a sneaking player or one who may not build passes, and the client predicts success so the casing is not placed. Copper casings have no encased forms upstream and do nothing.
- **Metal scaffolding behaviour**: it never falls or breaks, `bottom` follows what holds it, it is scaffolding to a sneaking player, and a scaffolding item clicked on itself stacks a column (up, or the way the click points) to the first replaceable block.
- **Schematic requirements** (`create::api::schematics::register_item_requirement`): the 27 encased shafts, cogwheels and large cogwheels charge their bare Create part (`create:shaft`, `create:cogwheel`, `create:large_cogwheel`), matching upstream's `EncasedShaftBlock` / `EncasedCogwheelBlock` inheritance and loot tables.
- The jar's data, converted to 26.3 by `tools/upgrade-jar-data`: 20 recipes (13 `create:item_application`, 7 stonecutting), 45 loot tables (encased forms drop Create's shaft/cogwheel, casings and scaffolding drop themselves), and the `minecraft` block tags it adds to (`climbable`, `mineable/axe`, `mineable/pickaxe`).
- Item definitions this port authors (`assets/createprism/items/*.json`) pointing at the jar's own item models.

## What doesn't

- **Connected textures** (upstream's `GlassEncasedCTBehaviour`, `GlassEncasedCogCTBehaviour`, `IlluminationEncasedCTBehaviour`, `IlluminationEncasedCogCTBehaviour`, the sprite shifts and casing connectivity): Sunrise's content and model API has no connected-texture support, so every texture renders in its plain, non-connected form. Cosmetic.
- **Render layers** (upstream puts casings and encased blocks on `translucent` and scaffolding on `cutout`): the mod API has no render-layer declaration; the game picks by template and model.
- **`create:casing` block/item tags**: added as the world's data loads (`src/create_tags.rs`). No Create behaviour depends on them here, since the encasing variants are ported natively.
- **Wrench pickup of the scaffolding**: the port's scaffolding is in `create:wrench_pickup` the same way, so Create's wrench pickup sees it (checked in a client on 2026-12-22).
- **Middle-click pick block** of an encased block (upstream gives the shaft/cogwheel on a shaft end and the casing on the side): the SDK notes `native_block_clone_item` but exposes no part for a mod to answer it.
- **Item tooltips** with Create's kinetic stats (upstream's `TooltipModifier`): no item-tooltip API.
- The scaffolding outline while holding the item (upstream shows a full cube) and the "build too high" message when stacking: no declaration or hook for them.
- **Ponder scenes**: upstream's ponder plugin registers no scenes.
- No game client was run, so in-world behaviour is unverified.

## Licence

Manifest: MIT. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is MIT: what was converted from it keeps its terms ([LICENSE](LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib   # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
