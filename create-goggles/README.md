# Create Goggles for Sunrise

- **Popularity Rank:** #18 (3.43M Modrinth downloads)
- **Mod ID / Namespace:** `creategoggles`
- **Modrinth:** https://modrinth.com/mod/create-goggles
- **Upstream Source:** https://github.com/Robocraft999/CreateGoggles
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Simplified. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 5 blocks and 17 items, with recipes and loot. Wearing a goggle helmet, an empty-handed click on a Create block shows its speed above the hotbar.

## What doesn't

- It is not Create's goggle overlay. Every helmet protects like iron, whatever it is made of.
- The goggle armour trim is left out.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
