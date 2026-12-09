# Create: Oxidized for Sunrise

- **Popularity Rank:** #23 (2.48M Modrinth downloads)
- **Mod ID / Namespace:** `create_oxidized`
- **Modrinth:** https://modrinth.com/mod/create_oxidized
- **Upstream Source:** https://modrinth.com/mod/create_oxidized
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Functional. Run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`): Create's spout over a depot took a copper block, a copper chain, a copper lantern, cut copper stairs, a copper golem statue and Create's copper shingles through every stage to oxidized. Recipes only (no Rust gameplay code, no blocks or items of its own). Unit tests and `cargo sunrise-mod check` pass.

## What works

- 63 `create:filling` recipes, 250 mB of water per step, so Create's spout oxidizes copper one stage at a time (clean, exposed, weathered, oxidized). 21 block families:
  - Vanilla: copper block, cut copper (block, slab, stairs), chiseled copper, grate, bulb, door, trapdoor, bars, chain, lantern, lightning rod, chest, golem statue.
  - Create: copper shingles and copper tiles, each as block, slab and stairs.
- The bars, chain, lantern, lightning rod, chest and golem statue recipes (18) are this port's addition: those blocks oxidize in Minecraft 26.3 but are not in the upstream's 45. A chest or statue oxidizes as an item, so it comes out empty, with the default pose.
- Found in that run: each recipe wrote its result as `{"item": {"id": ...}}`, which Create's recipe loader does not read, so the spout matched none of them. The results are now Create's flat `{"id": ...}`.
- A test checks every recipe's shape (the flat result included), that each family is a clean-to-oxidized chain of three steps with no duplicate input or output, and that no waxed block oxidizes.

## What doesn't

- Nothing local is open. Waxed copper does not oxidize, as in vanilla. Nothing here depends on an unmerged `create::api` change.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Modrinth says MIT; upstream publishes no source or licence text.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
