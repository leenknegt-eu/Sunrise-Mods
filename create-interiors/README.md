# Create: Interiors for Sunrise

- **Popularity Rank:** #12 (5.05M Modrinth downloads)
- **Mod ID / Namespace:** `interiors`
- **Modrinth:** https://modrinth.com/mod/interiors
- **Upstream Source:** https://github.com/sudolev/CreateInteriorsMod
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 53 blocks, with recipes and loot. Dye recolours furniture (and is used up); the wrench sets armrests, backs and direction.
- Real sitting on chairs, floor chairs, and kelp seats via `interiors:seat` and `interiors:big_seat` entities, with clean dismount and automatic cleanup.
- Accurate non-cube VoxelShapes for chairs, floor chairs, kelp seats, and wall-mounted tables, plus bouncy fall-absorbing cushions.

## What doesn't

- Mobs do not auto-sit when walking onto chairs, and chair contraption movement waits on Create's contraption API.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
