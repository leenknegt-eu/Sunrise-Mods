//! PR2 Create kinetic parts, `FLUIDS` (`ModFluidTanks`), and `ITEMS` (`ModContainer`) machines
//! for Create: Diesel Generators.

use crate::create_kinetics;
use crate::engines;
use crate::addons;
use crate::fuel;
use crate::goggles;
use crate::pumpjack;
use crate::engine::{
    HeatLevel, match_distillation, parse_distillation_recipe, parse_fermenting_recipe,
    resolve_heat_level,
};
use crate::held;
use crate::lid::{CreateBasin, Lid};
use crate::molds::{CASTING, COMPRESSION_MOLDING};
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockPart, BlockUpdateFlags, Compound,
    FluidKey, HostBlockStates, HostTransaction, ITEMS, Identifier,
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
pub const PUMPJACK_HOLE: &str = "createdieselgenerators:pumpjack_hole";
pub const ANDESITE_GIRDER: &str = "createdieselgenerators:andesite_girder";
pub const GIRDER_SHAFT: &str = "createdieselgenerators:andesite_girder_encased_shaft";
pub const POWERED_SHAFT: &str = "createdieselgenerators:powered_engine_shaft";
pub const CHEMICAL_TURRET: &str = "createdieselgenerators:chemical_turret";

pub const BASIN_FERMENTING: &str = "createdieselgenerators:basin_fermenting";
/// The recipe types Create loads and runs in its basin (`create::api::basin`), which registers
/// them itself.
pub const BASIN_RECIPE_TYPES: [&str; 3] = [BASIN_FERMENTING, COMPRESSION_MOLDING, CASTING];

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

struct FluidMachinePart;

#[mod_api::sunrise_part]
impl BlockPart for FluidMachinePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for FluidMachinePart {
    /// The burner's shaft (`BurnerRenderer` is a `ShaftRenderer`).
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if event.block == BURNER {
            crate::engines::submit_kinetic(host, event);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(goggles::update_tag(event.entity.nbt()))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_machine(event);
        if let Some((level, pos)) = event.subject.with_view(|v| (v.level(), v.position())) {
            engines::sync_goggles(event, level, pos);
        }
    }
}

fn tick_machine(event: &mut BlockEntityTickEvent<'_>) {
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
                // `BurnerBlockEntity.tick`: the valve opens with the Burner's own speed (not a
                // neighbour's), redstone opens it from a signal of 1, and the fuel sets the heat.
                let (mut fid, mut amt) = t0;
                let saved_valve = event.subject.with_view(|v| {
                    match v.nbt().get(&"Valve".into()) {
                        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
                        _ => None,
                    }
                });
                let valve0 = saved_valve.flatten().unwrap_or(fuel::BURNER_DEFAULT_VALVE);
                let (rpm, signal, fuel) = {
                    let host = event.subject.host();
                    let rpm = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
                    let signal = level.best_neighbor_signal(&*host, pos).unwrap_or(0).clamp(0, 15);
                    let fuel = fid
                        .as_deref()
                        .filter(|_| amt > 0)
                        .and_then(|f| engines::fuel_for(&*host, f));
                    (rpm, signal, fuel)
                };
                let valve = fuel::valve_step(valve0, rpm);
                let heat = fuel::burner_heat(valve, signal, fuel.map_or(0.0, |f| f.burner));
                let lit = heat > 0.0;
                if lit {
                    timer = (timer + 1) & 0xFFFF;
                    if fuel::burner_drains(timer as u32, valve, signal) {
                        amt = (amt - 1).max(0);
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
                let saved_heat = event.subject.with_view(|v| v.nbt().get(&addons::HEAT.into()).cloned());
                let heat_tag = Some(Tag::Float(heat.to_bits()));
                if saved_heat.flatten() != heat_tag {
                    event
                        .subject
                        .with_view(|mut v| v.set_nbt(addons::HEAT.into(), heat_tag));
                }
                if valve != valve0 || saved_valve.flatten().is_none() {
                    event.subject.with_view(|mut v| {
                        v.set_nbt("Valve".into(), Some(Tag::Float(valve.to_bits())));
                    });
                }
                let host = event.subject.host();
                let want_lit = if lit { "true" } else { "false" };
                let want_blaze = fuel::burner_level(heat);
                let next = {
                    let facts = host.block_states();
                    if state.property(&facts, "lit").ok().flatten() != Some(want_lit)
                        || state.property(&facts, "blaze").ok().flatten() != Some(want_blaze)
                    {
                        state
                            .with(&facts, "lit", want_lit)
                            .and_then(|s| s.with(&facts, "blaze", want_blaze))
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
                note_contents(event);
            }
            BASIN_LID => {
                tick_basin_lid(event, pos, level, state);
            }
            PUMPJACK_HOLE => pumpjack::tick_hole(event, level, pos, timer),
            PUMPJACK_HEAD => {
                timer += 1;
                if timer >= 20 {
                    timer = 0;
                    let host = event.subject.host();
                    let rpm = nearby_crank_rpm(&*host, level, pos);
                    pumpjack::pump(host, level, pos, rpm);
                }
                event
                    .subject
                    .with_view(|mut v| v.set_nbt("Tick".into(), Some(Tag::Int(timer))));
            }
            _ => {}
        }
}

/// Keeps what the goggles show of the fermenter's slots in its data ([`goggles::CONTENTS`]).
fn note_contents(event: &mut BlockEntityTickEvent<'_>) {
    let stacks: Vec<_> = event
        .subject
        .with_view(|v| {
            (0..v.item_slots() as u32)
                .filter_map(|slot| v.item_slot(slot).map(|s| (s.item(), s.count())))
                .collect()
        })
        .unwrap_or_default();
    let contents = {
        let host = event.subject.host();
        goggles::contents_tag(
            stacks
                .iter()
                .filter_map(|(item, count)| Some((item.as_ref()?.id(&*host)?, *count))),
        )
    };
    event
        .subject
        .with_view(|mut v| v.set_nbt(goggles::CONTENTS.into(), Some(contents)));
}

/// `ProcessingOutput.rollOutput`: each of `count` items comes out by its own chance.
fn rolled(count: u32, chance: f32, mut random: impl FnMut() -> f32) -> u32 {
    (0..count).filter(|_| random() <= chance).count() as u32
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
                let count = rolled(item_out.count, item_out.chance, || {
                    level.with_random(host, |random| random.next_float()).unwrap_or(1.0)
                });
                if count > 0
                    && let Some(st) = held::stack(&*host, &item_out.id, count)
                {
                    let res = mod_api::ItemResource::of(&st);
                    for s in 2..4 {
                        if let Ok(ins) = item_cap.insert_at(host, tx, s, &res, count)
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
) {
    let Some(before) = event.subject.with_view(|v| Lid::read(v.nbt())) else {
        return;
    };
    let mut lid = before.clone();
    let host = event.subject.host();
    let basin = [pos[0], pos[1] - 1, pos[2]];
    let on_basin = level
        .block_state(&*host, basin)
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
    lid.step(on_basin && !is_open, &mut CreateBasin { host, level, pos: basin });
    if lid != before {
        event.subject.with_view(|mut v| {
            for (key, tag) in lid.entries() {
                v.set_nbt(key.into(), Some(tag));
            }
        });
    }
}

pub(crate) fn fluid_in_tag(host: &dyn ServerHost, fluid_id: &str, tag_id: &str) -> bool {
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
    let facts = host.block_states();
    resolve_heat_level(state.property(&facts, "blaze").ok().flatten())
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

    // 2. Passive kinetic blocks (pumpjack crank/bearing, powered engine shaft, turret).
    let kin_be = r
        .block_entity_type("diesel_kinetic")
        .blocks(&[
            PUMPJACK_CRANK,
            PUMPJACK_BEARING,
            PUMPJACK_BEARING_B,
            POWERED_SHAFT,
            CHEMICAL_TURRET,
        ])
        .build();
    engines::register_parts(r, &engine_be, &kin_be);
    // Create gives a girder family's encased shaft its own parts, so it has its own type.
    let girder_be = r
        .block_entity_type("andesite_girder_encased_shaft")
        .blocks(&[GIRDER_SHAFT])
        .build();
    #[cfg(test)]
    let _ = girder_be;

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

    let hole_k = r.block_key(PUMPJACK_HOLE);
    r.block_fluids(&hole_k, single_tank(pumpjack::HOLE_TANK_MB));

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
            PUMPJACK_HOLE,
        ])
        .build();
    let _ = r.block_entity_part(&fluid_be, FluidMachinePart);

    #[cfg(not(test))]
    {
        register_kinetic_parts(r, &kin_be, &fluid_be);
        engines::register_kinetic_parts(r, &engine_be, &kin_be);
        addons::register(r, &girder_be);
        goggles::register();
    }
}

#[cfg(not(test))]
fn register_kinetic_parts(
    r: &mut dyn Registrar,
    kin_be: &mod_api::BlockEntityTypeKey,
    fluid_be: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{Axis, Cog, KineticPart, register_part};

    let _ = register_part(r, PUMPJACK_CRANK, kin_be, |q| {
        let facing = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let axis = create_kinetics::axis_of_direction(facing);
        Some(KineticPart::shaft(axis).with_impact(16.0))
    });

    let _ = register_part(r, PUMPJACK_BEARING, kin_be, |q| {
        let facing = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let mut part = KineticPart::shaft(create_kinetics::axis_of_direction(facing));
        part.shafts = [false; 6];
        Some(part)
    });

    let _ = register_part(r, BURNER, fluid_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        Some(KineticPart::shaft(axis))
    });

    let _ = register_part(r, CHEMICAL_TURRET, kin_be, |_| {
        let mut part = KineticPart::shaft(Axis::Y)
            .with_cog(Cog::Small)
            .with_impact(4.0);
        part.shafts = [false; 6];
        Some(part)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_chanced_result_is_rolled_by_itself() {
        let mut rolls = [0.05_f32, 0.5, 0.09].into_iter();
        assert_eq!(rolled(3, 0.1, || rolls.next().unwrap()), 2);
        assert_eq!(rolled(4, 1.0, || 0.999), 4);
        assert_eq!(rolled(0, 1.0, || 0.0), 0);
    }

    #[test]
    fn create_loads_only_types_the_port_has() {
        for id in BASIN_RECIPE_TYPES {
            assert!(crate::engine::CDG_RECIPE_TYPES.contains(&id), "{id}");
        }
    }
}
