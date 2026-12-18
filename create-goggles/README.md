# Create Goggles for Sunrise

- **Popularity Rank:** #18 (3.43M Modrinth downloads)
- **Mod ID / Namespace:** `creategoggles`
- **Modrinth:** https://modrinth.com/mod/create-goggles
- **Upstream Source:** https://github.com/Robocraft999/CreateGoggles
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.3"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 5 wearable & placeable armored backtank blocks (`leather`, `chainmail`, `iron`, `golden`, `diamond`) with non-cube shapes, chestplate stats (`max_stack_size = 1`, equippable, armor/toughness, durability), air durability bar, and full preservation of air, enchantments (`create:capacity` and others), durability damage, trims, and dye color across place, break, and right-click equip.
- **PR1+PR2 kinetics:** Wearing any addon goggle helmet or `creategoggles:goggle`-trimmed helmet renders a Create-style HUD overlay via `create::api::kinetics::client::*` (including RPM, overstressed state, and stress readout when synced), and bare-hand right-click reports live RPM + network stress impact/capacity via `create::api::kinetics::stress`.
- Placed backtanks join Create's kinetic network (4 SU/RPM) and refill air from turning shafts (skipping refilling while `waterlogged=true`).
- Diving helmets (`goggle_diving_helmet`, `goggle_netherite_diving_helmet`, and `create:*_diving_helmet` paired with addon backtanks) consume worn backtank air underwater to refill breath; addon backtanks absorb durability damage for Create Goggles helmets and backtanks while air remains.
- 10 material-accurate goggle helmets, the `creategoggles:goggle` armor trim, and `creategoggles:modifier_remover` in an anvil to strip goggle modifiers/trim back to base helmets.
- **PR3 client drawing:** the overlay reads every kinetic block through `create::api::kinetics::client`, other mods' kinetic parts included. Placed backtanks draw Create's turning shaft and cogs. Not yet seen in game.
- **Create goggles API** (upstream `GogglesItem.addIsWearingPredicate(IGoggleHelmet::isGoggleHelmet)`): the ten addon helmets are registered with `create::api::goggles::add_wearing_item`, and head equipment with the `creategoggles:goggle` trim through `add_is_wearing_predicate`, so Create's own overlay, item kinetic stats and rotation sparks treat them as goggles. Upstream's `enableGoggles` and creative-mode config switches (both off by default) are not ported. The addon keeps its own RPM/stress readout, now drawn left of the crosshair so it does not cover Create's overlay on the right. Wearing detection and the two overlays have not been checked in game.

## What doesn't

- Create's own tools (`create:potato_cannon`, `create:extendo_grip`) query Create's internal backtank list and do not draw air from addon `creategoggles:*_backtank` items.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
