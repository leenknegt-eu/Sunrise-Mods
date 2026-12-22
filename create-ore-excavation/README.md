# Create Ore Excavation for Sunrise

- **Popularity Rank:** #17 (3.73M Modrinth downloads)
- **Mod ID / Namespace:** `createoreexcavation`
- **Modrinth:** https://modrinth.com/mod/create-ore-excavation
- **Upstream Source:** https://github.com/tom5454/Create-Ore-Excavation
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- 6 blocks and 8 items with non-cube machine shapes (`drilling_machine`, `extractor`, `sample_drill`), recipes, loot tables, and tiered drill items (`drill`, `diamond_drill`, `netherite_drill` with `1.0x`/`1.5x`/`2.0x` speed multipliers).
- Loads `createoreexcavation:vein`, `drilling`, and `extracting` datapack recipes with world-seeded deterministic vein placement, live biome filtering, finite vein depletion persisted in world `SavedData`, drilling fluid consumption (e.g. Lava for Hardened Diamond & Netherite), and weighted chance outputs.
- **PR1+PR2 kinetics + `FLUIDS` + `ITEMS`:**
  - `drilling_machine`: 10-slot `ITEMS` (slot 0 strictly filtered to drill bits), 16,000 mB `FLUIDS` input tank with bucket interaction, dynamic per-vein recipe stress impact via `create::api::kinetics::refresh`.
  - `extractor`: drill bit slot + 16,000 mB `FLUIDS` output tank updated cleanly through `FLUIDS` capability (pipes/pumps + bucket interaction), dynamic recipe stress impact.
  - `sample_drill`: kinetic consumer (`register_part`, 4 SU/RPM, cog + vertical shaft, hand-crankable) that samples chunks over time and records discovered veins.
  - `kinetic_input`: 6-way shaft part (the multiblock's power input).
- **3x3x3 drilling multiblock:** surround a Drilling Machine or Fluid Extractor with 26 Andesite Casings and sneak-use a wrench on the machine to form it (again to take it apart; breaking any part does too, and each part drops a casing). The `io_block` (middle of the top face) hands items and fluids on to the machine, so pipes and hoppers reach it and a click on it is a click on the machine. The `kinetic_input` (middle of the face behind the machine, on its shaft axis) is a six-way shaft that drives it. The other 24 cells are `multiblock` walls. The cube is held together by its blocks alone, so nothing needs saving; a formed machine cannot be turned with the wrench. Any item Create takes for a wrench works.
- **Vein Finder & Vein Atlas:** Vein Finder locates nearest non-depleted veins with direction, distance, and remaining capacity; Vein Atlas opens a filterable, paginated screen of discovered veins.
- **Goggles:** on a Drilling Machine or Fluid Extractor they show, after Create's own lines, the vein, whether it turns, the installed drill, a progress bar, what the vein has left, a wrong drill or missing drilling fluid, why it stands still (no vein, vein depleted, no recipe), and the tank. Every part of a formed multiblock shows its machine's lines. On a Sample Drill they show the vein, the progress and what is left. The server looks twice a second and sends a machine again only when something shown changed.
- **Drawing:** stressometers read every kinetic block, and overstressed ones smoke. The drill's kinetic input draws a turning half shaft.

## What doesn't

- The multiblock's shape and the way it is built are this port's own, not upstream's (whose machines are placed whole from one item). Its machine needs no solid ground under it, so the goggles have no line about that, nor about too many extractors on one vein, which the port does not limit.
- The Sample Drill turns by rotation, where upstream's takes air from a Copper Backtank on top of it; the goggles' air lines are left out with it.
- The drill head is not drawn: upstream draws it as an entity model, not a kinetic partial.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
