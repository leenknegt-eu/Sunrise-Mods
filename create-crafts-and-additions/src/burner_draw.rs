//! The blaze in a Liquid Blaze Burner, drawn from Create's own blaze parts. Its head looks at the
//! player, or ahead while it heats a basin or tank, under which it sinks.

use crate::create_kinetics::draw_state;
use mod_api::{BlockEntityDrawContext, BlockEntitySubmitEvent, ClientHost, Compound, HostBlockStates, Tag};
use std::cell::RefCell;
use std::collections::HashMap;

/// `LightTexture.FULL_BRIGHT`.
const FULL_BRIGHT: u32 = 0xF0F0;
/// How far a head is caught up when its burner was out of sight for longer.
const MOST_STEPS: i64 = 100;

thread_local! {
    static HEADS: RefCell<HashMap<[i32; 3], Head>> = RefCell::new(HashMap::new());
}

/// The head's turn and how far it has sunk (0 to 1), run on once a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Head {
    tick: i64,
    angle: f32,
    sink: f32,
    last_angle: f32,
    last_sink: f32,
}

impl Head {
    fn new(tick: i64, angle: f32) -> Self {
        Self { tick, angle, sink: 0.0, last_angle: angle, last_sink: 0.0 }
    }

    /// Runs on to `tick`, toward `target`: slowly while it looks at a player, and
    /// toward its front, sinking, while `heating`.
    fn run_to(&mut self, tick: i64, target: f32, heating: bool) {
        if tick < self.tick {
            self.tick = tick;
        }
        for _ in 0..(tick - self.tick).min(MOST_STEPS) {
            (self.last_angle, self.last_sink) = (self.angle, self.sink);
            let turn = shortest_turn(self.angle, target);
            self.angle += if heating { turn * 0.125 } else { (turn * 0.25).clamp(-5.0, 5.0) };
            let to = if heating { 1.0 } else { 0.0 };
            self.sink += (to - self.sink) * 0.25;
        }
        self.tick = tick;
    }

    fn at(&self, partial: f32) -> (f32, f32) {
        let between = |from: f32, to: f32| from + (to - from) * partial;
        (between(self.last_angle, self.angle), between(self.last_sink, self.sink))
    }
}

/// The turn from one angle to another, the short way round.
fn shortest_turn(from: f32, to: f32) -> f32 {
    let turn = (to - from).rem_euclid(360.0);
    if turn > 180.0 { turn - 360.0 } else { turn }
}

/// The angle a head at `pos` looks at `player` from.
fn toward(pos: [i32; 3], player: [f64; 3]) -> f32 {
    let [dx, dz] = [0, 2].map(|i| player[i] - f64::from(pos[i]) - 0.5);
    (-dz.atan2(dx)).to_degrees() as f32 - 90.0
}

/// The angle a head looks along `facing` at.
fn ahead(facing: &str) -> f32 {
    match facing {
        "north" => 0.0,
        "west" => 90.0,
        "east" => 270.0,
        _ => 180.0,
    }
}

/// The head and rods of a blaze by heat, and by whether it heats something: none when there is
/// no blaze.
fn parts(blaze: &str, heating: bool) -> Option<(&'static str, Option<[&'static str; 2]>)> {
    let rods = ["part_blaze_rods_small", "part_blaze_rods_large"];
    let super_rods = ["part_blaze_super_rods_small", "part_blaze_super_rods_large"];
    Some(match blaze {
        "smouldering" => ("part_blaze_inert", None),
        "kindled" if heating => ("part_blaze_active", Some(rods)),
        "fading" | "kindled" => ("part_blaze_idle", Some(rods)),
        "seething" if heating => ("part_blaze_super_active", Some(super_rods)),
        "seething" => ("part_blaze_super", Some(super_rods)),
        _ => return None,
    })
}

fn goggles(data: &Compound) -> bool {
    matches!(data.get(&"Goggles".into()), Some(Tag::Byte(b)) if *b != 0)
}

pub fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let pos = event.pos;
    let (blaze, facing) = {
        let states = host.block_states();
        let read = |key: &str| event.state.property(&states, key).ok().flatten().map(str::to_owned);
        (read("blaze"), read("facing"))
    };
    let blaze = blaze.unwrap_or_default();
    if parts(&blaze, false).is_none() {
        HEADS.with_borrow_mut(|h| h.remove(&pos));
        return;
    }
    let lit = blaze != "smouldering";
    let heating = lit
        && host
            .level(host.dimension())
            .and_then(|level| level.block_state(host, [pos[0], pos[1] + 1, pos[2]]))
            .and_then(|state| state.block().id(host))
            .is_some_and(|id| {
                matches!(id, "create:basin" | "create:fluid_tank" | "create:creative_fluid_tank")
            });
    let front = ahead(facing.as_deref().unwrap_or("south"));
    let target = if heating {
        front
    } else {
        host.local_player()
            .map(|player| player.entity())
            .filter(|entity| entity.is_invisible(host) != Some(true))
            .and_then(|entity| entity.position(host))
            .map_or(0.0, |at| toward(pos, at))
    };

    let draw = &mut *event.draw;
    let time = draw.animation_time();
    let partial = draw.partial();
    let head = HEADS.with_borrow_mut(|heads| {
        let tick = time.floor() as i64;
        let head = heads.entry(pos).or_insert_with(|| Head::new(tick, front));
        head.run_to(tick, target, heating);
        *head
    });
    let (angle, sink) = head.at(partial);
    let sink = sink * 0.175;
    let Some((face, rods)) = parts(&blaze, sink > 0.125) else {
        return;
    };

    // Each burner bobs at its own time.
    let apart = pos.iter().fold(0_i32, |h, v| h.wrapping_mul(31).wrapping_add(*v)) % 13;
    let phase = (time / 16.0 + f64::from(apart)) as f32;
    let reach = if lit { 64.0 } else { 16.0 };
    let bob = |ahead: f32| (phase + ahead).sin() / reach;
    let head_y = bob(0.0) - sink * 0.75;

    draw.set_light(FULL_BRIGHT);
    let part = |draw: &mut dyn BlockEntityDrawContext, name: &str, y: f32, turn: f32| {
        draw.push();
        draw.translate([0.0, y, 0.0]);
        draw.rotate_about([0.0, 1.0, 0.0], turn, [0.5; 3]);
        draw_state(host, draw, &format!("create:{name}[facing=up]"), pos);
        draw.pop();
    };
    part(draw, face, head_y, angle);
    if goggles(event.entity.nbt()) {
        let worn = if lit { "part_blaze_goggles" } else { "part_blaze_goggles_small" };
        part(draw, worn, head_y + 0.5, angle);
    }
    if let Some([small, large]) = rods {
        let half = std::f32::consts::PI;
        part(draw, small, bob(half) + sink + 0.125, 0.0);
        part(draw, large, bob(half / 2.0) + sink - 0.1875, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_looks_at_the_player_whichever_side_they_stand() {
        let at = [4, 64, -9];
        let same = |a: f32, b: f32| shortest_turn(a, b).abs() < 0.01;
        for (facing, [dx, dz]) in
            [("north", [0.0, -5.0]), ("south", [0.0, 5.0]), ("east", [5.0, 0.0]), ("west", [-5.0, 0.0])]
        {
            let player = [4.5 + dx, 65.0, -8.5 + dz];
            assert!(same(toward(at, player), ahead(facing)), "{facing}");
        }
    }

    #[test]
    fn a_head_turns_the_short_way_and_sinks_only_while_it_heats() {
        let mut head = Head::new(0, 350.0);
        head.run_to(1, 10.0, false);
        assert_eq!((head.angle, head.sink), (355.0, 0.0), "at most five degrees a tick");
        head.run_to(200, 10.0, false);
        assert!(shortest_turn(head.angle, 10.0).abs() < 0.1);
        head.run_to(300, 90.0, true);
        assert!(shortest_turn(head.angle, 90.0).abs() < 0.1);
        assert!(head.sink > 0.99);
        head.run_to(400, 90.0, false);
        assert!(head.sink < 0.01);
    }

    #[test]
    fn frames_between_ticks_and_a_world_with_an_earlier_time_keep_the_head_in_place() {
        let mut head = Head::new(50, 0.0);
        head.run_to(51, 90.0, false);
        let was = head;
        head.run_to(51, 90.0, false);
        assert_eq!(head, was);
        head.run_to(3, 90.0, false);
        assert_eq!((head.angle, head.tick), (was.angle, 3));
        assert_eq!(head.at(0.5).0, 2.5);
    }

    #[test]
    fn every_heat_with_a_blaze_has_a_face_and_only_lit_ones_have_rods() {
        assert_eq!(parts("none", false), None);
        assert_eq!(parts("smouldering", true), Some(("part_blaze_inert", None)));
        for blaze in ["fading", "kindled", "seething"] {
            assert!(parts(blaze, false).unwrap().1.is_some(), "{blaze}");
        }
        assert_ne!(parts("kindled", false), parts("kindled", true));
        assert_ne!(parts("seething", false), parts("seething", true));
    }
}
