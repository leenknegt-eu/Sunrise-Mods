# Create: Dragons Plus for Sunrise

- **Popularity Rank:** #15 (3.78M Modrinth downloads)
- **Mod ID / Namespace:** `create_dragons_plus`
- **Modrinth:** https://modrinth.com/mod/create-dragons-plus
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateDragonsPlus
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 4 blocks, 52 fluids and 1 item, with recipes and loot.
- **FLUIDS (`0.2.0`):** Fluid Hatch (4,000 mB), Fragile Fluid Tank (8,000 mB), and Levitite Fragile Fluid Tank (8,000 mB) expose Sunrise `FLUIDS` for Create fluid pipes/pumps plus bucket fill/drain and bare-hand inspection.
- Dragon's breath goes in and out of its cauldron by the bottle.

## What doesn't

- Ending and freezing fan recipes wait on `create::api` fan processing types (PR6).


## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
