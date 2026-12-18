# Create: Diesel Generators for Sunrise

- **Popularity Rank:** #7 (6.54M Modrinth downloads)
- **Mod ID / Namespace:** `createdieselgenerators`
- **Modrinth:** https://modrinth.com/mod/create-diesel-generators
- **Upstream Source:** https://github.com/george8188625/Create-Diesel-Generators
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.3"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 43 blocks, 22 fluids, and 15 items with recipes, loot tables, non-cube VoxelShapes, and `en_us.json` translations for Sunrise messages.
- **PR2 kinetics + `FLUIDS`:** Diesel Engine (2-ended shaft along `facing`, 96 RPM / 6,144 SU on diesel, 2x turbocharger, analog redstone throttle), Modular Diesel Engine (chaining up to 21 segments along `facing` with scaled capacity, wrench pipe toggle), and Huge Diesel Engine (non-kinetic; drives a `powered_engine_shaft` 2 blocks ahead at up to 224 RPM / 16,384 SU on diesel) expose Sunrise `FLUIDS` (1,000 mB), update `powered` state, refresh on RPM/capacity/upgrade changes, and drive Create shafts. Burner (2-ended shaft along `axis`, 0 SU/RPM impact, valve opens with own kinetic speed) and Chemical Turret (small cogwheel on Y axis, 4 SU/RPM impact) also join Create's kinetic network.
- **Pumpjacks & Oil Deposits:** Pumpjack Crank (shaft along `facing` axis, 16 SU/RPM), Pumpjack Bearing (`pumpjack_bearing` kinetic with no shaft ends; `pumpjack_bearing_b` non-kinetic), and Pumpjack Head (`FLUIDS` 4,000 mB pumping `crude_oil` while persistently depleting chunk oil deposits); Oil Scanner reports remaining mB.
- **Refining & Fermenting:** Distillation Tank (3-tank `FLUIDS` reading `createdieselgenerators:distillation` recipes to produce both `diesel` and `gasoline`, respecting heated/superheated burners and rejecting unlit burners/campfires), Bulk Fermenter (`ITEMS` + `FLUIDS` running `bulk_fermenting` recipes), Basin Lid (runs `basin_fermenting` on an underlying `create:basin` when closed).
- **Tools, Shafts & Storage:** Canister fluid retention on break/place, Andesite Girder Encased Shaft & Powered Engine Shaft in-world conversion on `create:shaft`, Hammer & Wire Cutters offhand recipe processing, Lighter & Chemical Sprayer fueling/ignition, Oil Barrel dyeing, and Asphalt speed boost.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. The Diesel and Modular Diesel Engines draw their turning shaft and pistons (the piston frame follows the shaft's angle), the Powered Engine Shaft turns as a whole block, the pumpjack bearings draw their bearing top, the burner and other shafts a turning shaft. Not yet seen in game.

- 4 block files named a sound type (`minecraft:wood`, `minecraft:metal`) where Sunrise wants a block whose sounds to use; they now name one (`minecraft:oak_planks`, `minecraft:iron_block`). A client run of other ports on 2026-12-09 showed that this stops the game loading; this port has not been run itself.

## What doesn't

- **Compression molding and casting, blocked on `create::api` (create-sunrise `6.0.11-0.2.3`):** the recipes are loaded as raw recipe types, but no machine runs them.
  - *Compression molding* (`create:mechanical_press` over a basin): `create::api::basin::register_press_recipe_type` would let the press run `compression_molding`, but upstream's `BasinRecipeMixin` also refuses a recipe unless the basin holds a `mold` item of the recipe's mold type. The basin API reads only standard `BasinRecipe` JSON (it drops `mold`) and has no per-recipe match hook. Without that check the press would turn any iron plate in a basin into a bucket or a sheet metal panel, and four wood chips into a bowl or sticks (these recipes differ only by mold), so the type is not registered with the press.
  - *Casting* (a spout over a basin holding a mold, upstream's `BasinSpoutCasting`): upstream registers a `BlockSpoutingBehaviour` for Create's own basin. `create::api::spouting` refuses `create:` targets (`create:basin`), and the basin API has no fill-from-spout path, so casting can't be registered.
- The Huge Diesel Engine's pistons are not drawn.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
