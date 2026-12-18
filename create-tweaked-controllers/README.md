# Create: Tweaked Controllers for Sunrise

- **Popularity Rank:** #38 (1.44M Modrinth downloads)
- **Mod ID / Namespace:** `create_tweaked_controllers`
- **Modrinth:** https://modrinth.com/mod/create-tweaked-controllers
- **Upstream Source:** https://github.com/getItemFromBlock/Create-Tweaked-Controllers
- **Upstream Jar:** `1.21.1-1.2.7` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.3"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. Run in a client on 2026-12-10: a lectern started being used by the player (its saved `User` and the player's `IsUsingLecternController` flag), turned back into a lectern on a sneaking click with the controller dropped, took a controller from a clicked plain lectern, swapped controllers on a sneaking click, and dropped its controller when broken; the frequency menu opened, copied a carried stack into a ghost slot without consuming it, cleared it with an empty hand, filled the first empty slot on a shift-click, and saved to the item on close.

## What works

- The `tweaked_linked_controller` item and the `tweaked_lectern_controller` block with its block entity type, in the mod's `main` creative tab, with the crafting recipe and loot table converted from the jar by `tools/upgrade-jar-data` and the axe-mineable tag.
- **The lectern controller** (`TweakedLecternControllerBlockEntity`): right-click starts using it (saved `User`, and the player's `IsUsingLecternController` persistent flag), a sneaking click turns it back into a plain lectern and drops the controller, a click with the controller on a plain lectern makes it a tweaked lectern holding one, a sneaking click with a controller swaps the two, and breaking it drops the controller. Its user is dropped when they leave range or the flag, and the flag is cleared when a player joins. Its comparator output is 15, as upstream's `getAnalogOutputSignal`.
- **The controller's data** (`TweakedLinkedControllerItem`): its 50 frequency slots (two per button or axis), read and written as upstream's `ItemContainerContents`, saved as `{slot, item}` entries. The menu edits them: 50 slots over two pages (30 buttons, then 20 axes), a click copies one of the carried stack without consuming it, an empty hand clears a slot, and a shift-click from the inventory fills the first empty slot. The menu saves to the item when it closes.
- **The menu screen**: the jar's own two background pages, the upstream slot positions, the page tabs, and Clear/Done buttons. Page 0 and the ghost-slot clicks were seen in game; the page switch and the Clear/Done clicks are exercised only by unit tests, and Clear/Done are text buttons because the port draws no Create icon atlas.
- **The button and axis packing** (`ControllerRedstoneOutput`) and the lectern's `GetButton`/`GetAxis` reads, unit-tested against Java's bit operations.
- **Create Redstone Links (server):** The Sunrise `controller_input` payload feeds 15 buttons and 10 directional/trigger axis outputs to Create's virtual transmitters, from the held controller or the player's active lectern. Releasing controls, leaving the controller or losing input for 30 ticks removes their transmitters. The `controller_bind` payload copies a nearby Create or addon Link's two frequencies to the selected control on the held item. Signal mapping and binding are unit-tested; packet delivery and wireless reception have not been checked in game.

## What doesn't

- **The controller input GUI and its key/mouse/gamepad mapping** (`TweakedLinkedControllerClientHandler`, `TweakedLinkedControllerScreen`, `TweakedControlsUtil`, `ControlProfile`, `GamepadInputs`/`JoystickInputs`, the configuration screens) are not ported. The Sunrise SDK exposes keyboard mappings and mouse input to a client mod, but no gamepad or joystick state, which is the controller's main input; the keyboard/mouse profiles and their screens are a separate client port. So nothing in game sends the `controller_input` or `controller_bind` payloads yet, and the Redstone Link output above is reachable only through them. The separate Java input packets, full-precision lectern packets and explicit stop-lectern packet are not ported.
- **ComputerCraft integration** (`TweakedLecternPeripheral`): ComputerCraft is not available on Sunrise, and Create's `AbstractComputerBehaviour` is not in `create::api`.
- **The schematic requirement** (`SpecialBlockItemRequirement`): `create::api` has no schematics API.
- **VS mass compat** (`vs_mass/masses.json`): it is data for Valkyrien Skies, which the port does not depend on.
- **The kinetic flicker mixin**: it cancels Create's client-side `KineticBlockEntity.getFlickerScore`, a rendering tweak with no server behaviour.
- The block takes `heavy_core`'s `waterlogged` property, so it can hold water; upstream's lectern cannot. Sunrise has no way to remove a template's state property.
- A controller drops only when a player breaks the lectern or it is turned back into one: Sunrise has no hook for other removals (a piston, an explosion, `/setblock`) that can spawn an item.

## Licence

Manifest: `MIT`. Upstream is MIT, so what was converted from it keeps its terms ([LICENSE](LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
