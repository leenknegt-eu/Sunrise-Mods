//! PR2 Create kinetic parts, Fluid Vessel (`FLUIDS`), and Sequenced Pulse Generator for Create: Connected.

use crate::create_kinetics;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags, Compound, HostBlockStates,
    LevelRef, ModFluidTanks, Registrar, ServerHost, Tag,
};

pub const KINETIC_BLOCKS: [&str; 17] = [
    "create_connected:parallel_gearbox",
    "create_connected:six_way_gearbox",
    "create_connected:brass_gearbox",
    "create_connected:inverted_clutch",
    "create_connected:inverted_gearshift",
    "create_connected:brake",
    "create_connected:freewheel_clutch",
    "create_connected:centrifugal_clutch",
    "create_connected:overstress_clutch",
    "create_connected:shear_pin",
    "create_connected:cross_connector",
    "create_connected:andesite_encased_cross_connector",
    "create_connected:brass_encased_cross_connector",
    "create_connected:encased_chain_cogwheel",
    "create_connected:crank_wheel",
    "create_connected:large_crank_wheel",
    "create_connected:kinetic_battery",
];

pub const FLUID_VESSELS: [&str; 2] = [
    "create_connected:fluid_vessel",
    "create_connected:creative_fluid_vessel",
];

pub const PULSE_GENERATOR: &str = "create_connected:sequenced_pulse_generator";

struct ConnectedKineticPart;

#[mod_api::sunrise_part]
impl BlockPart for ConnectedKineticPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for ConnectedKineticPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, crank_ticks)) = event.subject.with_view(|v| {
            let ct = match v.nbt().get(&"CrankTicks".into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.position(), v.level(), ct)
        }) else {
            return;
        };
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let Some(block_id) = state.block().id(&*host).map(str::to_owned) else {
            return;
        };

        // 1. Crank wheels count down and stop generating after 10 ticks.
        if matches!(
            block_id.as_str(),
            "create_connected:crank_wheel" | "create_connected:large_crank_wheel"
        ) && crank_ticks > 0
        {
            let next = crank_ticks - 1;
            event.subject.with_view(|mut v| {
                v.set_nbt("CrankTicks".into(), Some(Tag::Int(next)));
            });
            if next == 0 {
                let host = event.subject.host();
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        // 2. Shear Pin breaks itself when its kinetic network is overstressed (`ShearPinBlockEntity`).
        if block_id == "create_connected:shear_pin"
            && create_kinetics::stress(level, pos).is_some_and(|s| s.overstressed)
        {
            let _ = level.destroy_block(host, pos, false, None, None, false);
            return;
        }

        // 3. Overstress Clutch decouples automatically when its network overstresses.
        if block_id == "create_connected:overstress_clutch"
            && create_kinetics::stress(level, pos).is_some_and(|s| s.overstressed)
        {
            let next_state = {
                let facts = host.block_states();
                let cur = state.property(&facts, "state").ok().flatten();
                if cur != Some("uncoupled") {
                    state.with(&facts, "state", "uncoupled").ok()
                } else {
                    None
                }
            };
            if let Some(u) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
            }
            return;
        }

        // 4. Redstone-controlled blocks (brake, inverted_clutch, inverted_gearshift) track neighbor signal.
        if matches!(
            block_id.as_str(),
            "create_connected:brake"
                | "create_connected:inverted_clutch"
                | "create_connected:inverted_gearshift"
        ) {
            let sig = level.has_neighbor_signal(&*host, pos);
            let want = if sig { "true" } else { "false" };
            let next_state = {
                let facts = host.block_states();
                let cur = state.property(&facts, "powered").ok().flatten();
                if cur != Some(want) {
                    state.with(&facts, "powered", want).ok()
                } else {
                    None
                }
            };
            if let Some(u) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
            }
        }
    }
}

struct PulseGenPart;

#[mod_api::sunrise_part]
impl BlockPart for PulseGenPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for PulseGenPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut timer, was_in)) = event.subject.with_view(|v| {
            let t = match v.nbt().get(&"PulseTimer".into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            let w = matches!(v.nbt().get(&"WasIn".into()), Some(Tag::Byte(b)) if *b != 0);
            (v.position(), v.level(), t, w)
        }) else {
            return;
        };
        let sig = {
            let host = event.subject.host();
            level.has_neighbor_signal(&*host, pos)
        };
        if sig && !was_in && timer == 0 {
            timer = 10;
        }
        let next_timer = timer.saturating_sub(1);
        let powering = timer > 0;
        event.subject.with_view(|mut v| {
            v.set_nbt("PulseTimer".into(), Some(Tag::Int(next_timer)));
            v.set_nbt("WasIn".into(), Some(Tag::Byte(if sig { 1 } else { 0 })));
        });
        let host = event.subject.host();
        if let Some(state) = level.block_state(&*host, pos) {
            let want_in = if sig { "true" } else { "false" };
            let want_out = if powering { "true" } else { "false" };
            let next_state = {
                let facts = host.block_states();
                if state.property(&facts, "powered").ok().flatten() != Some(want_in)
                    || state.property(&facts, "powering").ok().flatten() != Some(want_out)
                {
                    state
                        .with(&facts, "powered", want_in)
                        .and_then(|s| s.with(&facts, "powering", want_out))
                        .ok()
                } else {
                    None
                }
            };
            if let Some(u) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
            }
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let kin_be = r
        .block_entity_type("connected_kinetic")
        .blocks(&KINETIC_BLOCKS)
        .build();
    let _ = r.block_entity_part(&kin_be, ConnectedKineticPart);

    // Fluid Vessel & Creative Fluid Vessel (`FLUIDS` capability for Create pumps/pipes).
    for id in FLUID_VESSELS {
        let key = r.block_key(id);
        let mut cfg = ModFluidTanks::default();
        cfg.tanks = vec![8_000];
        cfg.faces = std::array::from_fn(|_| vec![0]);
        cfg.inputs = vec![0];
        cfg.outputs = vec![0];
        r.block_fluids(&key, cfg);
    }
    let _ = r
        .block_entity_type("fluid_vessel")
        .blocks(&FLUID_VESSELS)
        .build();

    // Sequenced Pulse Generator block entity.
    let pg_be = r
        .block_entity_type("sequenced_pulse_generator")
        .blocks(&[PULSE_GENERATOR])
        .build();
    let _ = r.block_entity_part(&pg_be, PulseGenPart);

    #[cfg(not(test))]
    register_kinetic_parts(r, &kin_be);
}

#[cfg(not(test))]
fn register_kinetic_parts(r: &mut dyn Registrar, kin_be: &mod_api::BlockEntityTypeKey) {
    use create::api::kinetics::{Axis, Cog, KineticPart, Rotation, register_part};

    // Parallel Gearbox: 4 shaft ends around `axis`, all rotating in the SAME direction.
    let _ = register_part(r, "create_connected:parallel_gearbox", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        Some(KineticPart::gearbox(axis).with_rotation(Rotation::Straight))
    });

    // Six-Way Gearbox: shaft ends on all 6 faces.
    let _ = register_part(r, "create_connected:six_way_gearbox", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let mut p = KineticPart::gearbox(axis);
        p.shafts = [true; 6];
        Some(p)
    });

    // Brass Gearbox: 4 shaft ends around `axis`.
    let _ = register_part(r, "create_connected:brass_gearbox", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        Some(KineticPart::gearbox(axis))
    });

    // Inverted Clutch: uncoupled when unpowered, coupled when powered.
    let _ = register_part(r, "create_connected:inverted_clutch", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let powered = q.property("powered") == Some("true");
        let rot = if powered {
            Rotation::Straight
        } else {
            Rotation::Split(0.0)
        };
        Some(KineticPart::shaft(axis).with_rotation(rot))
    });

    // Inverted Gearshift: reverses when unpowered, straight when powered.
    let _ = register_part(r, "create_connected:inverted_gearshift", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let powered = q.property("powered") == Some("true");
        let rot = if powered {
            Rotation::Straight
        } else {
            Rotation::Split(-1.0)
        };
        Some(KineticPart::shaft(axis).with_rotation(rot))
    });

    // Brake: high stress impact when powered to stop the network.
    let _ = register_part(r, "create_connected:brake", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let powered = q.property("powered") == Some("true");
        Some(KineticPart::shaft(axis).with_impact(if powered { 16_384.0 } else { 0.0 }))
    });

    // Freewheel & Centrifugal clutches.
    for id in [
        "create_connected:freewheel_clutch",
        "create_connected:centrifugal_clutch",
    ] {
        let _ = register_part(r, id, kin_be, |q| {
            let face = q
                .property("facing")
                .and_then(create_kinetics::parse_direction)
                .unwrap_or(mod_api::Direction::North);
            let uncoupled = q.property("uncoupled") == Some("true");
            let rot = if uncoupled {
                Rotation::Split(0.0)
            } else {
                Rotation::Straight
            };
            Some(
                KineticPart::shaft(create_kinetics::axis_of_direction(face)).with_rotation(rot),
            )
        });
    }

    // Overstress Clutch.
    let _ = register_part(r, "create_connected:overstress_clutch", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let uncoupled = q.property("state") == Some("uncoupled");
        let rot = if uncoupled {
            Rotation::Split(0.0)
        } else {
            Rotation::Straight
        };
        Some(KineticPart::shaft(axis).with_rotation(rot))
    });

    // Shear Pin & Cross Connectors.
    for id in [
        "create_connected:shear_pin",
        "create_connected:cross_connector",
        "create_connected:andesite_encased_cross_connector",
        "create_connected:brass_encased_cross_connector",
    ] {
        let _ = register_part(r, id, kin_be, |q| {
            let axis = q
                .property("axis")
                .and_then(create_kinetics::parse_axis)
                .unwrap_or(Axis::X);
            Some(KineticPart::shaft(axis))
        });
    }

    // Encased Chain Cogwheel.
    let _ = register_part(r, "create_connected:encased_chain_cogwheel", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        Some(KineticPart::shaft(axis).with_cog(Cog::Small))
    });

    // Crank Wheel & Large Crank Wheel (hand-crankable kinetic source).
    let _ = register_part(r, "create_connected:crank_wheel", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::half(face).with_cog(Cog::Small);
        Some(if active {
            part.generating(32.0, 8.0)
        } else {
            part
        })
    });
    let _ = register_part(r, "create_connected:large_crank_wheel", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::half(face).with_cog(Cog::Large);
        Some(if active {
            part.generating(32.0, 8.0)
        } else {
            part
        })
    });

    // Kinetic Battery: draws 4 SU/RPM while charging; generates 32 RPM / 16 SU/RPM when discharging.
    let _ = register_part(r, "create_connected:kinetic_battery", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let discharging =
            matches!(q.data.get(&"Discharging".into()), Some(Tag::Byte(b)) if *b != 0);
        let part = KineticPart::half(face);
        if discharging {
            Some(part.generating(32.0, 16.0))
        } else {
            Some(part.with_impact(4.0))
        }
    });
}

/// Start a 10-tick hand-crank impulse on a `crank_wheel` or `large_crank_wheel`.
pub fn crank_wheel_click(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    let _ = be.merge_data(host, Compound::from([("CrankTicks".into(), Tag::Int(10))]));
    create_kinetics::refresh(host, level, pos)
}

/// Update `Discharging` flag on a Kinetic Battery BE and refresh Create kinetics when it changes.
pub fn set_battery_discharging(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    discharging: bool,
) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let prev = be
        .data(&*host)
        .is_some_and(|d| matches!(d.get(&"Discharging".into()), Some(Tag::Byte(b)) if *b != 0));
    if prev != discharging {
        let _ = be.merge_data(
            host,
            Compound::from([(
                "Discharging".into(),
                Tag::Byte(if discharging { 1 } else { 0 }),
            )]),
        );
        let _ = create_kinetics::refresh(host, level, pos);
    }
}
