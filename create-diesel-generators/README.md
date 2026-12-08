# Create: Diesel Generators for Sunrise

- **Popularity Rank:** #7 (6.54M Modrinth downloads)
- **Mod ID / Namespace:** `createdieselgenerators`
- **Modrinth:** https://modrinth.com/mod/create-diesel-generators
- **Upstream Source:** https://github.com/george8188625/Create-Diesel-Generators
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 43 blocks, 22 fluids, and 15 items with recipes, loot tables, non-cube VoxelShapes, and `en_us.json` translations for Sunrise messages.
- **PR2 kinetics + `FLUIDS`:** Diesel Engine, Modular Diesel Engine (two-ended chaining shaft + wrench rotation + sneak-wrench pipe toggle), and Huge Diesel Engine expose Sunrise `FLUIDS` (1,000 mB), update `powered` state, refresh on RPM or capacity changes, and drive Create shafts (redstone stops them).
- **Pumpjacks & Oil Deposits:** Pumpjack Crank (16 SU/RPM), Pumpjack Bearings (`pumpjack_bearing`, `pumpjack_bearing_b`), and Pumpjack Head (`FLUIDS` 4,000 mB pumping `crude_oil` while persistently depleting chunk oil deposits); Oil Scanner reports remaining mB.
- **Refining & Fermenting:** Distillation Tank (3-tank `FLUIDS` reading `createdieselgenerators:distillation` recipes to produce both `diesel` and `gasoline`, respecting heated/superheated burners and rejecting unlit burners/campfires), Bulk Fermenter (`ITEMS` + `FLUIDS` running `bulk_fermenting` recipes), Basin Lid (runs `basin_fermenting` on an underlying `create:basin` when closed).
- **Tools, Shafts & Storage:** Canister fluid retention on break/place, Andesite Girder Encased Shaft & Powered Engine Shaft in-world conversion on `create:shaft`, Hammer & Wire Cutters offhand recipe processing, Lighter & Chemical Sprayer fueling/ignition, Oil Barrel dyeing, and Asphalt speed boost.

## What doesn't

- Compression molding & casting via `create:mechanical_press` on a basin (`mold` pressing hook) and spinning engine partials (PR3) wait on later `create::api` PRs.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
