//! PR2 Create kinetic parts, `FLUIDS` (`ModFluidTanks`), and `ITEMS` (`ModContainer`) machines
//! for Create: Diesel Generators.

use crate::create_kinetics;
use crate::engine::{
    HeatLevel, OilDeposit, match_distillation, parse_distillation_recipe, parse_fermenting_recipe,
    resolve_heat_level,
};
use crate::held;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags, Compound, FLUIDS,
    FluidKey, FluidResource, FluidStack, HostBlockStates, HostTransaction, ITEMS, Identifier,
    ItemStack, LevelRef, ModContainer, ModFluidTanks, Registrar, ResourceHandler, ServerHost,
    SetPlacedByEvent, Tag, TransactionContext,
};

pub const DIESEL_ENGINE: &str = "createdieselgenerators:diesel_engine";
pub const LARGE_DIESEL_ENGINE: &str = "createdieselgenerators:large_diesel_engine";
pub const HUGE_DIESEL_ENGINE: &str = "createdieselgenerators:huge_diesel_engine";
pub const BURNER: &str = "createdieselgenerators:burner";
pub const OIL_BARREL: &str = "createdieselgenerators:oil_barrel";
pub const CANISTER: &str = "createdieselgenerators:canister";
pub const DISTILLATION_TANK: &str = "createdieselgenerators:distillation_tank";
pub const BULK_FERMENTER: &str = "createdieselgenerators:bulk_fermenter";
pub const BASIN_LID: &str = "createdieselgenerators:basin_lid";
pub const PUMPJACK_CRANK: &str = "createdieselgenerators:pumpjack_crank";
pub const PUMPJACK_HEAD: &str = "createdieselgenerators:pumpjack_head";
pub const PUMPJACK_BEARING: &str = "createdieselgenerators:pumpjack_bearing";
pub const PUMPJACK_BEARING_B: &str = "createdieselgenerators:pumpjack_bearing_b";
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

struct CanisterPart;

#[mod_api::sunrise_part]
impl BlockPart for CanisterPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else {
            return;
        };
        let Some(comps) = stack.components() else {
            return;
        };
        let Some(Tag::Compound(custom)) = comps.as_nbt().get(&"minecraft:custom_data".into()) else {
            return;
        };
        let Some(fluids) = custom.get(&"fluids".into()) else {
            return;
        };
        if let Some(be) = host.block_entity(event.level, event.pos) {
            let _ = be.merge_data(host, Compound::from([("fluids".into(), fluids.clone())]));
        }
    }
}

struct EngineTickPart;

#[mod_api::sunrise_part]
impl BlockPart for EngineTickPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for EngineTickPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut tick_counter, prev_rpm, prev_cap, (mut fid, mut amount))) =
            event.subject.with_view(|v| {
                let nbt = v.nbt();
                let tc = match nbt.get(&"FuelTick".into()) {
                    Some(Tag::Int(n)) => *n,
                    _ => 0,
                };
                let prev_rpm = match nbt.get(&"GenRpm".into()) {
                    Some(Tag::Float(bits)) => f32::from_bits(*bits),
                    _ => 0.0,
                };
                let prev_cap = match nbt.get(&"GenCap".into()) {
                    Some(Tag::Float(bits)) => f32::from_bits(*bits),
                    _ => 0.0,
                };
                (v.position(), v.level(), tc, prev_rpm, prev_cap, read_tank(nbt, 0))
            })
        else {
            return;
        };
        let (state, block_id, redstone_off) = {
            let host = event.subject.host();
            let Some(state) = level.block_state(&*host, pos) else {
                return;
            };
            let Some(block_id) = state.block().id(&*host).map(str::to_owned) else {
                return;
            };
            (state, block_id, level.has_neighbor_signal(&*host, pos))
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

        let changed_kinetics =
            (want_rpm - prev_rpm).abs() > 0.25 || (want_cap - prev_cap).abs() > 0.05;
        if consumed || changed_kinetics || want_rpm > 0.0 {
            event.subject.with_view(|mut v| {
                v.set_nbt("FuelTick".into(), Some(Tag::Int(tick_counter)));
                if changed_kinetics {
                    v.set_nbt("GenRpm".into(), Some(Tag::Float(want_rpm.to_bits())));
                    v.set_nbt("GenCap".into(), Some(Tag::Float(want_cap.to_bits())));
                }
                if consumed {
                    v.set_nbt(
                        "fluids".into(),
                        Some(make_tank_list(&[(fid.as_deref(), amount)])),
                    );
                }
            });
        }
        let host = event.subject.host();
        let want_pow = if want_rpm.abs() >= 1.0 { "true" } else { "false" };
        let next_pow = {
            let facts = host.block_states();
            if state.property(&facts, "powered").ok().flatten() != Some(want_pow) {
                state.with(&facts, "powered", want_pow).ok()
            } else {
                None
            }
        };
        if let Some(ns) = next_pow {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, pos, ns, flags);
        }
        if changed_kinetics {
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
        let Some((pos, level, mut timer, t0, t1, t2)) = event.subject.with_view(|v| {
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
                read_tank(nbt, 2),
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
                let lit = amt > 0
                    && fid
                        .as_deref()
                        .is_some_and(|f| engine_fuel_spec(f).is_some() || f == "minecraft:lava");
                if lit {
                    timer += 1;
                    if timer >= 20 {
                        timer = 0;
                        amt = (amt - 10).max(0);
                        if amt == 0 {
                            fid = None;
                        }
                        event.subject.with_view(|mut v| {
                            v.set_nbt(
                                "fluids".into(),
                                Some(make_tank_list(&[(fid.as_deref(), amt)])),
                            );
                        });
                    }
                    event
                        .subject
                        .with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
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
                let (heat, rules) = {
                    let host = event.subject.host();
                    let h = heat_below(&*host, level, pos);
                    let raw = host.recipes_of_type("createdieselgenerators:distillation");
                    let parsed: Vec<_> = raw
                        .iter()
                        .filter_map(|r| parse_distillation_recipe(&r.json))
                        .collect();
                    (h, parsed)
                };
                let (mut in_fid, mut in_amt) = t0;
                let (mut out1_fid, mut out1_amt) = t1;
                let (mut out2_fid, mut out2_amt) = t2;
                let matched = in_fid.as_deref().and_then(|f| {
                    let host = event.subject.host();
                    match_distillation(&rules, f, heat, |fid, tag| {
                        fluid_in_tag(&*host, fid, tag)
                    })
                });
                if let Some(rule) = matched
                    && in_amt >= rule.input.amount
                {
                    let out_a = rule.outputs.first();
                    let out_b = rule.outputs.get(1);
                    let fits_a = out_a.is_none_or(|(id, amt)| {
                        (out1_fid.is_none() || out1_fid.as_deref() == Some(id.as_str()))
                            && out1_amt + amt <= 4_000
                    });
                    let fits_b = out_b.is_none_or(|(id, amt)| {
                        (out2_fid.is_none() || out2_fid.as_deref() == Some(id.as_str()))
                            && out2_amt + amt <= 4_000
                    });
                    if fits_a && fits_b {
                        timer += 1;
                        if timer >= rule.processing_time {
                            timer = 0;
                            in_amt -= rule.input.amount;
                            if in_amt == 0 {
                                in_fid = None;
                            }
                            if let Some((id, amt)) = out_a {
                                out1_fid = Some(id.clone());
                                out1_amt += amt;
                            }
                            if let Some((id, amt)) = out_b {
                                out2_fid = Some(id.clone());
                                out2_amt += amt;
                            }
                            event.subject.with_view(|mut v| {
                                v.set_nbt(
                                    "fluids".into(),
                                    Some(make_tank_list(&[
                                        (in_fid.as_deref(), in_amt),
                                        (out1_fid.as_deref(), out1_amt),
                                        (out2_fid.as_deref(), out2_amt),
                                    ])),
                                );
                            });
                        }
                        event
                            .subject
                            .with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
                    }
                }
            }
            BULK_FERMENTER => {
                tick_bulk_fermenter(event, pos, level, timer, t0, t1);
            }
            BASIN_LID => {
                tick_basin_lid(event, pos, level, state, timer);
            }
            PUMPJACK_HEAD => {
                timer += 1;
                if timer >= 20 {
                    timer = 0;
                    let (dim, crank_rpm) = {
                        let host = event.subject.host();
                        let d = level.dimension().id(&*host).unwrap_or("minecraft:overworld").to_owned();
                        let r = nearby_crank_rpm(&*host, level, pos);
                        (d, r)
                    };
                    if crank_rpm >= 1.0 {
                        let cx = pos[0].div_euclid(16);
                        let cz = pos[2].div_euclid(16);
                        let deposit = OilDeposit::sample_chunk(cx, cz);
                        let rem = crate::remaining_oil(&dim, cx, cz, deposit);
                        if deposit != OilDeposit::None && rem != Some(0) {
                            let (mut fid, mut amt) = t0;
                            let want = ((crank_rpm / 4.0).round() as i32).clamp(10, 200);
                            let cap_space = 4_000 - amt;
                            let add = match rem {
                                Some(r) => want.min(cap_space).min(r as i32),
                                None => want.min(cap_space),
                            };
                            if add > 0
                                && (fid.is_none()
                                    || fid.as_deref() == Some("createdieselgenerators:crude_oil"))
                            {
                                fid = Some("createdieselgenerators:crude_oil".to_owned());
                                amt += add;
                                crate::record_oil_extracted(&dim, cx, cz, add as u32);
                                event.subject.with_view(|mut v| {
                                    v.set_nbt(
                                        "fluids".into(),
                                        Some(make_tank_list(&[(fid.as_deref(), amt)])),
                                    );
                                });
                            }
                        }
                    }
                }
                event
                    .subject
                    .with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
            }
            _ => {}
        }
    }
}

fn tick_bulk_fermenter(
    event: &mut BlockEntityTickEvent<'_>,
    pos: [i32; 3],
    level: LevelRef,
    mut timer: i32,
    t0: (Option<String>, i32),
    t1: (Option<String>, i32),
) {
    let host = event.subject.host();
    let heat = heat_below(&*host, level, pos);
    let raw = host.recipes_of_type("createdieselgenerators:bulk_fermenting");
    let rules: Vec<_> = raw
        .iter()
        .filter_map(|r| parse_fermenting_recipe(&r.json))
        .collect();
    let Some(item_cap) = level.capability(host, &ITEMS, pos, None) else {
        return;
    };
    let in_stacks: Vec<(usize, ItemStack)> = (0..2)
        .filter_map(|i| {
            let res = item_cap.resource(host, i)?;
            let amt = item_cap.amount(host, i);
            (amt > 0).then(|| res.to_stack(amt)).flatten().map(|s| (i, s))
        })
        .collect();

    let (mut in_fid, mut in_amt) = t0;
    let (mut out_fid, mut out_amt) = t1;

    let mut matched = None;
    for rule in &rules {
        if !heat.meets(rule.heat) {
            continue;
        }
        // Check fluid input requirement.
        let fluid_ok = rule.fluid_inputs.iter().all(|fi| {
            in_amt >= fi.amount
                && in_fid.as_deref().is_some_and(|f| {
                    if fi.is_tag {
                        fluid_in_tag(&*host, f, &fi.fluid_or_tag)
                    } else {
                        f == fi.fluid_or_tag
                    }
                })
        });
        if !fluid_ok {
            continue;
        }
        // Check item ingredients against input slots (greedy distinct item counts).
        let mut counts = vec![0u32; in_stacks.len()];
        for (idx, (_, st)) in in_stacks.iter().enumerate() {
            counts[idx] = st.count();
        }
        let mut items_ok = true;
        let mut used_slots = Vec::new();
        for ing_val in &rule.item_ingredients {
            let Ok(Some(ing)) = host.recipe_ingredient(&ing_val.to_string()) else {
                items_ok = false;
                break;
            };
            if let Some(pos_idx) = in_stacks
                .iter()
                .enumerate()
                .position(|(idx, (_, st))| counts[idx] > 0 && ing.test(&*host, st))
            {
                counts[pos_idx] -= 1;
                used_slots.push(in_stacks[pos_idx].0);
            } else {
                items_ok = false;
                break;
            }
        }
        if !items_ok {
            continue;
        }
        // Check fluid output fits in tank 1.
        let fluid_out_ok = rule.fluid_outputs.first().is_none_or(|(id, amt)| {
            (out_fid.is_none() || out_fid.as_deref() == Some(id.as_str()))
                && out_amt + amt <= 4_000
        });
        // Check first deterministic item output fits in slots 2..4.
        let item_out_ok = rule.item_outputs.is_empty()
            || (2..4).any(|s| item_cap.amount(host, s) == 0);
        if fluid_out_ok && item_out_ok {
            matched = Some((rule, used_slots));
            break;
        }
    }

    let Some((rule, used_slots)) = matched else {
        return;
    };
    timer += 1;
    if timer >= rule.processing_time {
        timer = 0;
        let _ = host.transaction(|host, tx: &TransactionContext| {
            for slot in &used_slots {
                if let Some(r) = item_cap.resource(host, *slot) {
                    let _ = item_cap.extract_at(host, tx, *slot, &r, 1);
                }
            }
            for item_out in &rule.item_outputs {
                if item_out.chance >= 1.0
                    && let Some(st) = held::stack(&*host, &item_out.id, item_out.count)
                {
                    let res = mod_api::ItemResource::of(&st);
                    for s in 2..4 {
                        if let Ok(ins) = item_cap.insert_at(host, tx, s, &res, item_out.count)
                            && ins > 0
                        {
                            break;
                        }
                    }
                }
            }
            Ok::<_, mod_api::TransactionError<mod_api::Overanswered>>(())
        });
        for fi in &rule.fluid_inputs {
            in_amt = (in_amt - fi.amount).max(0);
            if in_amt == 0 {
                in_fid = None;
            }
        }
        if let Some((id, amt)) = rule.fluid_outputs.first() {
            out_fid = Some(id.clone());
            out_amt += amt;
        }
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
    event
        .subject
        .with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
}

fn tick_basin_lid(
    event: &mut BlockEntityTickEvent<'_>,
    pos: [i32; 3],
    level: LevelRef,
    state: mod_api::BlockState,
    mut timer: i32,
) {
    let host = event.subject.host();
    let basin_pos = [pos[0], pos[1] - 1, pos[2]];
    let on_basin = level
        .block_state(&*host, basin_pos)
        .and_then(|s| s.block().id(&*host))
        == Some("create:basin");
    let want_on = if on_basin { "true" } else { "false" };
    let (next_state, is_open) = {
        let facts = host.block_states();
        let cur = state.property(&facts, "on_a_basin").ok().flatten();
        let ns = if cur != Some(want_on) {
            state.with(&facts, "on_a_basin", want_on).ok()
        } else {
            None
        };
        let open = state.property(&facts, "open").ok().flatten() == Some("true");
        (ns, open)
    };
    if let Some(ns) = next_state {
        let _ = level.set_block(host, pos, ns, BlockUpdateFlags::CLIENTS);
    }
    if !on_basin || is_open {
        return;
    }
    let heat = heat_below(&*host, level, basin_pos);
    let raw = host.recipes_of_type("createdieselgenerators:basin_fermenting");
    let rules: Vec<_> = raw
        .iter()
        .filter_map(|r| parse_fermenting_recipe(&r.json))
        .collect();
    let Some(items) = level.capability(host, &ITEMS, basin_pos, None) else {
        return;
    };
    let fluids = level.capability(host, &FLUIDS, basin_pos, None);

    let item_count = items.size(host);
    let in_stacks: Vec<(usize, ItemStack)> = (0..item_count)
        .filter_map(|i| {
            let res = items.resource(host, i)?;
            let amt = items.amount(host, i);
            (amt > 0).then(|| res.to_stack(amt)).flatten().map(|s| (i, s))
        })
        .collect();

    for rule in &rules {
        if !heat.meets(rule.heat) {
            continue;
        }
        let fluid_ok = rule.fluid_inputs.iter().all(|fi| {
            fluids.as_ref().is_some_and(|fc| {
                (0..fc.size(host)).any(|idx| {
                    fc.amount(host, idx) >= fi.amount as u32
                        && fc
                            .resource(host, idx)
                            .and_then(|r| r.fluid().key())
                            .and_then(|k| k.id(&*host))
                            .is_some_and(|fid| {
                                if fi.is_tag {
                                    fluid_in_tag(&*host, fid, &fi.fluid_or_tag)
                                } else {
                                    fid == fi.fluid_or_tag
                                }
                            })
                })
            })
        });
        if !fluid_ok {
            continue;
        }
        let mut counts: Vec<u32> = in_stacks.iter().map(|(_, s)| s.count()).collect();
        let mut used_slots = Vec::new();
        let mut items_ok = true;
        for ing_val in &rule.item_ingredients {
            let Ok(Some(ing)) = host.recipe_ingredient(&ing_val.to_string()) else {
                items_ok = false;
                break;
            };
            if let Some(pos_idx) = in_stacks
                .iter()
                .enumerate()
                .position(|(idx, (_, st))| counts[idx] > 0 && ing.test(&*host, st))
            {
                counts[pos_idx] -= 1;
                used_slots.push(in_stacks[pos_idx].0);
            } else {
                items_ok = false;
                break;
            }
        }
        if !items_ok {
            continue;
        }
        timer += 1;
        if timer >= rule.processing_time {
            timer = 0;
            let _ = host.transaction(|host, tx: &TransactionContext| {
                for slot in &used_slots {
                    if let Some(r) = items.resource(host, *slot) {
                        let _ = items.extract_at(host, tx, *slot, &r, 1);
                    }
                }
                if let Some(ref fc) = fluids {
                    for fi in &rule.fluid_inputs {
                        for idx in 0..fc.size(host) {
                            if let Some(r) = fc.resource(host, idx)
                                && fc.amount(host, idx) >= fi.amount as u32
                            {
                                let _ = fc.extract_at(host, tx, idx, &r, fi.amount as u32);
                                break;
                            }
                        }
                    }
                    for (fid, amt) in &rule.fluid_outputs {
                        if let Some(fk) = host.fluid_key(fid) {
                            let fr = FluidResource::of(&FluidStack::new(fk, 1));
                            let _ = fc.insert(host, tx, &fr, *amt as u32);
                        }
                    }
                }
                for item_out in &rule.item_outputs {
                    if item_out.chance >= 1.0
                        && let Some(st) = held::stack(&*host, &item_out.id, item_out.count)
                    {
                        let res = mod_api::ItemResource::of(&st);
                        let _ = items.insert(host, tx, &res, item_out.count);
                    }
                }
                Ok::<_, mod_api::TransactionError<mod_api::Overanswered>>(())
            });
        }
        event
            .subject
            .with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
        return;
    }
}

fn fluid_in_tag(host: &dyn ServerHost, fluid_id: &str, tag_id: &str) -> bool {
    if let (Some(fk), Ok(ident)) = (host.fluid_key(fluid_id), Identifier::parse(tag_id)) {
        let tags = host.tags();
        if let Some(tk) = tags.key(&ident)
            && fk.is_in_tag(tags, tk.typed::<FluidKey>()) == Some(true)
        {
            return true;
        }
    }
    tag_id == "c:crude_oil" && fluid_id == "createdieselgenerators:crude_oil"
}

fn heat_below(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> HeatLevel {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let Some(state) = level.block_state(host, below) else {
        return HeatLevel::None;
    };
    let Some(id) = state.block().id(host).map(str::to_owned) else {
        return HeatLevel::None;
    };
    let facts = host.block_states();
    let blaze = state.property(&facts, "blaze").ok().flatten().map(str::to_owned);
    let lit = state.property(&facts, "lit").ok().flatten().map(str::to_owned);
    resolve_heat_level(&id, blaze.as_deref(), lit.as_deref())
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
                    best = best.max(create_kinetics::own_or_adjacent_rpm(host, level, p));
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

    // 2. Passive kinetic blocks (pumpjack crank/bearings, girder shaft, powered engine shaft).
    let kin_be = r
        .block_entity_type("diesel_kinetic")
        .blocks(&[
            PUMPJACK_CRANK,
            PUMPJACK_BEARING,
            PUMPJACK_BEARING_B,
            GIRDER_SHAFT,
            POWERED_SHAFT,
        ])
        .build();
    let _ = &kin_be;

    // 3. Fluid storage & refining machines (`FLUIDS` + `ITEMS`).
    let burner_k = r.block_key(BURNER);
    r.block_fluids(&burner_k, single_tank(1_000));
    let barrel_k = r.block_key(OIL_BARREL);
    r.block_fluids(&barrel_k, single_tank(8_000));
    let canister_k = r.block_key(CANISTER);
    r.block_fluids(&canister_k, single_tank(4_000));
    r.block_part(canister_k, CanisterPart);
    let head_k = r.block_key(PUMPJACK_HEAD);
    r.block_fluids(&head_k, single_tank(4_000));

    let dist_k = r.block_key(DISTILLATION_TANK);
    let mut dist_cfg = ModFluidTanks::default();
    dist_cfg.tanks = vec![4_000, 4_000, 4_000];
    dist_cfg.faces = std::array::from_fn(|_| vec![0, 1, 2]);
    dist_cfg.inputs = vec![0];
    dist_cfg.outputs = vec![1, 2];
    r.block_fluids(&dist_k, dist_cfg);

    let ferm_k = r.block_key(BULK_FERMENTER);
    let mut ferm_fcfg = ModFluidTanks::default();
    ferm_fcfg.tanks = vec![4_000, 4_000];
    ferm_fcfg.faces = std::array::from_fn(|_| vec![0, 1]);
    ferm_fcfg.inputs = vec![0];
    ferm_fcfg.outputs = vec![1];
    r.block_fluids(&ferm_k, ferm_fcfg);
    r.block_container(
        &ferm_k,
        ModContainer {
            slots: 4,
            faces: std::array::from_fn(|_| vec![0, 1, 2, 3]),
            inputs: vec![0, 1],
            outputs: vec![2, 3],
            insert_rules: Vec::new(),
            menu: None,
        },
    );

    let fluid_be = r
        .block_entity_type("diesel_fluid_machine")
        .blocks(&[
            BURNER,
            OIL_BARREL,
            CANISTER,
            DISTILLATION_TANK,
            BULK_FERMENTER,
            BASIN_LID,
            PUMPJACK_HEAD,
        ])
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

    for id in [DIESEL_ENGINE, HUGE_DIESEL_ENGINE] {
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

    let _ = register_part(r, LARGE_DIESEL_ENGINE, engine_be, |q| {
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
        // Modular Diesel Engine has two-ended chaining shaft along its axis.
        let part = KineticPart::shaft(create_kinetics::axis_of_direction(face));
        if rpm.abs() >= 1.0 && cap > 0.0 {
            Some(part.generating(rpm, cap))
        } else {
            Some(part)
        }
    });

    let _ = register_part(r, PUMPJACK_CRANK, kin_be, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let axis = create_kinetics::horizontal_perpendicular_axis(facing);
        Some(KineticPart::shaft(axis).with_impact(16.0))
    });

    for id in [PUMPJACK_BEARING, PUMPJACK_BEARING_B] {
        let _ = register_part(r, id, kin_be, |q| {
            let facing = q.property("facing").unwrap_or("north");
            let axis = create_kinetics::horizontal_perpendicular_axis(facing);
            Some(KineticPart::shaft(axis))
        });
    }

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
