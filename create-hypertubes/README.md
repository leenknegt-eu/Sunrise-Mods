# Create: Hypertubes for Sunrise

- **Popularity Rank:** #42 (1.34M Modrinth downloads)
- **Mod ID / Namespace:** `create_hypertube`
- **Modrinth:** https://modrinth.com/mod/hypertube
- **Upstream Source:** https://github.com/PedroRok/CreateHypertubes
- **Upstream Jar:** `0.6.1` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## Overview

Travel arround the world with tubes! Tube blocks join into a network of Bezier
connections. An entrance pulls travelling entities in while its cogwheel turns,
accelerators speed them up or brake them, and junctions send them out one of
three ways.

## What works

- **Goggles speed information** (`create::api::goggles::register_goggle_tooltip`): after Create's own kinetic lines, entrances and accelerators add upstream's `SpeedLevel` line (theoretical RPM, struck through and grey below 16 RPM of actual speed), then the blocked-entrance or no-speed warning, or the accelerator's accelerate/brake mode. The block entities' update tag now carries Create's kinetic `synced_keys`, which the client reads. Not checked in game: the overlay layout, colours and live updates.
- **The five blocks** `hypertube`, `hypertube_entrance`, `hypertube_accelerator`, `hypertube_junction` and the invisible `tube_path` filler, with upstream's state properties (connected axes, facing, open, locked, active, accelerate, junction mode, power/powered, block-in-front, waterlogged), shapes and waterlogging.
- **The five block entities** and their saved data: two/one/two/three connection slots per block, attachments, and the filler's owner and collision boxes. Connection NBT is upstream's 0.6.1 relative format, and the old absolute format is upgraded on read.
- **Bezier connections**: control points, cached curve samples, angle/distance validation, inversion and tube-segment flipping.
- **The hypertube placement wand**: selecting a tube face starts a connection, the preview validates angle, distance, block collision and tube count, sneaking clears it, and placing a tube continues the chain.
- **Tube collision**: every curve fills the blocks it passes with `tube_path` blocks carrying clipped collision boxes (upstream `TubeFiller`/`TubeCollision`), and travellers pass through every tube shape.
- **Travel**: entrance suction at 16+ RPM, the path walk from an entrance through tubes and curves, server-side movement along the path, junction continuation, accelerator speed changes, action points for the redstone detector and tube scanner, and the exit boost.
- **Kinetic parts**: the entrance and accelerator as small cogwheels and the junction as a kinetic block, each with upstream's stress impact of 4, through `create::api::kinetics` (PR2).
- **Safe travel**: nothing hurts a traveller, the first hit within two seconds of leaving a tube does nothing, and a traveller can't break or place blocks.
- **Redstone and attachments**: the detector's signal output, the scanner's power pulse with its scheduled reset, attachment placement and wrench removal.
- **Wrench behaviour**: rotating unconnected tubes, flipping tube sampling, toggling the entrance lock and accelerator mode, cycling the junction mode, removing attachments, and sneak-wrench pickup with the connection refund. Wrenches other mods register with `create::api::wrench` (Extended Wrenches' among them) work as Create's.
- **Drops**: the curve length in extra tubes when a connected tube is broken, plus the block's loot-table item.
- **Data**: the jar's recipes and loot tables converted to 26.3, the axe/pickaxe mineable tags, the traveller entity tag, and the mod's own creative tab.
- **The tube surface between blocks** (`BezierTextureRenderer`): drawn as chunk section geometry. The client keeps the tube curves it receives, builds upstream's square rings with stable perpendiculars, and emits the exterior, interior and line layers with the jar's glass textures. Sections are re-meshed through `set_section_dirty` when tube data arrives or leaves.

## What doesn't

- **The junction pulse and the tube path outline** (`TubePulseRenderer`, `TubePathOutline`): the pulse is an outliner animation, and the path outline cancels the block highlight; the SDK's `block_highlight` can only cancel, with no draw context to replace it.
- **The detached camera and the in-tube player pose/model** (`DetachedCameraController`, `DetachedPlayerDirController`, `CameraMixin`, `PlayerModelMixin`): `camera_position` and `compute_camera_angles` exist, but upstream's orbit camera needs raw mouse velocity (`MouseHandler.getXVelocity`), the `Camera.detached` flag, and `getMaxZoom`/`move`, none of which the SDK exposes; the client also does not know the player is travelling (that state is server-side). The pose itself has no override hook (only a read-only `entity_pose_change`); the 0.5 by 0.5 box is applied through `entity_size`.
- **Client-side travel prediction and its packets** (`ClientTravelPathMover`, `ClientTravelPathRender`, `MovePathPacket`, `SpeedChangePacket`, `FinishPathPacket`, `ActionPointReachPacket`, `SyncEntityPosPacket`, `SyncPersistentDataPacket`): the server moves the traveller along the path and the client follows the teleports. The ride is therefore server-authoritative and less smooth, and the traveller's client-side box stays vanilla-sized.
- **Junction steering and the escape key** (`MoveDirectionPacket`, `EscapeTubePacket`, `ClientKeyInputTracker`, `TubeEscapeHandler`): a junction takes upstream's default direction (right turn first). The keys and their packets are not ported; nothing in Create's API is missing for them.
- **Block entity renderers and partial models** (the cogwheel hole, attachment models): the attachment models would need standalone-model resolution and per-face transforms; not ported.
- **Ambient and looping tube sounds** and the **suction particle** (`TubeSoundManager`'s client sounds, `SuctionParticle`): client-only. The server-side open/close, suction and wrench sounds are played.
- **Ponder scenes**: Create's ponder is client-side, and its assets stay in the player's jar.
- **Manual junction direction display** (`TubePulseRenderer` in the junction's goggle overlay): client rendering. Upstream's junction adds no goggle lines, so none are registered for it; Create's own kinetic lines still show here, where in Java the junction skips them and returns `false`, so no overlay shows.
- **The entrance's "sneak to enter" hint** (upstream's `IHaveHoveringInformation.addToTooltip`, shown without goggles): `create::api::goggles` exposes only goggle-gated lines.
- **Config files**: the port uses upstream's defaults as constants: entity list mode `BLACKLIST` with the wither and ender dragon excluded, speed multiplier 1, entrance/accelerator stress impact 4, tube collision on.
- **Sable and Better Third Person compatibility**: optional third-party mods, out of scope.
- **Recipe-unlock advancements**: the data converter writes them as never-loading overrides, as Sunrise does not load Java advancements.

## Licence

Manifest: `Apache-2.0`. Upstream is Apache-2.0, so its converted recipes, loot tables and tags are committed here with its terms. The port's own code is Apache-2.0. Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
