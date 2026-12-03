# Create: Framed for Sunrise

- **Popularity Rank:** #19 (2.96M Modrinth downloads)
- **Mod ID / Namespace:** `createframed`
- **Modrinth:** https://modrinth.com/mod/create-framed
- **Upstream Source:** https://github.com/DakotaPride/create-framed
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Ported (verified with `cargo test` and `cargo sunrise-mod check`)

## What Is Ported

489 colored, tinted, and reinforced framed glass blocks, panes, doors, and trapdoors, 745 recipes via `[[jar]]`, and native Rust wrench orientation.

Original jar textures, models, and sounds are referenced externally via `[[jar]]` in `sunrise-mod.toml` and are never committed to this repository.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
