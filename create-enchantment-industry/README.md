# Create: Enchantment Industry for Sunrise

- **Popularity Rank:** #8 (6.49M Modrinth downloads)
- **Mod ID / Namespace:** `create_enchantment_industry`
- **Modrinth:** https://modrinth.com/mod/create-enchantment-industry
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateEnchantmentIndustry
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 16 blocks, experience fluid and 14 items, with recipes and loot. Bookshelves give enchanting power.
- **PR2 kinetics + `FLUIDS`:** Mechanical Grindstone joins Create's kinetic network (4 SU/RPM), exposes 10-slot `ITEMS` + 8,000 mB `FLUIDS`, and runs `grinding`, `sandpaper_polishing`, and enchantment stripping.
- Printer, Blaze Enchanter, Classic Blaze Enchanter, Blaze Forger, Experience Hatch, Experience Lantern, Grindstone Drain, and Infuser expose Sunrise `FLUIDS` (8,000 mB of `create_enchantment_industry:experience`) synced bidirectionally so Create pumps and pipes move liquid XP.
- Printer duplication, XP nugget consumption, lantern lighting, world persistence, and XP nugget drops on block break.

## What doesn't

- Blaze Enchanter/Forger interactive enchanting/hyper-enchanting GUI and spinning grindstone partials (PR3) are not ported yet. The jar's 32 advancements are left out.


## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
