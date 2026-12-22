//! The automatic clutches (`AutoClutchBlock`, `AutoClutchBlockEntity`): a shaft that lets go
//! while what it reads of its network, the stress in use, left or in all or the speed, is less
//! than, equal to or greater than a set value. A click opens its settings, a comparator reads how
//! near the value is, and a display link shows it.

use crate::create_kinetics;
use mod_api::{
    AnalogOutputEvent, BlockEntityRef, BlockPart, BlockState, BlockUpdateFlags, Button, ClientHost,
    Compound, HasAnalogOutputEvent, HostBlockStates, HostSide, InteractionResult, LevelHost,
    LevelRandomHost, LevelRef, NeighbourUpdate, PayloadId, PlayerRef, Registrar,
    ScreenInitPostEvent, ScreenRenderPostEvent, ServerHost, Tag, Text, TextField, ToServer,
    UseWithoutItemEvent, Wire,
};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

const MOD_ID: &str = "createcasing";

/// The saved keys, as upstream's.
const VALUE: &str = "configuredValue";
const MODE: &str = "mode";
const OPERATION: &str = "operation";
/// What the comparator last read, so it is told only of a change.
const OUTPUT: &str = "comparatorOutput";

/// `AutoClutchBlockEntity.BASE_STRESS`.
const BASE_STRESS: i32 = 1024;

/// `BlockEntityConfigurationPacket.maxRange`, past the block's own edge.
const RANGE: f64 = 20.0;

/// What a clutch reads (`AutoClutchBlockEntity.Mode`), by name.
pub const MODES: [&str; 4] = ["used_stress", "remaining_stress", "max_stress", "speed"];
/// How it compares it (`AutoClutchBlockEntity.Operation`), by name, with its sign.
pub const OPERATIONS: [(&str, &str); 3] = [("less", "<"), ("equals", "="), ("greater", ">")];

pub fn is_clutch(id: &str) -> bool {
    id.starts_with("createcasing:") && id.ends_with("_automatic_clutch")
}

/// What a clutch is set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub value: i32,
    pub mode: usize,
    pub operation: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self { value: BASE_STRESS, mode: 0, operation: 2 }
    }
}

/// The figures of the clutch's network.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures {
    pub stress: f32,
    pub capacity: f32,
    pub speed: f32,
}

impl Settings {
    /// What `data` holds; a clutch placed before it was ever set has none of the keys.
    pub fn read(data: &Compound) -> Self {
        let name = |key: &str| match data.get(&key.into()) {
            Some(Tag::String(s)) => s.to_string().ok(),
            _ => None,
        };
        let default = Self::default();
        let mode = name(MODE).and_then(|n| MODES.iter().position(|m| *m == n));
        let operation = name(OPERATION).and_then(|n| OPERATIONS.iter().position(|(o, _)| *o == n));
        Self {
            value: match data.get(&VALUE.into()) {
                Some(Tag::Int(v)) => (*v).max(0),
                _ => default.value,
            },
            mode: mode.unwrap_or(default.mode),
            operation: operation.unwrap_or(default.operation),
        }
    }

    /// The settings a client asks for: one out of range takes upstream's `byId` default.
    pub fn asked(value: i32, mode: i32, operation: i32) -> Self {
        let within = |i: i32, n: usize| usize::try_from(i).ok().filter(|i| *i < n);
        let default = Self::default();
        Self {
            value: value.max(0),
            mode: within(mode, MODES.len()).unwrap_or(default.mode),
            operation: within(operation, OPERATIONS.len()).unwrap_or(default.operation),
        }
    }

    pub fn write(self) -> Compound {
        Compound::from([
            (VALUE.into(), Tag::Int(self.value)),
            (MODE.into(), Tag::String(MODES[self.mode].into())),
            (OPERATION.into(), Tag::String(OPERATIONS[self.operation].0.into())),
        ])
    }

    /// The figure the mode reads, as a whole number.
    fn figure(self, f: Figures) -> i32 {
        (match self.mode {
            0 => f.stress,
            1 => f.capacity - f.stress,
            2 => f.capacity,
            _ => f.speed.abs(),
        }) as i32
    }

    /// Whether the clutch lets go (`Operation.isValid`).
    pub fn lets_go(self, f: Figures) -> bool {
        let figure = self.figure(f);
        match self.operation {
            0 => figure < self.value,
            1 => figure == self.value,
            _ => figure > self.value,
        }
    }

    /// `calculatePercentage`: the figure as a share of the value.
    pub fn share(self, f: Figures) -> f32 {
        self.figure(f) as f32 / self.value as f32
    }

    /// `getComparatorOutput`.
    pub fn output(self, f: Figures) -> i32 {
        if self.lets_go(f) { 15 } else { (self.share(f) * 15.0).clamp(0.0, 15.0) as i32 }
    }

    /// `PercentOrProgressBarDisplaySource.formatNumeric`.
    pub fn shown(self, f: Figures) -> String {
        format!("{}%", ((self.share(f) * 100.0) as i32).clamp(0, 100))
    }
}

/// The clutch's own keys its clients read: the settings its screen opens with.
pub fn synced(data: &Compound) -> Option<Compound> {
    let own: Compound = [VALUE, MODE, OPERATION]
        .into_iter()
        .filter_map(|key| Some((key.into(), data.get(&key.into())?.clone())))
        .collect();
    (!own.is_empty()).then_some(own)
}

/// The network of the clutch at `pos`; none while Create doesn't know the block.
fn figures(level: LevelRef, pos: [i32; 3]) -> Option<Figures> {
    let stress = create_kinetics::stress(level, pos)?;
    let speed = create_kinetics::theoretical_speed(level, pos)?;
    Some(Figures { stress: stress.impact, capacity: stress.capacity, speed })
}

/// `AutoClutchBlockEntity.tick` on the server.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let data = be.data(&*host).unwrap_or_default();
    let settings = Settings::read(&data);
    let Some(figures) = figures(level, pos) else {
        return;
    };
    let output = settings.output(figures);
    if !matches!(data.get(&OUTPUT.into()), Some(Tag::Int(old)) if *old == output) {
        let _ = be.merge_data_quiet(host, Compound::from([(OUTPUT.into(), Tag::Int(output))]));
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
    }
    let active = if settings.lets_go(figures) { "true" } else { "false" };
    let next = {
        let facts = host.block_states();
        if state.property(&facts, "active").ok().flatten() == Some(active) {
            return;
        }
        state.with(&facts, "active", active)
    };
    if let Ok(next) = next {
        let _ = level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS);
        let _ = create_kinetics::refresh(host, level, pos);
    }
}

// ---------------------------------------------------------------------------------------------
// The settings screen (`AutoClutchScreen`)

/// `ConfigureAutoClutchPacket`.
#[derive(Clone, Debug, Wire)]
struct Configure {
    x: i32,
    y: i32,
    z: i32,
    value: i32,
    mode: i32,
    operation: i32,
}

static TO_SERVER: OnceLock<ToServer<Configure>> = OnceLock::new();
static SCREEN: Mutex<Option<([i32; 3], Settings)>> = Mutex::new(None);

fn screen() -> MutexGuard<'static, Option<([i32; 3], Settings)>> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `Player.canInteractWithBlock`: the eyes within reach and `RANGE` of the block's box.
fn in_reach(eyes: [f64; 3], pos: [i32; 3]) -> bool {
    let square: f64 = (0..3)
        .map(|i| {
            let low = f64::from(pos[i]);
            (low - eyes[i]).max(eyes[i] - (low + 1.0)).max(0.0).powi(2)
        })
        .sum();
    let reach = RANGE + 4.5;
    square < reach * reach
}

fn configure(host: &mut dyn ServerHost, player: PlayerRef, msg: &Configure) {
    let pos = [msg.x, msg.y, msg.z];
    if player.is_spectator(&*host) == Some(true) || player.may_build(&*host) != Some(true) {
        return;
    }
    let Some(at) = player.entity().position(&*host) else {
        return;
    };
    if !in_reach([at[0], at[1] + 1.62, at[2]], pos) {
        return;
    }
    let Some(level) = player.level(&*host) else {
        return;
    };
    let ours = level
        .block_state(&*host, pos)
        .and_then(|s| s.block().id(&*host))
        .is_some_and(is_clutch);
    if !ours {
        return;
    }
    if let Some(be) = host.block_entity(level, pos) {
        let settings = Settings::asked(msg.value, msg.mode, msg.operation);
        let _ = be.merge_data(host, settings.write());
        let _ = be.sync(host);
    }
}

/// Changes the open screen's settings and tells the server.
fn change(host: &mut dyn ClientHost, change: impl FnOnce(&mut Settings)) -> Option<Settings> {
    let (pos, settings) = {
        let mut open = screen();
        let (pos, settings) = open.as_mut()?;
        change(settings);
        (*pos, *settings)
    };
    if let Some(channel) = TO_SERVER.get() {
        let _ = channel.send(
            host,
            &Configure {
                x: pos[0],
                y: pos[1],
                z: pos[2],
                value: settings.value,
                mode: settings.mode as i32,
                operation: settings.operation as i32,
            },
        );
    }
    Some(settings)
}

fn mode_text(settings: Settings) -> Text {
    let key = format!("createcasing.auto_clutch.mode.{}", MODES[settings.mode]);
    Text::translate(&key, vec![])
}

fn operation_text(settings: Settings) -> Text {
    Text::literal(OPERATIONS[settings.operation].1)
}

/// The value a text field holds, or none while it isn't one.
fn typed(text: &str) -> Option<i32> {
    text.trim().parse::<i32>().ok().filter(|v| *v >= 0)
}

pub fn screen_init(host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let Some((_, settings)) = *screen() else {
        return;
    };
    let x = (event.screen.rect[2] / 2.0 - 100.0).floor();
    let y = (event.screen.rect[3] / 2.0 - 30.0).floor();
    event.widgets.add_button(Button::new(
        [x, y, 200.0, 20.0],
        mode_text(settings),
        |button, host| {
            if let Some(now) = change(host, |s| s.mode = (s.mode + 1) % MODES.len()) {
                button.message = mode_text(now);
            }
        },
    ));
    event.widgets.add_button(Button::new(
        [x, y + 24.0, 24.0, 20.0],
        operation_text(settings),
        |button, host| {
            if let Some(now) = change(host, |s| s.operation = (s.operation + 1) % OPERATIONS.len()) {
                button.message = operation_text(now);
            }
        },
    ));
    let field = event.widgets.add_text_field(
        TextField::new([x + 28.0, y + 24.0, 172.0, 20.0], 10)
            .value(settings.value.to_string())
            .hint(Text::translate("createcasing.auto_clutch.configured_value", vec![]))
            .on_change(|text, host| {
                if let Some(value) = typed(text) {
                    let _ = change(host, |s| s.value = value);
                }
            }),
    );
    event.widgets.set_initial_focus(field);
    event.widgets.add_button(Button::new(
        [x, y + 48.0, 200.0, 20.0],
        Text::translate("gui.done", vec![]),
        |_, host| {
            host.close_screen();
        },
    ));
}

pub fn screen_render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let Some((pos, _)) = *screen() else {
        return;
    };
    let title = create_kinetics::client_level(host)
        .and_then(|level| level.block_state(host, pos))
        .and_then(|state| state.block().id(host))
        .map(|id| format!("block.{}", id.replace(':', ".")))
        .and_then(|key| host.translate(&key));
    let Some(title) = title else {
        return;
    };
    let draw = &mut *event.draw;
    let [width, height] = draw.size();
    let x = (width - draw.text_width(&title)) / 2.0;
    draw.text(&title, [x, (height / 2.0 - 44.0).floor()], 0xFFFF_FFFF, true);
}

struct ClutchPart;

#[mod_api::sunrise_part]
impl BlockPart for ClutchPart {
    /// `AutoClutchBlock.useWithoutItem`: the screen, whatever the hand holds.
    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if let HostSide::Client(host) = host {
            let pos = event.click.pos;
            let level = create_kinetics::client_level(&*host)?;
            let data = host
                .block_entity(level, pos)
                .and_then(|be: BlockEntityRef| be.data(&*host))
                .unwrap_or_default();
            *screen() = Some((pos, Settings::read(&data)));
            host.mod_screen_open(MOD_ID);
        }
        Some(InteractionResult::Success)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let data = level
            .block_entity([event.pos.x, event.pos.y, event.pos.z])
            .and_then(|be| level.block_entity_data(be));
        if let Some(Tag::Int(output)) = data.as_ref().and_then(|d| d.get(&OUTPUT.into())) {
            event.output = (*output).clamp(0, 15);
        }
    }
}

pub fn register(r: &mut dyn Registrar, clutches: &[&str]) {
    for id in clutches {
        let key = r.block_key(id);
        r.block_part(key, ClutchPart);
        #[cfg(not(test))]
        {
            use create::api::display::{DisplaySource, register_source};
            let _ = register_source(
                id,
                DisplaySource::new("createcasing:auto_clutch", "Automatic Clutch", |q| {
                    let data = q.host.block_entity(q.level, q.pos).and_then(|be| be.data(q.host));
                    let settings = Settings::read(&data.unwrap_or_default());
                    figures(q.level, q.pos).map(|f| settings.shown(f)).into_iter().collect()
                }),
            );
        }
    }
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let to_server = view.play_to_server_typed::<Configure>(
        PayloadId("createcasing:configure_auto_clutch".into()),
        |msg, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            configure(host, player, &msg);
            Ok(())
        },
    );
    let _ = TO_SERVER.set(to_server);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(stress: f32, capacity: f32, speed: f32) -> Figures {
        Figures { stress, capacity, speed }
    }

    #[test]
    fn a_new_clutch_lets_go_above_1024_stress_in_use() {
        let new = Settings::read(&Compound::new());
        assert!(!new.lets_go(network(0.0, 0.0, 0.0)));
        assert!(!new.lets_go(network(1024.0, 9000.0, 64.0)));
        assert!(new.lets_go(network(1025.0, 9000.0, 64.0)));
    }

    #[test]
    fn each_mode_reads_its_own_figure() {
        let f = network(300.0, 1000.0, -64.0);
        for (mode, figure) in [300, 700, 1000, 64].into_iter().enumerate() {
            let s = Settings { value: figure, mode, operation: 1 };
            assert!(s.lets_go(f), "{}", MODES[mode]);
            assert!(!Settings { operation: 0, ..s }.lets_go(f));
            assert!(!Settings { operation: 2, ..s }.lets_go(f));
            assert!(Settings { value: figure + 1, operation: 0, ..s }.lets_go(f));
            assert!(Settings { value: figure - 1, operation: 2, ..s }.lets_go(f));
        }
    }

    #[test]
    fn comparators_and_displays_read_the_share_of_the_value() {
        let s = Settings::default();
        assert_eq!(s.output(network(512.0, 2000.0, 1.0)), 7);
        assert_eq!(s.shown(network(512.0, 2000.0, 1.0)), "50%");
        assert_eq!(s.output(network(2000.0, 4000.0, 1.0)), 15);
        assert_eq!(s.shown(network(2000.0, 4000.0, 1.0)), "100%");
        // Letting go, a comparator reads 15 whatever the share is.
        let below = Settings { operation: 0, ..s };
        assert_eq!(below.output(network(0.0, 0.0, 0.0)), 15);
        assert_eq!(below.shown(network(0.0, 0.0, 0.0)), "0%");
        // A value of 0 divides by nothing.
        let zero = Settings { value: 0, ..s };
        assert_eq!(zero.output(network(0.0, 0.0, 0.0)), 0);
        assert_eq!(zero.shown(network(0.0, 0.0, 0.0)), "0%");
    }

    #[test]
    fn settings_are_saved_under_upstreams_keys() {
        for mode in 0..MODES.len() {
            for operation in 0..OPERATIONS.len() {
                let s = Settings { value: 77, mode, operation };
                assert_eq!(Settings::read(&s.write()), s);
                assert_eq!(synced(&s.write()), Some(s.write()));
            }
        }
        let saved = Settings::default().write();
        assert_eq!(saved.get(&"mode".into()), Some(&Tag::String("used_stress".into())));
        assert_eq!(saved.get(&"operation".into()), Some(&Tag::String("greater".into())));
        assert_eq!(synced(&Compound::new()), None);
    }

    #[test]
    fn bad_settings_from_a_client_or_a_save_are_held_in_range() {
        assert_eq!(Settings::asked(-5, 9, -1), Settings { value: 0, mode: 0, operation: 2 });
        assert_eq!(Settings::asked(5, 3, 0), Settings { value: 5, mode: 3, operation: 0 });
        let bad = Compound::from([
            ("configuredValue".into(), Tag::Int(-1)),
            ("mode".into(), Tag::String("torque".into())),
        ]);
        assert_eq!(Settings::read(&bad), Settings { value: 0, ..Settings::default() });
        assert_eq!(typed("12 "), Some(12));
        assert_eq!(typed("-1"), None);
        assert_eq!(typed(""), None);
    }

    #[test]
    fn only_a_player_nearby_sets_a_clutch() {
        assert!(in_reach([0.5, 65.0, 0.5], [0, 64, 0]));
        assert!(in_reach([25.0, 65.0, 0.5], [0, 64, 0]));
        assert!(!in_reach([26.0, 65.0, 0.5], [0, 64, 0]));
    }
}
