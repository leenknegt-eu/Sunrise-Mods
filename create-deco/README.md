# Create Deco for Sunrise

- **Popularity Rank:** #5 (8.23M Modrinth downloads)
- **Mod ID / Namespace:** `createdeco`
- **Modrinth:** https://modrinth.com/mod/create-deco
- **Upstream Source:** https://github.com/talrey/CreateDeco
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Decorative & interactive blocks complete locally; unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 389 blocks and 13 items, with recipes and loot. Coin stacks grow up to 8 layers with layer-accurate VoxelShapes.
- Non-cube VoxelShapes and `occludes: false` configured for catwalks, catwalk railings, catwalk stairs, mesh fences, supports, support wedges, cage lamps, decals, placards, and train hulls.
- All 16 colored shipping containers expose 27-slot Sunrise item storage (compatible with hoppers and Create funnels/chutes/arms).
- Cage lamps toggle manually by bare hand or wrench, invert with sneak+wrench, and respond to redstone power changes (`inverted ^ powered`).
- Unlocked metal doors (`andesite_door`, `brass_door`, `industrial_iron_door`, `zinc_door`) and trapdoors open by hand as well as redstone, while `locked_*_door` remain redstone-only.
- Catwalk stairs sneak+wrench cycles through all 4 `(railing_left, railing_right)` states; shipping containers, wedges, supports, placards, and decals rotate with the wrench.

## What doesn't

- Connected textures (blockstates/models rely on standard per-block models).
- The jar's 1,700 recipe-book advancements are left out.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's repository is CC0 (the text here), Modrinth says MIT and the jar says All Rights Reserved.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
