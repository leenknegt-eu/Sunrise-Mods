//! Connectors and relays: how they are placed (`AbstractConnectorBlock.getStateForPlacement`),
//! what goggles show of them, and their wires when a contraption carries them.

use crate::engine::WireKind;
use crate::figures::{short, styled, translate};
use mod_api::{
    BlockPart, BlockState, BlockUpdateFlags, Compound, Direction, ENERGY, EnergyHandler, Host,
    HostBlockStates, HostTransaction, LevelHost, LevelRef, LevelSide, PlacementSource, Registrar, ServerHost,
    SetPlacedByEvent, StateForPlacementEvent, Tag, Text,
};
use std::collections::{BTreeMap, HashMap};

pub const CONNECTORS: [&str; 3] = [
    "createaddition:connector",
    "createaddition:large_connector",
    "createaddition:small_light_connector",
];
pub const RELAY: &str = "createaddition:redstone_relay";
/// The FE its wire network moves in a tick, in a connector's client data.
pub const FLOW: &str = "GoggleFlow";

/// Registered before the shared placement part, whose answer would turn them to the player.
pub fn register(r: &mut dyn Registrar) {
    for id in CONNECTORS.into_iter().chain([RELAY, crate::tesla::BLOCK]) {
        let block = r.block_key(id);
        r.block_part(block, PlacedOn);
    }
    #[cfg(not(test))]
    for id in CONNECTORS.into_iter().chain([RELAY]) {
        use create::api::goggles::{for_goggles, register_goggle_tooltip};
        if let Err(e) = register_goggle_tooltip(id, |q, lines| {
            let own = goggle_lines(q.property("mode"), q.data);
            lines.extend(own.into_iter().map(|(indent, text)| for_goggles(text, indent)));
            true
        }) {
            log::error!("{id}'s goggle lines were refused: {e}");
        }
    }
}

/// `ConnectorVariant.test`: the girder foot, for a connector on a face of Create's girder that
/// has no plate of its own.
pub fn variant(on: &str, face: Direction, has: impl Fn(&str) -> bool) -> &'static str {
    let bare = match on {
        "create:metal_girder" => !match face {
            Direction::Up => has("top"),
            Direction::Down => has("bottom"),
            Direction::East | Direction::West => has("x"),
            Direction::North | Direction::South => has("z"),
        },
        "create:metal_girder_encased_shaft" => match face {
            Direction::Up => !has("top"),
            Direction::Down => !has("bottom"),
            _ => false,
        },
        _ => false,
    };
    if bare { "girder" } else { "default" }
}

/// `ConnectorMode.test`, from what the energy block a connector is put on gives and takes.
pub fn mode_for(gives: bool, takes: bool) -> &'static str {
    match (gives, takes) {
        (true, _) => "pull",
        (_, true) => "push",
        _ => "none",
    }
}

/// `getStateForPlacement` of a connector (facing the block it is put on), the Tesla Coil (that,
/// or away from it when sneaking) and the relay (along the wall it is put on, else across the
/// look), for a click on `face`.
pub fn placed(
    block: &str,
    face: Direction,
    yaw: f32,
    sneaking: bool,
) -> Vec<(&'static str, &'static str)> {
    let name = crate::create_kinetics::direction_name;
    let into = crate::create_kinetics::opposite(face);
    if block != RELAY {
        let away = sneaking && block == crate::tesla::BLOCK;
        return vec![("facing", name(if away { face } else { into }))];
    }
    if !matches!(face, Direction::Up | Direction::Down) {
        return vec![("facing", name(into)), ("vertical", "true")];
    }
    // `getHorizontalDirection`, by quarter turns clockwise from south.
    let look = ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize;
    let turn = if sneaking { 3 } else { 1 };
    let facing = ["south", "west", "north", "east"][(look + turn) % 4];
    vec![("facing", facing), ("vertical", "false")]
}

struct PlacedOn;

#[mod_api::sunrise_part]
impl BlockPart for PlacedOn {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let level: &dyn LevelHost = level;
        let face = event.context.face;
        let (yaw, sneaking) = match event.context.source {
            PlacementSource::Player { yaw, sneaking, .. } => (yaw, sneaking),
            _ => (0.0, false),
        };
        let block = level.state_block(event.state)?;
        let into = crate::create_kinetics::opposite(face);
        let at = event.context.pos;
        let on = crate::engine::add([at.x, at.y, at.z], into.normal());
        let mut set = placed(block, face, yaw, sneaking);
        if CONNECTORS.contains(&block)
            && let Some(state) = level.block_state(on)
        {
            let facts = level.block_states();
            let foot = variant(level.state_block(state).unwrap_or_default(), face, |property| {
                state.property(&facts, property).ok().flatten() == Some("true")
            });
            set.push(("variant", foot));
        }
        let turned = set.into_iter().fold(event.state, |state, (property, value)| {
            level.state_with_property(state, property, value).unwrap_or(state)
        });
        Some(Some(turned))
    }

    /// The mode is set as it is placed: what the block it is on gives and takes is the server's.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let (level, pos) = (event.level, event.pos);
        if !event.state.block().id(&*host).is_some_and(|id| CONNECTORS.contains(&id)) {
            return;
        }
        let Some(facing) = facing_of(&*host, event.state) else {
            return;
        };
        let on = crate::engine::add(pos, facing.normal());
        let kind = level
            .block_state(&*host, on)
            .and_then(|state| state.block().id(&*host))
            .and_then(crate::engine::NodeKind::from_block_id);
        let (gives, takes) = match kind {
            // This mod's own, whatever they hold now (`canExtract`, `canReceive`).
            Some(kind) if kind.is_energy_buffer() => (kind.gives(), kind.max_input_fe() > 0),
            // Upstream sees another connector's store both give and take.
            Some(_) => (true, true),
            None => {
                let (supply, room) = foreign(host, level, on, facing, 1);
                (supply > 0, room > 0)
            }
        };
        let next = {
            let facts = host.block_states();
            event.state.with(&facts, "mode", mode_for(gives, takes)).ok()
        };
        if let Some(next) = next.filter(|next| *next != event.state) {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, pos, next, flags);
        }
    }
}

pub fn facing_of(host: &dyn Host, state: BlockState) -> Option<Direction> {
    let facts = host.block_states();
    state
        .property(&facts, "facing")
        .ok()
        .flatten()
        .and_then(crate::create_kinetics::parse_direction)
}

/// What another mod's energy block at `on` would give and take now, up to `most`, through the
/// face a connector facing `facing` touches.
pub fn foreign(
    host: &mut dyn ServerHost,
    level: LevelRef,
    on: [i32; 3],
    facing: Direction,
    most: u32,
) -> (u64, u64) {
    let side = crate::create_kinetics::opposite(facing);
    let Some(store) = level.capability(host, &ENERGY, on, Some(side)) else {
        return (0, 0);
    };
    // Tried and taken back: a transaction that fails changes nothing.
    let mut ask = |out: bool| {
        let mut moved = 0;
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            let done = if out {
                store.extract(host, tx, most)
            } else {
                store.insert(host, tx, most)
            };
            moved = done.unwrap_or(0);
            Err(())
        });
        u64::from(moved)
    };
    (ask(true), ask(false))
}

/// Moves `amount` FE into (+) or out of (-) the block at `on`, as [`foreign`] said it could.
pub fn move_foreign(
    host: &mut dyn ServerHost,
    level: LevelRef,
    on: [i32; 3],
    facing: Direction,
    amount: i64,
) {
    let side = crate::create_kinetics::opposite(facing);
    let Some(store) = level.capability(host, &ENERGY, on, Some(side)) else {
        return;
    };
    let fe = u32::try_from(amount.unsigned_abs()).unwrap_or(u32::MAX);
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        if amount > 0 {
            store.insert(host, tx, fe).map(|_| ()).map_err(|_| ())
        } else {
            store.extract(host, tx, fe).map(|_| ()).map_err(|_| ())
        }
    });
}

/// `addToGoggleTooltip`: a connector's mode and its network's flow; a relay's flow. Each line
/// with its indent.
pub fn goggle_lines(mode: Option<&str>, data: &Compound) -> Vec<(u8, Text)> {
    let flow = match data.get(&FLOW.into()) {
        Some(Tag::Long(fe)) => *fe,
        _ => 0,
    };
    let mut lines = Vec::new();
    if let Some(mode) = mode {
        lines.push((0, translate("createaddition.tooltip.connector.info")));
        lines.push((0, styled(translate("createaddition.tooltip.energy.mode"), "gray")));
        let key = format!("createaddition.tooltip.energy.{mode}");
        lines.push((1, styled(translate(&key), "aqua")));
    } else {
        lines.push((0, translate("createaddition.tooltip.relay.info")));
    }
    lines.push((0, styled(translate("createaddition.tooltip.energy.usage"), "gray")));
    lines.push((1, styled(Text::literal(format!("{}⚡/t", short(flow))), "aqua")));
    lines
}

/// A connector a contraption put down, with the wires its block entity kept: the way to each
/// other end, as it was when it was picked up.
pub type Landed = ([i32; 3], Vec<([i32; 3], WireKind)>);

/// The ten turns a contraption can land with (`StructureTransform`): none, or a quarter, half or
/// three quarters about one axis.
fn turned(d: [i32; 3], turn: usize) -> [i32; 3] {
    let [x, y, z] = d;
    match turn {
        0 => d,
        1 => [z, y, -x],
        2 => [-x, y, -z],
        3 => [-z, y, x],
        4 => [x, -z, y],
        5 => [x, -y, -z],
        6 => [x, z, -y],
        7 => [-y, x, z],
        8 => [-x, -y, z],
        _ => [y, -x, z],
    }
}

/// The wires to put back between connectors that landed in one tick. A wire comes back when, with
/// one of the turns a contraption lands with, both its ends stand where the other end's wire
/// points; the turn that joins most wires is tried first, then the rest for a second contraption.
/// A wire whose other end stayed behind has none, and was dropped there when it was picked up.
pub fn rejoin(landed: &[Landed]) -> Vec<([i32; 3], [i32; 3], WireKind)> {
    let mut left: BTreeMap<[i32; 3], Vec<([i32; 3], WireKind)>> = landed.iter().cloned().collect();
    let mut joined = Vec::new();
    loop {
        let pairs = |turn: usize| {
            let ends: HashMap<_, _> = left.iter().map(|(p, w)| (*p, w)).collect();
            let mut found = Vec::new();
            for (&a, wires) in &left {
                for &(way, kind) in wires {
                    let b = crate::engine::add(a, turned(way, turn));
                    let back = [-way[0], -way[1], -way[2]];
                    if a < b && ends.get(&b).is_some_and(|w| w.contains(&(back, kind))) {
                        found.push((a, b, way, kind));
                    }
                }
            }
            found
        };
        let best = (0..10).map(pairs).reduce(|best, next| {
            if next.len() > best.len() { next } else { best }
        });
        let Some(best) = best.filter(|b| !b.is_empty()) else {
            return joined;
        };
        for (a, b, way, kind) in best {
            let back = [-way[0], -way[1], -way[2]];
            for (end, way) in [(a, way), (b, back)] {
                if let Some(wires) = left.get_mut(&end) {
                    wires.retain(|w| *w != (way, kind));
                }
            }
            joined.push((a, b, kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connector_takes_from_what_gives_and_gives_to_what_only_takes() {
        assert_eq!(mode_for(true, true), "pull");
        assert_eq!(mode_for(true, false), "pull");
        assert_eq!(mode_for(false, true), "push");
        assert_eq!(mode_for(false, false), "none");
    }

    #[test]
    fn a_connector_stands_on_a_girders_bare_face_with_the_girder_foot() {
        let girder = "create:metal_girder";
        let along_x = |p: &str| p == "x";
        assert_eq!(variant(girder, Direction::East, along_x), "default");
        assert_eq!(variant(girder, Direction::North, along_x), "girder");
        assert_eq!(variant(girder, Direction::Up, along_x), "girder");
        assert_eq!(variant(girder, Direction::Up, |p| p == "top"), "default");
        let encased = "create:metal_girder_encased_shaft";
        assert_eq!(variant(encased, Direction::Down, |_| false), "girder");
        assert_eq!(variant(encased, Direction::East, |_| false), "default");
        assert_eq!(variant("minecraft:stone", Direction::Up, |_| false), "default");
    }

    #[test]
    fn wiring_is_put_on_the_face_clicked() {
        use Direction::{Down, East, North, Up};
        let coil = crate::tesla::BLOCK;
        for (block, face, yaw, sneaking, expected) in [
            (CONNECTORS[0], Up, 0.0, false, vec![("facing", "down")]),
            (CONNECTORS[1], East, 0.0, true, vec![("facing", "west")]),
            (coil, Down, 0.0, false, vec![("facing", "up")]),
            (coil, Down, 0.0, true, vec![("facing", "down")]),
            (RELAY, North, 0.0, false, vec![("facing", "south"), ("vertical", "true")]),
            // Looking north onto the floor: clockwise of it, or the other way sneaking.
            (RELAY, Up, 180.0, false, vec![("facing", "east"), ("vertical", "false")]),
            (RELAY, Up, 180.0, true, vec![("facing", "west"), ("vertical", "false")]),
        ] {
            assert_eq!(placed(block, face, yaw, sneaking), expected, "{block} {face:?}");
        }
    }

    #[test]
    fn connectors_outlines_stand_on_the_face_they_are_facing() {
        for id in ["connector", "large_connector", "small_light_connector", "connector_old", "tesla_coil"]
        {
            let file = format!(
                "{}/data/createaddition/sunrise/block/{id}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let json: mod_api::serde_json::Value =
                mod_api::serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
            for (facing, index, edge) in [
                ("down", 1, 0.0),
                ("north", 2, 0.0),
                ("west", 0, 0.0),
                ("up", 4, 1.0),
                ("south", 5, 1.0),
                ("east", 3, 1.0),
            ] {
                let shape = &json["shapes"]["values"][facing][0];
                assert_eq!(shape[index].as_f64(), Some(edge), "{id} {facing}");
            }
        }
    }

    #[test]
    fn goggles_show_a_connectors_mode_and_flow() {
        let data = Compound::from([(FLOW.into(), Tag::Long(1_000))]);
        let text = |mode| {
            goggle_lines(mode, &data).iter().map(|(_, t)| format!("{t:?}")).collect::<Vec<_>>()
        };
        let connector = text(Some("pull"));
        assert_eq!(connector.len(), 5);
        assert!(connector[2].contains("energy.pull") && connector[4].contains("1.0K⚡/t"));
        let relay = text(None);
        assert_eq!(relay.len(), 3);
        assert!(relay[0].contains("relay.info"));
        // Nothing sent yet: nothing moves that the client knows of.
        assert!(format!("{:?}", goggle_lines(None, &Compound::new())[2].1).contains("0⚡/t"));
    }

    #[test]
    fn wires_between_carried_connectors_come_back_however_the_contraption_landed() {
        use WireKind::{Copper, Gold};
        // Three connectors as they were picked up: a chain, and a wire to one that stayed.
        let before = [[0, 0, 0], [3, 1, 0], [3, 1, 5]];
        let way = |a: usize, b: usize| -> [i32; 3] {
            std::array::from_fn(|i| before[b][i] - before[a][i])
        };
        let wires = [
            vec![(way(0, 1), Copper), ([-4, 0, 0], Gold)],
            vec![(way(1, 0), Copper), (way(1, 2), Gold)],
            vec![(way(2, 1), Gold)],
        ];
        for turn in 0..10 {
            let at = |i: usize| crate::engine::add([100, 70, -20], turned(before[i], turn));
            let landed: Vec<Landed> = (0..3).map(|i| (at(i), wires[i].clone())).collect();
            let mut joined = rejoin(&landed);
            joined.sort_by_key(|w| w.2.as_str());
            let ends = |i, j| (at(i).min(at(j)), at(i).max(at(j)));
            let expected = [(ends(0, 1), Copper), (ends(1, 2), Gold)];
            let found: Vec<_> = joined.iter().map(|&(a, b, k)| ((a, b), k)).collect();
            assert_eq!(found, expected, "turn {turn}");
        }
    }

    #[test]
    fn a_wire_with_one_end_landed_is_not_put_back() {
        let landed = vec![([0, 0, 0], vec![([3, 0, 0], WireKind::Copper)]), ([3, 0, 0], vec![])];
        assert!(rejoin(&landed).is_empty());
        assert!(rejoin(&[]).is_empty());
    }
}
