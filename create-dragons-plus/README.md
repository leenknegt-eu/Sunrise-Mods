# Create: Dragons Plus for Sunrise

- **Popularity Rank:** #15 (3.78M Modrinth downloads)
- **Mod ID / Namespace:** `create_dragons_plus`
- **Modrinth:** https://modrinth.com/mod/create-dragons-plus
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateDragonsPlus
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.1.0"`)
- **Pinned Sunrise SDK:** `ba1f24e4ad41246b558230aa665539dc768b1287`
- **Status:** Content only. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- 4 blocks, 52 fluids and one item, with recipes and loot.
- Dragon's breath goes in and out of its cauldron by the bottle.

## What doesn't

- The fluid hatch and the fragile tanks hold nothing. Ending and freezing recipes load, and nothing runs them. Fluids don't interact.
- Create's funnels, chutes and arms work with any block that offers Sunrise's item storage. No block here offers it yet. Create's fluid pipes only reach its own blocks until it adopts Sunrise's newer transaction journals, and another mod's block can read a Create shaft's speed but can't pass rotation on, drive it, load it, or join Create's trains.

## Waits on

- **Create's port, fluids:** its pipes reach only its own blocks until it adopts Sunrise's newer transaction journals (Sunrise has them; create-sunrise PR #735 moves to that Sunrise, and this repository's pin has to follow). The fluid hatch and tanks need it.
- **Create's port, fans:** its fans run only Create's own four processing types, not an addon's. Ending and freezing are fan recipes.

## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
