# Create: Interiors for Sunrise

- **Popularity Rank:** #12 (5.05M Modrinth downloads)
- **Mod ID / Namespace:** `interiors`
- **Modrinth:** https://modrinth.com/mod/interiors
- **Upstream Source:** https://github.com/sudolev/CreateInteriorsMod
- **Dependency:** [`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise) (`create = "=6.0.11-0.2.2"`)
- **Pinned Sunrise SDK:** `814d486a73389a36d02a4e5b1e04e43edd13a439`
- **Status:** Functional. Run in a client on 2026-12-09 (create-sunrise `main` at `3bd85cdf`): blue dye turned a red chair blue in place, a click sat the player on it (walking then did nothing), sneaking got them off, the wrench took off an armrest, and chairs, floor chairs, kelp seats, cushions and wall-mounted tables drew with their models. Unit tests and `cargo sunrise-mod check` pass; moving seats have not been tested in game.

## What works

- 53 blocks, with recipes and loot. `seatwood_planks` is a plank (axe-mined, `#planks`) rather than wool.
- Dye recolours chairs and floor chairs in place, keeping facing, armrests and backrest. As for Create's seats, the dye is not used up; sneaking skips it. Cushions take no dye.
- Wrench: a click toggles the armrest on the clicked side of a chair (left, right, none, both); sneaking toggles the cropped backrest; a top or bottom click turns a kelp seat or wall-mounted table a quarter.
- Real sitting on chairs, floor chairs, and kelp seats via `interiors:seat` and `interiors:big_seat` entities, with any item in hand (not while sneaking). A click on a seat a player sits on does nothing; a mob's seat is taken over. Leashed mobs sit in the clicking player's place, and mobs that land or walk onto a free seat sit. Clean dismount and seat cleanup.
- Chairs, floor chairs, and kelp seats register as moving seats via Create's contraption API (#1061), using Create's standard passenger rules. Boarding, riding, and dismounting moving chairs were not checked in game.
- Accurate non-cube VoxelShapes for chairs, floor chairs, kelp seats, and wall-mounted tables.
- Fall damage is halved on chairs and cushions; cushions bounce (0.66 of the fall speed) and chairs bounce what will not sit on them or lands on a taken seat, as Create's seats do.

- Found in that run: 52 block files named a sound type (`minecraft:wool`, `minecraft:wood`) where Sunrise wants a block whose sounds to use, and the game would not load. They now name `minecraft:white_wool` and `minecraft:oak_planks`.

## What doesn't

- Interiors' `BigSeatMovementBehaviour` ejects a passenger when its tall chair moves into a solid block or bottom slab. The contraption API does not expose the seat's passenger or let an actor dismount that passenger.
- Interiors' stationary seat entities are separate from Create's. This does not transfer a passenger already sitting on an Interiors chair at assembly or unify stationary occupancy with Create's seat after landing.
- No kinetics: this mod has none, so PR1/PR2 do not apply.

## Licence

Manifest: `GPL-3.0-or-later AND MIT`. The port's own code is GPL-3.0-or-later ([the text](../LICENSE)). Upstream's licence, for what was converted from it, is in [LICENSE](LICENSE).
Textures, models, sounds and translations are read from the player's own copy of the jar.

## Validation

```sh
cargo test --lib
cargo sunrise-mod check --with /path/to/create-sunrise/create
```
