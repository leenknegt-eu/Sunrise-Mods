# Create: Framed for Sunrise

- **Popularity Rank:** #19 (2.96M Modrinth downloads)
- **Mod ID / Namespace:** `createframed`
- **Modrinth:** https://modrinth.com/mod/create-framed
- **Upstream Source:** https://github.com/DakotaPride/create-framed
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Decorative. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 489 decorative blocks: colored framed glass blocks, panes, hand-openable framed doors (oak-door template: thin, vanilla door collision and selection shapes, default `visible=true`) and trapdoors (oak-trapdoor template, so they open by hand), light-blocking tinted framed glass blocks, glowing radon lamps (`light = 15`), and colored cardboard blocks, with recipes and loot tables.
- Create wrench rotation works on doors (rotating both `lower` and `upper` halves cleanly together), trapdoors, and all 66 cardboard blocks (`facing` and horizontal `axis`).

- Its 47 Create recipes (deploying and the like) wrote each result as `{"item": {"id": ...}}`, which Create's recipe loader does not read; they now use the flat `{"id": ...}`. Found when Create: Oxidized, which had the same shape, was run in a client on 2026-12-09; this port has not been run itself.

## What doesn't

- Connected textures (the jar's glass-border connection models) need Sunrise engine support for connected-texture block models, which does not exist yet; blocks render with their unconnected textures.
- Tinted framed glass panes, doors, and trapdoors cannot override light occlusion separately from their pane/door/trapdoor templates in the current Sunrise block schema (the 4 full tinted glass blocks use `minecraft:tinted_glass` and block light).

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
