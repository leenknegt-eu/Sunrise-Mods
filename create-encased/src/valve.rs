//! The encased valve handles (`ValveHandleBlock`, `ValveHandleBlockEntity`, which upstream's
//! extend): a click gives the shaft behind them a short turn at 32 RPM, sneaking the other way,
//! while nothing else turns it. A dye turns one into Create's dyed handle.
//!
//! Upstream's angle, 45° until set, is fixed here: Create refuses a scroll setting on a kinetic
//! block. So is its sequence context, which stops what it turns at exactly that angle.

use crate::create_kinetics;
use mod_api::{
    BlockPart, BlockState, BlockUpdateFlags, CanSurviveEvent, Compound, Direction, FluidKey, Flow,
    HostSide, InteractionResult, LevelHost, LevelRef, LevelSide, LevelTicksHost,
    Registrar, RightClickBlockEvent, ServerHost, StateForPlacementEvent, Tag, UpdateShapeEvent,
};
use std::sync::OnceLock;

/// `ValveHandleBlock.getRotationSpeed`.
const RPM: f32 = 32.0;
/// `ValveHandleBlockEntity.activate`: the ticks 45° take at 9.6° a tick, and two more.
const USE_TICKS: i32 = 7;
const COOLDOWN: i32 = 4;

const IN_USE: &str = "InUse";
const BACKWARDS: &str = "Backwards";
const COOLDOWN_KEY: &str = "Cooldown";

const DYES: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
    "cyan", "purple", "blue", "brown", "green", "red", "black",
];

static WATER: OnceLock<FluidKey> = OnceLock::new();

pub fn is_valve(id: &str) -> bool {
    id.starts_with("createcasing:") && id.ends_with("_valve_handle")
}

/// What a handle is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    /// Ticks left of the turn.
    pub in_use: i32,
    pub backwards: bool,
    /// Ticks before the next one, counted once the turn is over.
    pub cooldown: i32,
}

impl Turn {
    pub fn read(data: &Compound) -> Self {
        let int = |key: &str| match data.get(&key.into()) {
            Some(Tag::Int(v)) => *v,
            _ => 0,
        };
        Self {
            in_use: int(IN_USE).clamp(0, USE_TICKS),
            backwards: matches!(data.get(&BACKWARDS.into()), Some(Tag::Byte(v)) if *v != 0),
            cooldown: int(COOLDOWN_KEY).clamp(0, COOLDOWN),
        }
    }

    pub fn write(self) -> Compound {
        Compound::from([
            (IN_USE.into(), Tag::Int(self.in_use)),
            (BACKWARDS.into(), Tag::Byte(self.backwards.into())),
            (COOLDOWN_KEY.into(), Tag::Int(self.cooldown)),
        ])
    }

    /// `ValveHandleBlockEntity.activate`: the turn a click starts, or none while the handle
    /// turns, rests or is turned by something else.
    pub fn activated(self, theoretical_speed: f32, sneaking: bool) -> Option<Self> {
        (theoretical_speed == 0.0 && self.in_use == 0 && self.cooldown == 0).then_some(Self {
            in_use: USE_TICKS,
            backwards: sneaking,
            cooldown: COOLDOWN,
        })
    }

    /// One tick on, or none at rest.
    pub fn ticked(self) -> Option<Self> {
        if self.in_use == 0 && self.cooldown == 0 {
            return None;
        }
        let in_use = (self.in_use - 1).max(0);
        let cooldown = if in_use == 0 { (self.cooldown - 1).max(0) } else { self.cooldown };
        Some(Self { in_use, cooldown, ..self })
    }

    /// `HandCrankBlockEntity.getGeneratedSpeed`.
    pub fn rpm(self, facing: Direction) -> f32 {
        if self.in_use == 0 {
            return 0.0;
        }
        let positive = matches!(facing, Direction::Up | Direction::South | Direction::East);
        if self.backwards == positive { -RPM } else { RPM }
    }
}

/// Create's handle a dye makes, or none.
pub fn dyed(item: &str) -> Option<String> {
    let color = item.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    DYES.contains(&color).then(|| format!("create:{color}_valve_handle"))
}

/// `ValveHandleBlock.onBlockActivated`: every click but a sneaking wrench's is the handle's, with
/// either hand and whatever it holds.
pub fn right_click(host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let reads: &dyn mod_api::Host = match &host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    };
    let found = (|| {
        let level = reads.level(click.dimension.key().id())?;
        let state = level.block_state(reads, click.pos)?;
        let player = reads.player(click.player)?;
        if !is_valve(state.block().id(reads)?) || player.may_build(reads) != Some(true) {
            return None;
        }
        let sneaking = player.entity().is_shift_key_down(reads) == Some(true);
        let item = click.stack.and_then(|s| s.item().id(reads)).map(str::to_owned);
        if sneaking && item.as_deref().is_some_and(crate::clicks::is_wrench) {
            return None;
        }
        Some((level, state, sneaking, item.as_deref().and_then(dyed)))
    })();
    let Some((level, state, sneaking, dyed)) = found else {
        return Flow::Continue;
    };
    if let HostSide::Server(host) = host {
        match dyed {
            Some(target) => {
                if let Some(next) = crate::clicks::copied(&*host, state, &target) {
                    let all = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(host, click.pos, next, all);
                }
            }
            None => activate(host, level, click.pos, sneaking),
        }
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn activate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sneaking: bool) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let turn = Turn::read(&be.data(&*host).unwrap_or_default());
    let speed = create_kinetics::theoretical_speed(level, pos).unwrap_or(0.0);
    if let Some(turn) = turn.activated(speed, sneaking) {
        let _ = be.merge_data_quiet(host, turn.write());
        let _ = create_kinetics::refresh(host, level, pos);
    }
}

/// The handle's server tick.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let turn = Turn::read(&be.data(&*host).unwrap_or_default());
    let Some(next) = turn.ticked() else {
        return;
    };
    let _ = be.merge_data_quiet(host, next.write());
    if turn.in_use > 0 && next.in_use == 0 {
        let _ = create_kinetics::refresh(host, level, pos);
    }
}

struct ValvePart;

/// `HandCrankBlock.canSurvive`: the block behind has a collision shape; one whose shape the level
/// can't tell keeps the handle.
fn held_up(level: &dyn LevelHost, pos: [i32; 3], state: BlockState) -> bool {
    let facts = level.block_states();
    let facing = state.property(&facts, "facing").ok().flatten();
    let Some(facing) = facing.and_then(create_kinetics::parse_direction) else {
        return true;
    };
    let to = facing.normal();
    level
        .collision_shape([pos[0] - to[0], pos[1] - to[1], pos[2] - to[2]])
        .is_none_or(|shape| !shape.is_empty())
}

#[mod_api::sunrise_part]
impl BlockPart for ValvePart {
    /// Out of the clicked face. (`HandCrankBlock` first looks for a shaft end beside it, which a
    /// placement can't read here.)
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let facing = create_kinetics::direction_name(event.context.face);
        let placed = level.state_with_property(event.state, "facing", facing)?;
        let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
        let logged = level.state_with_property(placed, "waterlogged", &water.to_string());
        Some(Some(logged.unwrap_or(placed)))
    }

    fn can_survive(&self, level: LevelSide, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        Some(held_up(level, [event.pos.x, event.pos.y, event.pos.z], event.state))
    }

    /// `HandCrankBlock.neighborChanged`: it breaks with its drops once the block behind is gone.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        if held_up(&*level, [event.pos.x, event.pos.y, event.pos.z], event.state) {
            return None;
        }
        level.block_state_id("minecraft:air")
    }
}

pub fn register(r: &mut dyn Registrar, valves: &[&str]) {
    let _ = WATER.set(r.fluid_key("minecraft:water"));
    for id in valves {
        let key = r.block_key(id);
        r.block_part(key, ValvePart);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_turns_the_shaft_for_seven_ticks_at_32_rpm() {
        let start = Turn::default().activated(0.0, false).expect("a handle at rest turns");
        let mut turn = start;
        let mut turning = 0;
        while turn.rpm(Direction::Up) != 0.0 {
            assert_eq!(turn.rpm(Direction::Up), 32.0);
            turning += 1;
            turn = turn.ticked().unwrap();
            assert!(turn.activated(0.0, false).is_none(), "no second click before it rests");
        }
        assert_eq!(turning, 7);
        let mut rest = 0;
        while let Some(next) = turn.ticked() {
            turn = next;
            rest += 1;
        }
        // The first tick of the cooldown is the turn's last.
        assert_eq!(rest, 3);
        assert!(turn.activated(0.0, true).is_some());
    }

    #[test]
    fn sneaking_and_facing_turn_it_the_other_way() {
        let rpm = |sneaking, facing| {
            Turn::default().activated(0.0, sneaking).unwrap().rpm(facing)
        };
        assert_eq!(rpm(false, Direction::Up), 32.0);
        assert_eq!(rpm(true, Direction::Up), -32.0);
        assert_eq!(rpm(false, Direction::North), -32.0);
        assert_eq!(rpm(true, Direction::North), 32.0);
        assert_eq!(Turn::default().rpm(Direction::Up), 0.0);
    }

    #[test]
    fn a_handle_already_turned_does_nothing() {
        assert_eq!(Turn::default().activated(16.0, false), None);
        assert_eq!(Turn::default().activated(-16.0, true), None);
    }

    #[test]
    fn turns_are_saved_and_held_in_range() {
        let turn = Turn { in_use: 3, backwards: true, cooldown: 4 };
        assert_eq!(Turn::read(&turn.write()), turn);
        let bad = Turn { in_use: 90_000, backwards: false, cooldown: -4 };
        assert_eq!(Turn::read(&bad.write()), Turn { in_use: 7, backwards: false, cooldown: 0 });
        assert_eq!(Turn::read(&Compound::new()), Turn::default());
    }

    #[test]
    fn a_dye_makes_creates_dyed_handle() {
        assert_eq!(dyed("minecraft:light_blue_dye").as_deref(), Some("create:light_blue_valve_handle"));
        assert_eq!(dyed("minecraft:stick"), None);
        assert_eq!(dyed("create:light_blue_dye"), None);
    }
}
