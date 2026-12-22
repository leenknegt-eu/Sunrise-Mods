# Create Jetpack for Sunrise

- **Popularity Rank:** #13 (4.38M Modrinth downloads)
- **Mod ID / Namespace:** `create_jetpack`
- **Modrinth:** https://modrinth.com/mod/create-jetpack
- **Upstream Source:** https://github.com/PssbleTrngle/CreateJetpack
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial (no accessory slot, so no elytra boost). Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- Two jetpacks (copper/brass Jetpack and enchantable, fireproof Netherite Jetpack) crafted via `create:mechanical_crafting` and smithing upgrades, with non-cube VoxelShapes, item air bars, and comparator output on placed jetpacks.
- **Crafting keeps the backtank's air and Capacity:** the two mechanical crafting recipes name the backtank's symbol in Create's `copy_from` (create-sunrise #1135), as upstream's `copy_components_mechanical_crafting` does: the crafted jetpack takes the backtank's own components, so its `create:backtank_air` and enchantments (`create:capacity` among them) carry over, along with any other component the backtank holds of its own (a name, trims, damage), while the jetpack keeps its own item, model and name (upstream's `applyComponents(it.components)` also lays the backtank's defaults over it; Create's `copy_from` copies only what the stack holds of its own, by design). The smithing upgrade to Netherite keeps everything too. **Not seen in a game yet**: only the unit test (the recipes against the docs' rules) and `cargo sunrise-mod check` ran.
- **PR1+PR2 kinetics:** Placed jetpacks join Create's kinetic network (`KineticPart::half(Up).with_impact(4.0)`, as Create's backtank) and fill as `BacktankBlockEntity.tick` does: nothing while still or waterlogged, `clamp((rpm - 100) / 20, 1, 5)` air per fill with a wait of up to 20 ticks between fills. Right-click equips from the world, and the full item components (enchantments including `create:capacity`, trims, custom names, damage) survive placement, breaking, pickup, and Ctrl+pick-block.
- **PR3 client drawing:** a placed jetpack draws its turning parts, matching its kinetic part: Create's backtank shaft input on top (`create:part_copper_backtank_shaft`, the netherite one for the Netherite Jetpack) turning at the block's network speed, and the cogs on its back at a quarter speed, turned with the block's facing. Both spin on the animation clock and show Create's overstress flash tint.
- Flight follows FlightLib and upstream's config defaults: `G` toggles the engine, `H` hover (plus sneak+right-click in air); jump thrusts to 0.4 b/t, hover falls at 0.03 b/t and holds 0.8 of the speeds, sneaking in hover descends, and held direction keys push 0.02 b/t. A full tank lasts 450 s of thrust or 900 s of hover whatever its Capacity. The tank warns at a tenth and when empty. Fall distance resets while active; flame/smoke thruster particles, worn 3D player layer, state sync on login/unequip, translated HUD gauge.
- Gliding boost: with the engine on and jump held, a gliding wearer is pushed along the look every 15 ticks (`features.elytra_boost` 1.25).
- **Shared air:** the worn jetpacks are in `#create:pressurized_air_sources` and keep their air under Create's `create:backtank_air` key, so Create's diving helmet, extendo grip and potato cannon draw from a jetpack as from Create's backtanks (create-sunrise #978).

## What doesn't

- The jetpack takes the chest slot, so it cannot be worn with an elytra and the boost above has nothing to boost. Upstream wears it in Curios/Trinkets slots through FlightLib; Sunrise has no accessory or back slot (engine feature). The jetpacks are not made gliders in compensation.
- Not configurable: upstream's `ServerConfig` (speeds, seconds per tank, enchantment list, height limit) is fixed at its defaults.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). Upstream's code and data are MIT; its `assets/` are All Rights Reserved and are read from the jar.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
