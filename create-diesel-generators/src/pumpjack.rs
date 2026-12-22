//! The Pumpjack Hole: the pipe under it, the crude oil a pumpjack brings up into it and what it
//! tells goggles and Display Links (`PumpjackHoleBlockEntity`, `PumpjackOilAmountDisplaySource`).
//!
//! Upstream a pumpjack is a contraption that swings its head on a bearing. Here the head stays
//! where it is placed and pumps while a crank near it turns.

use crate::engine::OilDeposit;
use crate::machines::{PUMPJACK_HOLE, make_tank_list, read_tank};
use mod_api::{
    BlockEntityTickEvent, BlockKey, BlockState, Compound, Host, HostBlockStates, Identifier,
    LevelRef, ServerHost, Tag,
};

pub const CRUDE_OIL: &str = "createdieselgenerators:crude_oil";
/// The hole's tank (`SmartFluidTankBehaviour.single(this, 8000)`).
pub const HOLE_TANK_MB: i32 = 8_000;
/// How far under its head a pumpjack looks for the hole (`PumpjackHeadMovementBehaviour`).
const HEAD_REACH: i32 = 32;
/// The slowest crank that pumps (`PumpjackBearingBlockEntity.crankSpeed >= 8`).
pub const MIN_CRANK_RPM: f32 = 8.0;
/// More than any level is high: the walk down a pipe always ends.
const MAX_PIPE: i32 = 4_096;

/// What a block under the hole is to the pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Below {
    /// A pipe going on down.
    Pipe,
    /// `#createdieselgenerators:oil_deposit`: the pipe's end.
    Deposit,
    /// Anything else.
    Other,
}

/// The length of the pipe down to a deposit, the deposit's block counted; `None` if it ends
/// before one. `below` tells what is `n` blocks under the hole.
pub fn pipe_length(mut below: impl FnMut(i32) -> Below) -> Option<i32> {
    for depth in 1..=MAX_PIPE {
        match below(depth) {
            Below::Pipe => {}
            Below::Deposit => return Some(depth),
            Below::Other => return None,
        }
    }
    None
}

/// What block `id` is to the pipe; `property` reads its state, `tagged` its tags.
pub fn pipe_part<'a>(
    id: &str,
    property: impl Fn(&str) -> Option<&'a str>,
    tagged: impl Fn(&str) -> bool,
) -> Below {
    let open = |side| property(side) == Some("true");
    let own_encased = id
        .strip_prefix("createdieselgenerators:")
        .is_some_and(|path| path.ends_with("_concrete_encased_fluid_pipe"));
    if matches!(id, "create:fluid_pipe" | "create:encased_fluid_pipe") || own_encased {
        // Closed above or below, it carries nothing through.
        return if open("up") && open("down") { Below::Pipe } else { Below::Other };
    }
    if id == "create:glass_fluid_pipe" {
        return if property("axis") == Some("y") { Below::Pipe } else { Below::Other };
    }
    if tagged("createdieselgenerators:pumpjack_pipe") {
        Below::Pipe
    } else if tagged("createdieselgenerators:oil_deposit") {
        Below::Deposit
    } else {
        Below::Other
    }
}

/// How much oil a stroke brings up: `want`, as the hole's tank has room and the deposit oil
/// (`left` is `None` for one that never ends).
pub fn stroke(want: i32, held: i32, left: Option<u32>) -> i32 {
    let room = (HOLE_TANK_MB - held.max(0)).max(0);
    let left = left.map_or(i32::MAX, |mb| i32::try_from(mb).unwrap_or(i32::MAX));
    want.min(room).min(left).max(0)
}

/// `oilAmount`: the oil left, `Integer.MAX_VALUE` where it never ends.
pub fn oil_amount(left: Option<u32>) -> i32 {
    left.map_or(i32::MAX, |mb| i32::try_from(mb).unwrap_or(i32::MAX - 1))
}

/// `PumpjackOilAmountDisplaySource.provideLine`: the oil in buckets.
pub fn display_line(data: &Compound) -> String {
    let oil = match data.get(&"OilAmount".into()) {
        Some(Tag::Int(oil)) => (*oil).max(0),
        _ => 0,
    };
    format!("{}B", oil / 1_000)
}

fn state_tagged(host: &dyn Host, state: BlockState, tag: &str) -> bool {
    let tags = host.tags();
    Identifier::parse(tag)
        .ok()
        .and_then(|id| tags.key(&id))
        .is_some_and(|key| state.is_in_tag(tags, key.typed::<BlockKey>()) == Some(true))
}

fn below_hole(host: &dyn Host, level: LevelRef, hole: [i32; 3], depth: i32) -> Below {
    let Some(state) = level.block_state(host, [hole[0], hole[1] - depth, hole[2]]) else {
        return Below::Other;
    };
    let Some(id) = state.block().id(host) else {
        return Below::Other;
    };
    let facts = host.block_states();
    pipe_part(
        id,
        |name| state.property(&facts, name).ok().flatten(),
        |tag| state_tagged(host, state, tag),
    )
}

/// The hole's own tick: every second it looks whether its pipe reaches a deposit.
pub fn tick_hole(event: &mut BlockEntityTickEvent<'_>, level: LevelRef, pos: [i32; 3], timer: i32) {
    let timer = timer + 1;
    if timer < 20 {
        event
            .subject
            .with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
        return;
    }
    let length = {
        let host = event.subject.host();
        pipe_length(|depth| below_hole(&*host, level, pos, depth))
    };
    event.subject.with_view(|mut v| {
        v.set_nbt("Tick".into(), Some(Tag::Int(0)));
        v.set_nbt("Valid".into(), Some(Tag::Byte(length.is_some().into())));
    });
}

/// The hole under a pumpjack head.
fn hole_under(host: &dyn Host, level: LevelRef, head: [i32; 3]) -> Option<[i32; 3]> {
    (0..HEAD_REACH)
        .map(|down| [head[0], head[1] - down, head[2]])
        .find(|pos| {
            level
                .block_state(host, *pos)
                .is_some_and(|s| s.block().id(host) == Some(PUMPJACK_HOLE))
        })
}

/// A pumpjack head's stroke with its crank at `rpm`: oil out of the chunk's deposit into the hole
/// under the head (`pumpjackRotation`).
pub fn pump(host: &mut dyn ServerHost, level: LevelRef, head: [i32; 3], rpm: f32) {
    if rpm < MIN_CRANK_RPM {
        return;
    }
    let Some(hole) = hole_under(&*host, level, head) else {
        return;
    };
    let Some(entity) = host.block_entity(level, hole) else {
        return;
    };
    let data = entity.data(&*host).unwrap_or_default();
    if !matches!(data.get(&"Valid".into()), Some(Tag::Byte(b)) if *b != 0) {
        return;
    }
    let (fluid, held) = read_tank(&data, 0);
    if fluid.as_deref().is_some_and(|f| f != CRUDE_OIL) {
        return;
    }
    let (cx, cz) = (hole[0].div_euclid(16), hole[2].div_euclid(16));
    let dim = level.dimension_id().to_owned();
    let deposit = OilDeposit::sample_chunk(cx, cz);
    let left = crate::remaining_oil(&dim, cx, cz, deposit);
    let want = ((rpm / 4.0).round() as i32).clamp(10, 200);
    let taken = stroke(want, held, left);
    crate::record_oil_extracted(&dim, cx, cz, taken as u32);
    let left = left.map(|mb| mb.saturating_sub(taken as u32));
    let mut update = Compound::from([
        ("OilAmount".into(), Tag::Int(oil_amount(left))),
        ("Started".into(), Tag::Byte(1)),
    ]);
    if taken > 0 {
        update.insert(
            "fluids".into(),
            make_tank_list(&[(Some(CRUDE_OIL), held.max(0) + taken)]),
        );
    }
    let changed = entity.merge_data(host, update) == Ok(true);
    if changed {
        notify_display(host, level, hole);
    }
}

#[cfg(not(test))]
fn notify_display(host: &mut dyn ServerHost, level: LevelRef, hole: [i32; 3]) {
    create::api::display::notify_source_changed(host, level, hole);
}

#[cfg(test)]
fn notify_display(_host: &mut dyn ServerHost, _level: LevelRef, _hole: [i32; 3]) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_counts_only_down_to_a_deposit() {
        let column = |parts: &'static [Below]| {
            move |depth: i32| parts.get(depth as usize - 1).copied().unwrap_or(Below::Other)
        };
        use Below::{Deposit, Other, Pipe};
        assert_eq!(pipe_length(column(&[Pipe, Pipe, Deposit])), Some(3));
        assert_eq!(pipe_length(column(&[Deposit])), Some(1));
        assert_eq!(pipe_length(column(&[Pipe, Other, Deposit])), None);
        assert_eq!(pipe_length(column(&[])), None);
        assert_eq!(pipe_length(|_| Pipe), None, "the walk ends");
    }

    #[test]
    fn pipes_carry_oil_only_when_open_above_and_below() {
        let part = |id, open: &'static [(&str, &str)], tag: &'static str| {
            pipe_part(
                id,
                |name| open.iter().find(|(n, _)| *n == name).map(|(_, v)| *v),
                |t| t == tag,
            )
        };
        let through: &[(&str, &str)] = &[("up", "true"), ("down", "true")];
        for id in [
            "create:fluid_pipe",
            "create:encased_fluid_pipe",
            "createdieselgenerators:red_concrete_encased_fluid_pipe",
        ] {
            assert_eq!(part(id, through, ""), Below::Pipe, "{id}");
            assert_eq!(part(id, &[("up", "true"), ("down", "false")], ""), Below::Other, "{id}");
        }
        assert_eq!(part("create:glass_fluid_pipe", &[("axis", "y")], ""), Below::Pipe);
        assert_eq!(part("create:glass_fluid_pipe", &[("axis", "x")], ""), Below::Other);
        let deposit = "createdieselgenerators:oil_deposit";
        assert_eq!(part("minecraft:bedrock", &[], deposit), Below::Deposit);
        let pipe = "createdieselgenerators:pumpjack_pipe";
        assert_eq!(part("a:industrial_pipe", &[], pipe), Below::Pipe);
        assert_eq!(part("minecraft:stone", &[], ""), Below::Other);
    }

    #[test]
    fn a_stroke_takes_no_more_than_the_tank_or_the_deposit_has() {
        assert_eq!(stroke(64, 0, None), 64);
        assert_eq!(stroke(64, 7_990, None), 10);
        assert_eq!(stroke(64, 8_000, None), 0);
        assert_eq!(stroke(64, 9_000, None), 0);
        assert_eq!(stroke(64, 0, Some(5)), 5);
        assert_eq!(stroke(64, -5, Some(u32::MAX)), 64);
    }

    #[test]
    fn a_display_link_reads_whole_buckets() {
        let hole = |oil| Compound::from([("OilAmount".into(), Tag::Int(oil))]);
        assert_eq!(display_line(&hole(15_999)), "15B");
        assert_eq!(display_line(&hole(-1)), "0B");
        assert_eq!(display_line(&Compound::new()), "0B", "a hole no pumpjack has used");
        assert_eq!(oil_amount(None), i32::MAX);
        assert_ne!(oil_amount(Some(u32::MAX)), i32::MAX, "only an endless deposit reads so");
    }
}
