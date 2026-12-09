# Create: Structures Arise for Sunrise

- **Popularity Rank:** #33 (1.71M Modrinth downloads)
- **Mod ID / Namespace:** `create_structures_arise`
- **Modrinth:** https://modrinth.com/mod/create-structures-arise
- **Upstream Source:** https://github.com/SmartStreamLabs/Create--Structures-Arise
- **Upstream Jar:** `176.49.49` (neoforge)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Converted worldgen data and the config port are in; unit tests and `cargo sunrise-mod check` pass. **Not yet run in a game client**; the structure NBT files still come from the player's own copy of the upstream jar.

## What works

- 28 Create-themed jigsaw structures, converted to 26.3's data format under `data/create_structures_arise/`:
  - `worldgen/structure/` (jigsaw starts, with biome ids namespaced as 26.3 requires),
  - `worldgen/structure_set/` (one random-spread set per structure, with upstream's spacing, separation and salt),
  - `worldgen/template_pool/` (single rigid pool element, with its `block_ignore` processor's block states written as `{"id": ...}`),
  - `advancement/structures/` (root plus one location advancement per structure).
- Biome tags under `data/structures_arise/` (`landbiomes`, `oceans`) and the airborne-avoidance tags under `data/create_structures_arise/`, plus the vanilla tag stubs, with the `structures_arise` namespace declared in [`sunrise-mod.toml`](sunrise-mod.toml).
- The upstream server config, `create_structures_arise-server.toml`, ported to the native config API (`src/config.rs`): `global.enabled`, `global.spawn_multiplier`, `spawn_rates.global_structure_multiplier`, and per-structure `enabled`, `weight`, `spacing` and `separation`. Defaults equal the shipped structure-set values.
- The config is applied to the structure sets at data load through the `data_pack_files` hook (`src/structure_sets.rs`): a blocked structure's set lists no structures, and an allowed one gets upstream's effective spacing (`round(spacing / (spawn_multiplier * structure_multiplier * max(1, weight)))`, never at or below the separation). Out-of-range values are clamped so the data pack still loads.

## What doesn't

- **Start-time config checks.** Upstream's per-world biome and dimension whitelists/blacklists, airborne mountain-biome avoidance, steep-terrain sampling (`max_allowed_height_difference`, `check_radius`), debug logging and the `/createarise` reload command need a structure-start hook; Sunrise has none. The keys are accepted in the config file but have no effect.
- **Brass Age compatibility.** Upstream can swap Brass Age blocks while placing templates; Brass Age is not a Sunrise mod, so this is not ported.
- **Blocks from mods that aren't installed.** Some templates name blocks from Twilight Forest, Amendments, Supplementaries, Quark, Forge and NeoForge. The template loader reads unknown blocks as air, so those pieces place without them.
- Not tried in game: world generation, the advanced config screen (no such screen here), or the nether/ocean structures.

## Licence

Manifest: MIT License. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Structure NBT files, textures, models, sounds and translations are read from the player's own copy of the jar (`[[jar]]`), never committed here.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
