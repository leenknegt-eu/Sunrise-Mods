# Create: Numismatics for Sunrise

- **Popularity Rank:** #35 (1.56M Modrinth downloads)
- **Mod ID / Namespace:** `numismatics`
- **Modrinth:** https://modrinth.com/mod/numismatics
- **Upstream Source:** https://github.com/Layers-of-Railways/CreateNumismatics
- **Upstream Jar:** `1.1.0+neoforge-mc1.21.1` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.7"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass; loaded in a client on 2026-12-22 together with the other ports (create-sunrise 0.2.6), where each of its blocks can be placed. Its features have not been tried in game.

## What works

- **All 55 items and 7 blocks** the mod registers: the six coins (`spur`, `bevel`, `sprocket`, `cog`, `crown`, `sun`), the 16 bank cards, 16 ID cards, 16 authorized cards, the banking guide, and `andesite_depositor`, `brass_depositor`, `bank_terminal`, `blaze_banker`, `vendor`, `creative_vendor` and `salepoint`, with upstream's stack sizes and coin rarities, in the mod's own creative tab.
- **The currency ladder**: a spur is 1, bevel 8, sprocket 16, cog 64, crown 512 and sun 4096 spurs, with upstream's conversion (and its cap-at-max form), closest-denomination, high-to-low breakdown and name lookups; and the discrete, merging and linked coin bags machines move money through.
- **Card binding** through the mod's five data components: a bank card stores its bound account UUID, an ID card the owner's UUID, an authorized card an account and sub-account UUID pair, coins a displayed count, and the salepoint item the selected target position. Right-click binds a card; sneak-right-click clears it.
- **The bank**: one account per player and per blaze banker, in spurs, with upstream's 32-bit balance and hidden overflow, deposits and deductions (including force), trust lists, sub-accounts with labels, spending limits and the three authorization modes, and the authorization checks cards use. Saved with the world (`numismatics:bank` in the world folder).
- **Commands**: `/numismatics` (and `/nm`) `pay`, `view`, `payall`, `deduct`, `deduct force` for players, and the `banker <pos>` forms for blaze bankers, at permission level 2, with the `numismatics:coin` argument.
- **Every block's server behaviour**, with its menu:
  - `andesite_depositor`: coin input from above, card slot, coin bag, redstone pulse, neighbour lock, owner, card/held-coin payment, bag auto-deposit to the account of a bank card or authorized card; menu with six coin slots and the card slot.
  - `brass_depositor`: the same, plus a per-denomination price. A front click charges the total from a card in hand or the player's coins and adds the paid coins to the bag. The menu has +/- price buttons.
  - `bank_terminal`: directional shape, opens the held card's account or the player's, six coin output slots, a coin input slot, a card-switch slot and a balance line.
  - `blaze_banker`: its own shareable account created on first use, owner, a 27-slot trust list of bound ID cards, a card-writing slot and its menu; breaking it removes the account and drops its balance. The `banker` command forms and the blaze-burner loot table work.
  - `vendor` / `creative_vendor`: nine stock slots, filter, card, coin bag, per-denomination price, SELL and BUY modes with bulk trading, automated-extraction toggle, owner, creative-vendor infinite stock and free buys, and a configuration menu with mode/extraction/price buttons. The filter slot holds a copy of the stack it is clicked with, and that count is the size of one trade. A selling vendor also takes Create's list, attribute and package filters, read by their own rules (`create::api::filter`): it then sells the first kind in stock that passes. As upstream, buying and creative vendors refuse them. A card in the vendor takes the coins into its account. Hoppers and other automation reach the stock slots only.
  - `salepoint`: the target selection through the salepoint item (click a container, then place within 16 blocks), a filter (a copy of the clicked stack; Create's filter items are refused, as upstream), a price, a coin bag with the same card deposit, a config menu (coin slots, card, filter, price buttons) and a purchase menu that charges the price and takes the filtered stack from the target.
- Every machine drops its coins and trust-list cards when it is removed.
- **The advancements**: the root, and the three hidden goals for coins bought from a vendor (`money_laundering`, `is_this_legal`, `questionable_investment`). The jar's recipe-unlock advancements are left out.
- **All 54 crafting recipes, all 7 block loot tables** and the item/block/menu declarations, converted from the jar; the jar's tags, models and lang load passively from the player's copy.

## What doesn't

Each of the nine menus and six remaining blocks, with what is missing and why:

| Content | Status | What is missing, and why |
|---|---|---|
| `andesite_depositor` menu | **Ported** | The price hover tooltip needs an ungated hover hook. |
| `brass_depositor` menu | **Partially ported** | The price is set with +/- buttons instead of Create's scroll-value sliders and value box (`SliderStylePriceBehaviour` is six numbers, and `create::api::settings` keeps one integer per block). The hover price breakdown needs an ungated hover hook. There is no ComputerCraft behaviour (ComputerCraft is a Java mod, absent in Sunrise). |
| `bank` menu | **Partially ported** | Coin withdraw/deposit, card switch, the balance line and the sub-account list button work, and admin mode is wired. The recipe-book/inventory labels and Create's VAR-INT data synchronizer for balances beyond a short are not ported (the SDK's data slots carry the balance as an `i32`). |
| `trust_list` menu | **Ported** | The 27-slot ID-card list and its screen, opened from the trust button of the depositor, brass depositor, salepoint and vendor screens; the trusted UUIDs feed each block's access check. The block's item is not drawn beside the screen, and the blaze banker keeps its own trust slots in its menu. |
| `blaze_banker` menu | **Ported** | The label text box is a mounted `TextField` (25 characters, applied on Enter and when the menu closes, as upstream's edit box); it saves the block's and the account's label. Its text colour (upstream's dark red) can't be set: the SDK's `TextField` has no text-colour option. The blaze head renderer, its particles and the goggles overlay are Create's blaze-burner client code, not ported. |
| `vendor` menu | **Partially ported** | The mode is a button, not a scroll selector. Scrolling over the filter to change its count is missing: the SDK's menu screens have no scroll callback. Hoppers can't fill a vendor whose filter is a Create filter item, because the SDK's `can_place_item` hook gets no host to read the filter's rules with; the menu can. The hover tooltip is upstream's `IHaveHoveringInformation`, shown without goggles, which `create::api::goggles` does not offer. The floating item renderer is not ported. |
| `sub_account_list` menu | **Partially ported** | Opened from the bank terminal's sub-account button: the alphabetized list, add/remove/select, authorization-type cycling, spending reset, limit +/-, the selected sub-account's 27-slot trust list, authorized-card writing and the way back to the bank menu. The new-sub-account name box and the label editor are mounted `TextField`s (25 characters; the label applies on Enter, and the name box feeds the add button), matching upstream's edit boxes except their text colour, which the SDK's `TextField` cannot set. Still missing from the screen: the triple-coin limit slider is replaced by +/- one-cog buttons, the authorization type cycles by button rather than upstream's scroll selector, and the card list pages with `<`/`>` buttons where upstream scrolls it. |
| `salepoint_config` menu | **Partially ported** | Coin slots, card, filter and price buttons work. The hover tooltip and custom overlay icon need separate hooks. |
| `salepoint_purchase` menu | **Partially ported** | The card slot, display and instant purchase work. Upstream's timed multi-step transaction with progress is one step here, and there is no progress display. |

Other gaps:

- **`salepoint` energy and fluid target states**: only item targets are ported. The energy/fluid capabilities exist in the SDK; the states' wrapping buffers and the target-control protocol are the missing work. Upstream's `SalepointTargetBehaviour` attaches to other blocks' capabilities through a Create mixin, which a mod cannot do from the SDK; this port reads the target's item container directly.
- **Depositor, salepoint and vendor hover information**: upstream implements `IHaveHoveringInformation` (shown without goggles) on these block entities, not `IHaveGoggleInformation`, and the salepoint also sets its own overlay stack (`CustomGoggleOverlayStack`). `create::api::goggles` registers only goggle-gated lines (`register_goggle_tooltip`) and has no overlay-icon hook, so registering there would hide the lines from players without goggles. No substitute was added; these overlays stay unported.
- **ComputerCraft peripherals** (bank terminal, brass depositor, salepoint, vendor): ComputerCraft is a Java mod, absent in Sunrise.
- **JEI ghost-ingredient support**: JEI is a client-side Java mod.
- **Ponder scenes**: Java scenes; their assets stay in the player's jar.
- **Config files**: the port uses upstream's defaults (starter coins all zero, cog as the reference coin) and reads no config.
- **Client rendering beyond the menus**: the blaze head, the floating item renderers and the goggles overlays are not drawn.

## Licence

Manifest: `LGPL-3.0-only`. The port's own code is under the same licence as the mod it ports; the upstream LGPL-3.0 text is in [LICENSE](LICENSE). What was converted from the jar (recipes, loot tables, declarations) keeps those terms.
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
