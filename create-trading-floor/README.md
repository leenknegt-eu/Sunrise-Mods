# Create: Trading Floor for Sunrise

- **Popularity Rank:** #30 (1.83M Modrinth downloads)
- **Mod ID / Namespace:** `trading_floor`
- **Modrinth:** https://modrinth.com/mod/create-trading-floor
- **Upstream Source:** https://github.com/cakeGit/Create-Trading-Floor
- **Upstream Jar:** `3.0.16` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; **not yet run in game**.

## What works

- The `trading_depot` block and its block entity, with a 10-slot item handler: slot 0 is the input, slots 1-8 the results, and an internal slot 9 the trade filter. Hoppers, Create's funnels, chutes and mechanical arms reach it through the standard item capability; only the input accepts inserts and only the results may be pulled.
- Right-clicking with an item puts it in the input and gives back what was there; an empty hand takes the results, else the input. Dropped items landing on the depot go into it, and a wrench turns it (a sneaking wrench picks it up).
- Automatic trading, upstream's core: during villagers' work hours, the villager that claimed the workstation behind the depot as its job site trades with it, up to 4 trades per work cycle. The depot's input pays the first cost, other depots attached to the same workstation pay the second, the results collect in the outputs, and the villager is paid its experience. It celebrates with a happy-villager puff and a yes.
- The trade filter: sneak-click with an item sets it, sneak-click with an empty hand clears it. A filter limits which offer results a depot accepts, and which depots share contents.
- The three advancements (`money_money_money`, `drop_shipper`, `happy_jeff`), awarded to the player who placed the depot.
- The depot item in Create's base creative tab, right after Create's depot, plus its crafting recipe, loot table and axe/pickaxe mineable tags.
- A client display of the input on the depot's tray and the results beside it.
- **Goggles information** (`create::api::goggles::register_goggle_tooltip`, upstream `TradingDepotBlockEntity.addToGoggleTooltip`): Create's goggles overlay shows the depot's input and results, its last trade and count, and how many other depots share the workstation, with upstream's indents and colours. The last trade is now in the client update tag, which is sent when a trade completes. Not checked in game: the overlay layout and live updates.

## What doesn't

- Upstream's server config: the port uses its defaults (4 trades per work, villager experience on, no experience nuggets).
- Belts treat only Create's own depot specially, so a belt does not hand items to this one (hoppers, funnels, chutes and arms reach it through the item capability). `acts_as` now covers `create:depot` (#999), but adopting it means moving this depot onto Create's nine-slot depot (its state needs `open` and six `facing` values), moving the filter out of item slot 9, and reconciling Create's landing, click, motion and renderer with the port's trade tick. Not done: the trade behaviour works today, and the merge has not been verified in game.
- Create display-link sources for trades completed and trade products total: display link targets wait on `create::api` PR8.
- Ponder scenes: upstream's are Java scenes, and their assets stay in the player's jar.
- JEI's virtual "potential villager trade" recipes.
- Villager level-ups from depot trades: the experience is added, but the new trades a level-up rolls come from the villager's own trading.
- Work detection is by proximity, profession and the claimed job site, not by vanilla's `WorkAtPoi` running: a villager standing near its workstation during work hours trades. The depot also needs offers already rolled (a villager that has neither traded nor restocked has none to read).
- Filter items' attribute matching (Create's `FilterItem`, such as an enchantment filter) is not read: a filter matches by item. The filter is also set by sneak-clicking, not through Create's value box.
- The drawn stacks can lag behind live changes, as the client's copy of the block entity is updated when the chunk or block data is sent.
- True client-side prediction of the depot's slots: the SDK's `ClientHost` allows reads and local effects, not authoritative writes, and upstream's client `useItemOn` also only answers `SUCCESS` (the swing). The port mirrors that answer; the slots arrive with the server's block entity update.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream is MIT: what was converted from it keeps its terms ([LICENSE](LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
