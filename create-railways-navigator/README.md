# Create Railways Navigator for Sunrise

- **Popularity Rank:** #25 (2.33M Modrinth downloads)
- **Mod ID / Namespace:** `createrailwaysnavigator`
- **Modrinth:** https://modrinth.com/mod/create-railways-navigator
- **Upstream Source:** https://github.com/MisterJulsen/Create-Train-Navigator (LGPL-3.0-or-later, as is this port)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial port. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What is ported

- **Content:** the 10 blocks with upstream's states and shapes, the Navigator, the creative tab, and recipes and loot
  tables in the 26.3 format (`tools/upgrade-jar-data`; `navigator_lectern`'s loot also drops the Navigator, added by hand).
- **Train data:** read from Create's own saved railway (`create:railway`), so stations, schedules and measured transit
  times are the real ones. Create writes it when a train arrives or leaves and every 100 ticks otherwise.
- **Delay tracking:** detects overrun on active transit and dwell phases, surfacing live `+Xm` delay badges across
  timetable departures, route searches, displays, and tracked journeys.
- **Navigator:** search between two stations with transfers (1000 ticks to change, upstream's default), up to six
  connections, two in-game days ahead. Clickable station name suggestions, scrollable route list, saved routes
  persisted per world/player, and station tags shown on routes and suggestions (`*` matches any text).
- **Route HUD & notifications:** click any searched connection to track it with a top-left live HUD overlay and
  server action-bar/chat alerts for departing, approaching stop, transfer ready, and arrival.
- **Lectern:** holds the Navigator; sneak-use gives it back and drops any overflow item if the inventory is full.
- **Advanced displays:** joined into one board (up to 16 by 16) with automatic `up`/`down` connected borders, multiple
  display layouts (`Departures`, `Platform`, `Compact`, `Detailed`), optional background colour (via GUI or sneak+dye;
  cleared with ink sac), and double-sided mode toggle. Dyes set text colour and glow ink makes it glow, consuming items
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
- **Station clock:** hands, colour, glow (consuming dyes/glow ink in Survival), four sides, and time above the hotbar.

## Different from upstream

- A display's station, layout, background colour, double-sided mode, and station tag are edited in its wrench settings.
  Create's port has a closed list of display link targets.
- Predictions need a measured transit time and a plain delay at the stop, as in Create; a stop that waits for
  anything else ends that train's timetable.

## Not ported

Not ported, and why:

- **Display link targets** (a Create display link writing to this mod's advanced displays): the `create::api` display
  target registration, PR8 (not written yet). Until then a display's station is set in its own wrench settings.
- **Penalty anchor behaviour and the Navigator's schedule instructions and conditions:** the later trains steps of PR10
  (schedule instructions/conditions and navigation extension points, not written yet). The penalty anchor is only a
  placeable block with its shape, recipe and loot.
- **Displays on moving trains/carriages:** `create::api` contraption support, PR9 (not written yet), plus PR10's train
  carriages.
- **Reading the live railway instead of Create's saved one:** `create::api::trains` exists only on the unmerged
  `create-sunrise-railway` branch (`docs/create-addon-api-railway-reads.md`), so this port still decodes the
  `create:railway` attachment and its times can lag by up to Create's save interval (100 ticks).
- **Train category filters:** categories are a schedule-instruction feature, so they wait on the PR10 step above.
- **The external web API** (a local web server for map mods): left out on purpose, not blocked: serving HTTP from a game mod is out of scope for these ports.

Messages are translatable keys (`createrailwaysnavigator.sunrise.*`) in
`assets/createrailwaysnavigator/lang/en_us.json`, beside the jar's own `gui.createrailwaysnavigator.*` keys.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
