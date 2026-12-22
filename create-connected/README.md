# Create: Connected for Sunrise

- **Popularity Rank:** #6 (7.70M Modrinth downloads)
- **Mod ID / Namespace:** `create_connected`
- **Modrinth:** https://modrinth.com/mod/create-connected
- **Upstream Source:** https://github.com/hlysine/create_connected
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Tried: speeds through the gearboxes, cross connector, brake, overstress clutch and shear pin; the centrifugal clutch (open at 16 RPM, engaged at 128); the wrench on the brake; the battery charging, its goggle lines, and a display link writing its charge on the dashboard. Nothing else below has been tried.

## What works

- 109 blocks and 12 items, with recipes, loot tables, shapes, and `en_us.json` translations for Sunrise messages.
- **Gearboxes and connectors:** Parallel, Six-Way and Brass Gearbox (each face with its own ratio), and the bare, andesite-encased and brass-encased Cross Connector, which pass two crossing shafts through without joining them. The vertical gearbox items line up with the shafts beside them, and a gearbox standing on its side drops its vertical item.
- **Clutches and the rest of the kinetics:** Inverted Clutch, Inverted Gearshift, Brake, Freewheel, Centrifugal and Overstress Clutch (a comparator reads the last), Shear Pin, Encased Chain Cogwheel, both Crank Wheels, and the Kinetic Bridge, which draws stress on one network and gives it to another.
- **Kinetic Battery:** charges from its network, discharges on a redstone signal, and lines up with batteries and shafts when placed. It keeps its charge when broken, and on a contraption; the item shows the charge in its model, bar and tooltip. Goggles and comparators read it, display links read it three ways (stress units, percentage, progress bar), mechanical arms can swap batteries, and so can a click with a battery in hand.
- **Linked levers and buttons:** Create's Redstone Link sits on the lever's or button's plate with its two frequency slots. The wrench on the plate takes the transmitter off again, honeycomb locks the slots and an axe unlocks them. The linked analog lever goes from 0 to 15, sends its strength a moment after the last click, and shows it in goggles. Buttons let go in time after a reload.
- **Dashboard:** a display link writes up to four lines on it. Clipboards, name tags, dyes and (glow) ink sacs work on it too, an empty hand clears it, and the wrench turns on the overlay that players seated at it see.
- **Inventory Bridge and Inventory Access Port:** the bridge joins the inventories at both ends into one, and each end has a filter slot that takes Create's list and attribute filters (`create::api::filtering::CompiledFilter`). The port passes on the one inventory it faces. A redstone signal cuts either off, and comparators read both.
- **Storage:** Fluid Vessel (8,000 mB, with goggle lines and a comparator), Creative Fluid Vessel, Item Silo (20 slots, a comparator, and it rides on contraptions as storage), Brass Chute.
- **Sequenced Pulse Generator:** runs its output, wait, loop and end instructions.
- **Copycats and fan catalysts:** copycats keep their material on contraptions; the fan catalysts work through Create's own fan catalyst tags, an empty one is filled by a click and a wrench empties it.
- **Wrench:** turns and picks up the port's blocks; any wrench registered with `create::api::wrench` works. Andesite and brass casings go on a bare cross connector.
- **Schematics:** the material list and the schematicannon charge the parts for the encased cross connectors and the 15 linked levers and buttons that need them.
- **Drawing:** goggles and stressometers read every kinetic block, overstressed ones smoke, and shafts, cogs, cranks and couplers turn.
- **Older worlds:** battery charges saved in the old per-world list are still read and written, as are bridge links and copycat materials. An access port placed before the direction fix is turned round once if only its back has an inventory, and an analog lever that was on becomes 15.

## What doesn't

- **Settings on kinetic blocks:** `create::api::settings::register_scroll_value` refuses a block with a kinetic part (`ConflictingRole`). The Centrifugal Clutch's threshold, the Freewheel Clutch's direction and the battery's turning direction are changed with a sneaking wrench instead. For the same reason they have no value box.
- **Display link options:** a `create::api::display` source has no settings, so the battery's three readings are three sources.
- **Battery:** its Threshold Switch reading needs an API for observables. Create's rule that belts need a minimum speed isn't taken into account when it discharges, since the members of a network can't be read; nor can the network be named, so batteries that share a load are matched by their equal figures.
- **Multi-block silos and vessels:** each block stands alone, so there are no boilers from vessels either.
- **Fluid vessels on contraptions** keep their fluid but can't be used while moving: `create::api` has no mounted fluid storage.
- **Behaviour upstream adds to blocks that aren't its own**, such as note blocks, jukeboxes and crafting tables on contraptions, and a display source for Create's boilers: `create::api` refuses `minecraft:` and `create:` blocks (`ReservedNamespace`).
- **Packages:** no unpacking handlers for the bridge and the access port in `create::api`.
- **Placement helpers** (the ghost block when holding a matching item) have no API.
- Arrows don't press linked wooden buttons, and the linked throttle lever stands without the base of Simulated's lever.
- The Inverted Clutch and Inverted Gearshift stay this port's own kinetic parts and don't act as Create's: they invert Create's redstone rule (the clutch passes rotation only while powered), which acting as Create's would undo.

## Licence

Manifest: `AGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
