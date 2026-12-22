# Create: Steam 'n' Rails for Sunrise

- **Popularity Rank:** #1 (13.75M + 2.79M 1.21.1 Modrinth downloads)
- **Mod ID / Namespace:** `railways`
- **Modrinth:** https://modrinth.com/mod/create-steam-n-rails (1.21.1 NeoForge jar: `create-steam-n-rails-1.21.1`)
- **Upstream Source:** https://github.com/Layers-of-Railways/Railway
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: oak, narrow and wide tracks and a medium bogey stay placed with their data. Trains, switches and the rest have not been tried.

## What works

- 1,440 blocks and 458 items, in 4 creative tabs, with recipes and loot. (324 more blocks have no item and are placed by nothing: they carry the models a track's curves are drawn with.)
- Repainting colored and uncolored locometal and hazard stripes with paint pitchers (including `sandy_paint_pitcher` mapping to unprefixed base blocks), `empty_paint_pitcher` filling from fluid tanks or washing painted blocks, and reusable `paint_brush` color sampling & painting.
- All 32 `railways:*locometal_flywheel` blocks integrated into Create's kinetic network (`KineticPart::shaft(axis)`).
- Hand-openable locometal doors and trapdoors with iron block sounds and redstone control.
- `fuel_tank` fluid storage (`FLUIDS`, 8,000 mB) with bucket/container interaction and inspection.
- `copycat_headstock` and `copycat_headstock_bars` material application, wrench extraction, break drops, and light emission.
- Styled smokestacks, headstocks, and couplers, redstone-gated `smokestack_diesel`, smokestack particle emission, track switches that keep the way they are set, conductor whistle dyeing (consuming dye) and sounding, and wrench cycling.
- The 32 locometal flywheels turn as whole blocks, as Create's flywheel does; goggles and stressometers read them.
- **Standard-gauge tracks.** All 108 are Create track materials (`create::api::trains::track`): they take curves, stations, signals and trains as Create's track does, and a curve is laid, drawn, dropped and given back in the material that laid it. The blocks have Create's outlines and collision; the slopes had no outline before.
- **Standard-gauge bogeys.** 17 bogeys with 29 styles (`create::api::trains::bogeys`): the invisible, single, double, triple and medium bogeys, the large Create-styled ones from 0-4-0 to 0-12-0, and the handcar, with upstream's wheel radii and wheel spacing. Stations assemble trains on them. A schematic asks a railway casing for each, and goggles name the style.
- **Choosing a bogey.** With railway casing in hand, left Alt (rebindable) opens a list of the styles by category; from then on the casing places that style on a station's assembly track. The pick lasts until the server stops, as upstream's does.
- **The wrench goes through the styles** of a bogey's group, on the mod's bogeys and on Create's own, and changes the bogey's size where the next style lacks it (`AbstractBogeyBlock.useItemOn`). A wrench used to turn a bogey instead.
- The schedule condition `railways:loaded` runs: the train waits until its station's chunk ticks entities. Create's schedule screen keeps the condition but cannot add it.
- Smokestacks on a moving contraption smoke, more the faster it goes. The puffs are sent by the server, because actors run there.
- Goggles show a fuel tank's fluid and the way a track switch is set, and a display link reads a track switch.
- Every wrench registered with Create works on the mod's blocks, not only `create:wrench`.

## What doesn't

- **Narrow, wide and monorail tracks and their bogeys** (`*_narrow`, `*_wide`, `track_monorail`, `narrow_*`, `wide_*`, `mono_bogey`, `invisible_mono_bogey`) are still plain blocks. Create's track API has one gauge: it cannot route a train by the kind of track. Straight and diagonal wide tracks also show as a purple and black cube: their models reach further than the game lets a block model go, a limit upstream lifts with a mixin.
- **The look of the bogey styles.** A moving bogey is drawn as its block's model, so styles that share a block look alike and no wheel or rod turns. The bogey API has no renderer for a style. For the same reason the bogey menu has no preview; it has no favourites or cycle menu either.
- **Track switches, couplers and buffers** steer, join and stop no train: the API has no switch, coupler or buffer. The coupler's display source and goggle lines wait on the same.
- **Semaphores** show nothing: no API reads a signal's state, and Create's signal cannot be given a display source by another mod. They are not a display target either, because their arm is not drawn.
- **The handcar item** places no train: the API cannot assemble one. The handcar block itself is a bogey.
- **Schedule instructions** (redstone link, waypoint destination): the API runs no instruction of another mod.
- **Conductors**, their caps and vents, and the `portable_fuel_interface` do nothing for trains: there is no API for train controls or for mounted fluids and fuel. A moving `fuel_tank` cannot be filled or drained.
- A flywheel does not turn on a moving contraption: only its owner can draw it, and the contraption API has no client side.
- Smokestacks cannot be dyed or lit with soul fire, so goggles say nothing of them.
- `benchcart` and `jukeboxcart`: Sunrise cannot spawn a mod's minecart (`SpawnBody` has no minecart).

## Worlds from an earlier version

- **Track switches keep their direction.** It used to be saved in `railways/switches.nbt` and now sits in the switch's block entity. An old switch gets its block entity and its saved direction a tick after its chunk loads, or when it is first used. Directions of switches in chunks not loaded yet stay in the file until then. Unit tests read a file in the old format; the move itself has not been run in game.
- **Tracks and bogeys** placed with an earlier version have no block entity, so Create's railway does not know them: break them and place them again.

## Licence

Manifest: `LGPL-3.0-only`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
