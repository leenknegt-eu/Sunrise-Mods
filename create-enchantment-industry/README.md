# Create: Enchantment Industry for Sunrise

- **Popularity Rank:** #8 (6.49M Modrinth downloads)
- **Mod ID / Namespace:** `create_enchantment_industry`
- **Modrinth:** https://modrinth.com/mod/create-enchantment-industry
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateEnchantmentIndustry
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 16 blocks, the experience fluid and 14 items, with recipes and loot. Bookshelves give their enchanting power.
- Mechanical Grindstone: 1 input + 9 output slots exposed via Sunrise item storage (hoppers, Create funnels/chutes/arms), runs `grinding` & `sandpaper_polishing` recipes and disenchants enchanted items into liquid XP at the speed of a turning Create shaft beside it.
- Printer duplicates enchanted books, written books, and name tags using stored liquid XP.
- The experience nugget gives 3 XP. Items with experience go into a block by hand, the hatch gives it back as XP, a lantern shines by its fill, amounts are saved with the world, and breaking a block drops its stored XP as experience nuggets.

## What doesn't

- Blaze enchanter/forger enchanting GUI and hyper-enchanting, and fluid-pipe transfer of liquid experience.
- All advancements of the jar are left out (32 real ones).

## Waits on

- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). The printer, the blaze enchanter and forger and the disenchanter move liquid experience.

## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
