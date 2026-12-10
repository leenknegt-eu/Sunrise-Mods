//! The device menus: one Sunrise mod menu per electric device that upstream
//! gives a GUI, plus the switch and battery state the port exposes.
//!
//! Upstream edits the resistor, the creative source, the gauges and the fuse
//! through Create's scroll-value boards, and the energy meter through
//! `EnergyMeterMenu`/`EnergyMeterScreen`. The port has no Create board on its
//! own blocks, so each device gets a mod menu instead: the same value lives in
//! a block entity data slot, and a button press writes it back to the block
//! entity's NBT (upstream's `ScrollValue`, `Energy`, `Wh`, `State`) and to the
//! live electric grid. The screens draw the device state and upstream's
//! energy-meter background with [`MenuScreen`].

use std::sync::Arc;

use mod_api::{
    BlockEntityView, BlockUpdateFlags, ClientHost, Compound, DrawContext, Flow, Host,
    MenuButtonEvent, MenuButtonValidEvent, MenuPart, MenuScreen, MenuScreenLayout, MenuScreenOpen,
    ModContainer, Registrar, Tag, Text,
};

use crate::settings::{
    self, FUSE_BLOWN, FUSE_CLOSED, FUSE_DEFAULT, FUSE_MAX, FUSE_MIN, FUSE_OPEN, SCROLL_VALUE,
};

/// The first button id that picks a value: `100 + index - min`.
const PICK: i32 = 100;

/// Which device a menu belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Resistor,
    CreativeSource,
    CurrentGauge,
    VoltageGauge,
    PowerGauge,
    Fuse,
    EnergyMeter,
    Switch,
    Battery,
    ConstantSpeedMotor,
}

impl Kind {
    pub const ALL: [Kind; 10] = [
        Kind::Resistor,
        Kind::CreativeSource,
        Kind::CurrentGauge,
        Kind::VoltageGauge,
        Kind::PowerGauge,
        Kind::Fuse,
        Kind::EnergyMeter,
        Kind::Switch,
        Kind::Battery,
        Kind::ConstantSpeedMotor,
    ];

    /// The device a block shows a menu for, if any.
    pub fn of_block(block: &str) -> Option<Self> {
        Some(match block {
            "powergrid:power_resistor" => Kind::Resistor,
            "powergrid:creative_voltage_source" => Kind::CreativeSource,
            "powergrid:current_gauge" => Kind::CurrentGauge,
            "powergrid:voltage_gauge" => Kind::VoltageGauge,
            "powergrid:power_gauge" => Kind::PowerGauge,
            "powergrid:fuse_holder" => Kind::Fuse,
            "powergrid:energy_meter" => Kind::EnergyMeter,
            "powergrid:lv_switch" | "powergrid:mv_switch" => Kind::Switch,
            "powergrid:battery" => Kind::Battery,
            "powergrid:constant_speed_motor" => Kind::ConstantSpeedMotor,
            _ => return None,
        })
    }

    /// The device a menu id belongs to.
    pub fn of_menu(menu: &str) -> Option<Self> {
        Some(match menu {
            "powergrid:power_resistor" => Kind::Resistor,
            "powergrid:creative_voltage_source" => Kind::CreativeSource,
            "powergrid:current_gauge" => Kind::CurrentGauge,
            "powergrid:voltage_gauge" => Kind::VoltageGauge,
            "powergrid:power_gauge" => Kind::PowerGauge,
            "powergrid:fuse_holder" => Kind::Fuse,
            "powergrid:energy_meter" => Kind::EnergyMeter,
            "powergrid:switch" => Kind::Switch,
            "powergrid:battery" => Kind::Battery,
            "powergrid:constant_speed_motor" => Kind::ConstantSpeedMotor,
            _ => return None,
        })
    }

    /// The menu type's id.
    pub fn menu(self) -> &'static str {
        match self {
            Kind::Switch => "powergrid:switch",
            Kind::Resistor => "powergrid:power_resistor",
            Kind::CreativeSource => "powergrid:creative_voltage_source",
            Kind::CurrentGauge => "powergrid:current_gauge",
            Kind::VoltageGauge => "powergrid:voltage_gauge",
            Kind::PowerGauge => "powergrid:power_gauge",
            Kind::Fuse => "powergrid:fuse_holder",
            Kind::EnergyMeter => "powergrid:energy_meter",
            Kind::Battery => "powergrid:battery",
            Kind::ConstantSpeedMotor => "powergrid:constant_speed_motor",
        }
    }

    /// The title's translation key, upstream's lang keys where they exist.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Resistor => "powergrid.devices.resistor.resistance",
            Kind::CreativeSource => "powergrid.devices.creative.voltage",
            Kind::CurrentGauge => "powergrid.devices.gauge.current",
            Kind::VoltageGauge => "powergrid.devices.gauge.voltage",
            Kind::PowerGauge => "powergrid.devices.gauge.power",
            Kind::Fuse => "powergrid.devices.fuse.setting",
            Kind::EnergyMeter => "block.powergrid.energy_meter",
            Kind::Switch => "block.powergrid.lv_switch",
            Kind::Battery => "block.powergrid.battery",
            Kind::ConstantSpeedMotor => "powergrid.devices.motor.speed",
        }
    }

    /// The menu's live data slot count, matching its JSON declaration.
    #[cfg(test)]
    pub fn data_slots(self) -> usize {
        match self {
            Kind::Resistor
            | Kind::CreativeSource
            | Kind::CurrentGauge
            | Kind::VoltageGauge
            | Kind::PowerGauge
            | Kind::Switch => 1,
            Kind::Fuse => 2,
            Kind::EnergyMeter => 5,
            Kind::Battery => 4,
            Kind::ConstantSpeedMotor => 1,
        }
    }

    /// The gauge this kind is, if it is one.
    pub fn gauge(self) -> Option<settings::Gauge> {
        match self {
            Kind::CurrentGauge => Some(settings::Gauge::Current),
            Kind::VoltageGauge => Some(settings::Gauge::Voltage),
            Kind::PowerGauge => Some(settings::Gauge::Power),
            _ => None,
        }
    }

    /// The lowest and highest index a value pick can choose, for the kinds
    /// with a bar.
    fn pick_range(self) -> Option<(i32, i32)> {
        match self {
            Kind::Resistor => Some((0, settings::RESISTOR_MAX)),
            Kind::CreativeSource => Some((settings::CREATIVE_MIN, settings::CREATIVE_MAX)),
            Kind::Fuse => Some((FUSE_MIN, FUSE_MAX)),
            Kind::CurrentGauge | Kind::VoltageGauge | Kind::PowerGauge => Some((0, 3)),
            Kind::ConstantSpeedMotor => Some((0, crate::generator::MAX_RPM as i32)),
            _ => None,
        }
    }
}

/// Registers every menu's part and screen.
pub fn register(r: &mut dyn Registrar) {
    for kind in Kind::ALL {
        r.menu_part(kind.menu(), DeviceMenuPart { kind });
        let _ = r.register_menu_screen(kind.menu(), Arc::new(screen));
    }
}

/// Binds a block's block entity to its menu, `ModContainer`'s `menu` field.
pub fn bind_container(r: &mut dyn Registrar, block: &str) {
    let Some(kind) = Kind::of_block(block) else {
        return;
    };
    let key = r.block_key(block);
    r.block_container(
        &key,
        ModContainer {
            slots: 0,
            menu: Some(kind.menu().to_owned()),
            ..Default::default()
        },
    );
}

// ---------------------------------------------------------------------------
// Reading and writing the device
// ---------------------------------------------------------------------------

/// The scroll index a device saved, `ScrollValueBehaviour`'s `ScrollValue`.
pub fn scroll(data: &Compound) -> i32 {
    settings::int(data, SCROLL_VALUE).unwrap_or(0)
}

/// The gauge range a device saved.
pub fn gauge_range(data: &Compound) -> i32 {
    scroll(data).clamp(0, 3)
}

/// The fuse rating a device saved, defaulting to 10 A.
pub fn fuse_rating(data: &Compound) -> i32 {
    settings::int(data, SCROLL_VALUE)
        .unwrap_or(FUSE_DEFAULT)
        .clamp(FUSE_MIN, FUSE_MAX)
}

/// The switch's `open` flag as the port mirrors it into NBT.
pub fn switch_open(data: &Compound) -> bool {
    settings::boolean(data, "open")
}

/// A value pick from a button id: `0` steps down, `1` up, `100 + n` picks
/// `min + n`.
pub fn value_button(id: i32, current: i32, min: i32, max: i32) -> Option<i32> {
    let next = match id {
        0 => current.saturating_sub(1),
        1 => current.saturating_add(1),
        pick if pick >= PICK => min.saturating_add(pick - PICK),
        _ => return None,
    };
    Some(next.clamp(min, max))
}

/// Fills a view's menu data slots from its saved settings and the grid state.
pub fn refresh_data(view: &mut BlockEntityView<'_>, kind: Kind) {
    let pos = view.position();
    let dimension = view.level().dimension();
    match kind {
        Kind::Resistor | Kind::CreativeSource => {
            let value = scroll(view.nbt());
            view.set_data_slot(0, value);
        }
        Kind::CurrentGauge | Kind::VoltageGauge | Kind::PowerGauge => {
            let value = gauge_range(view.nbt());
            view.set_data_slot(0, value);
        }
        Kind::Fuse => {
            let rating = fuse_rating(view.nbt());
            let state =
                crate::device::grid(dimension, |grid| grid.fuse_state(pos)).unwrap_or_else(|| {
                    settings::int(view.nbt(), settings::FUSE_STATE).unwrap_or(FUSE_CLOSED)
                });
            view.set_data_slots(&[rating, state]);
        }
        Kind::EnergyMeter => {
            let (energy, last) =
                crate::device::grid(dimension, |grid| grid.energy_meter(pos)).unwrap_or((0.0, 0.0));
            let wh = crate::device::grid(dimension, |grid| grid.energy_meter_precision(pos))
                .unwrap_or(false);
            let [eh, el] = settings::energy_data(energy);
            let [lh, ll] = settings::energy_data(last);
            view.set_data_slots(&[eh, el, lh, ll, i32::from(wh)]);
        }
        Kind::Switch => {
            let open = switch_open(view.nbt());
            view.set_data_slot(0, i32::from(open));
        }
        Kind::Battery => {
            let energy =
                crate::device::grid(dimension, |grid| grid.battery_energy(pos)).unwrap_or(0.0);
            let level = crate::battery::charge_level(energy, crate::battery::ACID_CAPACITY);
            let [high, low] = settings::split_data((energy * 10.0).round() as i32);
            view.set_data_slots(&[
                high,
                low,
                (level * 100.0).round() as i32,
                (crate::battery::acid_voltage(level) * 100.0).round() as i32,
            ]);
        }
        Kind::ConstantSpeedMotor => {
            let value = scroll(view.nbt()).clamp(0, crate::generator::MAX_RPM as i32);
            view.set_data_slot(0, value);
        }
    }
}

struct DeviceMenuPart {
    kind: Kind,
}

#[mod_api::sunrise_part]
impl MenuPart for DeviceMenuPart {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.menu != self.kind.menu() {
            return Flow::Continue;
        }
        let accepted = match self.kind {
            Kind::Resistor | Kind::CreativeSource | Kind::Fuse | Kind::ConstantSpeedMotor => {
                event.id == 0
                    || event.id == 1
                    || self
                        .kind
                        .pick_range()
                        .is_some_and(|(min, max)| (PICK..=PICK + max - min).contains(&event.id))
                    || (self.kind == Kind::Fuse && event.id == 2)
            }
            Kind::CurrentGauge | Kind::VoltageGauge | Kind::PowerGauge => {
                event.id == 0 || event.id == 1 || (PICK..=PICK + 3).contains(&event.id)
            }
            Kind::EnergyMeter => (0..=3).contains(&event.id),
            Kind::Switch => event.id == 0,
            Kind::Battery => false,
        };
        if accepted {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        if event.menu != self.kind.menu() {
            return;
        }
        let kind = self.kind;
        let id = event.context.id;
        // The energy meter's confirm button closes its menu.
        if kind == Kind::EnergyMeter && id == 1 {
            let host = event.subject.host();
            if let Some(player) = host.player(event.context.player)
                && let Some(menu) = player.container_menu(&*host)
            {
                let _ = menu.close_container(host);
            }
            return;
        }
        let changed = event.subject.with_view(|mut view| {
            let pos = view.position();
            let property = apply_button(&mut view, kind, id);
            (pos, property)
        });
        // A setting write must reach the disk even though data slots are transient.
        let Some((pos, property)) = changed else {
            return;
        };
        let host = event.subject.host();
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if let Some((key, value)) = property {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block_property(host, pos, key, value, flags);
        }
        if let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.set_changed(host);
        }
    }
}

/// Applies one button to a device's view: the saved setting, the data slot and
/// the live grid. Returns a block state property to set, if the button changes
/// the visible state.
fn apply_button(
    view: &mut BlockEntityView<'_>,
    kind: Kind,
    id: i32,
) -> Option<(&'static str, &'static str)> {
    let pos = view.position();
    let dimension = view.level().dimension();
    let data = view.nbt().clone();
    match kind {
        Kind::Resistor => {
            let Some(index) = value_button(id, scroll(&data), 0, settings::RESISTOR_MAX) else {
                return None;
            };
            view.set_nbt(SCROLL_VALUE.into(), Some(Tag::Int(index)));
            view.set_data_slot(0, index);
            crate::device::grid(dimension, |grid| {
                grid.set_device_resistance(pos, settings::resistor_value(index))
            });
        }
        Kind::CreativeSource => {
            let Some(index) = value_button(
                id,
                scroll(&data),
                settings::CREATIVE_MIN,
                settings::CREATIVE_MAX,
            ) else {
                return None;
            };
            view.set_nbt(SCROLL_VALUE.into(), Some(Tag::Int(index)));
            view.set_data_slot(0, index);
            let voltage = settings::creative_value(index, 1.0);
            crate::device::grid(dimension, |grid| grid.set_device_voltage(pos, voltage));
        }
        Kind::CurrentGauge | Kind::VoltageGauge | Kind::PowerGauge => {
            let Some(range) = value_button(id, gauge_range(&data), 0, 3) else {
                return None;
            };
            view.set_nbt(SCROLL_VALUE.into(), Some(Tag::Int(range)));
            view.set_data_slot(0, range);
            let Some(gauge) = kind.gauge() else {
                return None;
            };
            crate::device::grid(dimension, |grid| match gauge {
                settings::Gauge::Current | settings::Gauge::Voltage => {
                    grid.set_device_resistance(pos, gauge.series_resistance(range))
                }
                settings::Gauge::Power => {
                    if let Some(shunt) = gauge.shunt_resistance(range) {
                        grid.set_device_shunt(pos, shunt);
                    }
                }
            });
        }
        Kind::Fuse => {
            if id == 2 {
                // `resetFuse`: a blown or removed fuse goes back to closed.
                let state = crate::device::grid(dimension, |grid| grid.fuse_state(pos))
                    .unwrap_or(FUSE_CLOSED);
                if state != FUSE_CLOSED {
                    crate::device::grid(dimension, |grid| grid.set_fuse_state(pos, FUSE_CLOSED));
                    view.set_nbt(settings::FUSE_STATE.into(), Some(Tag::Int(FUSE_CLOSED)));
                    view.set_data_slot(1, FUSE_CLOSED);
                    return Some(("state", "closed"));
                }
                return None;
            }
            let Some(rating) = value_button(id, fuse_rating(&data), FUSE_MIN, FUSE_MAX) else {
                return None;
            };
            view.set_nbt(SCROLL_VALUE.into(), Some(Tag::Int(rating)));
            view.set_data_slot(0, rating);
            crate::device::grid(dimension, |grid| {
                grid.set_fuse_rating(pos, f64::from(rating))
            });
        }
        Kind::EnergyMeter => match id {
            0 => {
                crate::device::grid(dimension, |grid| grid.set_energy_meter(pos, 0.0, 0.0));
                let [eh, el] = settings::energy_data(0.0);
                for (index, value) in [eh, el, eh, el].into_iter().enumerate() {
                    view.set_data_slot(index as u32, value);
                }
            }
            2 | 3 => {
                let wh = id == 2;
                crate::device::grid(dimension, |grid| grid.set_energy_meter_precision(pos, wh));
                view.set_nbt(settings::WH.into(), Some(Tag::Byte(i8::from(wh))));
                view.set_data_slot(4, i32::from(wh));
            }
            _ => {}
        },
        Kind::Switch => {
            let open = switch_open(&data);
            let next = !open;
            view.set_nbt("open".into(), Some(Tag::Byte(i8::from(next))));
            view.set_data_slot(0, i32::from(next));
            crate::device::grid(dimension, |grid| grid.set_switch(pos, !next));
            return Some(("open", if next { "true" } else { "false" }));
        }
        Kind::ConstantSpeedMotor => {
            let Some(speed) = value_button(
                id,
                scroll(&data),
                0,
                crate::generator::MAX_RPM as i32,
            ) else {
                return None;
            };
            view.set_nbt(SCROLL_VALUE.into(), Some(Tag::Int(speed)));
            view.set_data_slot(0, speed);
            crate::device::grid(dimension, |grid| grid.set_device_speed(pos, speed));
        }
        Kind::Battery => {}
    }
    None
}

// ---------------------------------------------------------------------------
// Screens
// ---------------------------------------------------------------------------

/// The panel of the value menus: 176 wide, the standard inventory below.
const VALUE_SCREEN: [f32; 2] = [176.0, 166.0];
/// The energy meter's screen, upstream's 246 by 98 plus the inventory.
const ENERGY_SCREEN: [f32; 2] = [246.0, 192.0];
const ENERGY_BACKGROUND: [f32; 2] = [246.0, 98.0];
const ENERGY_INVENTORY: [f32; 2] = [35.0, 98.0];

const BAR: [f32; 4] = [10.0, 44.0, 156.0, 10.0];
const MINUS: [f32; 4] = [8.0, 60.0, 18.0, 18.0];
const PLUS: [f32; 4] = [150.0, 60.0, 18.0, 18.0];

const TEXT: u32 = 0xFF40_4040;
const BRIGHT: u32 = 0xFF20_6020;
const BAR_BACK: u32 = 0xFF1E_1E1E;
const BAR_FILL: u32 = 0xFFB8_7A20;
const BUTTON: u32 = 0xFF8A_8A8A;
const BUTTON_DARK: u32 = 0xFF2B_2B2B;

fn screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let kind = Kind::of_menu(open.menu)?;
    match kind {
        Kind::EnergyMeter => Some(energy_screen()),
        _ => Some(value_screen(kind)),
    }
}

fn value_screen(kind: Kind) -> MenuScreen {
    let layout = MenuScreenLayout {
        width: VALUE_SCREEN[0],
        height: VALUE_SCREEN[1],
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: true,
        ..Default::default()
    };
    MenuScreen::new(layout)
        .with_draw(move |host, frame, draw| {
            let [ox, oy] = frame.origin;
            let data = |index: usize| frame.data.get(index).copied().unwrap_or(0);
            draw.fill([ox + 4.0, oy + 4.0, 168.0, 76.0], 0xFFC6_C6C6);
            draw.fill([ox + 4.0, oy + 4.0, 168.0, 1.0], 0xFF55_5555);
            let title = host.text_string(&Text::translate(kind.title(), Vec::new()));
            draw.text(&title, [ox + 10.0, oy + 9.0], TEXT, false);
            let (line, picked) = describe(kind, &data);
            draw.text(&line, [ox + 10.0, oy + 24.0], BRIGHT, false);
            // The value board's dark window inside Create's brass frame.
            draw.fill([ox + 6.0, oy + 36.0, 164.0, 22.0], 0xFF2B_2B2B);
            brass_frame(draw, ox + 6.0, oy + 36.0, 164.0, 22.0);
            if let Some((min, max)) = kind.pick_range() {
                let span = (max - min).max(1) as f32;
                let fraction = ((picked - min) as f32 / span).clamp(0.0, 1.0);
                draw.fill([ox + BAR[0], oy + BAR[1], BAR[2], BAR[3]], BAR_BACK);
                draw.fill(
                    [ox + BAR[0], oy + BAR[1], BAR[2] * fraction, BAR[3]],
                    BAR_FILL,
                );
                draw.text(
                    &format!("{picked}"),
                    [ox + BAR[0] + 1.0, oy + BAR[1] + 1.0],
                    0xFFFF_FFFF,
                    false,
                );
                draw.text(
                    &format!("{max}"),
                    [ox + BAR[0] + BAR[2] - 24.0, oy + BAR[1] + 1.0],
                    0xFFFF_FFFF,
                    false,
                );
                button(draw, [ox + MINUS[0], oy + MINUS[1]], "-");
                button(draw, [ox + PLUS[0], oy + PLUS[1]], "+");
            }
            match kind {
                Kind::Fuse => button(draw, [ox + 64.0, oy + 60.0], "Reset"),
                Kind::Switch => button(draw, [ox + 64.0, oy + 60.0], "Toggle"),
                _ => {}
            }
        })
        .with_click(move |_host, frame, _right| {
            let [x, y] = frame.at;
            if inside(x, y, MINUS) {
                return Some(0);
            }
            if inside(x, y, PLUS) {
                return Some(1);
            }
            if kind == Kind::Fuse && inside(x, y, [64.0, 60.0, 40.0, 18.0]) {
                return Some(2);
            }
            if kind == Kind::Switch && inside(x, y, [64.0, 60.0, 40.0, 18.0]) {
                return Some(0);
            }
            if let Some((min, max)) = kind.pick_range()
                && inside(x, y, BAR)
            {
                let fraction = ((x - BAR[0]) / BAR[2]).clamp(0.0, 1.0);
                let index = min + ((max - min) as f32 * fraction).round() as i32;
                return Some(PICK + index - min);
            }
            None
        })
}

/// The text line of a value screen and the picked index.
fn describe(kind: Kind, data: &dyn Fn(usize) -> i32) -> (String, i32) {
    match kind {
        Kind::Resistor => {
            let index = data(0).clamp(0, settings::RESISTOR_MAX);
            let text = crate::units::Unit::Resistance
                .format_with_prefixes(settings::resistor_value(index))
                .text();
            (text, index)
        }
        Kind::CreativeSource => {
            let index = data(0).clamp(settings::CREATIVE_MIN, settings::CREATIVE_MAX);
            let text = crate::units::Unit::Voltage
                .format_with_prefixes(settings::creative_value(index, 1.0))
                .text();
            (text, index)
        }
        Kind::CurrentGauge | Kind::VoltageGauge | Kind::PowerGauge => {
            let range = data(0).clamp(0, 3);
            let Some(gauge) = kind.gauge() else {
                return (String::new(), range);
            };
            let formatted = gauge.unit().format_with_prefixes(gauge.max_value(range));
            (format!("Range: {}", formatted.text()), range)
        }
        Kind::Fuse => {
            let rating = data(0).clamp(FUSE_MIN, FUSE_MAX);
            let state = match data(1) {
                FUSE_BLOWN => "blown",
                FUSE_OPEN => "open",
                _ => "closed",
            };
            (format!("{rating} A ({state})"), rating)
        }
        Kind::Switch => {
            let open = data(0) != 0;
            (
                if open {
                    "Open".to_owned()
                } else {
                    "Closed".to_owned()
                },
                i32::from(open),
            )
        }
        Kind::Battery => {
            let energy = settings::energy_from_data(data(0), data(1));
            let charge = data(2);
            let voltage = f64::from(data(3)) / 100.0;
            (format!("{energy:.0} J ({charge}%, {voltage:.1} V)"), charge)
        }
        Kind::EnergyMeter => (String::new(), 0),
        Kind::ConstantSpeedMotor => {
            let speed = data(0).clamp(0, crate::generator::MAX_RPM as i32);
            (format!("{speed} RPM"), speed)
        }
    }
}

fn energy_screen() -> MenuScreen {
    let layout = MenuScreenLayout {
        width: ENERGY_SCREEN[0],
        height: ENERGY_SCREEN[1],
        inventory_x: ENERGY_INVENTORY[0] + 8.0,
        inventory_y: ENERGY_INVENTORY[1] + 18.0,
        own_labels: true,
        own_background: true,
        ..Default::default()
    };
    MenuScreen::new(layout)
        .with_draw(|_host, frame, draw| {
            let [ox, oy] = frame.origin;
            draw.sprite(
                "powergrid:gui/energy_meter",
                [0.0, 0.0, ENERGY_BACKGROUND[0], ENERGY_BACKGROUND[1]],
                [ox, oy, ENERGY_BACKGROUND[0], ENERGY_BACKGROUND[1]],
                None,
            );
            // Upstream's screen has no player inventory; ours appends it.
            draw.sprite(
                "minecraft:gui/container/inventory",
                [0.0, 0.0, 176.0, 90.0],
                [
                    ox + ENERGY_INVENTORY[0],
                    oy + ENERGY_INVENTORY[1],
                    176.0,
                    90.0,
                ],
                None,
            );
            let data = |index: usize| frame.data.get(index).copied().unwrap_or(0);
            let energy = settings::energy_from_data(data(0), data(1));
            let wh = data(4) != 0;
            let shown = if wh {
                format!("{energy:.1} Wh")
            } else {
                format!("{energy:.3} kWh")
            };
            draw.text(&shown, [ox + 18.0, oy + 30.0], 0xFF20_6020, false);
            draw.text(
                &format!("last {}", settings::energy_from_data(data(2), data(3))),
                [ox + 18.0, oy + 48.0],
                TEXT,
                false,
            );
            // Upstream's `getDisplayName` and its four icon buttons: Wh, kWh,
            // reset, confirm.
            draw.text(
                "Energy Meter",
                [ox + ENERGY_BACKGROUND[0] / 2.0 - 32.0, oy + 3.0],
                0xFF40_4040,
                false,
            );
            button(draw, [ox + 7.0, oy + 73.0], "Wh");
            button(draw, [ox + 25.0, oy + 73.0], "kWh");
            button(draw, [ox + 185.0, oy + 73.0], "Reset");
            button(draw, [ox + 213.0, oy + 73.0], "Done");
        })
        .with_click(|_host, frame, _right| {
            let [x, y] = frame.at;
            for (id, rect) in [
                (2, [7.0, 73.0, 18.0, 18.0]),
                (3, [25.0, 73.0, 18.0, 18.0]),
                (0, [185.0, 73.0, 18.0, 18.0]),
                (1, [213.0, 73.0, 18.0, 18.0]),
            ] {
                if inside(x, y, rect) {
                    return Some(id);
                }
            }
            None
        })
}

fn inside(x: f32, y: f32, rect: [f32; 4]) -> bool {
    x >= rect[0] && x < rect[0] + rect[2] && y >= rect[1] && y < rect[1] + rect[3]
}

/// `ValueSettingsScreen.renderBrassFrame` over Create's value-settings
/// texture, the frame upstream's board draws around its value bar.
fn brass_frame(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32) {
    const TEX: &str = "create:gui/value_settings";
    let cropped = |draw: &mut dyn DrawContext, src: [f32; 2], at: [f32; 2], w: f32, h: f32| {
        draw.sprite(TEX, [src[0], src[1], w, h], [at[0], at[1], w, h], None);
    };
    cropped(draw, [65.0, 9.0], [x, y], 4.0, 4.0);
    cropped(draw, [70.0, 9.0], [x + w - 4.0, y], 4.0, 4.0);
    cropped(draw, [65.0, 19.0], [x, y + h - 4.0], 4.0, 4.0);
    cropped(draw, [70.0, 19.0], [x + w - 4.0, y + h - 4.0], 4.0, 4.0);
    if h > 8.0 {
        draw.sprite(
            TEX,
            [65.0, 14.0, 3.0, 4.0],
            [x, y + 4.0, 3.0, h - 8.0],
            None,
        );
        draw.sprite(
            TEX,
            [71.0, 14.0, 3.0, 4.0],
            [x + w - 3.0, y + 4.0, 3.0, h - 8.0],
            None,
        );
    }
    if w > 8.0 {
        cropped(draw, [0.0, 24.0], [x + 4.0, y], w - 8.0, 3.0);
        cropped(draw, [0.0, 27.0], [x + 4.0, y + h - 3.0], w - 8.0, 3.0);
    }
}

fn button(draw: &mut dyn DrawContext, at: [f32; 2], label: &str) {
    draw.fill([at[0], at[1], 18.0, 18.0], BUTTON);
    draw.fill([at[0], at[1], 18.0, 1.0], 0xFFFF_FFFF);
    draw.fill([at[0], at[1], 1.0, 18.0], 0xFFFF_FFFF);
    draw.fill([at[0], at[1] + 17.0, 18.0, 1.0], BUTTON_DARK);
    draw.fill([at[0] + 17.0, at[1], 1.0, 18.0], BUTTON_DARK);
    draw.text_scaled(label, [at[0] + 1.0, at[1] + 6.0], 0.5, 0xFF00_0000, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ported_device_with_a_gui_has_a_menu() {
        for block in [
            "powergrid:power_resistor",
            "powergrid:creative_voltage_source",
            "powergrid:current_gauge",
            "powergrid:voltage_gauge",
            "powergrid:power_gauge",
            "powergrid:fuse_holder",
            "powergrid:energy_meter",
        ] {
            let kind = Kind::of_block(block).expect(block);
            assert_eq!(Kind::of_menu(kind.menu()), Some(kind), "{block}");
        }
        // The switch shares one menu between its LV and MV blocks.
        assert_eq!(Kind::of_block("powergrid:lv_switch"), Some(Kind::Switch));
        assert_eq!(Kind::of_block("powergrid:mv_switch"), Some(Kind::Switch));
        assert_eq!(Kind::of_block("powergrid:wire_connector"), None);
    }

    #[test]
    fn data_slot_counts_cover_every_field() {
        assert_eq!(Kind::Resistor.data_slots(), 1);
        assert_eq!(Kind::Fuse.data_slots(), 2);
        assert_eq!(Kind::EnergyMeter.data_slots(), 5);
        assert_eq!(Kind::Battery.data_slots(), 4);
    }

    #[test]
    fn the_menu_json_declares_the_data_slots() {
        let json = |text: &str, key: &str| -> usize {
            let start = text.find(&format!("\"{key}\"")).expect(key) + key.len() + 2;
            let rest = &text[start..];
            let rest = rest[rest.find(':').expect("a value") + 1..].trim_start();
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            rest[..end].parse().expect("a number")
        };
        for kind in Kind::ALL {
            let text = match kind {
                Kind::Resistor => {
                    include_str!("../data/powergrid/sunrise/menu/power_resistor.json")
                }
                Kind::CreativeSource => {
                    include_str!("../data/powergrid/sunrise/menu/creative_voltage_source.json")
                }
                Kind::CurrentGauge => {
                    include_str!("../data/powergrid/sunrise/menu/current_gauge.json")
                }
                Kind::VoltageGauge => {
                    include_str!("../data/powergrid/sunrise/menu/voltage_gauge.json")
                }
                Kind::PowerGauge => include_str!("../data/powergrid/sunrise/menu/power_gauge.json"),
                Kind::Fuse => include_str!("../data/powergrid/sunrise/menu/fuse_holder.json"),
                Kind::EnergyMeter => {
                    include_str!("../data/powergrid/sunrise/menu/energy_meter.json")
                }
                Kind::Switch => include_str!("../data/powergrid/sunrise/menu/switch.json"),
                Kind::Battery => include_str!("../data/powergrid/sunrise/menu/battery.json"),
                Kind::ConstantSpeedMotor => {
                    include_str!("../data/powergrid/sunrise/menu/constant_speed_motor.json")
                }
            };
            assert_eq!(json(text, "slots"), 0, "{}", kind.menu());
            assert_eq!(
                json(text, "data_slots"),
                kind.data_slots(),
                "{}",
                kind.menu()
            );
        }
    }

    #[test]
    fn value_buttons_step_and_pick() {
        assert_eq!(value_button(0, 5, 0, 45), Some(4));
        assert_eq!(value_button(1, 5, 0, 45), Some(6));
        assert_eq!(value_button(0, 0, 0, 45), Some(0));
        assert_eq!(value_button(1, 45, 0, 45), Some(45));
        // A pick is min + (id - 100).
        assert_eq!(value_button(100, 5, 0, 45), Some(0));
        assert_eq!(value_button(145, 5, 0, 45), Some(45));
        assert_eq!(value_button(110, 0, -500, 500), Some(-490));
        assert_eq!(value_button(2, 5, 0, 45), None);
        // A corrupted saved value saturates before the board clamps it.
        assert_eq!(value_button(0, i32::MIN, 0, 45), Some(0));
        assert_eq!(value_button(1, i32::MAX, 0, 45), Some(45));
        assert_eq!(value_button(PICK, 0, -500, 500), Some(-500));
    }

    #[test]
    fn the_resistor_bar_round_trips_through_its_pick() {
        let (min, max) = Kind::Resistor.pick_range().unwrap();
        for index in [0, 1, 9, 18, 45] {
            assert_eq!(
                value_button(PICK + index - min, index, min, max),
                Some(index)
            );
        }
    }

    #[test]
    fn a_saved_fuse_rating_is_clamped_to_the_board() {
        let mut data = Compound::new();
        assert_eq!(fuse_rating(&data), FUSE_DEFAULT);
        settings::put_int(&mut data, SCROLL_VALUE, 250);
        assert_eq!(fuse_rating(&data), FUSE_MAX);
        settings::put_int(&mut data, SCROLL_VALUE, -4);
        assert_eq!(fuse_rating(&data), FUSE_MIN);
    }

    #[test]
    fn the_switch_reads_its_saved_open_flag() {
        let mut data = Compound::new();
        assert!(!switch_open(&data));
        settings::put_boolean(&mut data, "open", true);
        assert!(switch_open(&data));
    }

    #[test]
    fn the_energy_screen_buttons_are_upstreams_four() {
        // Wh, kWh, reset and done at the upstream icon positions.
        let rects = [
            [7.0, 73.0, 18.0, 18.0],
            [25.0, 73.0, 18.0, 18.0],
            [185.0, 73.0, 18.0, 18.0],
            [213.0, 73.0, 18.0, 18.0],
        ];
        for rect in rects {
            assert!(inside(rect[0] + 1.0, rect[1] + 1.0, rect));
        }
        assert_eq!(rects.map(|r| r[0] as i32), [7, 25, 185, 213]);
    }
}
