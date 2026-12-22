# Create Railways Navigator for Sunrise

- **Popularity Rank:** #25 (2.33M Modrinth downloads)
- **Mod ID / Namespace:** `createrailwaysnavigator`
- **Modrinth:** https://modrinth.com/mod/create-railways-navigator
- **Upstream Source:** https://github.com/MisterJulsen/Create-Train-Navigator (LGPL-3.0-or-later, as is this port)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial port. Unit tests and `cargo sunrise-mod check` pass. Run in game on 2026-12-09 (single player,
  headless, against create-sunrise's `addon-api-railway` branch): the game starts with it, the live train reads,
  timings, a departure and a save and reload were checked with a probe, and placing a display and a clock and using
  glow ink on them work. The Navigator's screens, the HUD and what a display draws have not been looked at yet, and
  nothing added since then has been run in game: display links, the penalty anchor, the schedule conditions, the
  lectern's schematic price and picking blocks up with a wrench.

## What is ported

- **Advanced displays on moving structures and trains (#1061):** all seven advanced display variants are actors on a moving structure (`create::api::contraptions::register_movement_behaviour`, doing nothing on each event, as upstream's empty `AdvancedDisplayMovementBehaviour`) and consume a use while riding (`register_moving_interaction`, as upstream's `AdvancedDisplayInteractionBehaviour` returns true for an actor). The station clock has neither, as upstream. Not checked in game.

- **Content:** the 10 blocks with upstream's states and shapes, the Navigator, the creative tab, and recipes and loot
  tables in the 26.3 format (`tools/upgrade-jar-data`; `navigator_lectern`'s loot also drops the Navigator, added by hand).
- **Train data:** read live from Create's railway through `create::api::trains` every 20 ticks, so stations,
  schedules, measured transit times and how long a waiting train has waited are Create's own and at most 20 ticks old.
  Trains are told apart by their durable key (`TrainKey`), so two trains with one name keep their own times and a
  journey stays with its own train.
- **Delay tracking:** detects overrun on active transit and dwell phases, surfacing live `+Xm` delay badges across
  timetable departures, route searches, displays, and tracked journeys.
- **Navigator:** search between two stations with transfers (1000 ticks to change, upstream's default), up to six
  connections, two in-game days ahead. Clickable station name suggestions, scrollable route list, saved routes
  persisted per world/player, and station tags shown on routes and suggestions (`*` matches any text).
- **Route HUD & notifications:** click any searched connection to track it with a top-left live HUD overlay and
  server action-bar/chat alerts for departing, approaching stop, transfer ready, and arrival.
- **Lectern:** holds the Navigator; sneak-use gives it back and drops any overflow item if the inventory is full.
- **Advanced displays:** joined into one board (up to 16 by 16) with automatic `up`/`down` connected borders, multiple
  display layouts (`Departures`, `Platform`, `Compact`, `Detailed`), optional background colour (in the settings),
  and double-sided mode toggle. Dyes set text colour and glow ink makes it glow, consuming items
  cleanly in Survival.
- **Connected sprite and copycat frame (untested in game):** the wrench settings take a block-atlas sprite id (for
  example `create:block/brass_casing`) and a frame block id (for example `oak_planks`), saved on the board's controller
  and synced to clients. The sprite is read as a 3x3 grid and drawn across the whole board so its edges and corners
  fall on the board's edges whatever its size (tinted by the background colour); the frame block's own texture
  (`namespace:block/path`) is drawn as a thin frame round the board. The ids are sanitized on the server and the frame
  block must exist. Both use the display's block-entity renderer (`BlockEntityDrawContext::quad`), so they draw on the
  text plane of the display, not on its model: the display's own frame model stays under them. Layout maths and id
  validation are unit-tested; the drawing itself has not been seen in game, and a sprite or block whose atlas name
  differs from the id typed draws nothing (the plain background colour is used instead of an unknown sprite).
  Upstream's copycat takes the frame's material from a block used on the display; here it is typed in the settings, so
  that placing blocks against a display is not intercepted.
- **Display links:** a Create display link can write on all seven displays. A display with neither a station nor a text
  set shows the lines of the links, each link its own rows. One with a fixed text shows the link's first line instead of
  it. One that shows a station's departures takes no text, as upstream's.
- **Penalty anchor:** routes that cross it cost more, so trains prefer another way. Pick a track with the item, then
  place the block within 16 blocks. A wrench on its side sets the cost (0 to 1000 in tens, 50 at first), redstone from
  above or below weakens it, and a comparator reads what is left. It counts for trains in both directions.
- **Schedule conditions:** `createrailwaysnavigator:dynamic_delay` shortens a late train's stop down to its minimum, and
  `createrailwaysnavigator:train_separation` holds a train until enough time has passed since the last departure. The
  expected times and last departures are saved with the world, and a departure on a display or in the search shows the
  shortened stop. Create's schedule screen keeps these conditions, but can't add or edit them.
- **Wrench:** every wrench registered with Create opens the settings, and a sneaking one picks up a display, clock or
  anchor. Picking up did not work before.
- **Schematics:** the lectern asks for a lectern and a Navigator.
- **Station clock:** hands, colour, glow (consuming dyes/glow ink in Survival), four sides, and time above the hotbar.

## Different from upstream

- A display's station, layout, background colour, double-sided mode, and station tag are edited in its wrench settings,
  not by a display link.
- The train separation condition compares any train or trains of one name. By line or category it holds nothing, since
  only a travel section, which is not ported, gives a train those. It holds back only the column of conditions it is in.
- A sneaking click with a dye or ink sac does not change the background: upstream's code has a branch for it, but the
  game skips a block's use for a sneaking player with an item in hand.
- Predictions need a measured transit time and, at the stop, a plain delay, dynamic delay or train separation; a stop
  that waits for anything else ends that train's timetable.
- Only destination entries are stops: a package entry's station is chosen by address, so it is passed through.
- A waiting train's time at its stop is Create's own count of its delay (`create::api::trains`' `waited`), which a
  reload keeps, so its departure stays right across a reload. Upstream counts the stop itself and starts again after a
  reload (`RealtimeTracker.dwellTicks` is not saved). A train on its way is timed by this mod from when it is first seen
  moving, so after a reload its arrival shows later until it arrives; Create's own `ticksInTransit` starts again too.
- An unnamed train is shown by Create's `create.train.unnamed` name, as Create's `Train.name` is.

## Not ported

Not ported, and why:

- **The "Advanced Displays" display source** on Create's station: `create::api::display::register_source` refuses
  Create's own blocks. So a link can't set a display's station, layout or platform.
- **Reserved lines and target outline of display links:** the display API has no line reservation, line names or
  multiblock bounds, so two links set to the same row overwrite each other.
- **The penalty anchor's train filter and its redstone pulse when a train passes:** `create::api::trains::points` tells
  neither which train asks for a route nor that one passed, so every train pays and `powered` never lights.
- **Anchors on a curve, and the anchor's marker on the track:** nothing tells an addon which part of a curve was
  clicked, nor draws an addon's marker. Straight tracks can be picked.
- **Schedule instructions** (travel section, reset timings, prioritized destination): Create's API runs no instruction of
  another mod. Train lines and categories come from the travel section, so filters by them wait on this too.
- **Editing the two conditions in the schedule screen:** the condition API has no editor row.
- **Live displays on moving trains and structures:** upstream opens the settings when a moving display is used with a wrench, and Create draws its text on the structure. `create::api::contraptions` gives no mounted block entity, no client side of an interaction and no drawing of a moving block entity.
- **The external web API** (a local web server for map mods): left out on purpose, not blocked: serving HTTP from a game mod is out of scope for these ports.

## Worlds from an earlier version

A penalty anchor from an earlier version gets its settings (a cost of 50) a tick after its chunk loads, and stands on
the straight track right beside it, north, south, west or east at the same height. That version saved no picked track,
so an anchor without such a track beside it counts for no route: break it, pick a track with the item and place it again.
This has not been run in game.

Messages are translatable keys (`createrailwaysnavigator.sunrise.*`) in
`assets/createrailwaysnavigator/lang/en_us.json`, beside the jar's own `gui.createrailwaysnavigator.*` keys.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
