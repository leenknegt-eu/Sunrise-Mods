//! Create Crafts & Additions native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers `createaddition:rolling`, `createaddition:charging`, and `createaddition:liquid_burning`
//! recipe types, simulates electrical networks across connectors/wires/accumulators/alternators/
//! electric motors/Tesla coils/light connectors, and implements rolling mill processing,
//! Tesla coil charging, and wrench adjustments.

mod create_kinetics;
mod engine;
mod held;
mod placement;
mod rolling_mill;
mod saved;

use engine::{
    ChargingRecipe, EnergyGrid, NodeKind, WireKind, WireSpec, alternator_fe_from_rpm,
    liquid_burner_fuel, next_connector_mode, rotate_horizontal,
};
use mod_api::{
    self, BlockChangedEvent, BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags,
    Compound, ENERGY, EnergyHandler, EntityInsideEvent, Flow, Hand, Hooks, HostBlockStates,
    HostSide, HostTransaction, Identifier, InteractionResult, ItemStack, LevelHost,
    LevelRandomHost, LevelTickPostEvent, ModEnergyBuffer, ModFluidTanks, Registrar,
    RegistrationContext, ReloadContext, RightClickBlockEvent, ServerHost, ServerStoppedEvent,
    SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

const RECIPE_TYPES: [&str; 3] = [
    "createaddition:rolling",
    "createaddition:charging",
    "createaddition:liquid_burning",
];

#[derive(Default)]
struct LoadedRecipes {
    charging: Vec<ChargingRecipe>,
}

thread_local! {
    static GRIDS: RefCell<HashMap<String, EnergyGrid>> = RefCell::new(HashMap::new());
    static PENDING_WIRE: RefCell<HashMap<u128, (String, [i32; 3], WireSpec)>> = RefCell::new(HashMap::new());
    static DROPPED_WIRES: RefCell<Vec<(String, [i32; 3], WireKind)>> = const { RefCell::new(Vec::new()) };
    static BARBED_HITS: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
    static RECIPES: RefCell<LoadedRecipes> = RefCell::new(LoadedRecipes::default());
}

const ENERGY_BLOCKS: [(&str, i32, i32, i32); 6] = [
    ("createaddition:modular_accumulator", 4_000_000, 4096, 4096),
    ("createaddition:accumulator", 4_000_000, 4096, 4096),
    ("createaddition:alternator", 20_000, 0, 2048),
    ("createaddition:tesla_coil", 40_000, 4096, 0),
    ("createaddition:electric_motor", 20_000, 2048, 0),
    ("createaddition:creative_energy", 100_000_000, 0, 1_000_000),
];

struct BarbedWirePart;

#[mod_api::sunrise_part]
impl BlockPart for BarbedWirePart {
    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        BARBED_HITS.with_borrow_mut(|v| {
            v.push((event.dimension.to_owned(), event.entity as u32));
        });
    }
}

struct LiquidBurnerPart;

#[mod_api::sunrise_part]
impl BlockPart for LiquidBurnerPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for LiquidBurnerPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut burn_left, mut fluid_id, mut amount)) =
            event.subject.with_view(|v| {
                let nbt = v.nbt();
                let burn_left = match nbt.get(&"BurnTime".into()) {
                    Some(Tag::Int(t)) => *t,
                    _ => 0,
                };
                let (fluid_id, amount) = read_first_tank(nbt);
                (v.position(), v.level(), burn_left, fluid_id, amount)
            })
        else {
            return;
        };
        let _ = (pos, level);
        let mut changed = false;
        if burn_left > 0 {
            burn_left -= 1;
            changed = true;
        } else if amount >= 100
            && let Some(ref fid) = fluid_id
            && let Some((ticks, superheated)) = liquid_burner_fuel(fid)
        {
            amount -= 100;
            if amount == 0 {
                fluid_id = None;
            }
            burn_left = ticks as i32;
            changed = true;
            event.subject.with_view(|mut v| {
                v.set_nbt(
                    "Superheated".into(),
                    Some(Tag::Byte(if superheated { 1 } else { 0 })),
                );
            });
        }
        if changed {
            event.subject.with_view(|mut v| {
                v.set_nbt("BurnTime".into(), Some(Tag::Int(burn_left)));
                let mut t = Compound::new();
                t.insert(
                    "Fluid".into(),
                    Tag::String(fluid_id.as_deref().unwrap_or("minecraft:empty").into()),
                );
                t.insert("Amount".into(), Tag::Int(amount));
                v.set_nbt("fluids".into(), Some(Tag::List(vec![Tag::Compound(t)])));
            });
        }
    }
}

fn read_first_tank(nbt: &Compound) -> (Option<String>, i32) {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(first)) = list.first() else {
        return (None, 0);
    };
    let amount = match first.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => *a,
        _ => 0,
    };
    let fluid = (amount > 0)
        .then(|| match first.get(&"Fluid".into()) {
            Some(Tag::String(s)) => {
                let id = s.to_string_lossy();
                (id != "minecraft:empty").then_some(id)
            }
            _ => None,
        })
        .flatten();
    (fluid, amount)
}

#[derive(Default)]
struct CraftsAndAdditions;

#[mod_api::sunrise_mod]
impl Hooks for CraftsAndAdditions {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        rolling_mill::register(r);
        saved::register(r, "createaddition:machines");
        for id in RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        let energy_block_ids: Vec<&str> = ENERGY_BLOCKS.iter().map(|(id, ..)| *id).collect();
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
            .blocks(&energy_block_ids)
            .build();
        let _ = &energy_be;
        #[cfg(not(test))]
        {
            if let Err(e) = create::api::kinetics::register_part(
                r,
                "createaddition:alternator",
                &energy_be,
                |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::North);
                    Some(create::api::kinetics::KineticPart::half(face).with_impact(8.0))
                },
            ) {
                log::error!("alternator kinetic part refused: {e:?}");
            }
            if let Err(e) = create::api::kinetics::register_part(
                r,
                "createaddition:electric_motor",
                &energy_be,
                |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::North);
                    let powered = matches!(q.data.get(&"Powered".into()), Some(Tag::Byte(b)) if *b != 0);
                    let rpm = match q.data.get(&"TargetRpm".into()) {
                        Some(Tag::Int(v)) => *v as f32,
                        _ => 32.0,
                    };
                    let part = create::api::kinetics::KineticPart::half(face);
                    if powered && rpm.abs() >= 1.0 {
                        let signed = if matches!(
                            face,
                            mod_api::Direction::Up | mod_api::Direction::South | mod_api::Direction::East
                        ) {
                            rpm
                        } else {
                            -rpm
                        };
                        Some(part.generating(signed, 8.0))
                    } else {
                        Some(part)
                    }
                },
            ) {
                log::error!("electric_motor kinetic part refused: {e:?}");
            }
        }
        let lbb_key = r.block_key("createaddition:liquid_blaze_burner");
        let mut lbb_tanks = ModFluidTanks::default();
        lbb_tanks.tanks = vec![4_000];
        lbb_tanks.faces = std::array::from_fn(|_| vec![0]);
        lbb_tanks.inputs = vec![0];
        lbb_tanks.outputs = vec![0];
        r.block_fluids(&lbb_key, lbb_tanks);
        let lbb_be = r
            .block_entity_type("liquid_blaze_burner")
            .blocks(&["createaddition:liquid_blaze_burner"])
            .build();
        let _ = r.block_entity_part(&lbb_be, LiquidBurnerPart);
        let barbed = r.block_key("createaddition:barbed_wire");
        r.block_part(barbed, BarbedWirePart);
    }

    fn level_load(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(
        &self,
        host: &mut dyn mod_api::ServerHost,
        _event: &mut mod_api::WorldSavedEvent,
    ) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        GRIDS.with_borrow_mut(HashMap::clear);
        PENDING_WIRE.with_borrow_mut(HashMap::clear);
        DROPPED_WIRES.with_borrow_mut(Vec::clear);
        BARBED_HITS.with_borrow_mut(Vec::clear);
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if !matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            return;
        }
        let mut loaded = LoadedRecipes::default();
        rolling_mill::load(cx);
        for recipe in cx.recipes_of_type("createaddition:charging").iter() {
            let energy_fe = recipe
                .json
                .get("energy")
                .and_then(|v| v.as_u64())
                .unwrap_or(1000);
            let ing = recipe.json.get("ingredients").and_then(|v| v.as_array());
            let res = recipe.json.get("results").and_then(|v| v.as_array());
            if let (Some(ings), Some(ress)) = (ing, res) {
                if let (Some(i0), Some(r0)) = (ings.first(), ress.first()) {
                    if let (Some(in_id), Some(out_id)) = (
                        i0.as_str().filter(|id| !id.starts_with('#')),
                        r0.get("id").and_then(|v| v.as_str()),
                    ) {
                        loaded.charging.push(ChargingRecipe {
                            input_item: in_id.to_owned(),
                            output_item: out_id.to_owned(),
                            energy_fe,
                        });
                    }
                }
            }
        }
        RECIPES.with_borrow_mut(|r| *r = loaded);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let old_kind = level
            .state_block(event.old)
            .and_then(NodeKind::from_block_id);
        let new_kind = level
            .state_block(event.new)
            .and_then(NodeKind::from_block_id);
        if old_kind == new_kind {
            return;
        }
        GRIDS.with_borrow_mut(|grids| {
            let grid = grids.entry(dim.clone()).or_default();
            if old_kind.is_some() {
                for wire in grid.remove_node(pos) {
                    DROPPED_WIRES.with_borrow_mut(|d| d.push((dim.clone(), pos, wire)));
                }
            }
            if let Some(kind) = new_kind {
                grid.ensure_node(pos, kind);
            }
        });
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let Some(level) = host.level(&dim) else {
            return;
        };

        // Drop spools for broken connectors/relays.
        let drops = DROPPED_WIRES
            .with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, wire) in drops {
            held::drop_at(host, level, pos, wire.spool_item(), 1);
        }

        // Barbed wire slows and damages entities walking inside it (`BarbedWireBlock.entityInside`).
        let hits = BARBED_HITS
            .with_borrow_mut(|v| v.extract_if(.., |(at, _)| *at == dim).collect::<Vec<_>>());
        for (_, eid) in hits {
            if let Some(ent) = host.entity(eid)
                && host.living(ent).is_some()
            {
                if let Some(vel) = ent.delta_movement(&*host) {
                    let _ = ent.set_delta_movement(host, [vel[0] * 0.25, vel[1] * 0.05, vel[2] * 0.25]);
                }
                let _ = ent.hurt(host, "minecraft:sweet_berry_bush", 2.0, None, None);
            }
        }

        // Pull any external FE inserted/extracted via stock Sunrise ENERGY buffers into our grid.
        let tracked_nodes: Vec<([i32; 3], u64)> = GRIDS.with_borrow(|grids| {
            grids
                .get(&dim)
                .map(|g| {
                    g.nodes
                        .iter()
                        .filter(|(_, n)| {
                            matches!(
                                n.kind,
                                NodeKind::ModularAccumulator
                                    | NodeKind::Alternator
                                    | NodeKind::TeslaCoil
                                    | NodeKind::ElectricMotor
                                    | NodeKind::CreativeEnergy
                            )
                        })
                        .map(|(&p, n)| (p, n.last_synced_fe))
                        .collect()
                })
                .unwrap_or_default()
        });
        let mut external_deltas: Vec<([i32; 3], i64)> = Vec::new();
        for (pos, prev_synced) in &tracked_nodes {
            if let Some(cap) = level.capability(host, &ENERGY, *pos, None) {
                let current = cap.amount(host) as u64;
                if current != *prev_synced {
                    external_deltas.push((*pos, current as i64 - *prev_synced as i64));
                }
            }
        }

        // Read Create kinetic speed for every tracked Alternator (its own PR2 part speed, 0 if overstressed).
        let alternator_positions: Vec<[i32; 3]> = GRIDS.with_borrow(|grids| {
            grids
                .get(&dim)
                .map(|g| {
                    g.nodes
                        .iter()
                        .filter(|(_, n)| n.kind == NodeKind::Alternator)
                        .map(|(&p, _)| p)
                        .collect()
                })
                .unwrap_or_default()
        });
        let mut alt_gen = Vec::with_capacity(alternator_positions.len());
        for pos in alternator_positions {
            let rpm = create_kinetics::own_or_adjacent_rpm(level, pos);
            alt_gen.push((pos, alternator_fe_from_rpm(rpm)));
        }

        let (light_updates, motor_updates) = GRIDS.with_borrow_mut(|grids| {
            let Some(grid) = grids.get_mut(&dim) else {
                return (Vec::new(), Vec::new());
            };
            for (pos, delta) in external_deltas {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    let cap = node.kind.capacity_fe();
                    if delta >= 0 {
                        node.stored_fe = node.stored_fe.saturating_add(delta as u64).min(cap);
                    } else {
                        node.stored_fe = node.stored_fe.saturating_sub((-delta) as u64);
                    }
                }
            }
            for (pos, fe) in alt_gen {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    node.generation_fe_per_tick = fe;
                }
            }
            grid.tick()
        });

        // Push updated grid FE back to stock Sunrise ENERGY buffers.
        let post_sync: Vec<([i32; 3], u64)> = GRIDS.with_borrow_mut(|grids| {
            grids
                .get_mut(&dim)
                .map(|g| {
                    g.nodes
                        .iter_mut()
                        .filter(|(_, n)| {
                            matches!(
                                n.kind,
                                NodeKind::ModularAccumulator
                                    | NodeKind::Alternator
                                    | NodeKind::TeslaCoil
                                    | NodeKind::ElectricMotor
                                    | NodeKind::CreativeEnergy
                            )
                        })
                        .map(|(&p, n)| {
                            n.last_synced_fe = n.stored_fe;
                            (p, n.stored_fe)
                        })
                        .collect()
                })
                .unwrap_or_default()
        });
        for (pos, target_fe) in post_sync {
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

        // Refresh Electric Motors in Create's kinetic network whenever power state changes.
        for (pos, running, rpm) in motor_updates {
            if let Some(be) = host.block_entity(level, pos) {
                let data = Compound::from([
                    ("Powered".into(), Tag::Byte(if running { 1 } else { 0 })),
                    ("TargetRpm".into(), Tag::Int(rpm)),
                ]);
                let _ = be.merge_data(host, data);
                let _ = create_kinetics::refresh(host, level, pos);
            }
        }

        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        for (pos, powered) in light_updates {
            if let Some(state) = level.block_state(&*host, pos) {
                let facts = host.block_states();
                let val = if powered { "true" } else { "false" };
                if let Ok(next) = state.with(&facts, "powered", val) {
                    let _ = level.set_block(host, pos, next, flags);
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
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        // 1. Straw on Create Blaze Burner -> converts to Liquid Blaze Burner.
        if block_id == "create:blaze_burner" && held_id.as_deref() == Some("createaddition:straw") {
            if let Some(key) = host.block_key("createaddition:liquid_blaze_burner") {
                let facts = host.block_states();
                if let Some(next) = facts.states_of(key).and_then(|r| r.iter().next()) {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    if !held::use_one(host, player, click.hand) {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, next, flags);
                    level.play_sound(
                        host,
                        "minecraft:block.iron.place",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        1.1,
                        None,
                    );
                    let _ = player.tell(host, Text::literal("Installed Straw on Blaze Burner"));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 3. Spool wiring between connectors & relays.
        if let (Some(kind), Some(item_id)) = (NodeKind::from_block_id(&block_id), &held_id) {
            if kind.is_wire_endpoint() {
                if let Some(spec) = WireSpec::from_spool_item(item_id) {
                    GRIDS.with_borrow_mut(|grids| {
                        grids
                            .entry(dim.clone())
                            .or_default()
                            .ensure_node(click.pos, kind);
                    });
                    let previous = PENDING_WIRE.with_borrow_mut(|m| m.remove(&click.player));
                    match previous {
                        Some((prev_dim, prev_pos, prev_spec)) if prev_dim == dim => {
                            let res = GRIDS.with_borrow_mut(|grids| {
                                grids
                                    .entry(dim.clone())
                                    .or_default()
                                    .connect(prev_pos, click.pos, prev_spec)
                            });
                            match res {
                                Ok(()) => {
                                    let item = item_id.clone();
                                    if held::use_one(host, player, click.hand)
                                        && player.is_creative(&*host) != Some(true)
                                        && item != "createaddition:spool"
                                        && let Some(spool) =
                                            make_stack(host, "createaddition:spool", 1)
                                    {
                                        let _ = player.give_stack(host, spool);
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
                                    let _ = player.tell(
                                        host,
                                        Text::literal("Connected electrical wire link!"),
                                    );
                                }
                                Err(e) => {
                                    let _ = player.tell(
                                        host,
                                        Text::literal(format!("Cannot connect wire: {e:?}")),
                                    );
                                }
                            }
                        }
                        _ => {
                            PENDING_WIRE.with_borrow_mut(|m| {
                                m.insert(click.player, (dim.clone(), click.pos, spec));
                            });
                            let _ = player.tell(
                                host,
                                Text::literal(
                                    "Wire start selected — click another connector to link",
                                ),
                            );
                        }
                    }
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 5. Tesla Coil charging (pulls from coil + connected accumulators for exact recipe cost).
        if block_id == "createaddition:tesla_coil" {
            if let Some(ref item_id) = held_id {
                if let Some((out_id, cost_fe)) = lookup_charging(item_id) {
                    let drained = GRIDS.with_borrow_mut(|grids| {
                        grids
                            .get_mut(&dim)
                            .is_some_and(|g| g.drain_component(click.pos, cost_fe))
                    });
                    if drained {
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
                                1.6,
                                None,
                            );
                            *event.cancellation_result = InteractionResult::Success;
                            return Flow::Cancel;
                        }
                    } else {
                        let _ = player.action_bar(
                            host,
                            Text::literal(format!("Tesla Coil needs {cost_fe} FE!")),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        }

        // 5b. Modular Accumulator multiblock charge inspection with empty hand.
        if held_id.is_none()
            && matches!(
                block_id.as_str(),
                "createaddition:modular_accumulator" | "createaddition:accumulator"
            )
        {
            let (stored, cap, blocks) = GRIDS.with_borrow_mut(|grids| {
                let grid = grids.entry(dim.clone()).or_default();
                grid.ensure_node(click.pos, NodeKind::ModularAccumulator);
                grid.accumulator_stats(click.pos)
            });
            let pct = if cap > 0 { (stored * 100) / cap } else { 0 };
            let _ = player.action_bar(
                host,
                Text::literal(format!(
                    "Accumulator ({blocks} blocks): {stored} / {cap} FE ({pct}%)"
                )),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 5c. Electric Motor: bare-hand click adjusts target RPM (+16, sneak -16) and refreshes Create kinetics.
        if held_id.is_none() && block_id == "createaddition:electric_motor" {
            let (rpm, running, stored) = GRIDS.with_borrow_mut(|grids| {
                let grid = grids.entry(dim.clone()).or_default();
                let node = grid.ensure_node(click.pos, NodeKind::ElectricMotor);
                let delta = if sneaking { -16 } else { 16 };
                node.motor_target_rpm = (node.motor_target_rpm + delta).clamp(-256, 256);
                (node.motor_target_rpm, node.motor_running, node.stored_fe)
            });
            if let Some(be) = host.block_entity(level, click.pos) {
                let data = Compound::from([
                    ("Powered".into(), Tag::Byte(if running { 1 } else { 0 })),
                    ("TargetRpm".into(), Tag::Int(rpm)),
                ]);
                let _ = be.merge_data(host, data);
                let _ = create_kinetics::refresh(host, level, click.pos);
            }
            let state_str = if running { "running" } else { "needs FE" };
            let _ = player.action_bar(
                host,
                Text::literal(format!("Electric Motor: {rpm} RPM ({state_str}, {stored} FE)")),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 5d. Liquid Blaze Burner: bucket fill / bare-hand status.
        if block_id == "createaddition:liquid_blaze_burner" {
            if let Some(be) = host.block_entity(level, click.pos) {
                let data = be.data(&*host).unwrap_or_default();
                let (cur_fluid, cur_mb) = read_first_tank(&data);
                if let Some(ref item_id) = held_id
                    && item_id.ends_with("_bucket")
                    && item_id != "minecraft:bucket"
                {
                    let fid = item_id.trim_end_matches("_bucket");
                    if liquid_burner_fuel(fid).is_some()
                        && (cur_fluid.is_none() || cur_fluid.as_deref() == Some(fid))
                        && cur_mb <= 3_000
                        && held::empty_one(host, player, click.hand, item_id)
                    {
                        let mut t = Compound::new();
                        t.insert("Fluid".into(), Tag::String(fid.into()));
                        t.insert("Amount".into(), Tag::Int(cur_mb + 1_000));
                        let _ = be.merge_data(
                            host,
                            Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(t)]))]),
                        );
                        level.play_sound(
                            host,
                            "minecraft:item.bucket.empty",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if held_id.is_none() {
                    let burn = match data.get(&"BurnTime".into()) {
                        Some(Tag::Int(t)) => *t,
                        _ => 0,
                    };
                    let label = cur_fluid.as_deref().unwrap_or("Empty");
                    let _ = player.action_bar(
                        host,
                        Text::literal(format!(
                            "Liquid Blaze Burner: {label} ({cur_mb}/4000 mB, burn {burn}t)"
                        )),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 6. Wrench adjustments on Create Crafts & Additions blocks.
        if held_id.as_deref() == Some("create:wrench") && block_id.starts_with("createaddition:") {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let (updated, mode_msg) = {
                let facts = host.block_states();
                if matches!(
                    block_id.as_str(),
                    "createaddition:connector"
                        | "createaddition:large_connector"
                        | "createaddition:small_light_connector"
                ) {
                    if sneaking {
                        let cur = state
                            .property(&facts, "variant")
                            .ok()
                            .flatten()
                            .unwrap_or("default");
                        let next = if cur == "girder" { "default" } else { "girder" };
                        (state.with(&facts, "variant", next).ok(), None)
                    } else {
                        let cur = state
                            .property(&facts, "mode")
                            .ok()
                            .flatten()
                            .unwrap_or("none");
                        let next = next_connector_mode(cur);
                        (
                            state.with(&facts, "mode", next).ok(),
                            Some(format!("Connector mode: {next}")),
                        )
                    }
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        (
                            state.with(&facts, "facing", rotate_horizontal(facing)).ok(),
                            None,
                        )
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                }
            };
            if let Some(next_state) = updated {
                let _ = level.set_block(host, click.pos, next_state, flags);
                if let Some(msg) = mode_msg {
                    let _ = player.tell(host, Text::literal(msg));
                }
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

/// The grids as saved: each block with its energy, each wire with its spool.
fn write_state() -> mod_api::Compound {
    GRIDS.with_borrow(|grids| {
        let nodes = grids.iter().flat_map(|(dim, g)| {
            g.nodes.iter().map(move |(&pos, n)| {
                let mut c = saved::at(dim, pos);
                saved::put(&mut c, "Block", Tag::String(n.kind.block_id().into()));
                saved::put(&mut c, "Energy", Tag::Long(n.stored_fe as i64));
                if n.kind == NodeKind::ElectricMotor {
                    saved::put(&mut c, "MotorRpm", Tag::Int(n.motor_target_rpm));
                }
                c
            })
        });
        let wires = grids.iter().flat_map(|(dim, g)| {
            g.links.iter().map(move |l| {
                let mut c = saved::at(dim, l.a);
                saved::put(&mut c, "To", Tag::IntArray(l.b.to_vec()));
                saved::put(
                    &mut c,
                    "Spool",
                    Tag::String(l.spec.kind.spool_item().into()),
                );
                c
            })
        });
        mod_api::Compound::from([
            ("Nodes".into(), saved::list(nodes)),
            ("Wires".into(), saved::list(wires)),
        ])
    })
}

fn read_state(data: &mod_api::Compound) {
    GRIDS.with_borrow_mut(|grids| {
        for c in saved::entries(data, "Nodes") {
            if let (Some((dim, pos)), Some(kind)) = (
                saved::place(c),
                saved::text(c, "Block").and_then(|b| NodeKind::from_block_id(&b)),
            ) {
                let node = grids.entry(dim).or_default().ensure_node(pos, kind);
                node.stored_fe = saved::long(c, "Energy").max(0) as u64;
                node.last_synced_fe = node.stored_fe;
                if kind == NodeKind::ElectricMotor {
                    let rpm = saved::int(c, "MotorRpm");
                    if rpm != 0 {
                        node.motor_target_rpm = rpm.clamp(-256, 256);
                    }
                }
            }
        }
        for c in saved::entries(data, "Wires") {
            if let (Some((dim, a)), Some(b), Some(spec)) = (
                saved::place(c),
                saved::position(c, "To"),
                saved::text(c, "Spool").and_then(|s| WireSpec::from_spool_item(&s)),
            ) {
                let _ = grids.entry(dim).or_default().connect(a, b, spec);
            }
        }
    });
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

fn lookup_charging(item_id: &str) -> Option<(String, u64)> {
    RECIPES.with_borrow(|r| {
        r.charging
            .iter()
            .find(|rec| rec.input_item == item_id)
            .map(|rec| (rec.output_item.clone(), rec.energy_fe))
    })
}
