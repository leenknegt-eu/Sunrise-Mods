# Create: Diesel Generators for Sunrise

- **Popularity Rank:** #7 (6.54M Modrinth downloads)
- **Mod ID / Namespace:** `createdieselgenerators`
- **Modrinth:** https://modrinth.com/mod/create-diesel-generators
- **Upstream Source:** https://github.com/george8188625/Create-Diesel-Generators
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: the Diesel Engine fuelled from a bucket (96 RPM, 6,144 SU) and a basin lid fermenting spider eye, sugar and water in a basin. Nothing else has been tried.

## What works

- 43 blocks, 22 fluids and 15 items with recipes, loot tables, shapes and `en_us.json` lines for the port's own messages.
- **Engines.** The Diesel Engine (96 RPM and 6,144 SU on diesel, 2x with a turbocharger, throttled by redstone), the Modular Diesel Engine (up to 21 segments in a row, wrench pipe toggle) and the Huge Diesel Engine burn fuel from a 1,000 mB tank and drive Create's shafts. A Create shaft two blocks in front of a Huge Diesel Engine, placed before or after it, becomes a Powered Engine Shaft, and Create's shaft again once no engine faces it. The Burner (its valve opens with its own speed) and the Chemical Turret's cogwheel join the kinetic network.
- **Burner.** Heats basins by its `blaze` state and boilers with its flame's heat.
- **Molds.** Four mold types, cut from iron plates. A mechanical press over a basin runs the compression molding recipes when the last mold in the basin is of the recipe's type; a spout over a basin holding a mold runs the casting recipes. The mold is not used up. Casting pours through the basin's input tanks, so it needs room there for the recipe's fluid.
- **Pumpjack.** A Pumpjack Head near a crank turning at 8 RPM or more pumps crude oil into the Pumpjack Hole (8,000 mB) up to 32 blocks below it, if the hole's pipe reaches bedrock. Each chunk's oil runs out and is saved with the world; the Oil Scanner tells what is left. A Display Link reads the oil left from the hole.
- **Refining and fermenting.** The Distillation Tank makes diesel and gasoline over a fading, kindled or seething burner; the Bulk Fermenter runs `bulk_fermenting`; a closed Basin Lid runs `basin_fermenting` in Create's basin, with chanced results, potion ingredients and heat read by Create.
- **Storage and tools.** Canisters keep their fluid when broken and placed, and a spout two blocks above fills them. Hammer and Wire Cutters recipes, Lighter, Chemical Sprayer, Oil Barrel dyeing, Asphalt speed.
- **Andesite girders** join each other and Create's metal girders, take a shaft, are extended with their own item and turn or give the shaft back with a wrench, as Create's do.
- **Goggles** show the engines' stress and fuel, the oil left under a pumpjack, the Bulk Fermenter's contents and what is in the burner, canister, oil barrel and distillation tank.
- **Schematicannon** prices for the girder encased shaft, the distillation tank and a diesel engine with its upgrade.
- Any wrench registered with Create works on the port's blocks.
- The engines draw their shaft and pistons, the powered shaft turns, and the pumpjack bearings draw their top.

## What doesn't

- **The pumpjack does not swing.** Upstream it is a contraption on its own bearing; `create::api` has no servo or addon bearings yet. The head pumps from where it is placed, at a rate of the port's own.
- **Oil barrels on contraptions** do not work as tanks: `create::api::contraptions` registers mounted item storage (`register_simple_storage`) and has no mounted fluid storage.
- **Engine direction and pumpjack crank size** cannot be set: Create's settings API has no icon boards and refuses a block that is a kinetic part.
- **The Chemical Turret does not aim or spray**, and the Entity Filter does nothing. The filter's slot would also need a value box on a kinetic block, which the settings API refuses.
- **Hints without goggles** (a pumpjack's missing pipe, a full distillation output) are not shown: Create's API has goggle tooltips only.
- **Packages** are not unpacked into the Bulk Fermenter: no API for unpacking handlers.
- Engine sounds on trains, and the Huge Diesel Engine's pistons, are missing.
- Distillation Tanks, Bulk Fermenters and Oil Barrels are single blocks here, not multiblocks, and a chunk's oil is not worked out from the world seed as upstream does.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
