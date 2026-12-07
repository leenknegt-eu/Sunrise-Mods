//! PR2 Create kinetic parts and `FLUIDS` (`ModFluidTanks`) machines for Create: Diesel Generators.
//!
//! - Diesel Engine, Modular Diesel Engine, Huge Diesel Engine: accept liquid fuel via Create fluid
//!   pipes or buckets, burn fuel, and drive Create shafts with upstream RPM & stress capacity.
//! - Pumpjack Crank (kinetic load) + Pumpjack Head (`FLUIDS` output pumping `crude_oil` over oil chunks).
//! - Distillation Tank (`FLUIDS` 2-tank refining `crude_oil -> diesel` when heated from below).
//! - Oil Barrel (8,000 mB), Canister (4,000 mB), and Burner (1,000 mB) exposed via Sunrise `FLUIDS`.
//! - Andesite Girder Encased Shaft and Powered Engine Shaft as real Create kinetic shafts.

use crate::create_kinetics;
use crate::engine::OilDeposit;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags, Compound, HostBlockStates,
    LevelRef, ModFluidTanks, Registrar, ServerHost, Tag,
};

pub const DIESEL_ENGINE: &str = "createdieselgenerators:diesel_engine";
pub const LARGE_DIESEL_ENGINE: &str = "createdieselgenerators:large_diesel_engine";
pub const HUGE_DIESEL_ENGINE: &str = "createdieselgenerators:huge_diesel_engine";
pub const BURNER: &str = "createdieselgenerators:burner";
pub const OIL_BARREL: &str = "createdieselgenerators:oil_barrel";
pub const CANISTER: &str = "createdieselgenerators:canister";
pub const DISTILLATION_TANK: &str = "createdieselgenerators:distillation_tank";
pub const PUMPJACK_CRANK: &str = "createdieselgenerators:pumpjack_crank";
pub const PUMPJACK_HEAD: &str = "createdieselgenerators:pumpjack_head";
pub const GIRDER_SHAFT: &str = "createdieselgenerators:andesite_girder_encased_shaft";
pub const POWERED_SHAFT: &str = "createdieselgenerators:powered_engine_shaft";

/// Fuel spec for diesel engines: `(rpm, stress_capacity_per_rpm, mb_per_20_ticks)`.
pub fn engine_fuel_spec(fluid_id: &str) -> Option<(f32, f32, i32)> {
    match fluid_id {
        "createdieselgenerators:diesel" => Some((96.0, 21.333, 20)),
        "createdieselgenerators:biodiesel" => Some((96.0, 21.333, 25)),
        "createdieselgenerators:gasoline" => Some((128.0, 24.0, 30)),
        "createdieselgenerators:ethanol" => Some((64.0, 16.0, 25)),
        "createdieselgenerators:plant_oil" | "createaddition:seed_oil" => Some((48.0, 16.0, 20)),
        "createaddition:bioethanol" => Some((64.0, 16.0, 25)),
        "createdieselgenerators:crude_oil" => Some((32.0, 16.0, 30)),
        _ => None,
    }
}

pub fn read_tank(nbt: &Compound, idx: usize) -> (Option<String>, i32) {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(entry)) = list.get(idx) else {
        return (None, 0);
    };
    let amount = match entry.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => *a,
        _ => 0,
    };
    let fluid = (amount > 0)
        .then(|| match entry.get(&"Fluid".into()) {
            Some(Tag::String(s)) => {
                let id = s.to_string_lossy();
                (id != "minecraft:empty").then_some(id)
            }
            _ => None,
        })
        .flatten();
    (fluid, amount)
}

pub fn make_tank_list(entries: &[(Option<&str>, i32)]) -> Tag {
    Tag::List(
        entries
            .iter()
            .map(|(fid, amt)| {
                let mut c = Compound::new();
                c.insert(
                    "Fluid".into(),
                    Tag::String(fid.unwrap_or("minecraft:empty").into()),
                );
                c.insert("Amount".into(), Tag::Int(*amt));
                Tag::Compound(c)
            })
            .collect(),
    )
}

struct EngineTickPart;

#[mod_api::sunrise_part]
impl BlockPart for EngineTickPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for EngineTickPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut tick_counter, prev_rpm, (mut fid, mut amount))) =
            event.subject.with_view(|v| {
                let nbt = v.nbt();
                let tc = match nbt.get(&"FuelTick".into()) {
                    Some(Tag::Int(n)) => *n,
                    _ => 0,
                };
                let prev = match nbt.get(&"GenRpm".into()) {
                    Some(Tag::Float(bits)) => f32::from_bits(*bits),
                    _ => 0.0,
                };
                (v.position(), v.level(), tc, prev, read_tank(nbt, 0))
            })
        else {
            return;
        };
        let (block_id, redstone_off) = {
            let host = event.subject.host();
            let Some(state) = level.block_state(&*host, pos) else {
                return;
            };
            let Some(block_id) = state.block().id(&*host).map(str::to_owned) else {
                return;
            };
            (block_id, level.has_neighbor_signal(&*host, pos))
        };
        let mult = if block_id == HUGE_DIESEL_ENGINE {
            1.5_f32
        } else {
            1.0_f32
        };

        let (want_rpm, want_cap, consumed) = if !redstone_off
            && amount > 0
            && let Some(ref f) = fid
            && let Some((rpm, cap, mb_per_sec)) = engine_fuel_spec(f)
        {
            tick_counter += 1;
            let mut drank = false;
            if tick_counter >= 20 {
                tick_counter = 0;
                amount = (amount - mb_per_sec).max(0);
                if amount == 0 {
                    fid = None;
                }
                drank = true;
            }
            (rpm * mult, cap * mult, drank)
        } else {
            (0.0, 0.0, false)
        };

        let changed_speed = (want_rpm - prev_rpm).abs() > 0.25;
        if consumed || changed_speed || want_rpm > 0.0 {
            event.subject.with_view(|mut v| {
                v.set_nbt("FuelTick".into(), Some(Tag::Int(tick_counter)));
                if changed_speed {
                    v.set_nbt("GenRpm".into(), Some(Tag::Float(want_rpm.to_bits())));
                    v.set_nbt("GenCap".into(), Some(Tag::Float(want_cap.to_bits())));
                }
                if consumed {
                    v.set_nbt("fluids".into(), Some(make_tank_list(&[(fid.as_deref(), amount)])));
                }
            });
        }
        if changed_speed {
            let host = event.subject.host();
            let _ = create_kinetics::refresh(host, level, pos);
        }
    }
}

struct FluidMachinePart;

#[mod_api::sunrise_part]
impl BlockPart for FluidMachinePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for FluidMachinePart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut timer, t0, t1)) = event.subject.with_view(|v| {
            let nbt = v.nbt();
            let t = match nbt.get(&"Tick".into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (
                v.position(),
                v.level(),
                t,
                read_tank(nbt, 0),
                read_tank(nbt, 1),
            )
        }) else {
            return;
        };
        let (state, block_id) = {
            let host = event.subject.host();
            let Some(state) = level.block_state(&*host, pos) else {
                return;
            };
            let Some(block_id) = state.block().id(&*host).map(str::to_owned) else {
                return;
            };
            (state, block_id)
        };

        match block_id.as_str() {
            BURNER => {
                let (mut fid, mut amt) = t0;
                let lit = amt > 0 && fid.as_deref().is_some_and(|f| engine_fuel_spec(f).is_some() || f == "minecraft:lava");
                if lit {
                    timer += 1;
                    if timer >= 20 {
                        timer = 0;
                        amt = (amt - 10).max(0);
                        if amt == 0 {
                            fid = None;
                        }
                        event.subject.with_view(|mut v| {
                            v.set_nbt("fluids".into(), Some(make_tank_list(&[(fid.as_deref(), amt)])));
                        });
                    }
                    event.subject.with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
                }
                let host = event.subject.host();
                let want_lit = if lit { "true" } else { "false" };
                let next = {
                    let facts = host.block_states();
                    if state.property(&facts, "lit").ok().flatten() != Some(want_lit) {
                        state
                            .with(&facts, "lit", want_lit)
                            .and_then(|s| s.with(&facts, "blaze", if lit { "kindled" } else { "none" }))
                            .ok()
                    } else {
                        None
                    }
                };
                if let Some(u) = next {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(host, pos, u, flags);
                }
            }
            DISTILLATION_TANK => {
                // Distill crude_oil (tank 0) -> diesel (tank 1) when heated from below.
                let heated = {
                    let host = event.subject.host();
                    is_heated_below(&*host, level, pos)
                };
                let (mut in_fid, mut in_amt) = t0;
                let (mut out_fid, mut out_amt) = t1;
                if heated
                    && in_fid.as_deref() == Some("createdieselgenerators:crude_oil")
                    && in_amt >= 100
                    && (out_fid.is_none() || out_fid.as_deref() == Some("createdieselgenerators:diesel"))
                    && out_amt + 80 <= 4_000
                {
                    timer += 1;
                    if timer >= 20 {
                        timer = 0;
                        in_amt -= 100;
                        if in_amt == 0 {
                            in_fid = None;
                        }
                        out_fid = Some("createdieselgenerators:diesel".to_owned());
                        out_amt += 80;
                        event.subject.with_view(|mut v| {
                            v.set_nbt(
                                "fluids".into(),
                                Some(make_tank_list(&[
                                    (in_fid.as_deref(), in_amt),
                                    (out_fid.as_deref(), out_amt),
                                ])),
                            );
                        });
                    }
                    event.subject.with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
                }
            }
            PUMPJACK_HEAD => {
                // Pump crude oil into tank 0 when a nearby Pumpjack Crank is turning over an oil deposit.
                timer += 1;
                if timer >= 20 {
                    timer = 0;
                    let crank_rpm = {
                        let host = event.subject.host();
                        nearby_crank_rpm(&*host, level, pos)
                    };
                    if crank_rpm >= 1.0 {
                        let deposit = OilDeposit::sample_chunk(pos[0].div_euclid(16), pos[2].div_euclid(16));
                        if deposit != OilDeposit::None {
                            let (mut fid, mut amt) = t0;
                            let add = ((crank_rpm / 4.0).round() as i32).clamp(10, 200);
                            if (fid.is_none() || fid.as_deref() == Some("createdieselgenerators:crude_oil"))
                                && amt < 4_000
                            {
                                fid = Some("createdieselgenerators:crude_oil".to_owned());
                                amt = (amt + add).min(4_000);
                                event.subject.with_view(|mut v| {
                                    v.set_nbt("fluids".into(), Some(make_tank_list(&[(fid.as_deref(), amt)])));
                                });
                            }
                        }
                    }
                }
                event.subject.with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
            }
            _ => {}
        }
    }
}

fn is_heated_below(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let below = [pos[0], pos[1] - 1, pos[2]];
    level
        .block_state(host, below)
        .and_then(|s| s.block().id(host))
        .is_some_and(|id| {
            matches!(
                id,
                "create:blaze_burner"
                    | "createdieselgenerators:burner"
                    | "createaddition:liquid_blaze_burner"
                    | "create_new_age:heater"
                    | "minecraft:fire"
                    | "minecraft:soul_fire"
                    | "minecraft:campfire"
                    | "minecraft:soul_campfire"
                    | "minecraft:lava"
            )
        })
}

fn nearby_crank_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut best = 0.0_f32;
    for dx in -5..=5 {
        for dy in -3..=3 {
            for dz in -5..=5 {
                let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if level
                    .block_state(host, p)
                    .and_then(|s| s.block().id(host))
                    == Some(PUMPJACK_CRANK)
                {
                    best = best.max(create_kinetics::own_or_adjacent_rpm(level, p));
                }
            }
        }
    }
    best
}

fn single_tank(cap: i32) -> ModFluidTanks {
    let mut cfg = ModFluidTanks::default();
    cfg.tanks = vec![cap];
    cfg.faces = std::array::from_fn(|_| vec![0]);
    cfg.inputs = vec![0];
    cfg.outputs = vec![0];
    cfg
}

pub fn register(r: &mut dyn Registrar) {
    // 1. Diesel engines (`FLUIDS` 1,000 mB + PR2 kinetic generators).
    for id in [DIESEL_ENGINE, LARGE_DIESEL_ENGINE, HUGE_DIESEL_ENGINE] {
        let key = r.block_key(id);
        r.block_fluids(&key, single_tank(1_000));
    }
    let engine_be = r
        .block_entity_type("diesel_engine")
        .blocks(&[DIESEL_ENGINE, LARGE_DIESEL_ENGINE, HUGE_DIESEL_ENGINE])
        .build();
    let _ = r.block_entity_part(&engine_be, EngineTickPart);

    // 2. Passive kinetic blocks (pumpjack crank, girder shaft, powered engine shaft).
    let kin_be = r
        .block_entity_type("diesel_kinetic")
        .blocks(&[PUMPJACK_CRANK, GIRDER_SHAFT, POWERED_SHAFT])
        .build();
    let _ = &kin_be;

    // 3. Fluid storage & refining machines (`FLUIDS`).
    let burner_k = r.block_key(BURNER);
    r.block_fluids(&burner_k, single_tank(1_000));
    let barrel_k = r.block_key(OIL_BARREL);
    r.block_fluids(&barrel_k, single_tank(8_000));
    let canister_k = r.block_key(CANISTER);
    r.block_fluids(&canister_k, single_tank(4_000));
    let head_k = r.block_key(PUMPJACK_HEAD);
    r.block_fluids(&head_k, single_tank(4_000));

    let dist_k = r.block_key(DISTILLATION_TANK);
    let mut dist_cfg = ModFluidTanks::default();
    dist_cfg.tanks = vec![4_000, 4_000];
    dist_cfg.faces = std::array::from_fn(|_| vec![0, 1]);
    dist_cfg.inputs = vec![0];
    dist_cfg.outputs = vec![1];
    r.block_fluids(&dist_k, dist_cfg);

    let fluid_be = r
        .block_entity_type("diesel_fluid_machine")
        .blocks(&[BURNER, OIL_BARREL, CANISTER, DISTILLATION_TANK, PUMPJACK_HEAD])
        .build();
    let _ = r.block_entity_part(&fluid_be, FluidMachinePart);

    #[cfg(not(test))]
    register_kinetic_parts(r, &engine_be, &kin_be);
}

#[cfg(not(test))]
fn register_kinetic_parts(
    r: &mut dyn Registrar,
    engine_be: &mod_api::BlockEntityTypeKey,
    kin_be: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{Axis, KineticPart, register_part};

    for id in [DIESEL_ENGINE, LARGE_DIESEL_ENGINE, HUGE_DIESEL_ENGINE] {
        let _ = register_part(r, id, engine_be, |q| {
            let face = q
                .property("facing")
                .and_then(create_kinetics::parse_direction)
                .unwrap_or(mod_api::Direction::North);
            let rpm = match q.data.get(&"GenRpm".into()) {
                Some(Tag::Float(bits)) => f32::from_bits(*bits),
                _ => 0.0,
            };
            let cap = match q.data.get(&"GenCap".into()) {
                Some(Tag::Float(bits)) => f32::from_bits(*bits),
                _ => 0.0,
            };
            let part = KineticPart::half(face);
            if rpm.abs() >= 1.0 && cap > 0.0 {
                Some(part.generating(rpm, cap))
            } else {
                Some(part)
            }
        });
    }

    let _ = register_part(r, PUMPJACK_CRANK, kin_be, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let axis = create_kinetics::horizontal_perpendicular_axis(facing);
        Some(KineticPart::shaft(axis).with_impact(16.0))
    });

    for id in [GIRDER_SHAFT, POWERED_SHAFT] {
        let _ = register_part(r, id, kin_be, |q| {
            let axis = q
                .property("axis")
                .and_then(create_kinetics::parse_axis)
                .unwrap_or(Axis::X);
            Some(KineticPart::shaft(axis))
        });
    }
}
