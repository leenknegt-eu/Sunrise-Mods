# Create: Framed for Sunrise

- **Popularity Rank:** #19 (2.96M Modrinth downloads)
- **Mod ID / Namespace:** `createframed`
- **Modrinth:** https://modrinth.com/mod/create-framed
- **Upstream Source:** https://github.com/DakotaPride/create-framed
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Decorative. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 489 glass blocks, panes, doors and trapdoors, with recipes and loot. The wrench turns them.

## What doesn't

- Connected textures are missing.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
