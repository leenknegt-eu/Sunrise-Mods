# Create: Enchantment Industry for Sunrise

- **Popularity Rank:** #8 (6.49M Modrinth downloads)
- **Mod ID / Namespace:** `create_enchantment_industry`
- **Modrinth:** https://modrinth.com/mod/create-enchantment-industry
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateEnchantmentIndustry
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

- **Content declarations (`data/create_enchantment_industry/sunrise/` + `assets/create_enchantment_industry/items/`):**
  - All **16 blocks** (Blaze Enchanter, Classic Blaze Enchanter, Blaze Forger, Blaze Composer, Brass Bookshelf, Creative Bookshelf, Experience Hatch, Experience Lantern with 0..15 `state_light`, Grindstone Drain, Mechanical Grindstone, Printer, Super Experience Block, Affix Augmentor, Ender Woven Bag, Gem Cutter, Infuser).
  - All **4 world fluids** (`experience`, `infused_dragon_breath`, `apotheotic_essence`, `crystal_essence`) with auto-generated flowing fluid blocks and buckets.
  - All **14 items** (Super Experience Nugget, Experience Cake / Base / Slice, Enchanting & Super Enchanting Templates, Blaze's Enchanting Handbook, Affix Templates).
  - Creative tab, all client item definitions, and all recipes/loot/tags from the verified `[[jar]]`.
- **Native Rust engine & glue (`src/engine.rs`, `src/lib.rs`):**
  - Registers custom recipe types (`create_enchantment_industry:grinding`, `create_enchantment_industry:infusing`).
  - Real `BlockPart::enchant_power_bonus` for Brass Bookshelf (+3.0 enchanting power) and Creative Bookshelf (+15.0).
  - Liquid XP deposit/withdrawal on Experience Hatch & machines, Experience Lantern brightness scaling, Super Experience Nugget absorption, and `create:wrench` rotation & Blaze Enchanter heat cycling.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
