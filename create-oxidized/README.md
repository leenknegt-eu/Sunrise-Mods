# Create: Oxidized for Sunrise

- **Popularity Rank:** #23 (2.48M Modrinth downloads)
- **Mod ID / Namespace:** `create_oxidized`
- **Modrinth:** https://modrinth.com/mod/create_oxidized
- **Upstream Source:** https://modrinth.com/mod/create_oxidized
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Recipes only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 45 spout recipes that oxidize copper, in the 26.3 format, for Create's spout to run.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Modrinth says MIT; upstream publishes no source or licence text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
