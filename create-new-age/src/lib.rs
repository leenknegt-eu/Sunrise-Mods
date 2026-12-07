//! Create: New Age native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Full FE energy system exposed via Sunrise's stock `ENERGY` capability on Carbon Brushes,
//!   Electrical Connectors, and all three Energiser tiers.
//! - Magnetic Generator Coils read surrounding magnet strength + adjacent Create shaft RPM and
//!   generate FE/t into adjacent Carbon Brushes.
//! - Electrical Connectors wire-link via Copper / Overcharged Iron / Gold / Diamond wire spools
//!   (dropping spools back when broken).
//! - Energisers consume real FE from their buffer / connected grid to run `create_new_age:energising`
//!   recipes (tag-resolved + built-in fallback).
//! - Solar Heating Plates, Heat Pipes/Pumps, and Heaters (updating Create `blaze` heat tier).
//! - Nuclear Reactor Fuel Acceptors, Reactor Rods, and Heat Vents burning `nuclear_fuel` into heat.
//! - All networks, energy, heat, fuel, and wire links are saved with the world.

mod create_kinetics;
mod engine;
mod held;
mod placement;
mod saved;

use engine::{
    CNA_RECIPE_TYPE, MachineKind, NUCLEAR_FUEL_TICKS, NewAgeWorld, WireTier, builtin_energising,
    cycle_axis, energiser_tier_name, generator_fe_per_tick, magnet_strength, rotate_horizontal,
};
use mod_api::{
    self, BlockChangedEvent, BlockUpdateFlags, Compound, ENERGY, EnergyHandler, Flow, Hand, Hooks,
    HostBlockStates, HostSide, HostTransaction, Identifier, InteractionResult, ItemStack,
    LevelHost, LevelRef, LevelTickPostEvent, ModEnergyBuffer, Registrar, RegistrationContext,
    ReloadContext, RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag,
    TagsUpdateCause, TagsUpdatedEvent, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

const ENERGY_BLOCKS: [(&str, i32, i32, i32); 8] = [
    ("create_new_age:carbon_brushes", 16_000, 0, 8_192),
    ("create_new_age:electrical_connector", 4_096, 8_192, 8_192),
    ("create_new_age:basic_energiser", 20_000, 2_048, 0),
    ("create_new_age:advanced_energiser", 80_000, 8_192, 0),
    ("create_new_age:reinforced_energiser", 320_000, 32_768, 0),
    ("create_new_age:basic_motor", 16_000, 4_096, 0),
    ("create_new_age:advanced_motor", 64_000, 16_384, 0),
    ("create_new_age:reinforced_motor", 256_000, 32_768, 0),
];

const PURE_KINETIC_BLOCKS: [&str; 2] = [
    "create_new_age:generator_coil",
    "create_new_age:stirling_engine",
];

thread_local! {
    static WORLDS: RefCell<HashMap<String, NewAgeWorld>> = RefCell::new(HashMap::new());
    static PENDING_WIRE: RefCell<HashMap<u128, (String, [i32; 3], WireTier)>> = RefCell::new(HashMap::new());
    static DROPPED_WIRES: RefCell<Vec<(String, [i32; 3], WireTier)>> = const { RefCell::new(Vec::new()) };
    static ENERGISING: RefCell<Vec<(String, String, u64)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct CreateNewAge;

#[mod_api::sunrise_mod]
impl Hooks for CreateNewAge {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        saved::register(r, "create_new_age:machines");
        r.register_recipe_type(CNA_RECIPE_TYPE);
        r.register_raw_recipe_serializer(CNA_RECIPE_TYPE, CNA_RECIPE_TYPE);

        let energy_ids: Vec<&str> = ENERGY_BLOCKS.iter().map(|(id, ..)| *id).collect();
        for &(block_id, cap, max_in, max_out) in &ENERGY_BLOCKS {
            let key = r.block_key(block_id);
            r.block_energy(
                &key,
                ModEnergyBuffer {
                    capacity: cap,
                    max_insert: max_in,
                    max_extract: max_out,
                    insert_faces: [max_in > 0; 6],
                    extract_faces: [max_out > 0; 6],
                },
            );
        }
        let energy_be = r
            .block_entity_type("energy_machine")
            .blocks(&energy_ids)
            .build();
        let kinetic_be = r
            .block_entity_type("kinetic_machine")
            .blocks(&PURE_KINETIC_BLOCKS)
            .build();
        let _ = (&energy_be, &kinetic_be);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, PartQuery, register_part};
            fn motor_part(q: &PartQuery<'_>, base_cap: f32) -> Option<KineticPart> {
                let face = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::North);
                let powered = matches!(q.data.get(&"Powered".into()), Some(Tag::Byte(b)) if *b != 0);
                let rpm = match q.data.get(&"TargetRpm".into()) {
                    Some(Tag::Int(v)) => *v as f32,
                    _ => 32.0,
                };
                let cap = match q.data.get(&"Cap".into()) {
                    Some(Tag::Float(bits)) => f32::from_bits(*bits).max(base_cap),
                    _ => base_cap,
                };
                let part = KineticPart::half(face);
                if powered && rpm.abs() >= 1.0 {
                    let signed = if matches!(
                        face,
                        mod_api::Direction::Up | mod_api::Direction::South | mod_api::Direction::East
                    ) {
                        rpm
                    } else {
                        -rpm
                    };
                    Some(part.generating(signed, cap))
                } else {
                    Some(part)
                }
            }
            let _ = register_part(r, "create_new_age:basic_motor", &energy_be, |q| {
                motor_part(q, 4.0)
            });
            let _ = register_part(r, "create_new_age:advanced_motor", &energy_be, |q| {
                motor_part(q, 8.0)
            });
            let _ = register_part(r, "create_new_age:reinforced_motor", &energy_be, |q| {
                motor_part(q, 32.0)
            });
            let _ = register_part(r, "create_new_age:stirling_engine", &kinetic_be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::X);
                let powered = matches!(q.data.get(&"Powered".into()), Some(Tag::Byte(b)) if *b != 0);
                let part = KineticPart::shaft(axis);
                Some(if powered {
                    part.generating(16.0, 32.0)
                } else {
                    part
                })
            });
            let _ = register_part(r, "create_new_age:generator_coil", &kinetic_be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::X);
                let impact = match q.data.get(&"MagImpact".into()) {
                    Some(Tag::Float(bits)) => f32::from_bits(*bits).max(0.0),
                    _ => 1.0,
                };
                Some(KineticPart::shaft(axis).with_impact(impact))
            });
        }
    }

    fn level_load(&self, host: &mut dyn ServerHost, event: &mut mod_api::LevelLoadEvent<'_>) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut mod_api::WorldSavedEvent) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        WORLDS.with_borrow_mut(HashMap::clear);
        PENDING_WIRE.with_borrow_mut(HashMap::clear);
        DROPPED_WIRES.with_borrow_mut(Vec::clear);
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if !matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            return;
        }
        let mut loaded = Vec::new();
        for recipe in cx.recipes_of_type(CNA_RECIPE_TYPE).iter() {
            let energy = recipe
                .json
                .get("energy_needed")
                .and_then(|v| v.as_u64())
                .unwrap_or(1000);
            let out = recipe
                .json
                .get("results")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|o| o.get("id"))
                .and_then(|v| v.as_str());
            let Some(out_id) = out else {
                continue;
            };
            if let Some(ing_val) = recipe
                .json
                .get("ingredients")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
            {
                if let Ok(Some(resolved)) = cx.recipe_ingredient(&ing_val.to_string()) {
                    for item_id in &resolved.items {
                        loaded.push((item_id.clone(), out_id.to_owned(), energy));
                    }
                } else if let Some(id) = ing_val.as_str().filter(|s| !s.starts_with('#')) {
                    loaded.push((id.to_owned(), out_id.to_owned(), energy));
                }
            }
        }
        ENERGISING.with_borrow_mut(|v| *v = loaded);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let old_kind = level
            .state_block(event.old)
            .and_then(MachineKind::from_block_id);
        let new_kind = level
            .state_block(event.new)
            .and_then(MachineKind::from_block_id);
        if old_kind == new_kind {
            return;
        }
        WORLDS.with_borrow_mut(|worlds| {
            let w = worlds.entry(dim.clone()).or_default();
            if old_kind.is_some() {
                for tier in w.remove(pos) {
                    DROPPED_WIRES.with_borrow_mut(|d| d.push((dim.clone(), pos, tier)));
                }
            }
            if let Some(kind) = new_kind {
                w.ensure(pos, kind);
            }
        });
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let level = event.level;
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };

        // Drop wire spools from broken connectors.
        let drops = DROPPED_WIRES
            .with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, tier) in drops {
            held::drop_at(host, level, pos, tier.item_id(), 1);
        }

        // Pull any external FE inserted/extracted via stock Sunrise ENERGY buffers into our grid.
        let tracked_energy: Vec<([i32; 3], u64)> = WORLDS.with_borrow(|worlds| {
            worlds
                .get(&dim)
                .map(|w| {
                    w.nodes
                        .iter()
                        .filter(|(_, n)| n.kind.is_energy_node())
                        .map(|(&p, n)| (p, n.last_synced_fe))
                        .collect()
                })
                .unwrap_or_default()
        });
        let mut ext_deltas = Vec::new();
        for (pos, prev_synced) in tracked_energy {
            if let Some(cap) = level.capability(host, &ENERGY, pos, None) {
                let current = cap.amount(host) as u64;
                if current != prev_synced {
                    ext_deltas.push((pos, current as i64 - prev_synced as i64));
                }
            }
        }

        // Update Generator Coil FE/t and stress impact from surrounding magnets and Create kinetic speed.
        let coils: Vec<([i32; 3], f32)> = WORLDS.with_borrow(|worlds| {
            worlds
                .get(&dim)
                .map(|w| {
                    w.nodes
                        .iter()
                        .filter(|(_, n)| n.kind == MachineKind::GeneratorCoil)
                        .map(|(&p, n)| (p, n.mag_impact))
                        .collect()
                })
                .unwrap_or_default()
        });
        let mut coil_gen = Vec::with_capacity(coils.len());
        for (pos, prev_impact) in coils {
            let mag = scan_magnet_strength(&*host, level, pos);
            let rpm = create_kinetics::own_or_adjacent_rpm(level, pos);
            let impact = if mag > 0 { (mag as f32 * 0.5).max(1.0) } else { 0.0 };
            if (impact - prev_impact).abs() > 0.01
                && let Some(be) = host.block_entity(level, pos)
            {
                let _ = be.merge_data(
                    host,
                    Compound::from([("MagImpact".into(), Tag::Float(impact.to_bits()))]),
                );
                let _ = create_kinetics::refresh(host, level, pos);
            }
            coil_gen.push((pos, generator_fe_per_tick(mag, rpm), impact));
        }

        // Daytime check for solar plates (0..12000 mod 24000).
        let day_time = level.day_time(&*host).unwrap_or(6000).rem_euclid(24_000);
        let is_day = (0..12_000).contains(&day_time);

        let (heater_updates, rod_updates, kinetic_updates) = WORLDS.with_borrow_mut(|worlds| {
            let Some(w) = worlds.get_mut(&dim) else {
                return (Vec::new(), Vec::new(), Vec::new());
            };
            for (pos, delta) in ext_deltas {
                if let Some(n) = w.nodes.get_mut(&pos) {
                    let cap = n.kind.energy_capacity();
                    if delta >= 0 {
                        n.stored_fe = n.stored_fe.saturating_add(delta as u64).min(cap);
                    } else {
                        n.stored_fe = n.stored_fe.saturating_sub((-delta) as u64);
                    }
                }
            }
            for (pos, fe, impact) in coil_gen {
                if let Some(n) = w.nodes.get_mut(&pos) {
                    n.gen_fe_per_tick = fe;
                    n.mag_impact = impact;
                }
            }
            w.tick(is_day)
        });

        // Push updated FE back to stock Sunrise ENERGY buffers.
        let energy_sync: Vec<([i32; 3], u64)> = WORLDS.with_borrow_mut(|worlds| {
            worlds
                .get_mut(&dim)
                .map(|w| {
                    w.nodes
                        .iter_mut()
                        .filter(|(_, n)| n.kind.is_energy_node())
                        .map(|(&p, n)| {
                            n.last_synced_fe = n.stored_fe;
                            (p, n.stored_fe)
                        })
                        .collect()
                })
                .unwrap_or_default()
        });
        for (pos, target_fe) in energy_sync {
            if let Some(cap) = level.capability(host, &ENERGY, pos, None) {
                let current = cap.amount(host) as u64;
                let want = target_fe.min(cap.capacity(host) as u64);
                if want > current {
                    let diff = (want - current).min(u32::MAX as u64) as u32;
                    let _ = host.transaction(|host, tx| cap.insert(host, tx, diff));
                } else if current > want {
                    let diff = (current - want).min(u32::MAX as u64) as u32;
                    let _ = host.transaction(|host, tx| cap.extract(host, tx, diff));
                }
            }
        }

        // Refresh Motors and Stirling Engines in Create's kinetic network whenever power state changes.
        for (pos, running, rpm) in kinetic_updates {
            if let Some(be) = host.block_entity(level, pos) {
                let ext_mult = motor_extension_multiplier(&*host, level, pos);
                let base_cap = WORLDS.with_borrow(|worlds| {
                    worlds
                        .get(&dim)
                        .and_then(|w| w.nodes.get(&pos))
                        .and_then(|n| n.kind.motor_spec())
                        .map_or(32.0, |(_, cap, _)| cap)
                });
                let data = Compound::from([
                    ("Powered".into(), Tag::Byte(if running { 1 } else { 0 })),
                    ("TargetRpm".into(), Tag::Int(rpm)),
                    ("Cap".into(), Tag::Float((base_cap * ext_mult).to_bits())),
                ]);
                let _ = be.merge_data(host, data);
                let _ = create_kinetics::refresh(host, level, pos);
            }
        }

        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        for (pos, tier) in heater_updates {
            if let Some(st) = level.block_state(&*host, pos) {
                let next = {
                    let facts = host.block_states();
                    st.with(&facts, "blaze", tier).ok()
                };
                if let Some(u) = next {
                    let _ = level.set_block(host, pos, u, flags);
                }
            }
        }
        for (pos, lit) in rod_updates {
            if let Some(st) = level.block_state(&*host, pos) {
                let next = {
                    let facts = host.block_states();
                    st.with(&facts, "lit", if lit { "true" } else { "false" })
                        .ok()
                };
                if let Some(u) = next {
                    let _ = level.set_block(host, pos, u, flags);
                }
            }
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        if !block_id.starts_with("create_new_age:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        if let Some(kind) = MachineKind::from_block_id(&block_id) {
            WORLDS.with_borrow_mut(|worlds| {
                worlds.entry(dim.clone()).or_default().ensure(click.pos, kind);
            });
        }

        // 1. Electrical Connector wire linking.
        if block_id == "create_new_age:electrical_connector"
            && let Some(ref item_id) = held_id
            && let Some(tier) = WireTier::from_item(item_id)
        {
            let prev = PENDING_WIRE.with_borrow_mut(|m| m.remove(&click.player));
            match prev {
                Some((pdim, ppos, ptier)) if pdim == dim => {
                    let res = WORLDS.with_borrow_mut(|worlds| {
                        worlds
                            .entry(dim.clone())
                            .or_default()
                            .connect(ppos, click.pos, ptier)
                    });
                    match res {
                        Ok(()) => {
                            if !held::use_one(host, player, click.hand) {
                                return Flow::Continue;
                            }
                            level.play_sound(
                                host,
                                "minecraft:block.copper.place",
                                center(click.pos),
                                SoundSource::Blocks,
                                0.8,
                                1.2,
                                None,
                            );
                            let _ = player.action_bar(
                                host,
                                Text::literal(format!(
                                    "Linked electrical wire ({} FE/t)",
                                    ptier.max_transfer_fe()
                                )),
                            );
                        }
                        Err(e) => {
                            let _ = player.action_bar(host, Text::literal(e));
                        }
                    }
                }
                _ => {
                    PENDING_WIRE
                        .with_borrow_mut(|m| m.insert(click.player, (dim.clone(), click.pos, tier)));
                    let _ = player.action_bar(
                        host,
                        Text::literal("Wire start selected — click another Electrical Connector"),
                    );
                }
            }
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 2. Energiser overcharging items (consumes REAL FE from energiser / connected grid!).
        if let Some(tier) = energiser_tier_name(&block_id) {
            if let Some(ref item_id) = held_id
                && item_id != "create:wrench"
                && let Some((out_id, cost)) = lookup_energising(item_id)
            {
                let paid = WORLDS.with_borrow_mut(|worlds| {
                    worlds
                        .get_mut(&dim)
                        .is_some_and(|w| w.drain_energiser(click.pos, cost))
                });
                if paid {
                    if let Some(stack) = make_stack(host, &out_id, 1) {
                        if !held::use_one(host, player, click.hand) {
                            return Flow::Continue;
                        }
                        let _ = player.give_stack(host, stack);
                        level.play_sound(
                            host,
                            "minecraft:entity.lightning_bolt.impact",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.5,
                            1.5,
                            None,
                        );
                        let _ = player.action_bar(
                            host,
                            Text::literal(format!("{tier} Energiser: -{cost} FE -> {out_id}")),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else {
                    let stored = WORLDS.with_borrow(|worlds| {
                        worlds
                            .get(&dim)
                            .and_then(|w| w.nodes.get(&click.pos))
                            .map_or(0, |n| n.stored_fe)
                    });
                    let _ = player.action_bar(
                        host,
                        Text::literal(format!(
                            "{tier} Energiser needs {cost} FE (has {stored} FE)"
                        )),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if held_id.is_none() {
                let (stored, cap) = WORLDS.with_borrow(|worlds| {
                    worlds
                        .get(&dim)
                        .and_then(|w| w.nodes.get(&click.pos))
                        .map_or((0, 0), |n| (n.stored_fe, n.kind.energy_capacity()))
                });
                let _ = player.action_bar(
                    host,
                    Text::literal(format!("{tier} Energiser: {stored} / {cap} FE")),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 3. Nuclear Fuel inserted into Reactor Fuel Acceptor adds real fuel ticks (24,000 ticks/fuel).
        if block_id == "create_new_age:reactor_fuel_acceptor"
            && held_id.as_deref() == Some("create_new_age:nuclear_fuel")
        {
            if !held::use_one(host, player, click.hand) {
                return Flow::Continue;
            }
            let total_ticks = WORLDS.with_borrow_mut(|worlds| {
                let w = worlds.entry(dim.clone()).or_default();
                let acc = w.ensure(click.pos, MachineKind::ReactorFuelAcceptor);
                acc.fuel_ticks = acc.fuel_ticks.saturating_add(NUCLEAR_FUEL_TICKS);
                acc.fuel_ticks
            });
            // Also register nearby reactor rods & vents automatically so they begin heating right away.
            for dx in -2..=2 {
                for dy in -2..=2 {
                    for dz in -2..=2 {
                        let p = [click.pos[0] + dx, click.pos[1] + dy, click.pos[2] + dz];
                        if let Some(bid) = level
                            .block_state(&*host, p)
                            .and_then(|s| s.block().id(&*host).map(str::to_owned))
                            && let Some(k) = MachineKind::from_block_id(&bid)
                        {
                            WORLDS.with_borrow_mut(|worlds| {
                                worlds.entry(dim.clone()).or_default().ensure(p, k);
                            });
                        }
                    }
                }
            }
            level.play_sound(
                host,
                "minecraft:block.beacon.activate",
                center(click.pos),
                SoundSource::Blocks,
                0.8,
                1.2,
                None,
            );
            let _ = player.action_bar(
                host,
                Text::literal(format!(
                    "Loaded Nuclear Fuel ({}s burn time remaining)",
                    total_ticks / 20
                )),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 4. Bare-hand inspection / speed adjustment on Generator Coil, Motors, Carbon Brushes, Heat nodes.
        if held_id.is_none() {
            if let Some(kind) = MachineKind::from_block_id(&block_id)
                && let Some((max_rpm, base_cap, _)) = kind.motor_spec()
            {
                let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
                let (rpm, running, stored) = WORLDS.with_borrow_mut(|worlds| {
                    let node = worlds.entry(dim.clone()).or_default().ensure(click.pos, kind);
                    let delta = if sneaking { -16 } else { 16 };
                    node.target_rpm = (node.target_rpm + delta).clamp(-max_rpm, max_rpm);
                    (node.target_rpm, node.running, node.stored_fe)
                });
                let ext_mult = motor_extension_multiplier(&*host, level, click.pos);
                if let Some(be) = host.block_entity(level, click.pos) {
                    let data = Compound::from([
                        ("Powered".into(), Tag::Byte(if running { 1 } else { 0 })),
                        ("TargetRpm".into(), Tag::Int(rpm)),
                        ("Cap".into(), Tag::Float((base_cap * ext_mult).to_bits())),
                    ]);
                    let _ = be.merge_data(host, data);
                    let _ = create_kinetics::refresh(host, level, click.pos);
                }
                let state_str = if running { "running" } else { "needs FE" };
                let _ = player.action_bar(
                    host,
                    Text::literal(format!("Motor: {rpm} RPM ({state_str}, {stored} FE)")),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if matches!(
                block_id.as_str(),
                "create_new_age:generator_coil" | "create_new_age:carbon_brushes"
            ) {
                let mag = scan_magnet_strength(&*host, level, click.pos);
                let rpm = create_kinetics::own_or_adjacent_rpm(level, click.pos);
                let fe = generator_fe_per_tick(mag, rpm);
                let stored = WORLDS.with_borrow(|worlds| {
                    worlds
                        .get(&dim)
                        .and_then(|w| w.nodes.get(&click.pos))
                        .map_or(0, |n| n.stored_fe)
                });
                let _ = player.action_bar(
                    host,
                    Text::literal(format!(
                        "Generator: {fe} FE/t ({rpm:.0} RPM, mag {mag}, stored {stored} FE)"
                    )),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if let Some(kind) = MachineKind::from_block_id(&block_id)
                && kind.is_heat_node()
            {
                let heat = WORLDS.with_borrow(|worlds| {
                    worlds
                        .get(&dim)
                        .and_then(|w| w.nodes.get(&click.pos))
                        .map_or(0, |n| n.heat)
                });
                let _ = player.action_bar(
                    host,
                    Text::literal(format!("Heat: {heat} / {} ({})", engine::MAX_HEAT, engine::heater_blaze_state(heat))),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 5. Street Light brightness cycling on bare-hand click.
        if block_id == "create_new_age:street_light" && held_id.is_none() {
            let next_state = {
                let facts = host.block_states();
                if let Ok(Some(cur)) = state.property(&facts, "light_level") {
                    let next = match cur {
                        "0" => "5",
                        "5" => "10",
                        "10" => "15",
                        _ => "0",
                    };
                    state.with(&facts, "light_level", next).ok()
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.6,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 6. Wrench rotates facing/axis or toggles electrical connector mode.
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if let Ok(Some(mode)) = state.property(&facts, "mode") {
                    let next = match mode {
                        "in" => "out",
                        "out" => "none",
                        _ => "in",
                    };
                    state.with(&facts, "mode", next).ok()
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(axis)) = state.property(&facts, "axis") {
                    state.with(&facts, "axis", cycle_axis(axis)).ok()
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.copper.place",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

fn scan_magnet_strength(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> u32 {
    let mut total = 0u32;
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if let Some(bid) = level
                    .block_state(host, p)
                    .and_then(|s| s.block().id(host))
                {
                    total += magnet_strength(bid);
                }
            }
        }
    }
    total
}

fn write_state() -> Compound {
    WORLDS.with_borrow(|worlds| {
        let nodes = worlds.iter().flat_map(|(dim, w)| {
            w.nodes.iter().map(move |(&pos, n)| {
                let mut c = saved::at(dim, pos);
                saved::put(&mut c, "Block", Tag::String(n.kind.block_id().into()));
                saved::put(&mut c, "Fe", Tag::Long(n.stored_fe as i64));
                saved::put(&mut c, "Heat", Tag::Int(n.heat as i32));
                saved::put(&mut c, "Fuel", Tag::Int(n.fuel_ticks as i32));
                if n.kind.is_motor() {
                    saved::put(&mut c, "TargetRpm", Tag::Int(n.target_rpm));
                }
                c
            })
        });
        let links = worlds.iter().flat_map(|(dim, w)| {
            w.links.iter().map(move |l| {
                let mut c = saved::at(dim, l.a);
                saved::put(&mut c, "To", Tag::IntArray(l.b.to_vec()));
                saved::put(&mut c, "Wire", Tag::String(l.tier.item_id().into()));
                c
            })
        });
        Compound::from([
            ("Nodes".into(), saved::list(nodes)),
            ("Links".into(), saved::list(links)),
        ])
    })
}

fn read_state(data: &Compound) {
    WORLDS.with_borrow_mut(|worlds| {
        for c in saved::entries(data, "Nodes") {
            if let (Some((dim, pos)), Some(kind)) = (
                saved::place(c),
                saved::text(c, "Block").and_then(|b| MachineKind::from_block_id(&b)),
            ) {
                let node = worlds.entry(dim).or_default().ensure(pos, kind);
                node.stored_fe = saved::long(c, "Fe").max(0) as u64;
                node.last_synced_fe = node.stored_fe;
                node.heat = saved::int(c, "Heat").max(0) as u32;
                node.fuel_ticks = saved::int(c, "Fuel").max(0) as u32;
                if kind.is_motor() {
                    let rpm = saved::int(c, "TargetRpm");
                    if rpm != 0 {
                        node.target_rpm = rpm;
                    }
                }
            }
        }
        for c in saved::entries(data, "Links") {
            if let (Some((dim, a)), Some(b), Some(tier)) = (
                saved::place(c),
                saved::position(c, "To"),
                saved::text(c, "Wire").and_then(|s| WireTier::from_item(&s)),
            ) {
                let _ = worlds.entry(dim).or_default().connect(a, b, tier);
            }
        }
    });
}

fn lookup_energising(item_id: &str) -> Option<(String, u64)> {
    let from_dp = ENERGISING.with_borrow(|list| {
        list.iter()
            .find(|(i, _, _)| i == item_id)
            .map(|(_, o, e)| (o.clone(), *e))
    });
    from_dp.or_else(|| builtin_energising(item_id).map(|(o, e)| (o.to_owned(), e)))
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

fn motor_extension_multiplier(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut mult = 1.0_f32;
    for [dx, dy, dz] in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ] {
        let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(id) = level.block_state(host, nb).and_then(|s| s.block().id(host)) {
            match id {
                "create_new_age:basic_motor_extension" => mult += 0.5,
                "create_new_age:advanced_motor_extension" => mult += 1.0,
                _ => {}
            }
        }
    }
    mult
}
