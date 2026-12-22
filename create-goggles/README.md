# Create Goggles for Sunrise

- **Popularity Rank:** #18 (3.43M Modrinth downloads)
- **Mod ID / Namespace:** `creategoggles`
- **Modrinth:** https://modrinth.com/mod/create-goggles
- **Upstream Source:** https://github.com/Robocraft999/CreateGoggles
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- 5 wearable & placeable armored backtank blocks (`leather`, `chainmail`, `iron`, `golden`, `diamond`) with non-cube shapes, chestplate stats (`max_stack_size = 1`, equippable, armor/toughness, durability), air durability bar, and full preservation of air, enchantments (`create:capacity` and others), durability damage, trims, and dye color across place, break, and right-click equip.
- **PR1+PR2 kinetics:** Placed backtanks join Create's kinetic network (4 SU/RPM) and refill air from turning shafts (skipping refilling while `waterlogged=true`).
- Diving helmets (`goggle_diving_helmet`, `goggle_netherite_diving_helmet`, and `create:*_diving_helmet` paired with addon backtanks) consume worn backtank air underwater to refill breath; addon backtanks absorb durability damage for Create Goggles helmets and backtanks while air remains.
- 10 material-accurate goggle helmets, the `creategoggles:goggle` armor trim, and `creategoggles:modifier_remover` in an anvil to strip goggle modifiers/trim back to base helmets.
- **PR3 client drawing:** Placed backtanks draw Create's turning shaft and cogs. Not yet seen in game.
- **Create goggles API** (upstream `GogglesItem.addIsWearingPredicate(IGoggleHelmet::isGoggleHelmet)`): the ten addon helmets are registered with `create::api::goggles::add_wearing_item`, and head equipment with the `creategoggles:goggle` trim through `add_is_wearing_predicate`, so Create's own overlay, item kinetic stats and rotation sparks treat them as goggles. Upstream's `enableGoggles` and creative-mode config switches (both off by default) are not ported.
- **Backtank tag (`#create:pressurized_air_sources`):** as the world's data loads, `src/create_tags.rs` adds all 5 armored backtanks to `#create:pressurized_air_sources`, so Create's own tools (`create:potato_cannon`, `create:extendo_grip`) can draw air from them.

## What doesn't

- Upstream's `enableGoggles` and creative-mode config switches (both off by default) are not ported.
- `#create:pressurized_air_sources`, the goggles overlay, and diving helmet interactions have not been checked in game.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
