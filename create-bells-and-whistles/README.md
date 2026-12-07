# Create: Bells & Whistles for Sunrise

- **Popularity Rank:** #10 (5.27M Modrinth downloads)
- **Mod ID / Namespace:** `bellsandwhistles`
- **Modrinth:** https://modrinth.com/mod/bellsandwhistles
- **Upstream Source:** https://github.com/sudoLev/BellsAndWhistlesMod
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Decorative. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 38 blocks, with recipes and loot, non-cube VoxelShapes on 28 steps, panels, pilots, headlights, and station platforms, and wrench rotation/restyling.

## What doesn't

- Doors and steps do not animate with moving trains beyond what Create does for ordinary blocks (waits on `create::api` contraption API PR9).

## Licence

Manifest: `GPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
