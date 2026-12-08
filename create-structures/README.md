# Create: Structures for Sunrise

- **Popularity Rank:** #14 (3.80M Modrinth downloads)
- **Mod ID / Namespace:** `create_structures`
- **Modrinth:** https://modrinth.com/mod/create-structures
- **Upstream Source:** https://github.com/FusionSwarly/Create-Structures
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Blocked externally on Sunrise core (`[[jar]]` worldgen filtering / format conversion). `cargo test --lib` and `cargo sunrise-mod check` pass; **do not use in normal worlds**.

## Current Blocker

- **Externally blocked on Sunrise core:** Upstream `create_structures` is a data-only mod whose jar ships six village structures under a pre-26.3 layout and overrides vanilla village `template_pool` entries in the 1.21 format. Minecraft 26.3 cannot load those structure files directly, and Sunrise does not yet support filtering or remapping `[[jar]]` worldgen data.
- Upstream structures are All Rights Reserved, so converted copies cannot be redistributed in this repository.
- Loading this mod as-is may prevent a world from opening; test only in a throwaway world once core `[[jar]]` worldgen support lands.

## Licence

Manifest: `GPL-3.0-or-later`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is All Rights Reserved: nothing of it is here.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
