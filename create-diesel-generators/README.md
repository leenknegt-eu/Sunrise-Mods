# Create: Diesel Generators for Sunrise

- **Popularity Rank:** #7 (6.54M Modrinth downloads)
- **Mod ID / Namespace:** `createdieselgenerators`
- **Modrinth:** https://modrinth.com/mod/create-diesel-generators
- **Upstream Source:** https://github.com/george8188625/Create-Diesel-Generators
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 43 blocks, 22 fluids and 15 items, with recipes and loot.
- **PR2 kinetics + `FLUIDS`:** Diesel Engine, Modular Diesel Engine, and Huge Diesel Engine expose Sunrise `FLUIDS` (1,000 mB) and drive Create shafts at fuel-specific RPM & stress capacity when fueled by pipes or buckets (redstone stops them).
- Pumpjack Crank (16 SU/RPM kinetic load) + Pumpjack Head (`FLUIDS` 4,000 mB pumping `crude_oil` over oil chunks); Distillation Tank (`FLUIDS` 2-tank `crude_oil -> diesel` refining when heated below); Oil Barrel (8,000 mB), Canister (4,000 mB), and Burner (1,000 mB) reachable by Create pumps/pipes and buckets.
- Andesite Girder Encased Shaft & Powered Engine Shaft join Create's kinetic network; Asphalt speed boost, deterministic Oil Scanner, oil barrel dyeing, basin lid toggle, and distillation controller conversion.

## What doesn't

- Basin/bulk fermenting, moulding, hammering, wire cutting, chemical sprayer, and spinning engine partials (PR3) are not ported yet.


## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
