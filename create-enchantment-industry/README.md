# Create: Enchantment Industry for Sunrise

- **Popularity Rank:** #8 (6.49M Modrinth downloads)
- **Mod ID / Namespace:** `create_enchantment_industry`
- **Modrinth:** https://modrinth.com/mod/create-enchantment-industry
- **Upstream Source:** https://github.com/DragonsPlusMinecraft/CreateEnchantmentIndustry
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass. The mod was last loaded in a client on 2026-12-09; the machines below were rewritten after that and are loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## Older worlds

Before this version the port kept its machines in a file of its own, `machines.nbt`. Each machine still takes its entry from there the first time it runs, and entries of machines in chunks not visited yet stay saved.

- Machines that held more experience than their tank now takes keep it, and take no more until there is room.
- An Experience Hatch no longer has a tank. What it held is given out first when experience is withdrawn, and falls out as orbs when the hatch is broken.
- A Mechanical Grindstone no longer holds items or experience. What it held falls out at the grindstone.
- A printer keeps its template.
- An Experience Hatch or Lantern placed before may face the wrong way: turn it with a wrench.

## What works

- 16 blocks, the experience fluid and 14 items with recipes, loot tables and shapes. Bookshelves give enchanting power.
- **Blaze Enchanter, Classic Blaze Enchanter and Blaze Forger.** Each has a tank for experience and one for super experience (4,000 mB each), filled from below. They burn fuel given by hand or arm, enchant or forge from a template or book, and work with super enchanting after lightning or with super experience, with its curses. The enchanting level and the forging mode are set on the block. Mechanical arms can give to and take from all three.
- **Printer.** Prints onto items on a belt or depot below it from the template set on its front: enchanted books, written books, name tags, package addresses, clipboards, filters, schematics, banner patterns, and the `printing` recipes. Costs and fluids are upstream's. A comparator reads it.
- **Experience Hatch.** Moves experience between a player and the tank it is placed on: a bare hand stores, sneaking takes. The amount is set on the block.
- **Experience Lantern.** Pulls in orbs, drains players near it, holds 1,000 mB and gives light by what it holds.
- **Mechanical Grindstone and Grindstone Drain.** Hold an item to a turning grindstone to polish it, or to take off its enchantments for experience. Over a drain, two counter-turning wheels grind the items given to the drain, and the drain collects the experience.
- **Spouts** repair items with Mending from liquid experience. **Lightning** turns Experience Blocks into Super Experience Blocks.
- **Goggles** show the tanks, heat and templates of the machines. Any wrench registered with Create works on them. The schematicannon asks for the drain's parts.
- The Ender Woven Bag opens the player's ender chest, and Experience Cakes and Nuggets give experience. The Blaze Composer and the Infuser are worked by hand and are the port's own versions.

## What doesn't

- **Belts** neither feed nor empty the Classic Blaze Enchanter and the Grindstone Drain: `create::api` has no direct belt input for addon blocks. Arms, hoppers and dropped items work, as far as each block takes them.
- **A lantern or an Ender Woven Bag on a contraption** does nothing: `create::api::contraptions` has no mounted fluid storage and no mounted menus.
- **Filter slots** on the printer, the Classic Blaze Enchanter and the hatch are missing: the settings API has number and option boxes but no filter box. The printer's template is set by clicking its front instead.
- **Tank contents by pipe:** a fluid tank cannot refuse a fluid by itself, and the drain's and lantern's tanks can be reached from more sides than upstream, because an addon tank's faces do not follow the block's facing.
- **Steps of a sequenced assembly** under a printer are not run: `create::api` does not give an addon the step an item is at.
- Datapack changes to upstream's data maps (experience fuels, printing costs) are not read; upstream's own values are built in.
- The items and blaze heads inside the machines are not drawn. The hatch's setting box is not tilted.
- Experience from deployers and crushing wheels, and experience fluid that evaporates, are not ported.
- A hopper can put a whole stack into the drain; it is ground one item at a time.
- **Gem Cutter and Affix Augmentor** only work on items of Apotheosis, which is not ported. They can be placed and do nothing.
- The jar's 32 advancements are turned off.

## Licence

Manifest: `LGPL-3.0-or-later`. Upstream's licence text is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib  # plain `cargo test` also builds doctests, which need the `create` library
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
