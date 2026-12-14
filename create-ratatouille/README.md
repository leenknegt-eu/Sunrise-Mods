# Create: Ratatouille for Sunrise

- **Popularity:** 476k Modrinth downloads
- **Mod ID / Namespace:** `ratatouille`
- **Modrinth:** https://modrinth.com/mod/create-ratatouille
- **Upstream Source:** https://github.com/Neve133/RATATOUILLE
- **Upstream Jar:** `1.4.1` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependencies:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`) and [`ported_farmersdelight`](https://github.com/play-go/farmersdelight-sunrise) (`=3.6.31-sunrise.1`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- Every piece of content the addon registers is declared: the nine blocks (`oven`, `oven_fan`,
  `compost_tower`, `irrigation_tower`, `thresher`, `squeeze_basin`, `mechanical_demolder`,
  `spreader`, `frozen_block`), the 34 items plus the seven fluid buckets, the nine fluids
  (seven with a world block and a bucket, two tank-only: `cocoa_liquor` and `compost_fluid`) and
  the creative tab. Block states are the upstream ones (`is_2x2`, `facing`, `casing`), with
  their shapes, light and material properties; a data test checks the fluids and the tab
  against the jar's registrations.
- The six addon recipe types (`ratatouille:baking`, `threshing`, `squeezing`, `composting`,
  `demolding`, `freezing`) are registered and their recipes are read back from the recipe
  manager after each data load (`src/recipes.rs`).
- The jar's recipes are converted in memory at world load (`src/jar_recipes.rs`), as
  `create-copper-and-zinc` does: 1.21.1's `{"item": …}`/`{"tag": …}` ingredients become 26.3's
  `"id"`/`"#tag"`, and nested results `{"item": {"id": …}, "chance": …}` become
  `{"id": …, "chance": …}`. Nothing converted is shipped. Besides the whole `ratatouille`
  namespace, the six addon recipes filed under `create` (`create:freezing/*`,
  `create:demolding/*`) are filtered and converted; a test keeps the filter file and the list
  in step.
- **Frozen Block** (`src/blocks/frozen.rs`): dropped items in the quarter block above count a
  `ratatouille:collecting_chillness` component up to 50 and then become the freezing recipe's
  result with their count kept; a random tick turns the first nearby water source into ice
  unless a torch stands within four blocks; end-rod motes drift inside it on the client.
- **Irrigation Tower** (`src/blocks/irrigation.rs`): a 1,000 mB tank; a fluid container fills
  or drains it, a sponge empties it, any other item click is swallowed and an empty hand fails,
  as upstream. Its random tick spends 100 mB of compost tea to turn the first farmland under it
  into Farmer's Delight's rich soil farmland, and farmland near a tower holding water or
  compost tea counts as watered (the `can_be_hydrated` hook carries the two upstream mixins).
  The conversion's 100 mB is drained from the tank's next block-entity tick, in compost tea
  only.
- **Thresher** (`src/blocks/thresher.rs`): a kinetic machine (shaft across its facing, 4 SU
  per RPM) with one input and four output slots. It threshes at
  `clamp(|speed| / 16, 1, 512)` ticks per tick, drops its outputs in the block in front
  (splitting each stack as upstream does) and takes dropped items resting on top. Its item
  handler reaches all sides: only the input takes inserts, only the outputs leave.
- **Placement and wrench parts** for the inert machines (`src/blocks/declared.rs`): the oven
  fan, squeeze basin, demolder and spreader get upstream's placement facing, and the oven, oven
  fan and compost tower get Create's `IWrenchable` rotation and sneak pickup where upstream's
  own item-click handling lets the wrench through.
- **Chef Hat / Chef Hat with Goggles**: worn in the head slot through vanilla's equippable
  component.
- **Compost Tea Bottle**: grows a block as bone meal does, then leaves a glass bottle.
- **Bio Gas Bucket**: never places its fluid (upstream's `NoPlaceBucketItem`).
- Farmer's Delight interactions that come from data: the addon's cutting-board recipe runs on
  FD's board, its `farmersdelight:*` tag references resolve, and the irrigation tower writes
  FD's rich soil farmland.

## What doesn't

- **Oven and Oven Fan**: the oven's heat comes from Create blaze burners, which `create::api`
  does not expose (roadmap PR7, `create::api::boiler`: `register_heater`, `blaze_burner`); the
  oven is also a Create multiblock container (`IMultiBlockEntityContainer`) with no
  equivalent in the mod SDK or `create::api`, and the fan feeds Create's air current. The fan
  alone would turn but do nothing.
- **Compost Tower**: a Create multiblock fluid container (`IMultiBlockEntityContainer.Fluid`)
  whose tank holds several fluids at once with their own levels, and whose item handler
  inserts into that tank. It is not ported in this release: the mod SDK has a multiblock
  pattern matcher but no Create container/fluid-tank abstraction, and reimplementing the
  multi-fluid tank, its saved data and its renderer is a release of its own. The block, item,
  fluid and recipes are declared, and the block is inert.
- **Squeeze Basin**: operates only with a Create mechanical press two blocks above it, reading
  the press's `PressingBehaviour` cycle and clearing the basin when the press is removed.
  `create::api` has no pressing-behaviour or basin API; the nearest item is PR4a (`acts_as`
  for Create's machine families, press included) and #833 (belt/depot processing, in review),
  neither of which exposes a press's cycle. The block, item and squeezing recipes are
  declared, and the block is inert.
- **Mechanical Demolder**: a press with a demolding recipe on belts, depots and in sequenced
  assembly. It needs Create's `PressingBehaviour`, `TransportedItemStack` and sequenced
  assembly, the same missing API as the Squeeze Basin (#833 in review). The block, item,
  demolding recipes and the sequenced-assembly recipes are declared, and the block is inert.
- **Spreader**: its range, entity search and block search are Create's `AirCurrent`, which no
  `create::api` PR covers (PR6 is fan *processing kinds*, not air-current sources). It also
  rides on the fan's nozzle and chute blocks. The block, item and its matter items are
  declared, and the block is inert.
- **Client rendering**: the addon's models, textures, sounds and translations are All Rights
  Reserved, so none is shipped; the port has no runtime asset-injection hook for another
  jar's client assets. Blocks and items therefore use vanilla template looks, and the
  machines' moving parts, the oven's cooking display, the fluid levels and the spreader's
  particles are not drawn. Names come from the player's own jar where its assets are mounted.
- **Goggles tooltips** for the multiblock machines, and the Chef Hat with Goggles acting as
  Create goggles: no goggle-tooltip or wearing-predicate API (roadmap "Goggles extras").
- **Ponder scenes** (7) and **JEI** recipe categories (8): Java-only client integrations.
- **Item cooldown** after using the compost tea bottle (20 ticks upstream): the mod API has no
  item cooldown.
- **Automation admission on the Thresher**: upstream refuses items no threshing recipe reads
  in the input slot. `CanPlaceItemEvent` carries no host, so a tag-based recipe cannot be
  resolved there; any item may be inserted and simply never processes.
- **Thresher output into funnels, belts, chutes and other Create inserters**: upstream
  inserts through Create's `InvManipulationBehaviour`/`DirectBeltInputBehaviour`, which
  `create::api` does not expose, so the port takes upstream's fallback and drops the items in
  front instead.
- **Sculk-sensor game event** when an irrigation tower converts farmland: a random tick has
  no host to emit a game event. The conversion itself happens.
- **The dispenser behaviour** of the chef hat and of the no-place buckets: minor vanilla-side
  behaviours not reproduced.
- **The irrigation tank's fluid filter for automation**: it accepts only water and compost tea
  upstream, and item clicks are checked here, but `ModFluidTanks` has no per-tank filter, so a
  pipe can still insert another fluid. A shape with no context is not a filter either.
- **Durability of the irrigation conversion's unpaid fluid**: the random-tick host can read
  the tank but cannot write block-entity data, so the 100 mB owed is drained on the next block
  entity tick and kept in memory; a server crash in between leaves it unspent. It is cleared
  on server stop and when the tower is removed.

## Licence

Manifest: `LicenseRef-All-Rights-Reserved`. The port's own code is GPL-3.0-or-later
([the text](../LICENSE)). Upstream is All Rights Reserved: none of its files are here,
converted or not. Its recipes are read from the player's own copy of the jar at runtime.
Textures, models, sounds and translations are read from that jar too.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/farmersdelight-sunrise --with /path/to/create-sunrise/create
```
