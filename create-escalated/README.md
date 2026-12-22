# Create: Escalated for Sunrise

- **Popularity Rank:** #49 (1.10M Modrinth downloads)
- **Mod ID / Namespace:** `escalated`
- **Modrinth:** https://modrinth.com/mod/escalated
- **Upstream Source:** https://github.com/Create-In-Locomotion/Create-Escalated
- **Upstream Jar:** `1.3.2` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- All 20 blocks: the 14 walkway and escalator floor blocks (metal and wooden terminals, narrow walkways, wide walkway sides and centres, narrow escalators, wide escalator sides and centres) with upstream's state properties (`facing`, `caps`, `left`, `shaft`, `slope`), and the 6 handrail blocks (metal, wooden and glass, walkway and escalator) with `facing`, `side`, `part` and `waterlogged`. Their shapes are transcribed from upstream's `EscalatedShapes` and rotated per facing.
- Both block entity types (`escalated:walkway`, `escalated:handrail`) with upstream's saved fields: controller, chain length, width, visual progress, width reference position and dye colour.
- The walkway chain: a placed walkway finds its controller, is validated (at least 3 segments, 5 for an escalator) and is destroyed otherwise, exactly as `WalkwayBlock.initWalkway` does. Chain walking (`nextSegmentPosition`, `getWalkwayChain`) follows the slope geometry.
- Every walkway block is a Create kinetic part (`create::api::kinetics::register_part`) on the across axis, with upstream's shaft faces (`hasShaftTowards`).
- Riding: entities that step on or move into a walkway become passengers of its controller, which moves them at `speed / 480` blocks per tick, including the escalator climb and descent with its minimum vertical velocity, centring, the sneaking-player check, the blocking-entity scan and the ending-slope push. The step-height raise for mobs is applied and restored.
- Building: the two walkway steps items connect two shafts (or extend an existing walkway) into a walkway or escalator, validating the axis, the length/height/width limits, the shaft speeds and the space between, then writing the chain as upstream's `WalkwayConnectorItem` does. Sneak-click cancels a pending first terminal; the first terminal is kept on the stack as the `escalated:walkway_first_terminal` data component.
- **PR2b chain kinetics** (`KineticPart::with_propagation`, #1039; upstream's `canPropagateDiagonally` and `propagateRotationTo`): every walkway segment declares the segment before and after it along its chain on the `escalated:walkway_chain` channel at 1:1, so an interior slope segment names both diagonal neighbours, the top and bottom of a slope name the slope and the flat segment beside them, and flat segments name their flat neighbours. Escalator segments have no shaft ends, so this is what joins a slope to the terminals carrying the driving shafts. The offsets turn with the segment's facing and slope. Only the offset rules and their reciprocity have been unit-tested; network propagation, speeds and stress have not been checked in game.
- Widening and merging: extending a walkway beside an existing one widens it, moving its handrail, as `transformFromMerge` does.
- Dyeing and cleaning: right-click a walkway or handrail with a dye to colour it, or with a water-containing item to clear it.
- Handrails: right-click a walkway with a belt connector to place handrails (both sides of a wide walkway), and convert a handrail to glass with a glass block.
- Shafts: right-click with Create's shaft to add one, wrench a shaft face to cap it, sneak-wrench to take it back.
- The wrench turns a walkway terminal's caps, toggles a narrow walkway's or wide side's shaft caps; sneak-wrench picks the block up.
- Breaking a walkway merges its sides and turns the neighbouring segments into shafts or air; breaking a handrail removes the run and the other side of a wide one.
- The five upstream advancements with their triggers: `root`, `walkway`, `handrail`, `escalator_100` and `escalator_100_nether`, including the travel tracker that counts 100 blocks ridden on escalators.
- The two crafting recipes, the 20 block loot tables, the axe/pickaxe mineable tags and the mod's creative tab.

## What doesn't

- Client rendering: the moving steps, the scrolling handrail and the Flywheel visuals are Java client code with no Sunrise counterpart here; the port registers no renderer. The jar's models and textures are still read by the player's client.
- Ponder scenes: Java client scenes. Their assets stay in the player's jar.
- The stepped collision shape of a moving escalator step depends on the visual progress. The port uses the static escalator shape: the SDK's block-entity-published shape allows at most 64 boxes and the stepped shape is far larger. Its visual-progress index and shape tables would need a merged-shape API.
- Analog movement input: the server's `player_input` packet carries the movement buttons (the port reads them for the assist), but not a stick's analog values. The client-only `movement_input_update` hook has the full `MovementInput`; `LivingEntity.zza`/`xxa` are not exposed server-side. The hook is documented for guests, so the integrated-server host may not be covered.
- PR2b matches reciprocal offsets from the block state, not upstream's same-controller check (a part callback sees only the segment's own state). So the end terminals of two separate walkways placed head to tail with the same facing join one network, which upstream would not. Across-width propagation between the rows of a wide walkway is unchanged.
- Sable compatibility (`SableCompat`, the walkway transform on contraptions): optional third-party mod support, out of scope.
- The handrail and walkway blocks are added to Create's `#create:safe_nbt` block tag as the world's data loads (`src/create_tags.rs`); not checked in game.
- Upstream's server config values are not registered as settings; the port uses upstream's defaults (max walkway length 128, escalator height 32, walkway width 10, escalator width 10, diving boots do not stop motion).
- Chain cleanup runs on player breaks. A piston, explosion or `/setblock` removal of a walkway does not run upstream's `onRemove` merge-and-destroy logic.
- The break particles (level event 2001) for chain blocks removed with a walkway: the API doesn't expose a block state's numeric id.
- Map colours are the templates' (iron block for metal, oak planks for wooden): the SDK declares map colours by numeric id only, and upstream's podzol for wooden blocks is not reproduced.
- Player riding is moved on the server copy only (`EntityRef::move_by` sends no packet); the client is corrected on its next movement packet, so a survival player can rubber-band or log a moved-wrongly warning. Mobs and other entities move cleanly.

## Licence

Manifest: `MIT`. Upstream is MIT: the port's own code and what was converted from the jar (recipes, loot tables, tags, advancements) keep those terms ([LICENSE](LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
