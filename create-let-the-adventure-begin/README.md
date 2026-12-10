# Create: Let The Adventure Begin for Sunrise

- **Popularity Rank:** #40 (1.43M Modrinth downloads)
- **Mod ID / Namespace:** `create_ltab`
- **Modrinth:** https://modrinth.com/mod/create-let-the-adventure-begin
- **Upstream Source:** https://github.com/not-jun0/Create-Let-The-Adventure-Begin
- **Upstream Jar:** `4.1.0` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass, and the native listener path ran in a 26.3 client: its processor-list, template-pool, loot-table and biome-tag conversions were active and all 28 structures generated. The jar's predicates are read before any hook runs, so a client cannot start from an untouched install (see What doesn't); functions cannot be contributed at all.

## Overview

The upstream has no Java classes of its own: it is a data pack of Create-themed
jigsaw structures. The 4.1.0 jar holds 28 structure definitions, 19 structure sets,
70 template pools and 222 structure NBT pieces, two processor lists, biome and
structure tags, 16 loot tables, 18 advancements, 13 functions (the Evoker King boss),
two enchantments, two predicates, a flat-world preset and one Create mixing recipe.

The jar is All Rights Reserved for this repository's purposes (its licence
statements disagree), so nothing from it is committed: the pack is read from the
player's own copy through `[[jar]]`, and the few files 26.3 no longer reads as
1.21.1 wrote them are converted in memory at load time and contributed above the jar.

## What works

- The jar's data loads through the ordinary `[[jar]]` layer: worldgen, structure
  templates, tags, loot tables, advancements, functions, enchantments, predicates,
  the flat preset, the Create mixing recipe and the language assets.
- 26.3 reads most of the pack unchanged. The parts it does not are converted in
  memory by [`src/convert.rs`](src/convert.rs) and contributed by
  [`src/jar_data.rs`](src/jar_data.rs):
  - predicates: a root condition list becomes `all_of`, and the 1.21.1 `condition`
    key becomes 26.3's `type` (26.3 refuses the originals; the converter runs at the
    world stage, see What doesn't);
  - loot tables: the same rename, an entry's `conditions` list becomes its singular
    `condition`, and a lone conditioned function becomes an `alternatives` entry;
  - processor lists and inline template-pool processors: block states written as
    `{"Name": ..., "Properties": ...}` become `{"id": ..., "properties": ...}`;
  - functions (converted but not yet deliverable, see What doesn't): the old
    gamerule names become 26.3's registry ids, attribute ids lose their
    `generic.`/`horse.`/`player.`/`zombie.` prefixes, and
    `HandItems`/`ArmorItems`/`*DropChances` become `equipment`/`drop_chances`, as
    the game's own save upgrader does;
  - the jar's one Create mixing recipe: an old `{"item": ...}` ingredient becomes
    an id string;
  - an empty `minecraft:has_closer_water_fog` biome tag. Upstream's `grot` biome tag
    names it, 26.3 removed it, and the game treats a missing tag as empty only for
    optional entries, so the empty tag keeps the rest of the tag binding.
- Verified in a 26.3 dev server with the converted files loaded as content: all 28
  structures place with `/place structure` (six of them only after conversion:
  `cherry_house`, `jungle_well`, `nether_roof_house`, `not__junos_house`, `ruins`,
  `the_bunker`), templates load with `/place template`, chests keep their
  `create_ltab` loot tables, the loot tables roll, `create_ltab:random_chance`
  evaluates, and the converted Evoker King functions run (their gamerule line takes
  effect and the summoned evoker gets its goggles and totem).
- Verified in a real 26.3 client (`tools/run-in-client.sh`), with a converted copy
  of the two predicates supplied out of band because of the startup blocker below:
  the world opened, the native listener prepared the jar's files, `jungle_well`
  placed its Create blocks (its processor list was left out before conversion),
  `loot spawn ... loot create_ltab:...` dropped items from the converted loot
  tables, and the missing biome tag warning appeared only in the pre-hook world
  preload, not in the world's own load.

## What doesn't

- **The jar's predicates are read before any native hook can run.** At client
  startup the item registry reads `data/create_ltab/predicate/*.json` straight from
  the jar layer and refuses them (`predicate create_ltab:random_chance: loot
  condition has no type`), and `data_pack_files` only runs later, while a world's
  tables are staged. There is no SDK hook that contributes pack files before that
  load (a pack filter from `add_pack_finders` does not apply: the load builds its
  view over the mod content source only), so an untouched install cannot start. The
  converter is unit-tested and runs at the world stage; the client verification
  above needed a converted copy of the two predicates in the built package
  directory, which is not part of this port. Without that, the client exits with
  the error above.
- **Functions with old gamerule names cannot be delivered.**
  `data_pack_files` writes every contributed file as `<kind>/<id>.json` and skips
  non-JSON text, so `function/... is not JSON, skipped` is logged for
  `evoker/evoker_trigger`, `waterwheel`, `waterwheellarge` and `wind_mill`, and
  those functions stay unloaded. The other functions load from the jar, but the
  Evoker King's trigger/tick chain is among the missing ones, so the boss does not
  run. Its summon NBT is still 1.21.1 (`HandItems`, `ArmorItems`,
  `generic.*` attribute ids), which 26.3 ignores: the evoker spawns with its base
  health and no totem or goggles. Even where a converted function was tested, its
  `Health: 200` clamped to the base 24 before the attributes applied.
- Structure-mob equipment queries log `couldn't bind enchantment tag
  minecraft:non_treasure` (and its dependents). Create's jar adds
  `create:capacity` and `create:potato_recovery` to that vanilla tag, while the
  structure-mob enchantment table is built from the prepared data, which holds no
  Create enchantments. The port cannot add Create's enchantments; the warning is
  harmless.
- Advancements load without errors, but their triggers (`minecraft:location`,
  `player_generates_container_loot`, `player_killed_entity`, `effects_changed`,
  `consume_item`, `enter_block`, `inventory_changed`, `using_item`, `tick`) were
  not exercised: that needs a player.
- The mixing recipe file is accepted by the recipe loader (a malformed recipe
  crashes it, this one does not), but whether the Create mixer picks it up was not
  exercised: that needs a player or a running mixer.
- The jar's old plural data folders (`structures/`, `functions/`, `loot_tables/`,
  `advancements/`, `predicates/`, ...) are not read by 26.3, exactly as they were
  not read by 1.21.1; the singular folders beside them are.
- `data/minecraft/loot_tables/...` overrides in the jar are ignored for the same
  reason (26.3 reads `loot_table/`), so the pack's vanilla loot edits do not apply.
- `minecraft:has_closer_water_fog` no longer exists in 26.3, so the `grot`
  structure's biome group loses that one entry (the port supplies an empty tag
  rather than inventing a replacement).
- The three `tags/worldgen/structure` files are not read by the worldgen bundle
  (they belong to the gameplay tag registry); they still serve `/locate` and the
  map loot's `#create_ltab:plains` condition.

## Licence

Upstream's licence statements disagree (the jar/manifest say CDDL, the Modrinth
listing says something else), so by this repository's rule it is treated as
All Rights Reserved: `license = "LicenseRef-All-Rights-Reserved"` in the manifest.
No upstream material is committed - no assets, and no converted worldgen,
structures, recipes or loot. The port's own code is GPL-3.0-or-later
([the text](../LICENSE)). Textures, models, sounds and translations are read from
the player's own copy of the jar, and the data conversions happen in memory at
load time.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
