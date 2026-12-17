# Create: Power Loader for Sunrise

- **Popularity Rank:** #21 (2.81M Modrinth downloads)
- **Mod ID / Namespace:** `create_power_loader`
- **Modrinth:** https://modrinth.com/mod/create-power-loader
- **Upstream Source:** https://github.com/hlysine/create_power_loader
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game** (including the kinetics, which have only been checked against the PR2 API at build time).

## What works

- 4 blocks (`empty_andesite_chunk_loader`, `andesite_chunk_loader`, `empty_brass_chunk_loader`, `brass_chunk_loader`), with recipes, loot, and directional non-cube collision/outline shapes.
- **Ghast capture:** Right-clicking a `minecraft:ghast` with an empty chunk loader in Survival or Creative captures the Ghast and yields the active chunk loader item.
- **PR1+PR2 kinetics:** Andesite (8 SU/RPM) and Brass (16 SU/RPM) Chunk Loaders join Create's kinetic network via a single back-side shaft (`KineticPart::half(opposite(facing))`), read their own live RPM (stopping automatically when overstressed), support wrench rotation, allow placing shafts/blocks against them, and keep 1x1 / 3x3 / 5x5 chunks loaded with world-saved tickets that re-acquire after server restart.
- **PR3 client drawing:** Goggles and stressometers read every kinetic block, and overstressed ones smoke. A loader draws its turning back shaft (or its station attachment when attached) and its spinning core, in its active model while it keeps chunks loaded. Not yet seen in game.
- **Moving Brass Chunk Loader (#1061):** While the mounted actor ticks, it holds a 3×3 square of chunks around the loader, without needing RPM. Overlapping loaders share tickets; a chunk is released when no active loader requests it. Contraption controls can disable it. Following a moving contraption or train across chunk boundaries and releasing those tickets were not checked in game.

## What doesn't

- Moving Andesite loaders remain disabled (the upstream default). The API only ticks loaded actors; it does not expose the owning contraption or route to preload an unloaded train, and old moving tickets are discarded on reload rather than pinned to a stale position. Clockwork bearing actors are not yet ticked by Create for Sunrise (#1062).
- The stationary chunk radius thresholds (Andesite 16 RPM for 1x1; Brass 16/64/128 RPM for 1x1/3x3/5x5) are this port's reading of upstream, not checked against a running upstream.
- Messages (`create_power_loader.sunrise.*`) are translatable keys in `assets/create_power_loader/lang/en_us.json`.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE). The licence covers more than code upstream: see the text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
