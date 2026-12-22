//! The golden mixer (`GoldenMixerBE`): Create's mixer over a basin, two and a half times as fast.
//! Its head goes down for a second, mixes, and comes up when the basin can't go on. It needs
//! medium speed to start. Create's own shapeless and brewing recipes aren't among those
//! `create::api::basin` gives by a type.

use crate::basin::{self, Found};
use crate::create_kinetics::{self, TurnAxis};
use crate::machines::{MIXER_HEAD, MIXER_POLE};
use mod_api::{
    BlockEntityTickEvent, BlockEntitySubmitEvent, ClientHost, Compound, LevelRef, ServerHost,
    SoundSource, Tag,
};

pub const GOLD_MIXER: &str = "dndesires:gold_mixer";
const MIXING: &str = "create:mixing";
/// `speedMultiplier`.
const FASTER: f32 = 2.5;
const MEDIUM: f32 = 30.0;
/// `ticksHigh`: how long the head takes down, and up.
const DOWN: i32 = 20;
/// Ticks between two looks into the basin while idle.
const SCAN: i64 = 5;
/// The key of the run in the block entity's data, saved and sent to clients.
pub const RUN: &str = "Mixer";

/// A mixer at work.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Ticks run at game time `at`: on the way down to [`DOWN`], where it mixes, then up.
    pub ticks: i32,
    pub at: i64,
    /// Ticks left to mix, None before it is down.
    pub left: Option<i32>,
    pub recipe: Found,
}

impl Run {
    pub fn to_tag(&self) -> Tag {
        // In a list, so that merging a new run into saved data replaces the old one whole.
        Tag::List(vec![Tag::compound([
            ("Ticks", Tag::Int(self.ticks)),
            ("At", Tag::Long(self.at)),
            ("Left", Tag::Int(self.left.unwrap_or(-1))),
            ("Type", Tag::String(self.recipe.recipe_type.as_str().into())),
            ("Recipe", Tag::String(self.recipe.id.as_str().into())),
            ("Time", Tag::Int(self.recipe.processing_time)),
        ])])
    }

    pub fn from_data(data: &Compound) -> Option<Self> {
        let Some(Tag::List(list)) = data.get(&RUN.into()) else {
            return None;
        };
        let Some(Tag::Compound(tag)) = list.first() else {
            return None;
        };
        let int = |key: &str| match tag.get(&key.into()) {
            Some(Tag::Int(n)) => Some(*n),
            _ => None,
        };
        let text = |key: &str| match tag.get(&key.into()) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        };
        Some(Self {
            ticks: int("Ticks")?.clamp(0, 2 * DOWN),
            at: match tag.get(&"At".into()) {
                Some(Tag::Long(at)) => *at,
                _ => return None,
            },
            left: int("Left").filter(|left| *left >= 0).map(|left| left.min(512)),
            recipe: Found {
                recipe_type: text("Type")?,
                id: text("Recipe")?,
                processing_time: int("Time").unwrap_or(0),
            },
        })
    }

    /// Its ticks at game time `now` and `partial` of a tick, as the client counts them on: up to
    /// the bottom until it is told that the mixing is over.
    fn ticks_at(&self, now: i64, partial: f32) -> f32 {
        let since = now.saturating_sub(self.at).clamp(0, i64::from(2 * DOWN)) as f32 + partial;
        let end = if self.ticks <= DOWN { DOWN } else { 2 * DOWN };
        (self.ticks as f32 + since).min(end as f32)
    }
}

/// How far down the head is, in blocks, `ticks` into a run (`getRenderedHeadOffset`).
fn head(ticks: f32) -> f32 {
    let down = DOWN as f32;
    let part = if ticks <= down { ticks } else { 2.0 * down - ticks } / down;
    (1.0 - (part.clamp(0.0, 1.0) * std::f32::consts::PI).cos()) / 2.0 + 7.0 / 16.0
}

/// How fast the head is drawn turning, `rpm` its shaft's (`getRenderedHeadRotationSpeed`, at twice
/// a shaft's degrees).
fn head_rpm(rpm: f32, ticks: Option<f32>) -> f32 {
    let share = match ticks {
        None => 0.5,
        Some(ticks) if (15.0..DOWN as f32 + 1.0).contains(&ticks) => 2.0,
        Some(_) => 1.0,
    };
    rpm * FASTER * 2.0 * share
}

/// The ticks it mixes for, by the recipe's own time (0 for none given).
fn mixing_ticks(rpm: f32, processing_time: i32) -> i32 {
    let speed = (rpm * FASTER).abs();
    if speed <= 0.0 {
        return 512;
    }
    let long = match processing_time {
        n if n > 0 => n as f32 / 100.0,
        _ => 1.0,
    };
    // `Mth.log2`, which rounds down.
    let slow = ((512.0 / speed) as u32).max(1).ilog2() as f32;
    ((slow * (long * 15.0).ceil()) as i32).saturating_add(1).clamp(1, 512)
}

/// What a tick of a running mixer comes to.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Go,
    /// It mixed long enough: the recipe is made now.
    Mixed,
    /// The head is back up.
    Done,
}

/// `GoldenMixerBE.tick` of a run.
fn step(run: &mut Run, rpm: f32) -> Step {
    if run.ticks >= 2 * DOWN {
        return Step::Done;
    }
    if run.ticks != DOWN {
        run.ticks += 1;
        return Step::Go;
    }
    match run.left {
        None => run.left = Some(mixing_ticks(rpm, run.recipe.processing_time)),
        Some(left) if left > 1 => run.left = Some(left - 1),
        Some(_) => {
            run.left = None;
            return Step::Mixed;
        }
    }
    Step::Go
}

/// For the kinetic block entity's tick.
pub fn tick(event: &mut BlockEntityTickEvent<'_>, level: LevelRef, pos: [i32; 3]) {
    let Some((entity, run)) = event
        .subject
        .with_view(|view| (view.handle(), Run::from_data(view.nbt())))
    else {
        return;
    };
    let host = event.subject.host();
    let now = level.game_time(&*host).unwrap_or(0);
    let rpm = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
    let below = [pos[0], pos[1] - 2, pos[2]];
    let send = |host: &mut dyn ServerHost, run: Option<&Run>| {
        let tag = run.map_or_else(|| Tag::List(Vec::new()), Run::to_tag);
        let _ = entity.merge_data(host, Compound::from([(RUN.into(), tag)]));
    };
    let Some(mut run) = run else {
        let turn = now + i64::from(pos[0]) + i64::from(pos[2]);
        if rpm.abs() < MEDIUM || turn % SCAN != 0 || !basin::is_basin(&*host, level, below) {
            return;
        }
        if let Some(recipe) = basin::find(host, level, below, &[MIXING]) {
            let run = Run {
                ticks: 0,
                at: now,
                left: None,
                recipe,
            };
            send(host, Some(&run));
        }
        return;
    };
    // `onBasinRemoved`, which a stop of its shaft counts as too.
    if rpm == 0.0 || !basin::is_basin(&*host, level, below) {
        send(host, None);
        return;
    }
    let mixes = run.ticks == DOWN && run.left.is_none();
    match step(&mut run, rpm) {
        Step::Go => {
            run.at = now;
            if mixes {
                bubble(host, level, pos, below, rpm);
            }
            event
                .subject
                .with_view(|mut view| view.set_nbt(RUN.into(), Some(run.to_tag())));
        }
        Step::Mixed => {
            // On with the same recipe while the basin has what it takes, else back up.
            let again = basin::apply(host, level, below, &run.recipe)
                && basin::matches(host, level, below, &run.recipe);
            run.ticks = if again { DOWN } else { DOWN + 1 };
            run.at = now;
            send(host, Some(&run));
        }
        Step::Done => send(host, None),
    }
}

/// The gurgle of a basin with fluid in it, now and then.
fn bubble(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], below: [i32; 3], rpm: f32) {
    if !basin::has_fluid(&*host, level, below) {
        return;
    }
    let speed = (rpm * FASTER).abs();
    let one_in = (speed.ceil() as i32).max(1);
    let roll = level.with_random(host, |random| random.next_float()).unwrap_or(1.0);
    if roll * one_in as f32 > 33.0 {
        return;
    }
    level.play_sound(
        host,
        "minecraft:block.bubble_column.whirlpool_ambient",
        pos.map(|v| f64::from(v) + 0.5),
        SoundSource::Blocks,
        0.75,
        if speed < 65.0 { 0.75 } else { 1.5 },
        None,
    );
}

/// `GoldenMixerRenderer`: Create's large shaftless cog, the pole, and the head turning. Whether
/// all of it stays as it is drawn, without a run.
pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) -> bool {
    let pos = event.pos;
    let run = Run::from_data(event.entity.nbt());
    let rpm = create_kinetics::client_rpm(host, pos);
    let draw = &mut *event.draw;
    let ticks = run
        .as_ref()
        .map(|run| run.ticks_at(draw.game_time(), draw.partial()));
    let cog = create_kinetics::draw_shaftless_cog(host, draw, pos, TurnAxis::Y, true, rpm);
    draw.push();
    draw.translate([0.0, -head(ticks.unwrap_or(0.0)), 0.0]);
    let pole = create_kinetics::draw_model(draw, MIXER_POLE, pos);
    let turning = head_rpm(rpm, ticks);
    let head =
        create_kinetics::draw_model_turning(draw, pos, MIXER_HEAD, None, TurnAxis::Y, false, turning);
    draw.pop();
    (cog | pole | head) && run.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ticks: i32) -> Run {
        Run {
            ticks,
            at: 50,
            left: None,
            recipe: Found {
                recipe_type: MIXING.into(),
                id: "create:mixing/andesite_alloy".into(),
                processing_time: 0,
            },
        }
    }

    #[test]
    fn it_mixes_at_two_and_a_half_times_its_speed() {
        // 32 RPM count as 80: log2(6) is 2, times 15, and one.
        assert_eq!(mixing_ticks(32.0, 0), 31);
        assert_eq!(mixing_ticks(-32.0, 100), 31);
        assert_eq!(mixing_ticks(256.0, 0), 1);
        assert_eq!(mixing_ticks(32.0, 200), 61);
        assert_eq!(mixing_ticks(30.0, i32::MAX), 512);
        assert_eq!(mixing_ticks(0.0, 0), 512);
    }

    #[test]
    fn a_run_goes_down_mixes_and_comes_up() {
        let mut one = run(0);
        for _ in 0..DOWN {
            assert_eq!(step(&mut one, 32.0), Step::Go);
        }
        assert_eq!(one.ticks, DOWN);
        let mut mixed = 1;
        while step(&mut one, 32.0) == Step::Go {
            mixed += 1;
        }
        assert_eq!(mixed, 32);
        one.ticks = DOWN + 1;
        let mut up = 0;
        while step(&mut one, 32.0) == Step::Go {
            up += 1;
        }
        assert_eq!(up, DOWN - 1);
    }

    #[test]
    fn the_head_follows_its_ticks() {
        assert_eq!(head(0.0), 7.0 / 16.0);
        assert_eq!(head(20.0), 23.0 / 16.0);
        assert_eq!(head(40.0), 7.0 / 16.0);
        // Down there it waits for the server's word.
        assert_eq!(run(0).ticks_at(9_000, 0.5), 20.0);
        assert_eq!(run(21).ticks_at(55, 0.0), 26.0);
        assert_eq!(run(21).ticks_at(9_000, 0.5), 40.0);
        assert_eq!(head_rpm(32.0, None), 80.0);
        assert_eq!(head_rpm(32.0, Some(4.0)), 160.0);
        assert_eq!(head_rpm(32.0, Some(20.0)), 320.0);
    }

    #[test]
    fn a_run_is_saved() {
        let mut one = run(20);
        one.left = Some(12);
        let data = Compound::from([(RUN.into(), one.to_tag())]);
        assert_eq!(Run::from_data(&data), Some(one));
        assert_eq!(Run::from_data(&Compound::new()), None);
        let stopped = Compound::from([(RUN.into(), Tag::List(Vec::new()))]);
        assert_eq!(Run::from_data(&stopped), None);
    }
}
