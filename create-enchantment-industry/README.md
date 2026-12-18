# Create: Enchantment Industry for Sunrise

- **Popularity Rank:** #8 (6.49M Modrinth downloads)
- **Mod ID / Namespace:** `create_enchantment_industry`
- **Modrinth:** https://modrinth.com/mod/create-enchantment-industry
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateEnchantmentIndustry
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.3"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Loaded in a client on 2026-12-09; its machines were not tried.

## XP save migration

Older saves lack a `Synced` value. If the machine's saved XP and block entity tank disagree, the machine amount wins so a paid deposit or recipe is not undone. A pipe transfer made before that legacy save but not yet reflected in the machine amount cannot be distinguished from a pending machine change. Pipe changes after attachment count normally. Machines missing from the old save import their block entity tank.

## What works

- 16 blocks, experience fluid, and 14 items with recipes, loot tables, non-cube VoxelShapes, and `en_us.json` translations for Sunrise messages. Bookshelves give enchanting power (+3 / +15).
- **PR2 kinetics + `FLUIDS`:** Mechanical Grindstone (4 SU/RPM, shaft on both ends of `axis`, wrench-rotatable axis) and Grindstone Drain (4 SU/RPM, single shaft end on `facing`, wrench-rotatable facing) join Create's kinetic network; Mechanical Grindstone exposes 10-slot `ITEMS` + 8,000 mB `FLUIDS`, runs `grinding` & `sandpaper_polishing` at speed-scaled duration (`clamp(|rpm| / 24, 1, 128)` per tick), and strips enchantments while preserving tool damage and unrelated components.
- Printer, Blaze Enchanter, Classic Blaze Enchanter, Blaze Forger, Blaze Composer, Experience Hatch, Experience Lantern (starts unlit `light=0` when empty and updates dynamically), Grindstone Drain, and Infuser expose Sunrise `FLUIDS` (8,000 mB of `create_enchantment_industry:experience`) synced bidirectionally on placement and pipe transfer.
- Printer duplicates enchanted/written books and name tags (consuming a blank book/name tag + 100 mB XP), and through `create::api::processing` prints onto items on a belt or depot below it: right-clicking it with a template (enchanted book, written book or name tag) keeps that template in its block entity, and matching arriving items are held for 50 ticks then converted, 100 mB per print. Experience Hatch supports both withdraw and sneak-deposit of player XP, Blaze Enchanter/Forger/Composer enchant, merge (with seething overcap), and craft super templates, Infuser infuses XP items, Grindstone Drain disenchants & drains downward, Ender Woven Bag opens the player's Ender Chest, and Experience Cakes/Nuggets grant XP.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. The mechanical grindstone turns as a whole block, and the grindstone drain draws its grindstone turning. Not yet seen in game.

## What doesn't

- The printer has no filter slot and no printing recipes: its template is a copy kept in the block entity (set by right-clicking), it costs a flat 100 mB, and only enchanted books, written books and name tags are templates. Upstream's package/address printing and banner patterns are not ported.
- Found in that client run: the experience fluids and the blaze enchanter's book drew as the missing texture, because no atlas took them. `assets/minecraft/atlases/blocks.json` adds them. Two block files named a sound type where Sunrise wants a block, which stopped the game loading.
- **Gem Cutter and Affix Augmentor processing** (upstream's `LowerBeltProcessingBehaviour`, items on a belt or depot directly below): `create::api::processing::register_belt_processing_below` (create-sunrise #1047) now covers the position, but both machines act only on Apotheosis items. The Gem Cutter takes an Apotheosis gem (`Apoth.Items.GEM`) and raises its purity (`GemItem`); the Affix Augmentor takes gear with Apotheosis affixes (`AffixHelper`, `AffixRegistry`). Both draw Crystal Essence from a Create fluid tank two blocks below. Without Apotheosis, which is not ported, every item passes (`onItemEnters` returns `PASS`), and that is what an unregistered block already does, so the port registers nothing. Upstream also builds both machines as kinetic block entities only in its Apotheosis module; here they are placed blocks without a block entity. Blocked on an Apotheosis port.
- The jar's 32 advancements are left out.

## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
