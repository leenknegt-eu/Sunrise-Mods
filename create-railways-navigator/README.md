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
- **Navigator:** search between two stations with changes (1000 ticks to change, upstream's default), up to six
  connections, two in-game days ahead. Station name suggestions; `*` matches any text.
- **Lectern:** holds the Navigator; sneak-use gives it back.
- **Advanced displays:** joined into one board (up to 16 by 16), showing a station's departures or a fixed text. The
  wrench opens the settings; dyes set the text colour and glow ink makes it glow.
- **Station clock:** hands, colour, glow, four sides, and the time above the hotbar.

## Different from upstream

- A display's station is typed in its settings. Create's port has a closed list of display link targets.
- Predictions need a measured transit time and a plain delay at the stop, as in Create; a stop that waits for
  anything else ends that train's timetable.

## Not ported

- Penalty anchor behaviour, the schedule instructions and conditions, and displays on moving trains: Create's port
  has no way for another mod to add to its navigation, schedules or carriages.
- The other display layouts, double-sided setting, background colour, copycat materials and connected textures.
- Route overlay, notifications, saved routes, station tags and train categories, delays and the web API.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
