# Create: Power Loader for Sunrise

- **Popularity Rank:** #21 (2.81M Modrinth downloads)
- **Mod ID / Namespace:** `create_power_loader`
- **Modrinth:** https://modrinth.com/mod/create-power-loader
- **Upstream Source:** https://github.com/hlysine/create_power_loader
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: the Andesite Chunk Loader takes rotation and stress from the network. Loading chunks has not been tried.

## What works

- 4 blocks (`empty_andesite_chunk_loader`, `andesite_chunk_loader`, `empty_brass_chunk_loader`, `brass_chunk_loader`), with recipes, loot, and directional non-cube collision/outline shapes.
- **Ghast capture:** Right-clicking a `minecraft:ghast` with an empty chunk loader in Survival or Creative captures the Ghast and yields the active chunk loader item.
- **PR1+PR2 kinetics:** Andesite and Brass Chunk Loaders (16 SU/RPM each, upstream's default) join Create's kinetic network via a single back-side shaft (`KineticPart::half(opposite(facing))`), read their own live RPM (stopping automatically when overstressed), turn with a wrench (any item Create takes for one), allow placing shafts/blocks against them, and keep 1x1 / 3x3 / 5x5 chunks loaded with world-saved tickets that re-acquire after server restart.
- **Speeds:** upstream's defaults. 60 RPM loads 1x1 chunks, and on a Brass loader 120 RPM loads 3x3 and 240 RPM 5x5. Goggles say when a turning loader is too slow. A loader looks at its speed every 10 ticks, and one that stops keeps its chunks for upstream's grace period of 20 ticks.
- **At a train station:** a loader placed against a station turns its back to it and attaches (no shaft). While a train stands there an attached Brass loader keeps 3x3 chunks loaded, also when its own chunk was unloaded before. Andesite loaders do nothing at a station, as upstream by default.
- **Comparator:** 15 while a loader loads chunks, else 0.
- **Client drawing:** stressometers read every kinetic block, and overstressed ones smoke. A loader draws its turning back shaft (or its station attachment when attached) and its spinning core, in its active model while it keeps chunks loaded.
- **Moving Brass Chunk Loader (#1061):** While the mounted actor ticks, it holds a 3×3 square of chunks around the loader, without needing RPM. Overlapping loaders share tickets; a chunk is released when no active loader requests it. Contraption controls can disable it. Following a moving contraption or train across chunk boundaries and releasing those tickets were not checked in game.

## What doesn't

- Moving Andesite loaders remain disabled (the upstream default). The API only ticks loaded actors; it does not expose the owning contraption or route to preload an unloaded train, and old moving tickets are discarded on reload rather than pinned to a stale position. Clockwork bearing actors are not yet ticked by Create for Sunrise (#1062).
- A Brass loader's range can't be set. Upstream has a value box with three options on it; `create::api::settings` refuses a block that is a kinetic part (`ConflictingRole`) and has no option boards. The port's loader takes the largest range its speed allows instead.
- Upstream's config file (speeds, stress, ranges, grace period, which loaders work where), its commands and the portal particles of a working loader.
- Messages (`create_power_loader.sunrise.*`) are translatable keys in `assets/create_power_loader/lang/en_us.json`.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). The licence covers more than code upstream: see the text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
