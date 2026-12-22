//! Redstone blocks for Create: Design n' Decor:
//! - `dndecor:stepped_lever` (15-step analog lever, click up / sneak-click down)
//! - `dndecor:breaker_switch` (0 / 15 redstone toggle switch)
//! - All 8 `*_lamp` and 8 `*_frontlight` blocks (rising-edge toggle on redstone power)

use crate::engine::{
    dir_offset, face_attached_placement, lamp_power_transition, stepped_lever_next,
    stepped_lever_pitch, switch_connected_dir, switch_signal,
};
#[cfg(not(test))]
use mod_api::Text;
use mod_api::{
    BlockEntityPart, BlockEntityUpdateTagEvent, BlockPart, BlockSignalEvent, BlockState,
    BlockUpdateFlags, Compound, Direction, HostBlockStates, HostSide, InteractionResult,
    IsSignalSourceEvent, LevelHost, LevelSide, LevelWriteHost, NeighborChangedEvent,
    NeighbourUpdate, OnPlaceEvent, PlacementSource, Registrar, SoundSource, StateForPlacementEvent,
    Tag, UseWithoutItemEvent,
};

const LAMP_SUFFIXES: [&str; 8] = [
    "andesite",
    "brass",
    "copper",
    "gold",
    "industrial",
    "iron",
    "netherite",
    "zinc",
];

pub fn register(r: &mut dyn Registrar) {
    let stepped_be = r
        .block_entity_type("stepped_lever")
        .blocks(&["dndecor:stepped_lever"])
        .build();
    let breaker_be = r
        .block_entity_type("breaker_switch")
        .blocks(&["dndecor:breaker_switch"])
        .build();
    let _ = r.block_entity_part(&stepped_be, SwitchPart { analog: true });
    let _ = r.block_entity_part(&breaker_be, SwitchPart { analog: false });

    #[cfg(not(test))]
    {
        let _ = create::api::goggles::register_goggle_tooltip(
            "dndecor:stepped_lever",
            |query, lines| {
                let power = switch_power_from_nbt(query.data, true);
                lines.push(create::api::goggles::for_goggles(
                    Text::translate(
                        "create.tooltip.analogStrength",
                        vec![Text::literal(power.to_string())],
                    ),
                    0,
                ));
                true
            },
        );
        let _ = create::api::goggles::register_goggle_tooltip(
            "dndecor:breaker_switch",
            |query, lines| {
                let power = switch_power_from_nbt(query.data, false);
                lines.push(create::api::goggles::for_goggles(
                    Text::translate(
                        "create.tooltip.analogStrength",
                        vec![Text::literal(power.to_string())],
                    ),
                    0,
                ));
                true
            },
        );
    }

    for mat in LAMP_SUFFIXES {
        let lk = r.block_key(&format!("dndecor:{mat}_lamp"));
        r.block_part(lk, LampPart);
        let fk = r.block_key(&format!("dndecor:{mat}_frontlight"));
        r.block_part(fk, LampPart);
    }
}

struct SwitchPart {
    analog: bool,
}

#[mod_api::sunrise_part]
impl BlockPart for SwitchPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let yaw = match event.context.source {
            PlacementSource::Player { yaw, .. } => yaw,
            _ => 180.0,
        };
        let (face, facing) = face_attached_placement(dir_name(event.context.face), yaw);
        let placed = level
            .state_with_property(event.state, "face", face)
            .and_then(|s| level.state_with_property(s, "facing", facing))?;
        Some(Some(placed))
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let power = read_switch_power(level, [event.pos.x, event.pos.y, event.pos.z], self.analog);
        if power <= 0 {
            return;
        }
        let m = level.block_states();
        let face = event.state.property(&m, "face").ok().flatten().unwrap_or("wall");
        let facing = event
            .state
            .property(&m, "facing")
            .ok()
            .flatten()
            .unwrap_or("north");
        // `event.face` touches the reader, so `opposite` points from reader toward switch.
        let side = dir_name(opposite_dir(event.face));
        let sig = switch_signal(power, face, facing, side, event.direct);
        if sig > 0 {
            event.signal = sig;
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let be = host.block_entity(level, click.pos)?;

        let data = be.data(&*host).unwrap_or_default();
        let cur = if self.analog {
            nbt_int(&data, "Power").unwrap_or(0).clamp(0, 15)
        } else if nbt_int(&data, "Powered").unwrap_or(0) != 0 {
            15
        } else {
            0
        };

        let next_power = if self.analog {
            stepped_lever_next(cur, sneaking)
        } else if cur > 0 {
            0
        } else {
            15
        };

        let tag = if self.analog {
            Compound::from([("Power".into(), Tag::Int(next_power))])
        } else {
            Compound::from([("Powered".into(), Tag::Byte(i8::from(next_power > 0)))])
        };
        let _ = be.merge_data(host, tag);
        let _ = be.sync(host);

        let (face, facing) = {
            let m = host.block_states();
            (
                event
                    .state
                    .property(&m, "face")
                    .ok()
                    .flatten()
                    .unwrap_or("wall")
                    .to_owned(),
                event
                    .state
                    .property(&m, "facing")
                    .ok()
                    .flatten()
                    .unwrap_or("north")
                    .to_owned(),
            )
        };
        let _ = level.update_neighbors(host, click.pos, event.state, NeighbourUpdate::Neighbours);
        let offset = dir_offset(switch_connected_dir(&face, &facing));
        let attached = [
            click.pos[0] - offset[0],
            click.pos[1] - offset[1],
            click.pos[2] - offset[2],
        ];
        let _ = level.update_neighbors(host, attached, event.state, NeighbourUpdate::Neighbours);

        let pitch = if self.analog {
            stepped_lever_pitch(next_power)
        } else if next_power > 0 {
            0.6
        } else {
            0.5
        };
        level.play_sound(
            host,
            "minecraft:block.lever.click",
            [
                f64::from(click.pos[0]) + 0.5,
                f64::from(click.pos[1]) + 0.5,
                f64::from(click.pos[2]) + 0.5,
            ],
            SoundSource::Blocks,
            0.3,
            pitch,
            None,
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SwitchPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let key = if self.analog { "Power" } else { "Powered" };
        let value = event.entity.nbt().get(&key.into())?.clone();
        Some(Compound::from([(key.into(), value)]))
    }
}

fn switch_power_from_nbt(data: &Compound, analog: bool) -> i32 {
    if analog {
        nbt_int(data, "Power").unwrap_or(0).clamp(0, 15)
    } else if nbt_int(data, "Powered").unwrap_or(0) != 0 {
        15
    } else {
        0
    }
}

fn read_switch_power(level: &dyn LevelHost, pos: [i32; 3], analog: bool) -> i32 {
    let Some(be) = level.block_entity(pos) else {
        return 0;
    };
    let Some(data) = level.block_entity_data(be) else {
        return 0;
    };
    switch_power_from_nbt(&data, analog)
}

fn nbt_int(c: &Compound, key: &str) -> Option<i32> {
    match c.get(&key.into())? {
        Tag::Byte(v) => Some(i32::from(*v)),
        Tag::Short(v) => Some(i32::from(*v)),
        Tag::Int(v) => Some(*v),
        Tag::Long(v) => i32::try_from(*v).ok(),
        _ => None,
    }
}

struct LampPart;

#[mod_api::sunrise_part]
impl BlockPart for LampPart {
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        update_lamp_power(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        update_lamp_power(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
    }
}

fn update_lamp_power(level: &mut dyn LevelWriteHost, pos: [i32; 3], state: BlockState) {
    let Some(has_signal) = level.has_neighbor_signal(pos) else {
        return;
    };
    let (lit, powered) = {
        let m = level.block_states();
        (
            state.property(&m, "lit").ok().flatten() == Some("true"),
            state.property(&m, "powered").ok().flatten() == Some("true"),
        )
    };
    let Some((next_lit, next_powered)) = lamp_power_transition(lit, powered, has_signal) else {
        return;
    };
    let next = {
        let m = level.block_states();
        let Some(s) = state
            .with(&m, "lit", if next_lit { "true" } else { "false" })
            .ok()
        else {
            return;
        };
        let Some(s) = s
            .with(&m, "powered", if next_powered { "true" } else { "false" })
            .ok()
        else {
            return;
        };
        s
    };
    let _ = level.set_block(pos, next, BlockUpdateFlags::CLIENTS);
}

fn dir_name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

fn opposite_dir(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}
