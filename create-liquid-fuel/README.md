# Create: Liquid Fuel for Sunrise

- **Popularity Rank:** #31 (1.83M Modrinth downloads)
- **Mod ID / Namespace:** `createliquidfuel`
- **Modrinth:** https://modrinth.com/mod/create-liquid-fuel
- **Upstream Source:** https://github.com/Forsteri123/CreateLiquidFuel
- **Upstream Jar:** `3.0.0-1.21.1` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. The port's own code, unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6). Its features have not been tried in game. The burner's liquid tank and the data map work; turning the liquid into burn time and heat is blocked on `create::api`.

## What works

- A 1000 mB fluid tank on Create's blaze burner (`src/tank.rs`), saved in the burner's block entity data under `Stomach` as `{FluidName, Amount}` and exposed through the `FLUIDS` capability (`LevelRef::capability`, so Create's pipes, pumps, fluid tanks and dispensers reach it from every side).
- Right-clicking the burner with a fluid-container item fills or empties the tank (`BlockPart::use_item_on`, `fluid_util::interact_with_fluid_handler`), as the upstream's `tryUpdateFuel` mixin does.
- The `createliquidfuel:liquid_fuel` data map (`src/fuel.rs`), registered under the upstream's own map id for `minecraft:fluid`. Its values are read at runtime from the player's own jar (`data/createliquidfuel/data_maps/fluid/liquid_fuel.json`): nothing of the upstream file is committed here. Entries with `neoforge:conditions`/`neoforge:value` are read, and absent fields take the upstream codec's defaults (`burnTime` 32/20, `amountConsumedPerTick` 10/1, by `superHeat`).
- Only fluids the map names are accepted; a non-fuel fluid is refused and the tank holds one fluid at a time.

## What doesn't

- **Burning the liquid.** The upstream sets `create:blaze_burner`'s heat (seething for a superheating fuel, fading otherwise), adds `burnTime` to its remaining burn time and drinks `amountConsumedPerTick` each tick. `create::api::boiler` (`6.0.11-0.2.7`) provides `register_heater` (which explicitly refuses `create:blaze_burner` with `RegisterHeaterError::ReservedNamespace`), `find_heat` (read-only), and `blaze_burner` (a helper `HeaterFn` for another mod's own burner block). There is no API to mutate `create:blaze_burner`'s burn time or heat level, or to override its boiler heater. The tank therefore fills and drains by hand and pipes but never fuels the burner. Nothing here works around it.
- The deprecated `data/<namespace>/compat/` JSON format the upstream still reads; only the current data map format is.
- No game client was run, so in-world behaviour is unverified.

## Licence

The jar's manifest says MIT; Modrinth says All Rights Reserved. They disagree, so this port follows the stricter one. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). None of the upstream's files are here, neither the jar nor its assets, recipes or data map: the map's values are read from the player's own copy of the jar at runtime (`[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)).

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
