# Create: Bells & Whistles for Sunrise

- **Popularity Rank:** #10 (5.27M Modrinth downloads)
- **Mod ID / Namespace:** `bellsandwhistles`
- **Modrinth:** https://modrinth.com/mod/bellsandwhistles
- **Upstream Source:** https://github.com/sudoLev/BellsAndWhistlesMod
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Functional for stationary use; custom train animations are not implemented. Run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`): the sliding and folding metro doors and the metro window opened by hand, and its blocks drew with their textures. Unit tests and `cargo sunrise-mod check` pass.

## What works

- 38 blocks with recipes and loot tables, non-cube VoxelShapes on steps, pilots, station platforms (`occludes: false`), 6-way metro panels (`north`/`south`/`east`/`west`/`up`/`down`), and face-attached headlights (`floor`/`ceiling`/`wall`).
- Hand-openable metro doors, trapdoors, and windows with metal hardness and sounds.
- Wrench rotation (`create::api::wrench::is_wrench_stack`) and sneak-wrenching for headlight attachment faces and metro door visibility.
- Andesite, brass, and copper door and bogie steps register the face toward their backing block as an attachment for Create's contraption assembly (#1061). Carrying the steps on a train was not checked in game.

- Found in that run: the jar's metro door models name `block/metro/<name>`, but the textures are in `block/metro/door/`, so five sprites drew as the missing texture. `assets/minecraft/atlases/blocks.json` gives those five names their files.

## What doesn't

- Doors and steps have no custom train animation. The contraption API can handle clicks and run server callbacks, but it cannot change the mounted block state or animate a mounted model. Metro doors still open by hand when stationary.

## Licence

Manifest: `GPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
