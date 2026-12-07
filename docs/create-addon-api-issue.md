Title: An API for other mods: reading and joining Create's kinetic networks

Other mods built on create-sunrise can't call into Create: the root crate exports no `pub` items. On NeoForge, Create's
addons are written against `com.simibubi.create.api` and subclass `KineticBlockEntity` and
`GeneratingKineticBlockEntity`. Here an addon can only read the `Theory` and `Speeds` keys from a neighbouring
`create:kinetic` block entity's data, and no addon block can drive a shaft or put stress on a network.

In [Sunrise-Mods](https://github.com/leenknegt-eu/Sunrise-Mods), where we port Create addons, this is the most common
reason a block does nothing. It blocks 9 of our 25 ports, among them Crafts & Additions, New Age, Diesel Generators
and Encased.

## Proposal

A `create::api` module in the root crate. It is for mods that declare `create` under `[dependencies]`, and it needs no
change to Sunrise. The rules it follows:

- Each item names the Create method it ports.
- It takes and returns only `mod_api` types and its own, never `create_engine`'s, so the engine stays free to change.
- Rules stay in the engine, and the glue reaches the SDK only through `crate::platform`.

We'd send it as two small PRs:

1. **Reads.** `speed`, `theoretical_speed`, `face_speed` and `stress` on the server, plus `client::speed` and the
   others on a client (`KineticBlockEntity.getSpeed`, `getTheoreticalSpeed`, `isOverStressed`).
   - A read made from inside one of Create's own writes answers `None` instead of panicking.
   - It also adds `api::VERSION`.
2. **Other mods' blocks as kinetic parts.**
   - `register_part(r, block, block_entity_type, fn(&PartQuery) -> Option<KineticPart>)` says what each state of
     the block is to Create: its shaft faces, its cog, how it passes rotation on, its generated speed, its capacity
     and its impact. This covers `IRotate`, `GeneratingKineticBlockEntity` and `BlockStressValues`.
   - `refresh` covers a change with no new block state, such as a motor's speed setting.
   - In the engine it adds one method, `CreateWorld::set_addon_part`, which also puts the part in the level's walk of
     block entities. The solver treats an addon part like any of Create's own.

Both are drafted on `main` (`0df36eb`, 6.0.11-0.2.0). They pass `cargo sunrise-mod check`, fmt, clippy and the glue
and engine tests. Each was also run in game with a probe mod, on a dedicated server of Dev `814d486`. In those runs,
an addon motor turned Create's shafts and a gearbox, changed speed with `refresh`, stopped them when removed, and came
back from a saved world.

Those two only cover rotation. These are the other gaps our ports hit, which we'd send later in the same pattern if
you want them:

- **Kinetics on the client:** another mod's part drawn turning in step with Create's, and Create's goggle lines on
  it. Every kinetic addon.
- **Blocks that act as one of Create's** (encased shafts, gearboxes and machines, copycat cogs, chairs as seats).
  Encased, Copycats+, Interiors, Extended Cogwheels.
- **Stress values as data,** for addons with no code of their own.
- **Fan processing types.** Dragons Plus, Dreams & Desires.
- **Feeding a blaze burner from another mod's block, and boiler heaters with heat levels of their own.** Crafts &
  Additions, Liquid Fuel. Fuel items and passive heaters already work through Create's tags.
- **Display link sources and targets.** Railways Navigator.
- **Other mods' blocks on moving contraptions:** movement and interaction behaviours, and which faces a block hangs
  from. Interiors, Bells & Whistles, Power Loader, Tweaked Controllers. Whether a block moves, and carried
  containers, already go by Create's tags.
- **Trains:** railway reads, schedule instructions and conditions, edge points, bogeys, track materials. Railways
  Navigator, Steam 'n' Rails, Blocks & Bogies.

We haven't yet checked the 25 addons we've only scaffolded, so they may add to this list. Fluids and items aren't on
it: Create's pumps reach other mods' fluid handlers since #735, and funnels, chutes and arms already use Sunrise's
item storage.

## Questions for you

1. Do you want a public API in this repo at all, and under these rules?
2. In the second PR, Create writes its own keys (`Speeds`, `Theory`, the kinetic state) into the addon block
   entity's data, as it does for its own block entities. The other option is Create's per-column attachment. Which
   do you prefer?
3. **Versioning.** Addons pin `create = "=6.0.11-x.y.z"`. Is `api::VERSION`, raised only when a change breaks a
   caller, enough, or would you rather handle it some other way?
4. Is one PR per phase the right size, and should we wait for one to merge before opening the next?

AI tools helped draft this proposal and the code. I've read both PRs. Each PR's description lists what was tried in game and what wasn't.
