# Create: Bits 'n' Bobs for Sunrise

- **Popularity Rank:** #26 (2.30M Modrinth downloads)
- **Mod ID / Namespace:** `bits_n_bobs`
- **Modrinth:** https://modrinth.com/mod/create-bits-n-bobs
- **Upstream Source:** https://github.com/Industrialists-Of-Create/Create-Bits-n-Bobs
- **Upstream Jar:** `2.3.5` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.0"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass, the package builds
  (`cargo sunrise-mod build`) and it has been run in a Sunrise client: the world opens, the
  blocks place with their states, recipes unlock and loot rolls, chairs dye and sit (mount and
  dismount), lights switch, nixie displays orient, connect, keep their block-entity data and
  dye as a connected line, and a flanged cogwheel turns off a motor. It has not been played
  through.

## What works

- **All 148 blocks** are declared with their upstream state properties, hardness/sounds and
  items (with upstream's outlines where they are defined: `BnbShapes` for the lights, nixie displays,
  throttle lever, truss, flanged and gigantic cogwheels and grating panel; the chairs' half-block
  seat): 14 stone-type tile families (block, slab,
  stairs, wall each), 16 dyed chairs, 17 nixie boards and 17 large nixie tubes, the lightbulb,
  brass lamp and headlamp, industrial grating and grating panel, the truss, truss shaft and truss
  pipe, the encased piston poles, encased shafts and encased (large) cogwheels, the small/large
  flanged cogwheels, the gigantic cogwheel and its satellite, the flywheel bearing, the chain
  pulley family, the cogwheel chain carriage, the throttle lever, the struts, the weathered girder
  family and the weathered metal bracket. 110 block items plus the `test_rope` item.
- **Chairs (16):** sitting (a player or a mob, with the seat entity saved and reclaimed and
  Create's per-mob seat offsets for the rider's type), dye recolouring without using the dye,
  the wrench flipping the back flat, and the arm, corner, back-flat and inverted-corner states
  calculated from the neighbours exactly as `ChairBlock.calculateShape` does. Half-block fall
  distance and the bounce-off when a seat is taken or the entity can't sit (a shulker, a
  player). Clicks are answered `SUCCESS` on the client without changing anything, as
  upstream's `useItemOn`/`useWithoutItem` do, so the client predicts nothing and is not
  corrected later.
- **Lights (lightbulb, brass lamp, headlamp):** redstone `power` (a rising signal applied at
  once, a falling one after the 4-tick delay), the empty-hand `forced_on` toggle with the lever
  click, the lightbulb's cage toggled by the wrench, and light emission (`forced_on` 15, else
  `power`).
- **Nixie displays (34):** placement faces the clicked surface and turns the glyphs toward the
  player (`facing`/`orientation`), a board's `left`/`right`/`top`/`bottom` say whether the
  neighbour is a board (or a tube, for tubes) of the same facing and orientation, and each
  display has a block entity keeping `CustomTextIndex`/`CurrentDisplayOption` in its saved
  payload and syncing them. Dyeing walks the connected display (upstream's
  `walkNixies`/`applyToEachElementOfThisStructure`, at most 100 blocks) and recolours every
  block, keeping each one's data. No text is shown.
- **Industrial grating panel:** clicking a panel with another extends its line toward the
  click, and the item is spent (not in creative).
- **Kinetic blocks acting as Create's** (`create::api::blocks::acts_as`, #818): 17 blocks keep
  full Create kinetic behaviour, stress, wrench rules, goggles and contraption handling -
  2 encased shafts, 14 cogwheels (6 encased small, 6 encased large, 2 bare flanged) and the
  truss shaft (which acts as Create's encased shaft, as its casing is a truss). The bare
  flanged cogwheels also carry Create's `waterlogged` state, which Create's cogwheel requires
  and upstream's block lacks.
- **Data converted from the jar:** every recipe (177: 51 shaped, 50 shapeless, 72 stonecutting,
  3 Create splashing, 1 Create item application), every block loot table (148), and the jar's
  tags, loaded from the jar itself. 14 recipes that upstream puts in `create:` are re-shipped as
  `bits_n_bobs:create/...` with a recipe filter, as `create-sunrise` does.
- **Two creative tabs**, `bits_n_bobs:base` and `bits_n_bobs:deco`, with the jar's own lang keys
  (`tab.bits_n_bobs.base`, `tab.bits_n_bobs.deco`), holding what upstream shows: every block
  item but the encased ones, the red chair only (the other dyed chairs are search-only upstream),
  and the palette tiles in the second tab. The entries are sorted rather than in upstream's
  registration order, and search-only entries are not expressible in a tab file.

## What doesn't

- **Cogwheel chain drives** - the mod's centrepiece: forming and editing chain drives, riding
  them, the moving carriage and the chain rendering. Upstream's chain code is built on
  **Azimuth**'s `SuperBlockEntityBehaviour` framework and Create's chain-drive internals, which
  `create::api` doesn't expose; the carriage is a contraption (`create::api` PR9a/PR9b). The
  flanged and encased flanged cogwheels still work as ordinary cogwheels, but no chain attaches.
  `create::api`'s `Chain` (#832) is the chain of Create's `ChainDriveBlock` (encased chain drives
  and adjustable chain gearshifts); this mod adds no such block, so there is nothing here for it
  to join. The flanged cogwheels also mesh with each other as ordinary cogwheels do: upstream's
  rules that flanged cogwheels never mesh with each other, and large flanged never with large,
  depend on both blocks, not on one part's faces, so `Rotation::faces` doesn't express them.
- **Chain pulley, chain rope, chain pulley magnet:** Create's pulley (rope and magnet) machinery
  is not in `create::api`. The blocks are declared and inert.
- **Flywheel bearing:** a bearing turning a contraption; contraption APIs wait on `create::api`
  PR9a/PR9b. Declared and inert.
- **Gigantic cogwheel and its satellite:** both blocks are declared, and the cogwheel's centre
  turns as a kinetic shaft on its `axis` (shaft ends on the two faces along it, as
  `GiganticCogwheelBlock.hasShaftTowards`). The 3x3 multiblock placement, its 5:1 drive of small
  cogwheels three blocks away and the material-application block entity are unported. The 5:1
  drive is a custom connection between blocks that are not neighbours
  (`GiganticCogwheelBlockEntity.propagateRotationTo` + `addPropagationLocations`): #832's
  `Rotation::faces` covers per-face shaft ratios, and `create::api` still does not expose extra
  propagation links.
- **Cogwheel chain carriage:** a contraption entity; `create::api` PR9a. Declared and inert.
- **Nixie board and large nixie tube text:** upstream's text is a Create `DynamicComponent`
  (no SDK counterpart), drawn through a custom glyph-atlas renderer, and fed by display links
  (`create::api` PR8). The block entity keeps the display option and text index, but there is
  no text to show; the jar's static models draw.
- **Headlamp multi-placement:** several lamps (each dyed) in one block, with a dynamic shape and
  a ComputerCraft peripheral. The block has the shared light behaviour, not the block entity.
- **Throttle lever drag:** the drag screen and its packet are unported, so `power` stays 0 and
  the lever emits no redstone. The block and its properties are declared.
- **Dyeable pipes and tanks:** need Create's fluid pipe/tank internals (`create::api` PR4a's
  machine family) and Azimuth's model helpers.
- **Industrial truss pipe:** needs Create's fluid pipe internals.
- **Encased piston extension poles:** need Create's piston extension pole internals (`acts_as`
  doesn't cover them). Declared, with their `facing`/`empty` states.
- **Weathered girder family** (`weathered_metal_girder`, `weathered_metal_girder_encased_shaft`,
  `weathered_metal_bracket`): they extend Create's `GirderBlock`/`GirderEncasedShaftBlock`/
  `BracketBlock`, whose connecting behaviour `create::api` does not expose to addons. Declared
  and inert.
- **Struts** (`girder_strut`, `cable_girder_strut`, `weathered_girder_strut`): upstream builds
  them on the **Struts** mod, which is not ported. Declared and inert.
- **Advancements:** all 145 are recipe-unlock advancements plus one (`dye_fluid_component`)
  that needs a custom criterion trigger; none are ported (the data tool blocks advancements,
  as `create-sunrise` does).
- **`ponderous_planes` world preset / ponderflat generator and editor:** dev tools and worldgen,
  not ported.
- **`/bnb` commands**: not ported.
- **Common and server config:** not ported. Every feature is enabled (as in a dev environment);
  upstream's default config has several features off.
- **Ponder scenes, JEI category, ComputerCraft peripheral:** Java-only integrations, not ported.
- **Compat with other Create addons** (Create Encased, Design n' Decor, Create: Connected, TFMG)
  and the cogwheel-material remapping system: not ported.
- **Leashed mobs on chairs** (`SeatBlock.getLeashed`) and chairs on contraptions
  (`create::api` PR9a): not ported.

## Known asset gaps

- The jar's chain model asks for `minecraft:block/chain`, which 26.3 renamed to
  `minecraft:block/iron_chain`, so the chain-backed models draw a missing texture. The jar's
  assets are the player's and are not edited by this port.

## Licence

Manifest: MIT. Upstream is MIT: the port's converted data keeps its terms
([LICENSE](LICENSE)). The port's own Rust code is GPL-3.0-or-later, like the rest of this
repository ([the text](../LICENSE)).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo sunrise-mod build --with /path/to/create-sunrise/create
```

The client run used the repository's `tools/run-in-client.sh` and drove the game with
`sunrise-ctl` (setblock/give/interact/data get).
