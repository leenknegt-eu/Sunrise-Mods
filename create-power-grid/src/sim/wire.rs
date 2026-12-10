//! Wire kinds and their solve-cycle behaviour: a port of upstream
//! `AbstractElectricWire`, `ElectricWire`, `SwitchedWire` and the
//! `sim.special` wires this port covers.

use super::mna::Mna;
use super::network::{G_MIN, Network, NodeId, WireEntry, WireId};

/// `SwitchedWire.OFF_CONDUCTANCE`.
pub const OFF_CONDUCTANCE: f64 = G_MIN * 0.5;

/// The state of a `SwitchedWire`.
#[derive(Clone, Debug)]
pub struct SwitchedState {
    pub resistance: f64,
    pub on: bool,
    /// The network stamp at the last switch, `SwitchedWire.stamp`.
    pub stamp: u64,
}

impl SwitchedState {
    pub fn new(resistance: f64, on: bool) -> Self {
        Self {
            resistance,
            on,
            stamp: 0,
        }
    }

    pub fn conductance(&self) -> f64 {
        if self.on { 1.0 / self.resistance } else { OFF_CONDUCTANCE }
    }

    /// `SwitchedWire.setState`.
    pub fn set_state(net: &mut Network, id: WireId, on: bool) {
        let Some(entry) = net.wires.get(id) else {
            return;
        };
        let (current, resistance) = match &entry.kind {
            WireKind::Switched(s) => (s.on, s.resistance),
            WireKind::FuseSwitch(f) => (f.switched.on, f.switched.resistance),
            WireKind::RelaySwitch(r) => (r.switched.on, r.switched.resistance),
            _ => return,
        };
        if current == on {
            return;
        }
        let change = if on {
            1.0 / resistance - OFF_CONDUCTANCE
        } else {
            -1.0 / resistance + OFF_CONDUCTANCE
        };
        if let Some(entry) = net.wires.get_mut(id) {
            match &mut entry.kind {
                WireKind::Switched(s) => s.on = on,
                WireKind::FuseSwitch(f) => f.switched.on = on,
                WireKind::RelaySwitch(r) => r.switched.on = on,
                _ => {}
            }
        }
        // `network != null` in upstream: a wire of this port is always in one.
        net.update_conductance(id, change);
        let stamp = net.get_stamp();
        if let Some(entry) = net.wires.get_mut(id) {
            match &mut entry.kind {
                WireKind::Switched(s) => s.stamp = stamp,
                WireKind::FuseSwitch(f) => f.switched.stamp = stamp,
                WireKind::RelaySwitch(r) => r.switched.stamp = stamp,
                _ => {}
            }
        }
    }
}

/// `FuseSwitchWire`.
#[derive(Clone, Debug)]
pub struct FuseSwitch {
    pub switched: SwitchedState,
    pub max_current: f64,
    pub was_disconnected: bool,
    pub blown: bool,
}

/// `RelaySwitchWire`.
#[derive(Clone, Debug)]
pub struct RelaySwitch {
    pub switched: SwitchedState,
    pub coil: WireId,
    pub on_current: f64,
    pub off_current: f64,
    pub normally_closed: bool,
    pub polarized: bool,
    pub switched_flag: bool,
}

/// `CapacitorWire`.
#[derive(Clone, Debug, Default)]
pub struct Capacitor {
    pub capacitance: f64,
    pub ieq: f64,
    pub v: f64,
    pub iprev: f64,
}

/// `InductorWire`.
#[derive(Clone, Debug, Default)]
pub struct Inductor {
    pub inductance: f64,
    pub ieq: f64,
    pub i: f64,
    pub vprev: f64,
}

/// `LRSeriesWire`.
#[derive(Clone, Debug, Default)]
pub struct LrSeries {
    pub inductance: f64,
    pub resistance: f64,
    pub ieq: f64,
    pub i: f64,
    pub vprev: f64,
}

/// `CRSeriesWire`.
#[derive(Clone, Debug, Default)]
pub struct CrSeries {
    pub capacitance: f64,
    pub resistance: f64,
    pub ieq: f64,
    pub iprev: f64,
    pub v: f64,
}

/// `VaristorWire`.
#[derive(Clone, Debug)]
pub struct Varistor {
    pub off_conductance: f64,
    pub threshold_voltage: f64,
    pub integrated: f64,
    pub current_conductance: f64,
}

/// `NeonBulbWire`.
#[derive(Clone, Debug)]
pub struct NeonBulb {
    pub breakdown_voltage: f64,
    pub holding_voltage: f64,
    pub holding_current: f64,
    pub discharge_conductance: f64,
    pub conductance: f64,
    pub lit_ticks: i32,
    pub i: f64,
}

/// `PNJunctionWire`: a diode with a series resistance, solved by the
/// Newton-iteration hook.
#[derive(Clone, Debug)]
pub struct PnJunction {
    pub temperature_celsius: f64,
    pub reverse_saturation_current: f64,
    pub series_resistance: f64,
    pub ideality_factor: f64,
    pub breakdown_voltage: f64,
    pub breakdown_saturation_current: f64,
    pub g: f64,
    pub ieq: f64,
    pub prev_v: f64,
    pub iteration_limit: i32,
}

impl PnJunction {
    pub fn new(
        reverse_saturation_current: f64,
        series_resistance: f64,
        temperature_celsius: f64,
        ideality_factor: f64,
    ) -> Self {
        Self {
            temperature_celsius,
            reverse_saturation_current,
            series_resistance,
            ideality_factor,
            breakdown_voltage: 0.0,
            breakdown_saturation_current: 0.0,
            g: G_MIN,
            ieq: 0.0,
            prev_v: 0.0,
            iteration_limit: -1,
        }
    }

    pub fn with_breakdown(
        mut self,
        breakdown_voltage: f64,
        breakdown_saturation_current: f64,
    ) -> Self {
        self.breakdown_voltage = breakdown_voltage;
        self.breakdown_saturation_current = breakdown_saturation_current;
        self
    }
}

/// `BarretterWire`: a current limiter whose conductance follows the
/// current it should hold.
#[derive(Clone, Debug)]
pub struct Barretter {
    pub holding_current: f64,
    pub maximum_conductance: f64,
    pub current_conductance: f64,
}

impl Barretter {
    pub fn new(holding_current: f64, minimum_resistance: f64) -> Self {
        let maximum_conductance = 1.0 / minimum_resistance;
        Self {
            holding_current,
            maximum_conductance,
            current_conductance: maximum_conductance,
        }
    }
}

/// `BJTWire`: an Ebers-Moll bipolar transistor, between base (`node1`) and
/// emitter (`node2`), with its collector named.
#[derive(Clone, Debug)]
pub struct Bjt {
    pub collector: NodeId,
    pub saturation_current: f64,
    pub forward_gain: f64,
    pub reverse_gain: f64,
    pub emitter_resistance: f64,
    pub collector_resistance: f64,
    pub pnp: f64,
    pub vcrit: f64,
    pub omega_log_e: f64,
    pub omega_log_c: f64,
    pub prev_collector: f64,
    pub prev_emitter: f64,
    pub last_iter: i32,
    pub ib: f64,
    pub ic: f64,
    pub ie: f64,
    pub power: f64,
    pub g_ee: f64,
    pub g_cc: f64,
    pub g_ce: f64,
    pub g_ec: f64,
    pub g_add: f64,
}

/// `BJTWire.V_T`.
pub const BJT_V_T: f64 = 0.025;

impl Bjt {
    pub fn new(collector: NodeId, saturation_current: f64, beta: f64, series_resistance: f64, pnp: bool) -> Self {
        let forward_gain = beta / (beta + 1.0);
        let reverse_gain = (beta * 0.1 / (beta * 0.1 + 1.0)).max(0.5);
        let emitter_resistance = series_resistance;
        let collector_resistance = series_resistance;
        Self {
            collector,
            saturation_current,
            forward_gain,
            reverse_gain,
            emitter_resistance,
            collector_resistance,
            pnp: if pnp { -1.0 } else { 1.0 },
            vcrit: BJT_V_T * (BJT_V_T / (saturation_current * 2.0_f64.sqrt())).ln(),
            omega_log_e: (saturation_current * emitter_resistance / BJT_V_T).ln(),
            omega_log_c: (saturation_current * collector_resistance / BJT_V_T).ln(),
            prev_collector: 0.0,
            prev_emitter: 0.0,
            last_iter: -1,
            ib: 0.0,
            ic: 0.0,
            ie: 0.0,
            power: 0.0,
            g_ee: 0.0,
            g_cc: 0.0,
            g_ce: 0.0,
            g_ec: 0.0,
            g_add: 0.0,
        }
    }

    /// `BJTWire.pnLim`.
    fn pn_lim(&self, v1: f64, v0: f64, vcrit: f64) -> f64 {
        if v0 < 0.0 && v1 > vcrit {
            return vcrit;
        }
        if v0 >= 0.0 && v0 < vcrit && v1 > vcrit {
            return vcrit;
        }
        let dv = v1 - v0;
        if v1 > vcrit && dv.abs() > BJT_V_T * 2.0 {
            let arg = dv / BJT_V_T;
            if arg + 1.0 < 0.0 {
                return vcrit;
            }
            return v0 + BJT_V_T * (1.0 + arg).ln();
        }
        v1
    }
}

/// What a wire is, upstream's wire class.
#[derive(Clone, Debug)]
pub enum WireKind {
    Resistor {
        resistance: f64,
    },
    Switched(SwitchedState),
    FuseSwitch(FuseSwitch),
    RelaySwitch(RelaySwitch),
    CurrentSource {
        conductance: f64,
        current: f64,
    },
    Capacitor(Capacitor),
    Inductor(Inductor),
    LrSeries(LrSeries),
    CrSeries(CrSeries),
    Varistor(Varistor),
    NeonBulb(NeonBulb),
    PnJunction(PnJunction),
    Barretter(Barretter),
    Bjt(Bjt),
}

impl WireKind {
    pub fn resistor(resistance: f64) -> Self {
        validate_resistance(resistance);
        WireKind::Resistor { resistance }
    }

    pub fn switched(resistance: f64, on: bool) -> Self {
        validate_resistance(resistance);
        WireKind::Switched(SwitchedState::new(resistance, on))
    }

    pub fn fuse(resistance: f64, max_current: f64) -> Self {
        validate_resistance(resistance);
        WireKind::FuseSwitch(FuseSwitch {
            switched: SwitchedState::new(resistance, true),
            max_current,
            was_disconnected: false,
            blown: false,
        })
    }

    pub fn relay(
        resistance: f64,
        coil: WireId,
        on_current: f64,
        off_current: f64,
        normally_closed: bool,
        polarized: bool,
    ) -> Self {
        validate_resistance(resistance);
        WireKind::RelaySwitch(RelaySwitch {
            switched: SwitchedState::new(resistance, true),
            coil,
            on_current,
            off_current,
            normally_closed,
            polarized,
            switched_flag: false,
        })
    }

    pub fn current_source(conductance: f64) -> Self {
        WireKind::CurrentSource {
            conductance,
            current: 0.0,
        }
    }

    pub fn capacitor(capacitance: f64) -> Self {
        WireKind::Capacitor(Capacitor {
            capacitance,
            ..Default::default()
        })
    }

    pub fn inductor(inductance: f64) -> Self {
        WireKind::Inductor(Inductor {
            inductance,
            ..Default::default()
        })
    }

    pub fn lr_series(inductance: f64, resistance: f64) -> Self {
        WireKind::LrSeries(LrSeries {
            inductance,
            resistance,
            ..Default::default()
        })
    }

    pub fn cr_series(capacitance: f64, resistance: f64) -> Self {
        WireKind::CrSeries(CrSeries {
            capacitance,
            resistance,
            ..Default::default()
        })
    }

    pub fn varistor(off_conductance: f64, threshold_voltage: f64) -> Self {
        WireKind::Varistor(Varistor {
            off_conductance,
            threshold_voltage,
            integrated: 0.0,
            current_conductance: off_conductance,
        })
    }

    pub fn neon_bulb(
        breakdown_voltage: f64,
        holding_voltage: f64,
        holding_current: f64,
        discharge_conductance: f64,
    ) -> Self {
        WireKind::NeonBulb(NeonBulb {
            breakdown_voltage,
            holding_voltage,
            holding_current,
            discharge_conductance,
            conductance: 1e-6,
            lit_ticks: 0,
            i: 0.0,
        })
    }

    pub fn pn_junction(junction: PnJunction) -> Self {
        WireKind::PnJunction(junction)
    }

    pub fn barretter(holding_current: f64, minimum_resistance: f64) -> Self {
        WireKind::Barretter(Barretter::new(holding_current, minimum_resistance))
    }

    pub fn bjt(transistor: Bjt) -> Self {
        WireKind::Bjt(transistor)
    }

    pub fn is_source(&self) -> bool {
        matches!(
            self,
            WireKind::CurrentSource { .. } | WireKind::Capacitor(_) | WireKind::CrSeries(_)
        )
    }

    pub fn is_outer_hook(&self) -> bool {
        matches!(
            self,
            WireKind::Capacitor(_)
                | WireKind::Inductor(_)
                | WireKind::LrSeries(_)
                | WireKind::CrSeries(_)
                | WireKind::Varistor(_)
                | WireKind::NeonBulb(_)
                | WireKind::FuseSwitch(_)
                | WireKind::RelaySwitch(_)
                | WireKind::Barretter(_)
        )
    }

    pub fn is_solver_hook(&self) -> bool {
        matches!(self, WireKind::PnJunction(_) | WireKind::Bjt(_))
    }

    pub fn is_static_residual(&self) -> bool {
        matches!(
            self,
            WireKind::CurrentSource { .. }
                | WireKind::Capacitor(_)
                | WireKind::Inductor(_)
                | WireKind::LrSeries(_)
                | WireKind::CrSeries(_)
                | WireKind::NeonBulb(_)
        )
    }

    pub fn is_time_aware(&self) -> bool {
        matches!(
            self,
            WireKind::Capacitor(_)
                | WireKind::Inductor(_)
                | WireKind::LrSeries(_)
                | WireKind::CrSeries(_)
        )
    }
}

fn validate_resistance(resistance: f64) {
    assert!(resistance > 0.0, "wire resistance must be greater than zero");
    assert!(resistance.is_finite(), "wire resistance is not finite");
}

/// `ElectricWire.conductance`, per kind.
pub fn conductance(entry: &WireEntry, delta_time: f64) -> f64 {
    match &entry.kind {
        WireKind::Resistor { resistance } => {
            validate_resistance(*resistance);
            1.0 / resistance
        }
        WireKind::Switched(switched) => switched.conductance(),
        WireKind::FuseSwitch(fuse) => fuse.switched.conductance(),
        WireKind::RelaySwitch(relay) => relay.switched.conductance(),
        WireKind::CurrentSource { conductance, .. } => *conductance,
        WireKind::Capacitor(c) => c.capacitance / delta_time,
        WireKind::Inductor(l) => delta_time / l.inductance,
        WireKind::LrSeries(lr) => 1.0 / (lr.resistance + lr.inductance / delta_time),
        WireKind::CrSeries(cr) => 1.0 / (cr.resistance + delta_time / cr.capacitance),
        WireKind::Varistor(v) => v.current_conductance,
        WireKind::NeonBulb(neon) => neon.conductance,
        WireKind::PnJunction(p) => p.g,
        WireKind::Barretter(b) => b.current_conductance,
        WireKind::Bjt(_) => 0.0,
    }
}

/// `AbstractElectricWire.current`, per kind. `voltage` is the wire's
/// potential difference and `is_leaf` whether either end is an eliminated leaf.
pub fn current(entry: &WireEntry, is_leaf: bool, voltage: f64, delta_time: f64) -> f64 {
    let base = voltage * conductance(entry, delta_time);
    match &entry.kind {
        WireKind::Switched(s) => {
            if s.on { base } else { 0.0 }
        }
        WireKind::FuseSwitch(f) => {
            if f.switched.on { base } else { 0.0 }
        }
        WireKind::RelaySwitch(r) => {
            if r.switched.on { base } else { 0.0 }
        }
        WireKind::Capacitor(c) => base + c.ieq,
        WireKind::Inductor(l) => {
            if is_leaf {
                return 0.0;
            }
            base + l.ieq
        }
        WireKind::LrSeries(lr) => {
            if is_leaf {
                return 0.0;
            }
            base + lr.ieq
        }
        WireKind::CrSeries(cr) => base + cr.ieq,
        WireKind::NeonBulb(neon) => base - neon.i,
        WireKind::PnJunction(p) => p.ieq + p.g * voltage,
        _ => base,
    }
}

/// `ElectricWire.setResistance`: a plain resistor's conductance is updated in
/// the matrix.
pub fn set_wire_resistance(net: &mut Network, id: WireId, resistance: f64) {
    if !(resistance > 0.0) || !resistance.is_finite() {
        return;
    }
    let Some(entry) = net.wires.get(id) else {
        return;
    };
    let WireKind::Resistor { resistance: old } = entry.kind else {
        return;
    };
    if let Some(entry) = net.wires.get_mut(id)
        && let WireKind::Resistor { resistance: current } = &mut entry.kind
    {
        *current = resistance;
    }
    net.update_resistance(id, old);
}

/// `SwitchedWire.setResistance`: while on, the conductance matrix is updated;
/// while off it only changes what closing the switch would use.
pub fn set_switched_resistance(net: &mut Network, id: WireId, resistance: f64) {
    // A saved or computed resistance that isn't a positive finite number is
    // refused, as `set_wire_resistance` refuses one.
    if !(resistance > 0.0) || !resistance.is_finite() {
        return;
    }
    let Some(entry) = net.wires.get(id) else {
        return;
    };
    let (on, old) = match &entry.kind {
        WireKind::Switched(state) => (state.on, state.resistance),
        WireKind::FuseSwitch(fuse) => (fuse.switched.on, fuse.switched.resistance),
        WireKind::RelaySwitch(relay) => (relay.switched.on, relay.switched.resistance),
        _ => return,
    };
    if let Some(entry) = net.wires.get_mut(id) {
        match &mut entry.kind {
            WireKind::Switched(state) => state.resistance = resistance,
            WireKind::FuseSwitch(fuse) => fuse.switched.resistance = resistance,
            WireKind::RelaySwitch(relay) => relay.switched.resistance = resistance,
            _ => {}
        }
    }
    if on {
        net.update_resistance(id, old);
    }
}

/// Whether the wire is converged, `INetworkElement.isConverged` as the switched
/// wires override it.
pub fn is_converged(net: &Network, entry: &WireEntry) -> bool {
    match &entry.kind {
        WireKind::Switched(s) => net.get_stamp() != s.stamp,
        WireKind::FuseSwitch(f) => net.get_stamp() != f.switched.stamp,
        WireKind::RelaySwitch(r) => net.get_stamp() != r.switched.stamp,
        _ => net.is_converged(),
    }
}

/// `IStaticResidual.addStaticResidual`, adding to the right-hand side.
pub fn add_static_residual(
    entry: &mut WireEntry,
    delta_time: f64,
    voltage: f64,
    i1: Option<usize>,
    i2: Option<usize>,
    add: &mut dyn FnMut(usize, f64),
) {
    match &entry.kind {
        WireKind::CurrentSource { current, .. } => {
            if let Some(i1) = i1 {
                add(i1, *current);
            }
            if let Some(i2) = i2 {
                add(i2, -*current);
            }
        }
        WireKind::Capacitor(c) => {
            let g = c.capacitance / delta_time;
            let ieq = -g * c.v - c.iprev;
            if let Some(i1) = i1 {
                add(i1, -ieq);
            }
            if let Some(i2) = i2 {
                add(i2, ieq);
            }
        }
        WireKind::Inductor(l) => {
            let g = delta_time / l.inductance;
            let ieq = l.vprev * g + l.i;
            if let Some(i1) = i1 {
                add(i1, -ieq);
            }
            if let Some(i2) = i2 {
                add(i2, ieq);
            }
        }
        WireKind::LrSeries(lr) => {
            if lr.inductance == 0.0 {
                return;
            }
            let g_i = delta_time / lr.inductance;
            let residual_scale = 1.0 - g_i / (1.0 / lr.resistance + g_i);
            let ieq = (lr.vprev * g_i + lr.i) * residual_scale;
            if let Some(i1) = i1 {
                add(i1, -ieq);
            }
            if let Some(i2) = i2 {
                add(i2, ieq);
            }
        }
        WireKind::CrSeries(cr) => {
            if cr.capacitance == 0.0 {
                return;
            }
            let g_c = cr.capacitance / delta_time;
            let residual_scale = 1.0 - g_c / (1.0 / cr.resistance + g_c);
            let ieq = (-g_c * cr.v - cr.iprev) * residual_scale;
            if let Some(i1) = i1 {
                add(i1, -ieq);
            }
            if let Some(i2) = i2 {
                add(i2, ieq);
            }
        }
        WireKind::NeonBulb(neon) => {
            let i = if neon.lit_ticks > 0 {
                let i = neon.holding_voltage * neon.discharge_conductance * voltage.signum();
                if let Some(i1) = i1 {
                    add(i1, i);
                }
                if let Some(i2) = i2 {
                    add(i2, -i);
                }
                i
            } else {
                0.0
            };
            // `NeonBulbWire.I` is read back by `current()`.
            if let WireKind::NeonBulb(neon) = &mut entry.kind {
                neon.i = i;
            }
        }
        _ => {}
    }
}

/// `IOuterHook.preSolve`, before the Newton loop.
pub fn pre_solve(net: &mut Network, mna: &mut Mna, id: WireId) {
    let Some(entry) = net.wires.get(id).cloned() else {
        return;
    };
    let voltage = net.wire_potential_difference_with(mna, &entry);
    let delta_time = net.delta_time();
    let is_leaf = net.is_leaf_of(&entry);
    match &entry.kind {
        WireKind::FuseSwitch(fuse) => {
            if !is_converged(net, &entry) {
                return;
            }
            let i = current(&entry, is_leaf, voltage, delta_time).abs();
            let on = fuse.switched.on;
            let mut set = None;
            let mut blown = false;
            let mut disconnected = false;
            if on {
                if i > fuse.max_current && !fuse.was_disconnected {
                    set = Some(false);
                    blown = true;
                }
            } else {
                disconnected = true;
            }
            if let Some(entry) = net.wires.get_mut(id)
                && let WireKind::FuseSwitch(fuse) = &mut entry.kind
            {
                fuse.was_disconnected = disconnected;
                fuse.blown |= blown;
            }
            if let Some(on) = set {
                SwitchedState::set_state(net, id, on);
            }
        }
        WireKind::RelaySwitch(relay) => {
            let coil_entry = net.wires.get(relay.coil).cloned();
            let coil_converged = coil_entry
                .as_ref()
                .map(|coil| is_converged(net, coil))
                .unwrap_or(false);
            if !coil_converged {
                return;
            }
            let coil_current = net.wire_current_with(mna, relay.coil);
            let on = relay.switched.on;
            let mut set = None;
            if relay.polarized {
                if on == relay.normally_closed && coil_current > relay.on_current {
                    set = Some(!relay.normally_closed);
                } else if on != relay.normally_closed && coil_current < -relay.on_current {
                    set = Some(relay.normally_closed);
                }
            } else {
                let i = coil_current.abs();
                if on != relay.normally_closed && i < relay.off_current {
                    set = Some(relay.normally_closed);
                } else if on == relay.normally_closed && i > relay.on_current {
                    set = Some(!relay.normally_closed);
                }
            }
            if set.is_some()
                && let Some(entry) = net.wires.get_mut(id)
                && let WireKind::RelaySwitch(relay) = &mut entry.kind
            {
                relay.switched_flag = true;
            }
            if let Some(on) = set {
                SwitchedState::set_state(net, id, on);
            }
        }
        WireKind::Varistor(varistor) => {
            let x = (voltage.abs() / varistor.threshold_voltage - 0.75).max(0.0) * 2.0;
            let integrated = varistor.integrated * 0.5 + x * x;
            let conductance =
                varistor.off_conductance + varistor.off_conductance * 2000.0 * integrated.clamp(0.0, 5.0);
            if let Some(entry) = net.wires.get_mut(id)
                && let WireKind::Varistor(varistor) = &mut entry.kind
            {
                varistor.integrated = integrated;
            }
            let old = varistor.current_conductance;
            if let Some(entry) = net.wires.get_mut(id)
                && let WireKind::Varistor(varistor) = &mut entry.kind
            {
                varistor.current_conductance = conductance;
            }
            net.update_conductance_with(mna, id, conductance - old);
        }
        WireKind::Barretter(barretter) => {
            let mut g_target = barretter.maximum_conductance;
            if voltage != 0.0 {
                g_target = barretter.holding_current / voltage.abs();
            }
            let g = g_target.clamp(G_MIN, barretter.maximum_conductance);
            if let Some(entry) = net.wires.get_mut(id)
                && let WireKind::Barretter(barretter) = &mut entry.kind
            {
                barretter.current_conductance = g;
            }
            net.update_conductance_with(mna, id, g - barretter.current_conductance);
        }
        WireKind::NeonBulb(_) => {
            if !net.is_converged() {
                return;
            }
            let v = voltage.abs();
            let i = current(&entry, is_leaf, voltage, delta_time).abs();
            let neon = match &entry.kind {
                WireKind::NeonBulb(neon) => neon.clone(),
                _ => return,
            };
            if neon.lit_ticks <= 0 && v > neon.breakdown_voltage {
                set_neon_conductance(net, mna, id, neon.discharge_conductance, 2);
            } else if neon.lit_ticks > 0 && (i < neon.holding_current || v < neon.holding_voltage) {
                let ticks = neon.lit_ticks - 1;
                if ticks <= 0 {
                    set_neon_conductance(net, mna, id, 1e-6, 0);
                } else if let Some(entry) = net.wires.get_mut(id)
                    && let WireKind::NeonBulb(neon) = &mut entry.kind
                {
                    neon.lit_ticks = ticks;
                }
            }
        }
        _ => {}
    }
}

fn set_neon_conductance(net: &mut Network, mna: &mut Mna, id: WireId, conductance: f64, lit: i32) {
    let old = match net.wires.get(id).map(|e| &e.kind) {
        Some(WireKind::NeonBulb(neon)) => neon.conductance,
        _ => return,
    };
    if let Some(entry) = net.wires.get_mut(id)
        && let WireKind::NeonBulb(neon) = &mut entry.kind
    {
        neon.conductance = conductance;
        neon.lit_ticks = lit;
    }
    net.update_conductance_with(mna, id, conductance - old);
    net.warm_up(1);
}

/// `IOuterHook.postUpperSolve`, after the solve.
pub fn post_upper_solve(net: &mut Network, mna: &mut Mna, id: WireId) {
    let Some(entry) = net.wires.get(id).cloned() else {
        return;
    };
    let delta_time = net.delta_time();
    let voltage = net.wire_potential_difference_with(mna, &entry);
    let is_leaf = net.is_leaf_of(&entry);
    match &entry.kind {
        WireKind::Capacitor(c) => {
            if net.is_converged() {
                let v = voltage;
                if let Some(entry) = net.wires.get_mut(id)
                    && let WireKind::Capacitor(c) = &mut entry.kind
                {
                    c.iprev = 0.0;
                    c.v = v * 0.99999;
                }
            }
            let _ = c;
        }
        WireKind::Inductor(_) => {
            if net.is_converged() {
                let current = current(&entry, is_leaf, voltage, delta_time);
                if let Some(entry) = net.wires.get_mut(id)
                    && let WireKind::Inductor(l) = &mut entry.kind
                {
                    l.vprev = 0.0;
                    l.i = current * 0.99999;
                }
            }
        }
        WireKind::LrSeries(_) => {
            if net.is_converged() {
                let current = current(&entry, is_leaf, voltage, delta_time);
                if let Some(entry) = net.wires.get_mut(id)
                    && let WireKind::LrSeries(lr) = &mut entry.kind
                {
                    lr.vprev = 0.0;
                    lr.i = current * 0.99999;
                }
            }
        }
        WireKind::CrSeries(_) => {
            if net.is_converged() {
                let vcap = voltage - current(&entry, is_leaf, voltage, delta_time)
                    * match &entry.kind { WireKind::CrSeries(cr) => cr.resistance, _ => 0.0 };
                if let Some(entry) = net.wires.get_mut(id)
                    && let WireKind::CrSeries(cr) = &mut entry.kind
                {
                    cr.iprev = 0.0;
                    cr.v = vcap * 0.99999;
                }
            }
        }
        _ => {}
    }
    let _ = delta_time;
}

/// `PNJunctionWire.WrightOmega`, the D'Angelo, Gabrielli and Turchet
/// (2019) approximation.
pub fn wright_omega(z: f64) -> f64 {
    let x1 = -3.341459552768620;
    let x2 = 8.0;
    let alpha = -1.314293149877800e-3;
    let beta = 4.775931364975583e-2;
    let gamma = 3.631952663804445e-1;
    let zeta = 6.313183464296682e-1;
    if z <= x1 {
        0.0
    } else if z < x2 {
        alpha * z * z * z + beta * z * z + gamma * z + zeta
    } else {
        z - z.ln()
    }
}

/// `PNJunctionWire.WrightOmega4`: one Newton step on [`wright_omega`].
pub fn wright_omega4(z: f64) -> f64 {
    let w3 = wright_omega(z);
    w3 - (w3 - (z - w3).exp()) / (w3 + 1.0)
}

/// `PNJunctionWire.pnLim`: limits the Newton step around the critical voltage.
fn pn_lim(v1: f64, v0: f64, vcrit: f64, v_t: f64, ideality: f64) -> f64 {
    if v0 < 0.0 && v1 > vcrit {
        return vcrit;
    }
    if v0 >= 0.0 && v0 < vcrit && v1 > vcrit {
        return vcrit;
    }
    let dv = v1 - v0;
    if v1 > vcrit && dv.abs() > v_t * 2.0 {
        let arg = dv / (ideality * v_t);
        if arg + 1.0 < 0.0 {
            return vcrit;
        }
        return v0 + ideality * v_t * (1.0 + arg).ln();
    }
    v1
}

/// `ISolverHook.startIteration`, inside the Newton loop.
pub fn start_iteration(net: &mut Network, mna: &mut Mna, id: WireId, iteration: u32) {
    let Some(entry) = net.wires.get(id).cloned() else {
        return;
    };
    if let WireKind::Bjt(transistor) = &entry.kind {
        start_bjt_iteration(net, mna, id, &entry, transistor.clone(), iteration);
        return;
    }
    let WireKind::PnJunction(p) = &entry.kind else {
        return;
    };
    if p.iteration_limit > 0 && iteration as i32 > p.iteration_limit {
        return;
    }
    let k = 1.380649e-23;
    let q = 1.602176634e-19;
    let v_t = (k * (p.temperature_celsius + 273.15)) / q;
    let n = p.ideality_factor;
    let voltage = net.wire_potential_difference_with(mna, &entry);
    let vcrit = n * v_t * (v_t / (p.reverse_saturation_current * 2.0_f64.sqrt())).ln();
    let v = pn_lim(voltage, p.prev_v, vcrit, v_t, n);
    let i_s1 = p.reverse_saturation_current;
    let e_g = 1.12;
    let t_1 = 22.0 + 273.15;
    let t_2 = p.temperature_celsius + 273.15;
    let t_2_div_t_1 = t_2 / t_1;
    let i_s2 = i_s1 * t_2_div_t_1.powf(3.0 / n) * (-(q * e_g / k / t_2 / n) * (1.0 - t_2_div_t_1)).exp();
    let r_s = p.series_resistance;
    let is_rs = i_s2 * r_s;
    let omega_arg = (is_rs / n / v_t).ln() + (is_rs + v) / (n * v_t);
    let w_term = wright_omega4(omega_arg);
    let mut g = (w_term / (r_s * (1.0 + w_term))).max(G_MIN);
    let mut i = v_t * n * w_term / r_s - i_s2;
    if p.breakdown_voltage > 0.0 {
        let v_over = -p.breakdown_voltage - v;
        let b_is_rs = p.breakdown_saturation_current * r_s;
        let b_omega_arg = (b_is_rs / n / v_t).ln() + (b_is_rs + v_over) / (n * v_t);
        let b_w_term = wright_omega4(b_omega_arg);
        g += (b_w_term / (r_s * (1.0 + b_w_term))).max(G_MIN);
        i -= v_t * n * b_w_term / r_s - p.breakdown_saturation_current;
    }
    let g_add = if iteration > 100 { 1e-4 } else { 1e-6 };
    g += g_add;
    let old_g = p.g;
    if let Some(entry) = net.wires.get_mut(id)
        && let WireKind::PnJunction(p) = &mut entry.kind
    {
        p.prev_v = v;
        p.g = g;
        p.ieq = i - g * v;
    }
    net.update_conductance_with(mna, id, g - old_g);
}

/// `ISolverHook.addResidual`, inside the Newton loop.
pub fn add_residual(
    net: &Network,
    entry: &WireEntry,
    i1: Option<usize>,
    i2: Option<usize>,
    add: &mut dyn FnMut(usize, f64),
) {
    match &entry.kind {
        WireKind::PnJunction(p) => {
            if let Some(i1) = i1 {
                add(i1, p.ieq);
            }
            if let Some(i2) = i2 {
                add(i2, -p.ieq);
            }
        }
        WireKind::Bjt(t) => {
            add(net.index_of(t.collector), t.ic);
            if let Some(i1) = i1 {
                add(i1, t.ib);
            }
            if let Some(i2) = i2 {
                add(i2, t.ie);
            }
        }
        _ => {}
    }
}

/// One Newton iteration of `BJTWire.startIteration`.
fn start_bjt_iteration(
    net: &mut Network,
    mna: &mut Mna,
    id: WireId,
    entry: &WireEntry,
    mut t: Bjt,
    iteration: u32,
) {
    let (Some(base), Some(emitter)) = (entry.node1, entry.node2) else {
        return;
    };
    let collector = t.collector;
    let vc = net.get_value_with(mna, collector);
    let vb = net.get_value_with(mna, base);
    let ve = net.get_value_with(mna, emitter);
    let mut vbe = vb - ve;
    let mut vbc = vb - vc;
    if iteration == 0 {
        t.prev_emitter = vbe;
        t.prev_collector = vbc;
    }
    vbc = t.pnp * t.pn_lim(t.pnp * vbc, t.pnp * t.prev_collector, t.vcrit);
    vbe = t.pnp * t.pn_lim(t.pnp * vbe, t.pnp * t.prev_emitter, t.vcrit);
    if t.last_iter != iteration as i32 {
        t.prev_collector = vbc;
        t.prev_emitter = vbe;
    }
    t.last_iter = iteration as i32;

    let wbe_term = wright_omega4(t.omega_log_e + (t.saturation_current * t.emitter_resistance + t.pnp * vbe) / BJT_V_T);
    let wbc_term = wright_omega4(t.omega_log_c + (t.saturation_current * t.collector_resistance + t.pnp * vbc) / BJT_V_T);
    let ebe = BJT_V_T * wbe_term / t.emitter_resistance - t.saturation_current;
    let ebc = BJT_V_T * wbc_term / t.collector_resistance - t.saturation_current;

    let ie = t.pnp * (ebc * t.reverse_gain - ebe);
    let ic = t.pnp * (ebe * t.forward_gain - ebc);
    let ib = -ie - ic;

    let gee = (wbe_term / (t.emitter_resistance * (1.0 + wbe_term))).max(G_MIN);
    let gcc = (wbc_term / (t.collector_resistance * (1.0 + wbc_term))).max(G_MIN);
    let gce = -gee * t.forward_gain;
    let gec = -gcc * t.reverse_gain;
    let g_add = if iteration > 100 { 1e-3 } else { 1e-6 };

    let (g_ee, g_cc, g_ce, g_ec, g_add_old) = (t.g_ee, t.g_cc, t.g_ce, t.g_ec, t.g_add);
    // Base - emitter, a simple wire.
    stamp_terminals(mna, net, base, emitter, gee - g_ee);
    // Base - collector, a simple wire.
    stamp_terminals(mna, net, base, collector, gcc - g_cc);
    // Collector - emitter, a VCCS driven by base-emitter.
    stamp_cross(mna, net, base, base, collector, emitter, gce - g_ce);
    // Emitter - collector, a VCCS driven by base-collector.
    stamp_cross(mna, net, base, base, emitter, collector, gec - g_ec);
    // Collector - emitter, a resistor that helps convergence.
    stamp_terminals(mna, net, collector, emitter, g_add - g_add_old);

    t.g_ee = gee;
    t.g_cc = gcc;
    t.g_ce = gce;
    t.g_ec = gec;
    t.g_add = g_add;

    t.ib = ib - (gcc + gec) * vbc - (gee + gce) * vbe;
    t.ic = ic + gcc * vbc + gce * vbe;
    t.ie = ie + gee * vbe + gec * vbc;

    t.power = 0.0;
    if vbe > 0.0 {
        t.power += vbe * ib;
    }
    if vbc > 0.0 {
        t.power += vbc * ib;
    }
    if ic > 0.0 {
        t.power += (vc - ve) * ic;
    }
    if ie > 0.0 {
        t.power += (ve - vc) * ie;
    }
    if let Some(entry) = net.wires.get_mut(id)
        && let WireKind::Bjt(target) = &mut entry.kind
    {
        *target = t;
    }
}

fn stamp_terminals(mna: &mut Mna, net: &Network, a: NodeId, b: NodeId, change: f64) {
    if change == 0.0 {
        return;
    }
    let (ia, ib) = (net.index_of(a), net.index_of(b));
    mna.jacobian_add(ia, ia, change);
    mna.jacobian_add(ib, ib, change);
    mna.jacobian_add(ia, ib, -change);
    mna.jacobian_add(ib, ia, -change);
}

/// A `CrossWire` stamp: rows `(base, row)`, columns `(base, column)`.
fn stamp_cross(
    mna: &mut Mna,
    net: &Network,
    base: NodeId,
    base_col: NodeId,
    row: NodeId,
    column: NodeId,
    change: f64,
) {
    if change == 0.0 {
        return;
    }
    let (b, bc, r, c) = (
        net.index_of(base),
        net.index_of(base_col),
        net.index_of(row),
        net.index_of(column),
    );
    mna.jacobian_add(b, bc, change);
    mna.jacobian_add(b, c, -change);
    mna.jacobian_add(r, bc, -change);
    mna.jacobian_add(r, c, change);
}
