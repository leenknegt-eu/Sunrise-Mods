# Create: Bits 'n' Bobs for Sunrise

- **Popularity Rank:** #26 (2.30M Modrinth downloads)
- **Mod ID / Namespace:** `bits_n_bobs`
- **Modrinth:** https://modrinth.com/mod/create-bits-n-bobs
- **Upstream Source:** https://github.com/Industrialists-Of-Create/Create-Bits-n-Bobs
- **Upstream Jar:** `2.3.5` (neoforge), referenced by `[[jar]]` in [`sunrise-mod.toml`](sunrise-mod.toml)
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.6"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Partial. Unit tests and `cargo sunrise-mod check` pass, the package builds
  (`cargo sunrise-mod build`) and it has been run in a Sunrise client: the world opens, the
  blocks place with their states, recipes unlock and loot rolls, chairs dye and sit (mount and
  dismount), lights switch, nixie displays orient, connect, keep their block-entity data and
  dye as a connected line, and a flanged cogwheel turns off a motor. It has not been played
  through. Newer than that client run, and covered by unit tests only: the truss pipe, the
  weathered girders and bracket, the chain pulley, the encased extension poles, casings and
  wrench clicks, nixie text and display links, leashed mobs, chairs on contraptions and the
  schematicannon costs.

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
  Create's per-mob seat offsets for the rider's type), a leashed mob taking a free chair before
  the player who holds it, riding a contraption (`register_seat`), the `Entity Name` display
  source (whoever sits there), dye recolouring without using the dye,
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
  block, keeping each one's data. Clicking the end of a display with another of its kind
  extends it.
- **Nixie text:** a display shows text from a name tag, a clipboard (its first two entries) or
  Create's display link, which sees the rows and characters from the linked block to the right
  end. The wrench steps a block through its layouts (one character, two, or three by two on a
  board). The text is saved and synced under upstream's keys. It is drawn in the game's own font,
  in the display's colour: upstream's wider nixie glyphs are not drawn.
- **Industrial grating panel:** clicking a panel with another extends its line toward the
  click, and the item is spent (not in creative).
- **Kinetic blocks acting as Create's** (`create::api::blocks::acts_as`, #818): 17 blocks keep
  full Create kinetic behaviour, stress, wrench rules, goggles and contraption handling -
  2 encased shafts, 14 cogwheels (6 encased small, 6 encased large, 2 bare flanged) and the
  truss shaft (which acts as Create's encased shaft, as its casing is a truss). The bare
  flanged cogwheels also carry Create's `waterlogged` state, which Create's cogwheel requires
  and upstream's block lacks.
- **Industrial truss pipe acting as Create's glass fluid pipe** (`create::api::blocks::acts_as`,
  #949): upstream's `TrussFluidPipeBlock` extends Create's `AxisPipeBlock`, the straight pipe
  superclass of `GlassFluidPipeBlock`, so the port's `bits_n_bobs:industrial_truss_pipe` acts
  as `create:glass_fluid_pipe` under its own block entity type (`industrial_truss_pipe`). Its
  state gains Create's `alt` boolean property (default `false`) beside the template's `axis`
  and the declared `waterlogged`, so its states satisfy Create's state-property check; Create
  then gives it its fluid transport, flows, rim attachments and wrench rules. Not checked in
  game yet.
- **Weathered girders and bracket** (`register_girder`, `register_bracket`): the girder joins
  its neighbours as Create's does, takes a shaft, and the wrench works on both. The bracket goes
  on Create's shafts, cogwheels and pipes.
- **Chain pulley** (`register_rope_pulley`): works as Create's rope pulley, with the mod's own
  chain and magnet. Sneaking with the wrench turns it back into the rope pulley.
- **Encased piston extension poles** (`register_encased_pole`): part of a mechanical piston while
  the sleeve is filled. An empty sleeve takes an extension pole.
- **Casings and the wrench:** the andesite, brass, industrial iron and weathered iron casings and
  the truss go on Create's shafts, cogwheels, pipes and extension poles and on the flanged
  cogwheels, and nothing is used up, as upstream. Sneaking with the wrench takes the casing off
  again (an encased flanged cogwheel leaves the flanged one). Any wrench registered with
  `create-sunrise` works on this mod's blocks, not only Create's.
- **Schematicannon costs** (`register_item_requirement`): an encased block costs what is inside
  it, and the encased girder shaft a shaft and a girder.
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
  `create::api` doesn't expose; the carriage needs its own contraption drive. The
  flanged and encased flanged cogwheels still work as ordinary cogwheels, but no chain attaches.
  `create::api`'s `Chain` (#832) is the chain of Create's `ChainDriveBlock` (encased chain drives
  and adjustable chain gearshifts); this mod adds no such block, so there is nothing here for it
  to join. The flanged cogwheels also mesh with each other as ordinary cogwheels do: upstream's
  rules that flanged cogwheels never mesh with each other, and large flanged never with large,
  depend on both blocks, not on one part's faces, so `Rotation::faces` doesn't express them.
- **Flywheel bearing:** needs contraption assembly and a servo bearing drive (PR9b).
  Left declared and inert.
- **Gigantic cogwheel and its satellite:** both blocks are declared, and the cogwheel's centre
  turns as a kinetic shaft on its `axis` (shaft ends on the two faces along it, as
  `GiganticCogwheelBlock.hasShaftTowards`). The 3x3 multiblock placement, its 5:1 drive of small
  cogwheels three blocks away and the material-application block entity are unported. The 5:1
  drive (PR2b, #1039) is blocked: in upstream's jar (`GiganticCogwheelBlockEntity.addPropagationLocations`,
  `isCustomConnection`, `isValidDiff`) the other end is any of Create's own small cogwheels
  (`ICogWheel`, not large) three blocks away, perpendicular to the axis. `KineticPart::with_propagation`
  connects only when both ends declare the same channel with reciprocal ratios, and an addon cannot
  add a declaration to Create's `create:cogwheel` (no one-sided link to a stock block). The satellite
  (`GiganticCogwheelSatelliteBlock`, a plain `DirectionalBlock` pointing at the centre) is not
  kinetic, so a 5:1 link between the centre and its satellites would not be upstream's behaviour and
  was not added. Neither block was changed or checked in game.
- **Cogwheel chain carriage** (and `cogwheel_chain_carriage`'s moving behaviours): PR9a (#1061)
  registers actors and interactions on contraptions that are already moving. Upstream's
  `CogwheelChainCarriageMovementBehaviour` is empty and `CogwheelChainCarriageMovingInteraction` acts
  only on its own `CogwheelChainCarriageContraptionEntity` (queueing disassembly), which needs
  assembly and a drive along the custom chain (PR9b). Registering them now would do nothing, so they
  were not. Left declared and inert; no in-game checks.
- **Upstream's nixie glyphs:** its own glyph atlas and glow are drawn by a custom font renderer,
  and `create::api` and the SDK draw text in the game's font only. Text components with
  selectors or scores are not resolved.
- **The painted nixie displays' schematicannon cost:** upstream gives them none and they have no
  item, so the cannon skips them there too.
- **Headlamp multi-placement:** several lamps (each dyed) in one block, with a dynamic shape and
  a ComputerCraft peripheral. The block has the shared light behaviour, not the block entity.
- **Throttle lever drag:** the drag screen and its packet are unported, so `power` stays 0 and
  the lever emits no redstone. The block and its properties are declared.
- **Dyeable pipes and tanks:** upstream adds no blocks for this; it mixes dyeing behaviour
  into Create's own `create:fluid_pipe`, `glass_fluid_pipe`, `encased_fluid_pipe`,
  `smart_fluid_pipe`, `fluid_tank` and `item_vault` (and, optionally, Create: Connected's
  vessel/silo and Create Vibrant Vaults' vaults) and recolours their models through Azimuth.
  `create::api::blocks::acts_as` only aliases a mod's own block to one of Create's, so it
  cannot attach dyeing to Create's blocks, and this port has no dyeable pipe or tank block of
  its own to adopt. Unported.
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
