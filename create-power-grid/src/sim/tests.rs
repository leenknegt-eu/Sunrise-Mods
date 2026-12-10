//! Behaviour tests for the solver: circuits with known answers, each checked
//! against the analytic result of the same backward-Euler discretisation the
//! Java code uses.

use super::network::{Network, NodeId, WireId};
use super::wire::WireKind;

fn source(net: &mut Network, positive: NodeId, negative: Option<NodeId>, voltage: f64) -> NodeId {
    net.add_voltage_source(positive, negative, 0.0, voltage)
}

fn resistor(net: &mut Network, a: NodeId, b: Option<NodeId>, resistance: f64) -> WireId {
    net.add_wire(WireKind::resistor(resistance), Some(a), b)
}

fn solve(net: &mut Network) {
    net.calculate(1);
}

#[test]
fn a_voltage_divider_halves_its_source() {
    let mut net = Network::new(true);
    let top = net.add_floating_node();
    let middle = net.add_floating_node();
    source(&mut net, top, None, 10.0);
    resistor(&mut net, top, Some(middle), 1000.0);
    resistor(&mut net, middle, None, 1000.0);
    solve(&mut net);
    assert!((net.get_value(top) - 10.0).abs() < 1e-6, "{}", net.get_value(top));
    assert!((net.get_value(middle) - 5.0).abs() < 1e-6, "{}", net.get_value(middle));
}

#[test]
fn parallel_resistors_share_a_current_source() {
    let mut net = Network::new(true);
    let node = net.add_current_source_node(0.002);
    resistor(&mut net, node, None, 1000.0);
    resistor(&mut net, node, None, 1000.0);
    solve(&mut net);
    // 2 mA into 500 ohm.
    assert!((net.get_value(node) - 1.0).abs() < 1e-6, "{}", net.get_value(node));
}

#[test]
fn a_current_source_into_a_resistor_gives_ohms_law() {
    let mut net = Network::new(true);
    let node = net.add_current_source_node(0.001);
    let wire = resistor(&mut net, node, None, 2200.0);
    solve(&mut net);
    assert!((net.get_value(node) - 2.2).abs() < 1e-6);
    assert!((net.wire_current(wire) - 0.001).abs() < 1e-9);
}

#[test]
fn a_capacitor_charges_through_a_resistor() {
    let mut net = Network::new(true);
    let supply = net.add_floating_node();
    let node = net.add_floating_node();
    source(&mut net, supply, None, 10.0);
    resistor(&mut net, supply, Some(node), 1000.0);
    net.add_wire(WireKind::capacitor(0.001), Some(node), None);

    // Backward Euler charges toward the source: after enough ticks,
    // v = V * (1 - (1/(1 + dt/(RC)))^n), which is 10 V to within 1e-3 at 500.
    let mut last = 0.0;
    for _ in 0..500 {
        solve(&mut net);
        let v = net.get_value(node);
        assert!(v >= last - 1e-9, "the capacitor voltage fell: {last} -> {v}");
        last = v;
    }
    // The saved voltage leaks 0.99999 per tick, as upstream's does.
    assert!((last - 10.0).abs() < 5e-3, "{last}");
    // One more tick matches the backward-Euler step from the last, within the
    // 0.99999 leakage the saved voltage has.
    solve(&mut net);
    let expected = 10.0 - (10.0 - last) / 1.05;
    assert!((net.get_value(node) - expected).abs() < 2e-4, "{} vs {expected}", net.get_value(node));
}

#[test]
fn an_inductor_charges_through_a_resistor() {
    let mut net = Network::new(true);
    let supply = net.add_floating_node();
    let node = net.add_floating_node();
    source(&mut net, supply, None, 10.0);
    resistor(&mut net, supply, Some(node), 100.0);
    net.add_wire(WireKind::inductor(1.0), Some(node), None);
    solve(&mut net);
    // I = V/(R + L/dt) = 10 / (100 + 20) = 0.0833 A, V = I * L/dt.
    let v = net.get_value(node);
    let expected = 10.0 * 20.0 / 120.0;
    assert!((v - expected).abs() < 1e-4, "{v} vs {expected}");
}

#[test]
fn a_transformer_scales_its_secondary_voltage() {
    let mut net = Network::new(true);
    let primary = net.add_floating_node();
    let secondary = net.add_floating_node();
    source(&mut net, primary, None, 10.0);
    let coupling = net.add_transformer(
        2.0,
        0.001,
        super::network::TransformerKind::Tr1P1S {
            primary,
            secondary,
        },
    );
    resistor(&mut net, secondary, None, 100.0);
    solve(&mut net);
    // The coupling row is ratio * Vp - Vs = 0.
    let ratio = match &net.nodes.get(coupling).unwrap().kind {
        super::network::NodeKind::Transformer(t) => t.ratio,
        _ => unreachable!(),
    };
    assert!(
        (net.get_value(secondary) - ratio * net.get_value(primary)).abs() < 1e-3,
        "primary {} secondary {} ratio {}",
        net.get_value(primary),
        net.get_value(secondary),
        ratio
    );
}

#[test]
fn a_circuit_without_a_source_holds_zero() {
    let mut net = Network::new(true);
    let a = net.add_floating_node();
    let b = net.add_floating_node();
    resistor(&mut net, a, Some(b), 10.0);
    solve(&mut net);
    assert_eq!(net.get_value(a), 0.0);
    assert_eq!(net.get_value(b), 0.0);
    assert!(net.is_converged());
}

#[test]
fn a_floating_circuit_is_anchored_to_ground() {
    let mut net = Network::new(true);
    let a = net.add_floating_node();
    let b = net.add_floating_node();
    // An isolated source between two floating nodes: without the Gmin anchor
    // the matrix is singular.
    source(&mut net, a, Some(b), 10.0);
    resistor(&mut net, a, Some(b), 100.0);
    solve(&mut net);
    assert!((net.get_value(a) - net.get_value(b) - 10.0).abs() < 1e-3);
    // The anchor pulls the first floating node to nearly 0 V.
    assert!(net.get_value(b).abs() < 1e-2, "{}", net.get_value(b));
}

#[test]
fn a_switched_wire_opens_and_closes() {
    let mut net = Network::new(true);
    let node = net.add_current_source_node(0.001);
    let wire = net.add_wire(
        WireKind::switched(1000.0, true),
        Some(node),
        None,
    );
    solve(&mut net);
    assert!((net.get_value(node) - 1.0).abs() < 1e-3);
    super::wire::SwitchedState::set_state(&mut net, wire, false);
    solve(&mut net);
    assert!(net.get_value(node).abs() > 100.0, "off conductance: {}", net.get_value(node));
    super::wire::SwitchedState::set_state(&mut net, wire, true);
    solve(&mut net);
    assert!((net.get_value(node) - 1.0).abs() < 1e-3);
}

#[test]
fn a_fuse_blows_over_its_current() {
    let mut net = Network::new(true);
    let node = net.add_current_source_node(0.010);
    let fuse = net.add_wire(WireKind::fuse(10.0, 0.001), Some(node), None);
    // The first tick only warms the solver up; the fuse reads the current of
    // the previous solution.
    solve(&mut net);
    solve(&mut net);
    let blown = match &net.wires.get(fuse).unwrap().kind {
        WireKind::FuseSwitch(f) => f.blown,
        _ => unreachable!(),
    };
    assert!(blown, "10 mA through a 1 mA fuse blows it");
}

#[test]
fn leaves_track_their_node() {
    let mut net = Network::new(true);
    let a = net.add_floating_node();
    let b = net.add_floating_node();
    source(&mut net, a, None, 7.0);
    resistor(&mut net, a, Some(b), 10.0);
    solve(&mut net);
    assert!((net.get_value(b) - 7.0).abs() < 1e-6);
    net.make_leaf(b, Some(a));
    assert!(net.is_leaf(b));
    assert!((net.get_value(b) - 7.0).abs() < 1e-6);
    net.remove_leaf(b);
    assert!(!net.is_leaf(b));
    solve(&mut net);
    assert!((net.get_value(b) - 7.0).abs() < 1e-6);
}

#[test]
fn merging_takes_the_other_networks_nodes_and_wires() {
    let mut first = Network::new(true);
    let mut second = Network::new(true);
    let a = first.add_floating_node();
    source(&mut first, a, None, 5.0);
    let b = second.add_floating_node();
    resistor(&mut second, b, None, 100.0);
    let before = first.size();
    first.merge(&mut second);
    assert_eq!(first.size(), before + 1);
    assert!(second.is_empty());
    solve(&mut first);
    assert!((first.get_value(a) - 5.0).abs() < 1e-6);
    // The merged resistor hangs off its own node, with no source of its own.
    let merged = first.order.last().copied().unwrap();
    assert!(first.get_value(merged).abs() < 1e-6);
    assert_eq!(first.wire_order.len(), 1);
}

#[test]
fn wright_omega_matches_its_defining_equation() {
    // The true root of omega + ln(omega) = z, by plain Newton.
    let root = |z: f64| {
        let mut w = 1.0_f64.max(z);
        for _ in 0..80 {
            let f = w + w.ln() - z;
            let df = 1.0 + 1.0 / w;
            w -= f / df;
        }
        w
    };
    // One Newton step over upstream's polynomial approximation is within a
    // few percent in its fitted range (its own error, not the port's), and
    // never worse than the approximation it corrects.
    for z in [0.0, 0.5, 1.0, 2.0, 5.0, 7.0, 8.0, 10.0, 30.0] {
        let rough = super::wire::wright_omega(z);
        let w = super::wire::wright_omega4(z);
        assert!((w - root(z)).abs() < 5e-2, "z {z}: omega {w}");
        assert!(
            (w - root(z)).abs() <= (rough - root(z)).abs() + 1e-12,
            "z {z}: {w} is not better than {rough}"
        );
    }
    // Below -3.34 it is zero.
    assert_eq!(super::wire::wright_omega(-4.0), 0.0);
}

#[test]
fn a_diode_drops_about_a_forward_voltage() {
    let mut net = Network::new(true);
    let supply = net.add_floating_node();
    let node = net.add_floating_node();
    source(&mut net, supply, None, 5.0);
    resistor(&mut net, supply, Some(node), 1000.0);
    net.add_wire(
        WireKind::pn_junction(super::wire::PnJunction::new(1e-14, 1.0, 25.0, 1.0)),
        Some(node),
        None,
    );
    for _ in 0..20 {
        solve(&mut net);
    }
    let v = net.get_value(node);
    // A silicon diode at a few mA sits near 0.65 V.
    assert!(v > 0.4 && v < 0.8, "diode voltage {v}");
    let current = (5.0 - v) / 1000.0;
    assert!(current > 0.002 && current < 0.006, "current {current}");
}

#[test]
fn a_barretter_holds_its_current() {
    let mut net = Network::new(true);
    let supply = net.add_floating_node();
    source(&mut net, supply, None, 10.0);
    // 10 mA held, no less than 10 ohm.
    net.add_wire(WireKind::barretter(0.01, 10.0), Some(supply), None);
    for _ in 0..10 {
        solve(&mut net);
    }
    // The conductance settles at I / V, so I = G * V = 10 mA.
    let wire = net.wire_order[0];
    let i = net.wire_current(wire);
    assert!((i - 0.01).abs() < 1e-4, "barretter current {i}");
}

#[test]
fn an_npn_transistor_amplifies_its_base_current() {
    let mut net = Network::new(true);
    let supply = net.add_floating_node();
    source(&mut net, supply, None, 5.0);
    let collector = net.add_floating_node();
    let base = net.add_floating_node();
    let emitter = net.add_floating_node();
    // Tie the emitter to ground with a 0 V source.
    source(&mut net, emitter, None, 0.0);
    resistor(&mut net, supply, Some(collector), 1000.0);
    resistor(&mut net, supply, Some(base), 100_000.0);
    net.add_wire(
        WireKind::bjt(super::wire::Bjt::new(collector, 1e-14, 100.0, 1.0, false)),
        Some(base),
        Some(emitter),
    );
    for _ in 0..30 {
        solve(&mut net);
    }
    let vbe = net.get_value(base) - net.get_value(emitter);
    let vce = net.get_value(collector) - net.get_value(emitter);
    assert!(vbe > 0.4 && vbe < 0.9, "vbe {vbe}");
    assert!(vce > 0.1 && vce < 5.0, "vce {vce}");
    let ib = (5.0 - net.get_value(base)) / 100_000.0;
    let ic = (5.0 - net.get_value(collector)) / 1000.0;
    assert!(ib > 1e-5, "base current {ib}");
    assert!(ic > ib * 10.0, "collector {ic} vs base {ib}");
    assert!((ic / ib - 100.0).abs() < 60.0, "gain {}", ic / ib);
}

#[test]
fn a_disconnected_network_splits_into_components() {
    let mut net = Network::new(true);
    let a = net.add_floating_node();
    source(&mut net, a, None, 5.0);
    resistor(&mut net, a, None, 100.0);
    let b = net.add_floating_node();
    source(&mut net, b, None, 3.0);
    resistor(&mut net, b, None, 100.0);
    solve(&mut net);
    let components = net.components();
    assert_eq!(components.len(), 2);
    let (nodes, wires) = components[1].clone();
    let mut second = net.extract(&nodes, &wires);
    net.calculate(1);
    second.calculate(1);
    assert!((net.get_value(a) - 5.0).abs() < 1e-6, "{}", net.get_value(a));
    assert!((second.get_value(b) - 3.0).abs() < 1e-6, "{}", second.get_value(b));
}

#[test]
fn extracting_keeps_the_wire_state() {
    let mut net = Network::new(true);
    let supply = net.add_floating_node();
    let node = net.add_floating_node();
    source(&mut net, supply, None, 10.0);
    resistor(&mut net, supply, Some(node), 1000.0);
    net.add_wire(WireKind::capacitor(0.001), Some(node), None);
    for _ in 0..10 {
        solve(&mut net);
    }
    let before = net.get_value(node);
    assert!(before > 1.0, "{before}");
    let components = net.components();
    let (nodes, wires) = components[0].clone();
    let mut second = net.extract(&nodes, &wires);
    second.calculate(1);
    // The capacitor continued from its saved voltage: one backward-Euler
    // step of 10 - (10 - v) / 1.05, with the 0.99999 saved-voltage leak.
    let expected = 10.0 - (10.0 - before * 0.99999) / 1.05;
    let after = second.get_value(node);
    assert!((after - expected).abs() < 1e-3, "{after} vs {expected}");
}

#[test]
fn a_split_moves_a_leaf_as_a_leaf_with_its_wires() {
    let mut net = Network::new(true);
    let a = net.add_floating_node();
    let b = net.add_floating_node();
    let c = net.add_floating_node();
    source(&mut net, a, None, 5.0);
    resistor(&mut net, a, Some(b), 10.0);
    resistor(&mut net, b, Some(c), 10.0);
    solve(&mut net);
    // c is eliminated as a leaf tracking b.
    net.make_leaf(c, Some(b));
    assert_eq!(net.source_count, 1);
    let components = net.components();
    assert_eq!(components.len(), 1);
    let (nodes, wires) = components[0].clone();
    assert!(nodes.contains(&c));
    let mut second = net.extract(&nodes, &wires);
    // The leaf kept its relation and did not become a full node...
    assert!(second.is_leaf(c), "the leaf stayed a leaf");
    assert_eq!(second.leaf_nodes.get(&c), Some(&Some(b)));
    assert_eq!(net.source_count, 0);
    second.calculate(1);
    // ...and its wire was not dropped as stale.
    assert_eq!(second.wire_order.len(), 2);
}

#[test]
fn removing_a_wire_takes_its_conductance_out_of_the_matrix() {
    let mut net = Network::new(true);
    let supply = net.add_floating_node();
    let node = net.add_floating_node();
    source(&mut net, supply, None, 10.0);
    resistor(&mut net, supply, Some(node), 1000.0);
    let removed = resistor(&mut net, node, None, 1000.0);
    solve(&mut net);
    // Two equal resistors: half the source.
    assert!((net.get_value(node) - 5.0).abs() < 1e-6, "{}", net.get_value(node));
    net.remove_wire(removed);
    solve(&mut net);
    // One resistor left with no current: the whole source.
    assert!((net.get_value(node) - 10.0).abs() < 1e-6, "{}", net.get_value(node));
}

#[test]
fn removing_a_wire_gives_back_its_source_and_ground_counts() {
    let mut net = Network::new(true);
    let a = net.add_floating_node();
    let to_ground = net.add_wire(WireKind::resistor(10.0), Some(a), None);
    assert_eq!(net.ground_reference_count, 1);
    net.remove_wire(to_ground);
    assert_eq!(net.ground_reference_count, 0);

    let source_wire = net.add_wire(WireKind::current_source(0.001), Some(a), None);
    assert!(net.source_count > 0);
    let before = net.source_count;
    net.remove_wire(source_wire);
    assert_eq!(net.source_count, before - 1);
}

#[test]
fn an_invalid_switched_resistance_is_refused() {
    let mut net = Network::new(true);
    let node = net.add_current_source_node(0.001);
    let wire = net.add_wire(WireKind::switched(1000.0, true), Some(node), None);
    // A corrupted saved value must not reach the resistance assertion.
    for bad in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        super::wire::set_switched_resistance(&mut net, wire, bad);
        match &net.wires.get(wire).unwrap().kind {
            WireKind::Switched(state) => assert_eq!(state.resistance, 1000.0, "{bad}"),
            _ => unreachable!(),
        }
    }
    // A valid one still applies.
    super::wire::set_switched_resistance(&mut net, wire, 500.0);
    match &net.wires.get(wire).unwrap().kind {
        WireKind::Switched(state) => assert_eq!(state.resistance, 500.0),
        _ => unreachable!(),
    }
}

#[test]
fn a_generator_folds_its_back_emf_into_the_source_resistance() {
    let mut net = Network::new(true);
    let positive = net.add_floating_node();
    let negative = net.add_floating_node();
    let generator = net.add_generator(positive, Some(negative), 2.0, 0.5);
    net.set_generator_field_strength(generator, 3.0);
    solve(&mut net);
    let state = net.generator(generator).expect("a generator");
    // `setField`: field^2 * deltaTime / inertia, with one micro tick of 0.05 s.
    assert!((state.back_emf - 9.0 * 0.05 / 0.5).abs() < 1e-9, "{}", state.back_emf);
    assert!((state.field - 3.0).abs() < 1e-9);
    // The effective resistance is the base plus the braking term.
    let coupling = match &net.nodes.get(generator).unwrap().kind {
        super::network::NodeKind::VoltageSource(source) => source.resistance,
        _ => unreachable!(),
    };
    assert!((coupling - 2.9).abs() < 1e-6, "{coupling}");
    // A zero-inertia rotor has no braking term.
    let other = net.add_generator(positive, Some(negative), 2.0, 0.0);
    net.set_generator_field_strength(other, 3.0);
    solve(&mut net);
    assert_eq!(net.generator(other).unwrap().back_emf, 0.0);
}

#[test]
fn a_generators_voltage_is_field_times_angular_velocity() {
    let mut net = Network::new(true);
    let positive = net.add_floating_node();
    let negative = net.add_floating_node();
    let generator = net.add_generator(positive, Some(negative), 2.0, 0.5);
    net.set_generator_field_strength(generator, 3.0);
    // 60 RPM is 2 pi radians per second.
    net.set_rotor_speed(generator, 60.0);
    solve(&mut net);
    let voltage = match &net.nodes.get(generator).unwrap().kind {
        super::network::NodeKind::VoltageSource(source) => source.voltage,
        _ => unreachable!(),
    };
    assert!((voltage - 3.0 * std::f64::consts::TAU).abs() < 1e-6, "{voltage}");
}

#[test]
fn a_generator_drives_a_load_and_pushes_back_on_its_rotor() {
    let mut net = Network::new(true);
    let positive = net.add_floating_node();
    let negative = net.add_floating_node();
    let generator = net.add_generator(positive, Some(negative), 2.0, 0.5);
    net.set_generator_field_strength(generator, 3.0);
    net.set_rotor_speed(generator, 60.0);
    resistor(&mut net, positive, Some(negative), 10.0);
    // The solver warms up for five ticks before it is converged, so the
    // coupling's force and EMF state settle a few ticks in.
    for _ in 0..7 {
        solve(&mut net);
        let _ = net.take_rotor_force(generator);
    }
    let before = net.get_value(generator);
    solve(&mut net);
    assert!(net.is_converged());
    let current = net.get_value(generator);
    assert!(current.abs() > 1.0, "the load draws current: {current}");
    // `postUpperSolve` adds field * current / multiTick to the rotor's force.
    let force = net.take_rotor_force(generator);
    assert!((force - (3.0 * current) as f32).abs() < 1e-4, "{force}");
    // Taking it again gives nothing.
    assert_eq!(net.take_rotor_force(generator), 0.0);
    // `addStaticResidual`: the saved EMF state is the negated braking term
    // times the current of the tick before.
    let back_emf = net.generator(generator).unwrap().back_emf;
    let emf = net.generator_emf_value(generator).unwrap();
    assert!((emf - (-back_emf * before)).abs() < 1e-6, "{emf}");
}

#[test]
fn a_generator_rotor_state_moves_with_its_node() {
    let mut net = Network::new(true);
    let positive = net.add_floating_node();
    let generator = net.add_generator(positive, None, 2.0, 0.5);
    net.set_generator_field_strength(generator, 1.0);
    net.set_rotor_speed(generator, 30.0);
    solve(&mut net);
    // The rotor state is the coupling's own, so extracting the node keeps it.
    let components = net.components();
    let (nodes, wires) = components[0].clone();
    let mut second = net.extract(&nodes, &wires);
    let rotor = second.rotor(generator).expect("the rotor moved");
    assert_eq!(rotor.angular_velocity, 30.0);
    assert_eq!(rotor.inertia, 0.5);
    second.calculate(1);
    assert!(second.generator(generator).is_some());
}

#[test]
fn merging_keeps_a_generators_rotor_and_emf_state() {
    let mut first = Network::new(true);
    let _ = first.add_floating_node();
    let mut second = Network::new(true);
    let positive = second.add_floating_node();
    let generator = second.add_generator(positive, None, 2.0, 0.5);
    second.set_generator_field_strength(generator, 1.0);
    second.set_rotor_speed(generator, 42.0);
    second.set_generator_emf_value(generator, 0.25);
    first.merge(&mut second);
    assert!(second.is_empty());
    let rotor = first.rotor(generator).expect("the rotor moved");
    assert_eq!(rotor.angular_velocity, 42.0);
    assert_eq!(rotor.inertia, 0.5);
    assert_eq!(first.generator_emf_value(generator), Some(0.25));
}


