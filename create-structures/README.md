# Create: Structures for Sunrise

- **Popularity Rank:** #14 (3.80M Modrinth downloads)
- **Mod ID / Namespace:** `create_structures`
- **Modrinth:** https://modrinth.com/mod/create-structures
- **Upstream Source:** https://github.com/FusionSwarly/Create-Structures
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Not working. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What doesn't

- The jar holds six village buildings in a folder 26.3 does not read, and replaces vanilla's village pools in an old format. This may keep a world from opening. Try it alone, in a throwaway world.

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is All Rights Reserved: nothing of it is here.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
