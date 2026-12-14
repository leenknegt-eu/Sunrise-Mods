//! Create's press cycle (`PressingBehaviour`) as the Mechanical Cutter runs and saves it.
//!
//! The numbers and the state machine are Create's: a 240-tick cycle at the block's speed,
//! with the head's lowest point (and the cutting) halfway through. The four saved keys keep
//! Create's names, `Running`, `Ticks`, `Mode` and `Finished`.
//!
//! The cycle advances while the cutter holds an item (the port has no free-running block
//! entity tick for it), so a second item can wait for the rest of a cycle the first one began.

use mod_api::{Compound, JavaString, Tag};

/// `PressingBehaviour.CYCLE`: one press cycle, in cycle ticks.
pub const CYCLE: i32 = 240;
/// `CYCLE / 2`: the head's lowest point, where what lies below is processed.
pub const HEAD_DOWN: i32 = CYCLE / 2;

const RUNNING: &str = "Running";
const TICKS: &str = "Ticks";
const MODE: &str = "Mode";
const FINISHED: &str = "Finished";

fn key(name: &str) -> JavaString {
    JavaString::from(name)
}

/// `PressingBehaviour.Mode`: where a press presses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Items in the world under it.
    #[default]
    World,
    /// The item on a belt segment or depot.
    Belt,
    /// The basin below it.
    Basin,
}

impl Mode {
    /// Its ordinal, as Create saves it (`Mode.ordinal`).
    pub fn index(self) -> i32 {
        match self {
            Self::World => 0,
            Self::Belt => 1,
            Self::Basin => 2,
        }
    }

    /// The mode of a saved ordinal; an unknown one reads as [`Mode::World`], as
    /// `Mode.values()[i]` would fail and the port keeps the default.
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Belt,
            2 => Self::Basin,
            _ => Self::World,
        }
    }

    /// `Mode.headOffset`: how far the head goes down, in blocks.
    pub fn head_offset(self) -> f32 {
        match self {
            Self::World => 1.0,
            Self::Belt => 19.0 / 16.0,
            Self::Basin => 22.0 / 16.0,
        }
    }
}

/// `PressingBehaviour.getRunningTickSpeed`: cycle ticks a game tick at `speed`, 0 when standing
/// still. `Mth.lerp(clamp(|speed| / 512), 1, 60)`, truncated to an int.
pub fn tick_speed(speed: f32) -> i32 {
    if speed == 0.0 {
        return 0;
    }
    let t = (speed.abs() / 512.0).clamp(0.0, 1.0);
    (1.0 + t * 59.0) as i32
}

/// `PressingBehaviour.getRenderedHeadOffset`: how far down the head is, as a fraction of the
/// mode's depth, from the cycle ticks.
pub fn head_offset(ticks: f32) -> f32 {
    let ticks = ticks.abs();
    if ticks < 160.0 {
        ((ticks / CYCLE as f32 * 2.0).powi(3)).clamp(0.0, 1.0)
    } else {
        ((CYCLE as f32 - ticks) / CYCLE as f32 * 3.0).clamp(0.0, 1.0)
    }
}

/// What one [`Press::tick`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// Not running.
    Idle,
    /// The cycle moved on.
    Moving,
    /// The head is at its lowest point this tick.
    Down,
    /// The cycle ended.
    Done,
}

/// `PressingBehaviour`'s press state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Press {
    pub running: bool,
    pub ticks: i32,
    pub mode: Mode,
    /// The last cycle ran to its end (`PressingBehaviour.finished`).
    pub finished: bool,
}

impl Press {
    /// The state saved in `data`, Create's keys read as it reads them.
    pub fn from_data(data: &Compound) -> Self {
        let boolean = |name: &str| matches!(data.get(&key(name)), Some(Tag::Byte(1)));
        let int = |name: &str| match data.get(&key(name)) {
            Some(Tag::Int(value)) => *value,
            _ => 0,
        };
        Self {
            running: boolean(RUNNING),
            ticks: int(TICKS),
            mode: Mode::from_index(int(MODE)),
            finished: boolean(FINISHED),
        }
    }

    /// Writes the state into `data`, in Create's keys.
    pub fn write(&self, data: &mut Compound) {
        data.insert(key(RUNNING), Tag::Byte(i8::from(self.running)));
        data.insert(key(TICKS), Tag::Int(self.ticks));
        data.insert(key(MODE), Tag::Int(self.mode.index()));
        data.insert(key(FINISHED), Tag::Byte(i8::from(self.finished)));
    }

    /// `PressingBehaviour.start`: a fresh cycle in `mode`.
    pub fn start(&mut self, mode: Mode) {
        self.mode = mode;
        self.running = true;
        self.ticks = 0;
        self.finished = false;
    }

    /// `PressingBehaviour.tick`'s cycle, without the parts that need a world (sounds,
    /// particles, basin and world processing): advances a running press by `speed`.
    pub fn tick(&mut self, speed: f32) -> Tick {
        if !self.running {
            return Tick::Idle;
        }
        let down = self.ticks == HEAD_DOWN && speed != 0.0;
        if self.ticks > CYCLE {
            self.finished = true;
            self.running = false;
            return Tick::Done;
        }
        let before = self.ticks;
        self.ticks += tick_speed(speed);
        if before < HEAD_DOWN && self.ticks >= HEAD_DOWN {
            self.ticks = HEAD_DOWN;
        }
        if down { Tick::Down } else { Tick::Moving }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_speed_is_create_s_lerp() {
        assert_eq!(
            [0.0, 1.0, 16.0, 32.0, 256.0, 512.0, -64.0].map(tick_speed),
            [0, 1, 2, 4, 30, 60, 8]
        );
    }

    #[test]
    fn the_head_goes_down_cubically_and_back_linearly() {
        assert_eq!(head_offset(0.0), 0.0);
        assert_eq!(head_offset(60.0), 0.125);
        assert_eq!(head_offset(120.0), 1.0);
        assert_eq!(head_offset(159.0), 1.0);
        assert_eq!(head_offset(200.0), 0.5);
        assert_eq!(head_offset(240.0), 0.0);
        // `Math.abs`: a client's -120 ticks is the same head.
        assert_eq!(head_offset(-120.0), 1.0);
    }

    #[test]
    fn mode_ordinals_round_trip() {
        for mode in [Mode::World, Mode::Belt, Mode::Basin] {
            assert_eq!(Mode::from_index(mode.index()), mode);
        }
        assert_eq!(Mode::from_index(7), Mode::World);
        assert_eq!(Mode::default(), Mode::World);
        assert_eq!(Mode::Belt.head_offset(), 1.1875);
    }

    #[test]
    fn the_cycle_advances_by_speed_and_stops_at_the_head() {
        let mut press = Press::default();
        assert_eq!(press.tick(32.0), Tick::Idle, "not running");
        press.start(Mode::Belt);
        // 32 rpm: 4 cycle ticks a game tick.
        for _ in 0..30 {
            assert_eq!(press.tick(32.0), Tick::Moving);
        }
        assert_eq!(press.ticks, 120, "clamped at the head");
        // The next tick is at the head, and only then does the head go down.
        assert_eq!(press.tick(32.0), Tick::Down);
        assert_eq!(press.ticks, 124);
    }

    #[test]
    fn a_cycle_ends_after_240_ticks() {
        let mut press = Press::default();
        press.start(Mode::Belt);
        let mut last = Tick::Moving;
        let mut game_ticks = 0;
        while last != Tick::Done {
            last = press.tick(512.0);
            game_ticks += 1;
        }
        // At 60 cycle ticks a tick, 240 ticks take 5 ticks, and the 5th ends it.
        assert!(game_ticks <= 6, "{game_ticks}");
        assert!(!press.running);
        assert!(press.finished);
    }

    #[test]
    fn a_stopped_shaft_freezes_the_cycle() {
        let mut press = Press::default();
        press.start(Mode::Belt);
        press.ticks = 60;
        assert_eq!(press.tick(0.0), Tick::Moving);
        assert_eq!(press.ticks, 60);
    }

    #[test]
    fn the_state_round_trips_through_its_saved_keys() {
        let press = Press {
            running: true,
            ticks: 124,
            mode: Mode::Belt,
            finished: false,
        };
        let mut data = Compound::default();
        press.write(&mut data);
        assert_eq!(Press::from_data(&data), press);
        assert_eq!(data.get(&key("Ticks")), Some(&Tag::Int(124)));
        // A compound with no keys, or foreign ones, is the default press.
        assert_eq!(Press::from_data(&Compound::default()), Press::default());
        let mut foreign = Compound::default();
        foreign.insert(key("Ticks"), Tag::Long(9));
        assert_eq!(Press::from_data(&foreign).ticks, 0);
    }

    #[test]
    fn start_resets_the_cycle() {
        let mut press = Press {
            running: false,
            ticks: 240,
            mode: Mode::World,
            finished: true,
        };
        press.start(Mode::Belt);
        assert_eq!(
            press,
            Press {
                running: true,
                ticks: 0,
                mode: Mode::Belt,
                finished: false
            }
        );
    }
}
