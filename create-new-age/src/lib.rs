//! Create: New Age native mod for Sunrise, compatible with `create-sunrise`.

mod belt;
mod create_kinetics;
mod engine;
mod held;
mod placement;
mod saved;

use engine::{
    CNA_RECIPE_TYPE, MachineKind, NUCLEAR_FUEL_TICKS, NewAgeWorld, WireTier, builtin_energising,
    catenary_segments, coil_magnet_ring_offsets, cycle_axis, dir_offset, energiser_tier_name,
    generator_fe_per_tick, generator_total_impact, is_reactor_containment, magnet_strength,
    motor_capacity_per_rpm, rotate_horizontal,
};
use mod_api::{
    self, BlockChangedEvent, BlockEntityPart, BlockEntityRenderBoundingBoxEvent,
    BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, BlockUpdateFlags, ClientHost,
    Compound, Direction, ENERGY, EnergyHandler, Flow, Hand, Hooks, HostBlockStates, HostSide,
    HostTransaction, ITEMS, Identifier, InteractionResult, ItemResource, ItemStack, LevelHost,
    LevelRef, LevelTickPostEvent, LightLayer, ModContainer, ModEnergyBuffer, Registrar,
    RegistrationContext, ReloadContext, ResourceHandler, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

const ENERGY_BLOCKS: [(&str, i32, i32, i32); 9] = [
    ("create_new_age:carbon_brushes", 16_000, 0, 8_192),
    ("create_new_age:electrical_connector", 4_096, 8_192, 8_192),
    ("create_new_age:basic_energiser", 20_000, 2_048, 0),
    ("create_new_age:advanced_energiser", 80_000, 8_192, 0),
    ("create_new_age:reinforced_energiser", 320_000, 32_768, 0),
    ("create_new_age:basic_motor", 16_000, 4_096, 0),
    ("create_new_age:advanced_motor", 64_000, 16_384, 0),
    ("create_new_age:reinforced_motor", 128_000, 32_768, 0),
    ("create_new_age:street_light", 256, 256, 0),
];

const ENERGISERS: [&str; 3] = [
    "create_new_age:basic_energiser",
    "create_new_age:advanced_energiser",
    "create_new_age:reinforced_energiser",
];

const PURE_KINETIC_BLOCKS: [&str; 2] = [
    "create_new_age:generator_coil",
    "create_new_age:stirling_engine",
];

const HEAT_AND_REACTOR_BLOCKS: [&str; 8] = [
    "create_new_age:reactor_fuel_acceptor",
    "create_new_age:reactor_heat_vent",
    "create_new_age:reactor_rod",
    "create_new_age:heat_pipe",
    "create_new_age:heat_pump",
    "create_new_age:heater",
    "create_new_age:basic_solar_heating_plate",
    "create_new_age:advanced_solar_heating_plate",
];

thread_local! {
    static WORLDS: RefCell<HashMap<String, NewAgeWorld>> = RefCell::new(HashMap::new());
    static PENDING_WIRE: RefCell<HashMap<u128, (String, [i32; 3], WireTier)>> = RefCell::new(HashMap::new());
    static DROPPED_WIRES: RefCell<Vec<(String, [i32; 3], WireTier)>> = const { RefCell::new(Vec::new()) };
    static ENERGISING: RefCell<Vec<(String, String, u64)>> = const { RefCell::new(Vec::new()) };
    static EXT_CHANGES: RefCell<Vec<(String, [i32; 3])>> = const { RefCell::new(Vec::new()) };
    static WIRE_SYNC_DIRTY: RefCell<Vec<(String, [i32; 3])>> = const { RefCell::new(Vec::new()) };
    static NEIGHBOR_SHAPE_DIRTY: RefCell<Vec<(String, [i32; 3])>> = const { RefCell::new(Vec::new()) };
    static ENERGISER_PROGRESS: RefCell<HashMap<(String, [i32; 3]), u64>> = RefCell::new(HashMap::new());
}

/// The partial models [`draw_kinetic`] draws that no blockstate names.
const PARTIAL_MODELS: [&str; 1] = ["create_new_age:block/carbon_brushes/coil"];

/// The kinetic machines' turning parts, as upstream's renderers draw them: the motors' half shaft
/// (`HalfShaftRenderer`), the energisers' and the Stirling engine's shaft (`EnergiserRenderer`,
/// `StirlingEngineRenderer`: `ShaftRenderer`s), the carbon brushes' shaft and coil
/// (`CarbonBrushesRenderer`) and the generator coil's own model (`KineticBlockEntityRenderer`).
fn draw_kinetic(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) -> bool {
    use create_kinetics::TurnAxis;
    let pos = event.pos;
    let draw = &mut *event.draw;
    match event.block {
        "create_new_age:basic_motor" | "create_new_age:advanced_motor"
        | "create_new_age:reinforced_motor" => {
            create_kinetics::draw_half_shafts(host, draw, pos, &create_kinetics::ALL_DIRECTIONS)
        }
        "create_new_age:generator_coil" => {
            let axis = create_kinetics::state_axis(host, event.state).unwrap_or(TurnAxis::Y);
            let rpm = create_kinetics::client_rpm(host, pos);
            create_kinetics::draw_own_turning(host, draw, pos, event.state, axis, false, rpm)
        }
        "create_new_age:carbon_brushes" => {
            let shaft = create_kinetics::draw_shaft_through(host, draw, pos);
            let facing = create_kinetics::state_facing(host, event.state)
                .unwrap_or(mod_api::Direction::Up);
            let axis = TurnAxis::of(facing);
            let rpm = create_kinetics::client_rpm(host, pos);
            create_kinetics::spin(draw, pos, axis, false, rpm);
            draw.push();
            match axis {
                TurnAxis::X => draw.rotate_about([0.0, 0.0, 1.0], 90.0, [0.5; 3]),
                TurnAxis::Z => draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.5; 3]),
                TurnAxis::Y => {}
            }
            let coil = create_kinetics::draw_model(draw, PARTIAL_MODELS[0], pos);
            draw.pop();
            draw.still();
            shaft | coil
        }
        "create_new_age:stirling_engine"
        | "create_new_age:basic_energiser"
        | "create_new_age:advanced_energiser"
        | "create_new_age:reinforced_energiser" => {
            create_kinetics::draw_shaft_through(host, draw, pos)
        }
        _ => false,
    }
}

/// Draws the pure kinetic machines (the generator coil, the Stirling engine).
struct KineticMachineDraw;

#[mod_api::sunrise_part]
impl BlockPart for KineticMachineDraw {}

#[mod_api::sunrise_part]
impl BlockEntityPart for KineticMachineDraw {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        if draw_kinetic(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }
}

struct EnergyMachinePart;

#[mod_api::sunrise_part]
impl BlockPart for EnergyMachinePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for EnergyMachinePart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        // A kinetic machine's speed keys (Create's) ride in this tag, which the game sends in place
        // of Create's.
        let nbt = event.entity.nbt();
        let own = match nbt.get(&"WireLinks".into()) {
            Some(links) => Compound::from([("WireLinks".into(), links.clone())]),
            None => Compound::new(),
        };
        let tag = create_kinetics::with_synced_keys(nbt, own);
        (!tag.is_empty()).then_some(tag)
    }

    fn block_entity_render_bounding_box(
        &self,
        _host: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        if matches!(
            event.entity.nbt().get(&"WireLinks".into()),
            Some(Tag::List(l)) if !l.is_empty()
        ) {
            *event.bounds = [-17.0, -17.0, -17.0, 17.0, 17.0, 17.0];
        }
    }

    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntitySubmitEvent<'_>,
    ) {
        if event.block != "create_new_age:electrical_connector" {
            if draw_kinetic(host, event) {
                create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
            }
            return;
        }
        let Some(Tag::List(list)) = event.entity.nbt().get(&"WireLinks".into()) else {
            return;
        };
        if list.is_empty() {
            return;
        }
        let draw = &mut *event.draw;
        let mut drew = false;
        for entry in list {
            let Tag::Compound(c) = entry else {
                continue;
            };
            let int_of = |k: &str| match c.get(&k.into()) {
                Some(Tag::Int(v)) => *v as f32,
                _ => 0.0,
            };
            let dx = int_of("dx");
            let dy = int_of("dy");
            let dz = int_of("dz");
            let block_id = match c.get(&"block".into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => "create_new_age:copper_wire_block".to_owned(),
            };
            let sprite_name = host
                .block_state_id(&block_id)
                .and_then(|sid| host.block_sprites(&[sid]).pop().flatten())
                .and_then(|sp| {
                    sp.sides
                        .iter()
                        .flat_map(|faces| faces.iter())
                        .next()
                        .map(|f| f.texture.clone())
                });
            let Some(tex) = sprite_name else {
                continue;
            };
            let half = 0.045_f32;
            for (p0, p1) in catenary_segments([dx, dy, dz], 8) {
                let vx = p1[0] - p0[0];
                let vz = p1[2] - p0[2];
                let hlen = vx.hypot(vz).max(1e-4);
                let px = -vz / hlen * half;
                let pz = vx / hlen * half;
                let c_horiz = [
                    [p0[0] - px, p0[1], p0[2] - pz],
                    [p0[0] + px, p0[1], p0[2] + pz],
                    [p1[0] + px, p1[1], p1[2] + pz],
                    [p1[0] - px, p1[1], p1[2] - pz],
                ];
                let c_vert = [
                    [p0[0], p0[1] - half, p0[2]],
                    [p0[0], p0[1] + half, p0[2]],
                    [p1[0], p1[1] + half, p1[2]],
                    [p1[0], p1[1] - half, p1[2]],
                ];
                let uv = [0.0, 0.0, 16.0, 16.0];
                draw.quad(&tex, c_horiz, uv, 0xFF_FFFF);
                draw.quad(&tex, c_vert, uv, 0xFF_FFFF);
                drew = true;
            }
        }
        if drew {
            draw.keep();
        }
    }
}

#[derive(Default)]
struct CreateNewAge;

#[mod_api::sunrise_mod]
impl Hooks for CreateNewAge {
    fn standalone_models(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, &PARTIAL_MODELS);
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, &PARTIAL_MODELS);
    }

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
        for id in ENERGISERS {
            let key = r.block_key(id);
            r.block_container(
                &key,
                ModContainer {
                    slots: 2,
                    faces: std::array::from_fn(|_| vec![0, 1]),
                    inputs: vec![0],
                    outputs: vec![1],
                    insert_rules: Vec::new(),
                    menu: None,
                },
            );
        }
        belt::register();
        let acceptor_key = r.block_key("create_new_age:reactor_fuel_acceptor");
        r.block_container(
            &acceptor_key,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: Vec::new(),
                insert_rules: Vec::new(),
                menu: None,
            },
        );

        let energy_be = r
            .block_entity_type("energy_machine")
            .blocks(&energy_ids)
            .build();
        let _ = r.block_entity_part(&energy_be, EnergyMachinePart);
        let kinetic_be = r
            .block_entity_type("kinetic_machine")
            .blocks(&PURE_KINETIC_BLOCKS)
            .build();
        let _ = r
            .block_entity_type("heat_reactor_machine")
            .blocks(&HEAT_AND_REACTOR_BLOCKS)
            .build();
        if let Err(e) = r.block_entity_part(&kinetic_be, KineticMachineDraw) {
            log::error!("the kinetic machines' draw was refused: {e:?}");
        }
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, PartQuery, register_part};
            fn motor_part(q: &PartQuery<'_>, total_su: f32) -> Option<KineticPart> {
                let face = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::North);
                let powered = matches!(q.data.get(&"Powered".into()), Some(Tag::Byte(b)) if *b != 0);
                let rpm = match q.data.get(&"TargetRpm".into()) {
                    Some(Tag::Int(v)) => *v as f32,
                    _ => 16.0,
                };
                let cap = match q.data.get(&"Cap".into()) {
                    Some(Tag::Float(bits)) => f32::from_bits(*bits).max(0.0),
                    _ if rpm.abs() >= 1.0 => total_su / rpm.abs(),
                    _ => 0.0,
                };
                let part = KineticPart::half(face);
                if powered && rpm.abs() >= 1.0 && cap > 0.0 {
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
            fn horiz_facing_shaft(q: &PartQuery<'_>) -> KineticPart {
                let face = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::North);
                KineticPart::shaft(create_kinetics::axis_of_direction(face))
            }
            let _ = register_part(r, "create_new_age:basic_motor", &energy_be, |q| {
                motor_part(q, 512.0)
            });
            let _ = register_part(r, "create_new_age:advanced_motor", &energy_be, |q| {
                motor_part(q, 2_048.0)
            });
            let _ = register_part(r, "create_new_age:reinforced_motor", &energy_be, |q| {
                motor_part(q, 8_192.0)
            });
            let _ = register_part(r, "create_new_age:stirling_engine", &kinetic_be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::X);
                let powered = matches!(q.data.get(&"Powered".into()), Some(Tag::Byte(b)) if *b != 0);
                let rpm = match q.data.get(&"TargetRpm".into()) {
                    Some(Tag::Int(v)) if *v > 0 => *v as f32,
                    _ => 16.0,
                };
                let part = KineticPart::shaft(axis);
                Some(if powered {
                    part.generating(rpm, 32.0)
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
                    Some(Tag::Float(bits)) => f32::from_bits(*bits).max(engine::GENERATOR_PLAIN_IMPACT),
                    _ => engine::GENERATOR_PLAIN_IMPACT,
                };
                Some(KineticPart::shaft(axis).with_impact(impact))
            });
            let _ = register_part(r, "create_new_age:carbon_brushes", &energy_be, |q| {
                Some(horiz_facing_shaft(q))
            });
            let _ = register_part(r, "create_new_age:basic_energiser", &energy_be, |q| {
                Some(horiz_facing_shaft(q).with_impact(4.0))
            });
            let _ = register_part(r, "create_new_age:advanced_energiser", &energy_be, |q| {
                Some(horiz_facing_shaft(q).with_impact(8.0))
            });
            let _ = register_part(r, "create_new_age:reinforced_energiser", &energy_be, |q| {
                Some(horiz_facing_shaft(q).with_impact(32.0))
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
        EXT_CHANGES.with_borrow_mut(Vec::clear);
        WIRE_SYNC_DIRTY.with_borrow_mut(Vec::clear);
        NEIGHBOR_SHAPE_DIRTY.with_borrow_mut(Vec::clear);
        ENERGISER_PROGRESS.with_borrow_mut(HashMap::clear);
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
        let old_id = level.state_block(event.old);
        let new_id = level.state_block(event.new);

        let is_ext_or_motor = |id: Option<&str>| {
            matches!(
                id,
                Some(
                    "create_new_age:basic_motor_extension"
                        | "create_new_age:advanced_motor_extension"
                        | "create_new_age:basic_motor"
                        | "create_new_age:advanced_motor"
                        | "create_new_age:reinforced_motor"
                )
            )
        };
        if old_id != new_id && (is_ext_or_motor(old_id) || is_ext_or_motor(new_id)) {
            EXT_CHANGES.with_borrow_mut(|v| v.push((dim.clone(), pos)));
        }

        let old_kind = old_id.and_then(MachineKind::from_block_id);
        let new_kind = new_id.and_then(MachineKind::from_block_id);
        if old_kind.is_some() || new_kind.is_some() {
            NEIGHBOR_SHAPE_DIRTY.with_borrow_mut(|v| {
                v.push((dim.clone(), pos));
                for [dx, dy, dz] in [
                    [1, 0, 0],
                    [-1, 0, 0],
                    [0, 1, 0],
                    [0, -1, 0],
                    [0, 0, 1],
                    [0, 0, -1],
                ] {
                    v.push((dim.clone(), [pos[0] + dx, pos[1] + dy, pos[2] + dz]));
                }
            });
        }
        if old_kind == new_kind {
            return;
        }
        WORLDS.with_borrow_mut(|worlds| {
            let w = worlds.entry(dim.clone()).or_default();
            if old_kind.is_some() {
                for tier in w.remove(pos) {
                    DROPPED_WIRES.with_borrow_mut(|d| d.push((dim.clone(), pos, tier)));
                }
                WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim.clone(), pos)));
            }
            if let Some(kind) = new_kind {
                w.ensure(pos, kind);
            }
        });
        if old_kind.is_some() && new_kind.is_none() {
            ENERGISER_PROGRESS.with_borrow_mut(|m| {
                m.remove(&(dim, pos));
            });
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let level = event.level;
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };

        // 0. Drop wire spools from broken connectors.
        let drops = DROPPED_WIRES
            .with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, tier) in drops {
            held::drop_at(host, level, pos, tier.item_id(), 1);
        }

        // 0b. Update adjacent motor capacity & kinetics when motor extensions or motors change.
        let ext_events = EXT_CHANGES
            .with_borrow_mut(|d| d.extract_if(.., |(at, _)| *at == dim).collect::<Vec<_>>());
        for (_, changed_pos) in ext_events {
            let candidates = [
                changed_pos,
                [changed_pos[0] + 1, changed_pos[1], changed_pos[2]],
                [changed_pos[0] - 1, changed_pos[1], changed_pos[2]],
                [changed_pos[0], changed_pos[1] + 1, changed_pos[2]],
                [changed_pos[0], changed_pos[1] - 1, changed_pos[2]],
                [changed_pos[0], changed_pos[1], changed_pos[2] + 1],
                [changed_pos[0], changed_pos[1], changed_pos[2] - 1],
            ];
            for nb in candidates {
                let motor_kind = level
                    .block_state(&*host, nb)
                    .and_then(|s| s.block().id(&*host))
                    .and_then(MachineKind::from_block_id)
                    .filter(|k| k.is_motor());
                if let Some(kind) = motor_kind
                    && let Some((_, total_su)) = kind.motor_spec()
                    && let Some(be) = host.block_entity(level, nb)
                {
                    let (ext_mult, extra_cap) = motor_extension_spec(&*host, level, nb);
                    let rpm = WORLDS.with_borrow_mut(|worlds| {
                        let node = worlds.entry(dim.clone()).or_default().ensure(nb, kind);
                        node.ext_mult = ext_mult;
                        node.extra_energy_cap = extra_cap;
                        node.target_rpm
                    });
                    let cap = motor_capacity_per_rpm(total_su, ext_mult, rpm);
                    let _ = be.merge_data(
                        host,
                        Compound::from([("Cap".into(), Tag::Float(cap.to_bits()))]),
                    );
                    let _ = create_kinetics::refresh(host, level, nb);
                }
            }
        }

        // 0c. Sync heat_pipe / heat_pump / lamp_post neighbor connection properties.
        let shape_dirty = NEIGHBOR_SHAPE_DIRTY
            .with_borrow_mut(|d| d.extract_if(.., |(at, _)| *at == dim).collect::<Vec<_>>());
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        for (_, p) in shape_dirty {
            sync_neighbor_connections(host, level, p, flags);
        }

        // 0d. Sync catenary wire targets onto Electrical Connector BEs when links change.
        let wire_dirty = WIRE_SYNC_DIRTY
            .with_borrow_mut(|d| d.extract_if(.., |(at, _)| *at == dim).collect::<Vec<_>>());
        if !wire_dirty.is_empty() {
            sync_all_connector_wire_tags(host, level, &dim);
        }

        // 1. Pull/push external FE via stock Sunrise ENERGY buffers and connector pull/inert modes.
        let tracked_energy: Vec<([i32; 3], MachineKind, u64)> = WORLDS.with_borrow(|worlds| {
            worlds
                .get(&dim)
                .map(|w| {
                    w.nodes
                        .iter()
                        .filter(|(_, n)| n.kind.has_energy_buffer())
                        .map(|(&p, n)| (p, n.kind, n.last_synced_fe))
                        .collect()
                })
                .unwrap_or_default()
        });
        let mut ext_deltas: Vec<([i32; 3], i64)> = Vec::new();
        for &(pos, kind, prev_synced) in &tracked_energy {
            if let Some(cap) = level.capability(host, &ENERGY, pos, None) {
                let current = cap.amount(host) as u64;
                if current != prev_synced {
                    ext_deltas.push((pos, current as i64 - prev_synced as i64));
                }
            }
            if kind == MachineKind::ElectricalConnector
                && let Some(state) = level.block_state(&*host, pos)
            {
                let (mode, facing) = {
                    let facts = host.block_states();
                    (
                        state
                            .property(&facts, "mode")
                            .ok()
                            .flatten()
                            .unwrap_or("inert")
                            .to_owned(),
                        state
                            .property(&facts, "facing")
                            .ok()
                            .flatten()
                            .unwrap_or("north")
                            .to_owned(),
                    )
                };
                if mode == "pull"
                    && let Some(dir) = create_kinetics::parse_direction(&facing)
                {
                    let off = dir_offset(engine_opposite(dir));
                    let adj = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
                    let is_cna = level
                        .block_state(&*host, adj)
                        .and_then(|s| s.block().id(&*host))
                        .and_then(MachineKind::from_block_id)
                        .is_some();
                    if !is_cna
                        && let Some(adj_cap) = level.capability(host, &ENERGY, adj, Some(dir))
                    {
                        let pulled = host
                            .transaction(|host, tx| adj_cap.extract(host, tx, 4_096))
                            .unwrap_or(0);
                        if pulled > 0 {
                            ext_deltas.push((pos, i64::from(pulled)));
                        }
                    }
                }
            }
        }

        // 2. Scan Generator Coils (5x5 ring perpendicular to axis), solar sky exposure, heat pump facing, motor redstone, and reactor containment.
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
            let axis = level
                .block_state(&*host, pos)
                .and_then(|s| {
                    let facts = host.block_states();
                    s.property(&facts, "axis").ok().flatten().map(str::to_owned)
                })
                .unwrap_or_else(|| "y".to_owned());
            let mag = scan_magnet_strength(&*host, level, pos, &axis);
            let rpm = create_kinetics::speed(&*host, level, pos)
                .unwrap_or(0.0)
                .abs();
            let impact = generator_total_impact(mag);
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

        // Gather live world flags for solar, heat pumps, motors, reactor rods, and reactor fuel acceptors.
        let node_list: Vec<([i32; 3], MachineKind)> = WORLDS.with_borrow(|worlds| {
            worlds
                .get(&dim)
                .map(|w| w.nodes.iter().map(|(&p, n)| (p, n.kind)).collect())
                .unwrap_or_default()
        });
        let mut solar_sky = Vec::new();
        let mut pump_dirs = Vec::new();
        let mut motor_redstone = Vec::new();
        let mut rod_containment = Vec::new();
        let mut fuel_inserted = Vec::new();
        for &(pos, kind) in &node_list {
            match kind {
                MachineKind::BasicSolarPlate | MachineKind::AdvancedSolarPlate => {
                    let above = [pos[0], pos[1] + 1, pos[2]];
                    let can_sky = level.can_see_sky(&*host, above) == Some(true)
                        && level.brightness(&*host, LightLayer::Sky, above).unwrap_or(0) > 0;
                    solar_sky.push((pos, can_sky));
                }
                MachineKind::HeatPump => {
                    let dir = level.block_state(&*host, pos).and_then(|s| {
                        let facts = host.block_states();
                        s.property(&facts, "facing")
                            .ok()
                            .flatten()
                            .and_then(create_kinetics::parse_direction)
                    });
                    pump_dirs.push((pos, dir));
                }
                MachineKind::BasicMotor
                | MachineKind::AdvancedMotor
                | MachineKind::ReinforcedMotor => {
                    motor_redstone.push((pos, level.has_neighbor_signal(&*host, pos)));
                }
                MachineKind::ReactorRod => {
                    let contained = [
                        [1, 0, 0],
                        [-1, 0, 0],
                        [0, 1, 0],
                        [0, -1, 0],
                        [0, 0, 1],
                        [0, 0, -1],
                    ]
                    .into_iter()
                    .all(|[dx, dy, dz]| {
                        let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                        level
                            .block_state(&*host, nb)
                            .and_then(|s| s.block().id(&*host))
                            .is_some_and(is_reactor_containment)
                    });
                    rod_containment.push((pos, contained));
                }
                MachineKind::ReactorFuelAcceptor => {
                    if let Some(cap) = level.capability(host, &ITEMS, pos, None)
                        && let Some(res) = cap.resource(host, 0)
                        && cap.amount(host, 0) > 0
                        && res.item().id(&*host) == Some("create_new_age:nuclear_fuel")
                        && host
                            .transaction(|host, tx| cap.extract_at(host, tx, 0, &res, 1))
                            .is_ok_and(|taken| taken == 1)
                    {
                        fuel_inserted.push(pos);
                    }
                }
                _ => {}
            }
        }

        // Daytime check for solar plates (0..12000 mod 24000).
        let day_time = level.day_time(&*host).unwrap_or(6000).rem_euclid(24_000);
        let is_day = (0..12_000).contains(&day_time);

        let (heater_updates, rod_updates, kinetic_updates, light_updates, meltdowns) =
            WORLDS.with_borrow_mut(|worlds| {
                let Some(w) = worlds.get_mut(&dim) else {
                    return (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
                };
                for (pos, delta) in ext_deltas {
                    if let Some(n) = w.nodes.get_mut(&pos) {
                        let cap = n.kind.energy_capacity() + n.extra_energy_cap;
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
                for (pos, sky) in solar_sky {
                    if let Some(n) = w.nodes.get_mut(&pos) {
                        n.sky_exposed = sky;
                    }
                }
                for (pos, dir) in pump_dirs {
                    if let Some(n) = w.nodes.get_mut(&pos) {
                        n.pump_dir = dir;
                    }
                }
                for (pos, disabled) in motor_redstone {
                    if let Some(n) = w.nodes.get_mut(&pos) {
                        n.redstone_disabled = disabled;
                    }
                }
                for (pos, contained) in rod_containment {
                    if let Some(n) = w.nodes.get_mut(&pos) {
                        n.contained = contained;
                    }
                }
                for pos in fuel_inserted {
                    if let Some(n) = w.nodes.get_mut(&pos) {
                        n.fuel_ticks = n.fuel_ticks.saturating_add(NUCLEAR_FUEL_TICKS);
                    }
                }
                w.tick(is_day)
            });

        // Energisers give a belt/depot charge back after ten ticks without the belt asking
        // (`EnergiserBehaviour.tick`), and forget the item.
        let expired = WORLDS.with_borrow_mut(|worlds| {
            let Some(w) = worlds.get_mut(&dim) else {
                return Vec::new();
            };
            let mut expired = Vec::new();
            for (&pos, node) in w.nodes.iter_mut() {
                if node.belt_needed == 0 {
                    continue;
                }
                if let Some(refund) = node.belt_idle_tick() {
                    let cap = node.kind.energy_capacity() + node.extra_energy_cap;
                    node.stored_fe = node.stored_fe.saturating_add(refund).min(cap);
                    expired.push(pos);
                }
            }
            expired
        });
        for pos in expired {
            if let Some(entity) = host.block_entity(level, pos) {
                let _ = entity.merge_data_quiet(
                    host,
                    Compound::from([
                        ("charged".into(), Tag::Long(0)),
                        ("needed".into(), Tag::Long(0)),
                        ("capacitorMode".into(), Tag::Byte(0)),
                    ]),
                );
                let _ = entity.sync(host);
            }
        }

        // Push excess FE out of inert Electrical Connectors into adjacent non-CNA ENERGY consumers.
        for &(pos, kind, _) in &tracked_energy {
            if kind != MachineKind::ElectricalConnector {
                continue;
            }
            let Some(state) = level.block_state(&*host, pos) else {
                continue;
            };
            let (mode, facing) = {
                let facts = host.block_states();
                (
                    state
                        .property(&facts, "mode")
                        .ok()
                        .flatten()
                        .unwrap_or("inert")
                        .to_owned(),
                    state
                        .property(&facts, "facing")
                        .ok()
                        .flatten()
                        .unwrap_or("north")
                        .to_owned(),
                )
            };
            if mode != "inert" {
                continue;
            }
            let avail = WORLDS.with_borrow(|w| {
                w.get(&dim)
                    .and_then(|world| world.nodes.get(&pos))
                    .map_or(0, |n| n.stored_fe)
            });
            if avail == 0 {
                continue;
            }
            if let Some(dir) = create_kinetics::parse_direction(&facing) {
                let off = dir_offset(engine_opposite(dir));
                let adj = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
                let is_cna = level
                    .block_state(&*host, adj)
                    .and_then(|s| s.block().id(&*host))
                    .and_then(MachineKind::from_block_id)
                    .is_some();
                if !is_cna
                    && let Some(adj_cap) = level.capability(host, &ENERGY, adj, Some(dir))
                {
                    let want = avail.min(8_192) as u32;
                    let pushed = host
                        .transaction(|host, tx| adj_cap.insert(host, tx, want))
                        .unwrap_or(0);
                    if pushed > 0 {
                        WORLDS.with_borrow_mut(|w| {
                            if let Some(n) = w.get_mut(&dim).and_then(|world| world.nodes.get_mut(&pos)) {
                                n.stored_fe = n.stored_fe.saturating_sub(u64::from(pushed));
                            }
                        });
                    }
                }
            }
        }

        // Energiser ITEMS automation: craft slot 0 -> slot 1 at speed-scaled FE/t (`4^tier * floor(|rpm| * 0.1)`).
        for &(pos, kind) in &node_list {
            if !kind.is_energiser() {
                continue;
            }
            let rpm = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
            let rate = kind.energiser_rate_at(rpm);
            if rate > 0 {
                tick_energiser_container(host, level, &dim, pos, rate);
            }
        }

        // Push updated FE back to stock Sunrise ENERGY buffers.
        let energy_sync: Vec<([i32; 3], u64)> = WORLDS.with_borrow_mut(|worlds| {
            worlds
                .get_mut(&dim)
                .map(|w| {
                    w.nodes
                        .iter_mut()
                        .filter(|(_, n)| n.kind.has_energy_buffer())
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
                let (ext_mult, extra_cap) = motor_extension_spec(&*host, level, pos);
                let motor_su = WORLDS.with_borrow_mut(|worlds| {
                    let w = worlds.get_mut(&dim)?;
                    let n = w.nodes.get_mut(&pos)?;
                    n.ext_mult = ext_mult;
                    n.extra_energy_cap = extra_cap;
                    n.kind.motor_spec().map(|(_, su)| su)
                });
                let cap = match motor_su {
                    Some(total_su) => motor_capacity_per_rpm(total_su, ext_mult, rpm),
                    None => 32.0,
                };
                let data = Compound::from([
                    ("Powered".into(), Tag::Byte(if running { 1 } else { 0 })),
                    ("TargetRpm".into(), Tag::Int(rpm)),
                    ("Cap".into(), Tag::Float(cap.to_bits())),
                ]);
                let _ = be.merge_data(host, data);
                let _ = create_kinetics::refresh(host, level, pos);
            }
        }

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
        for (pos, lvl) in light_updates {
            if let Some(st) = level.block_state(&*host, pos) {
                let lvl_s = lvl.to_string();
                let next = {
                    let facts = host.block_states();
                    st.with(&facts, "light_level", &lvl_s).ok()
                };
                if let Some(u) = next {
                    let _ = level.set_block(host, pos, u, flags);
                }
            }
        }
        for pos in meltdowns {
            if let Some(corium_key) = host.block_key("create_new_age:corium") {
                let corium_state = {
                    let facts = host.block_states();
                    facts.states_of(corium_key).and_then(|r| r.iter().next())
                };
                if let Some(cs) = corium_state {
                    let _ = level.set_block(host, pos, cs, flags);
                    level.play_sound(
                        host,
                        "minecraft:block.lava.extinguish",
                        center(pos),
                        SoundSource::Blocks,
                        1.0,
                        0.7,
                        None,
                    );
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
                            WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim.clone(), ppos)));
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
                                Text::translate(
                                    "create_new_age.sunrise.wire.linked",
                                    vec![Text::literal(ptier.max_transfer_fe().to_string())],
                                ),
                            );
                        }
                        Err(key) => {
                            let _ = player.action_bar(host, Text::translate(key, vec![]));
                        }
                    }
                }
                _ => {
                    PENDING_WIRE
                        .with_borrow_mut(|m| m.insert(click.player, (dim.clone(), click.pos, tier)));
                    let _ = player.action_bar(
                        host,
                        Text::translate("create_new_age.sunrise.wire.start", vec![]),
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
                            Text::translate(
                                "create_new_age.sunrise.energiser.crafted",
                                vec![
                                    Text::literal(tier.to_owned()),
                                    Text::literal(cost.to_string()),
                                    Text::literal(out_id),
                                ],
                            ),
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
                        Text::translate(
                            "create_new_age.sunrise.energiser.need_fe",
                            vec![
                                Text::literal(tier.to_owned()),
                                Text::literal(cost.to_string()),
                                Text::literal(stored.to_string()),
                            ],
                        ),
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
                    Text::translate(
                        "create_new_age.sunrise.energiser.status",
                        vec![
                            Text::literal(tier.to_owned()),
                            Text::literal(stored.to_string()),
                            Text::literal(cap.to_string()),
                        ],
                    ),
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
                Text::translate(
                    "create_new_age.sunrise.reactor.loaded",
                    vec![Text::literal((total_ticks / 20).to_string())],
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 4. Bare-hand inspection / speed adjustment on Generator Coil, Motors, Carbon Brushes, Heat nodes.
        if held_id.is_none() {
            if let Some(kind) = MachineKind::from_block_id(&block_id)
                && let Some((max_rpm, total_su)) = kind.motor_spec()
            {
                let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
                let (ext_mult, extra_cap) = motor_extension_spec(&*host, level, click.pos);
                let (rpm, running, stored) = WORLDS.with_borrow_mut(|worlds| {
                    let node = worlds.entry(dim.clone()).or_default().ensure(click.pos, kind);
                    node.ext_mult = ext_mult;
                    node.extra_energy_cap = extra_cap;
                    let delta = if sneaking { -16 } else { 16 };
                    node.target_rpm = (node.target_rpm + delta).clamp(-max_rpm, max_rpm);
                    (node.target_rpm, node.running, node.stored_fe)
                });
                let cap = motor_capacity_per_rpm(total_su, ext_mult, rpm);
                if let Some(be) = host.block_entity(level, click.pos) {
                    let data = Compound::from([
                        ("Powered".into(), Tag::Byte(if running { 1 } else { 0 })),
                        ("TargetRpm".into(), Tag::Int(rpm)),
                        ("Cap".into(), Tag::Float(cap.to_bits())),
                    ]);
                    let _ = be.merge_data(host, data);
                    let _ = create_kinetics::refresh(host, level, click.pos);
                }
                let state_key = if running {
                    "create_new_age.sunrise.motor.running"
                } else {
                    "create_new_age.sunrise.motor.needs_fe"
                };
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        state_key,
                        vec![Text::literal(rpm.to_string()), Text::literal(stored.to_string())],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if matches!(
                block_id.as_str(),
                "create_new_age:generator_coil" | "create_new_age:carbon_brushes"
            ) {
                let axis = {
                    let facts = host.block_states();
                    if let Ok(Some(ax)) = state.property(&facts, "axis") {
                        ax.to_owned()
                    } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                        match facing {
                            "east" | "west" => "x",
                            "up" | "down" => "y",
                            _ => "z",
                        }
                        .to_owned()
                    } else {
                        "y".to_owned()
                    }
                };
                let mag = scan_magnet_strength(&*host, level, click.pos, &axis);
                let rpm = create_kinetics::speed(&*host, level, click.pos)
                    .unwrap_or(0.0)
                    .abs();
                let fe = generator_fe_per_tick(mag, rpm);
                let stored = WORLDS.with_borrow(|worlds| {
                    worlds
                        .get(&dim)
                        .and_then(|w| w.nodes.get(&click.pos))
                        .map_or(0, |n| n.stored_fe)
                });
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "create_new_age.sunrise.generator.status",
                        vec![
                            Text::literal(fe.to_string()),
                            Text::literal(format!("{rpm:.0}")),
                            Text::literal(mag.to_string()),
                            Text::literal(stored.to_string()),
                        ],
                    ),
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
                    Text::translate(
                        "create_new_age.sunrise.heat.status",
                        vec![
                            Text::literal(heat.to_string()),
                            Text::literal(engine::MAX_HEAT.to_string()),
                            Text::literal(engine::heater_blaze_state(heat).to_owned()),
                        ],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 5. Street Light target brightness cycling on bare-hand click (lit only when FE-powered).
        if block_id == "create_new_age:street_light" && held_id.is_none() {
            let (desired, has_fe) = WORLDS.with_borrow_mut(|worlds| {
                let n = worlds
                    .entry(dim.clone())
                    .or_default()
                    .ensure(click.pos, MachineKind::StreetLight);
                n.desired_light = match n.desired_light {
                    0 => 5,
                    5 => 10,
                    10 => 15,
                    _ => 0,
                };
                (n.desired_light, n.stored_fe >= 1)
            });
            let active_level = if has_fe { desired } else { 0 };
            let next_state = {
                let facts = host.block_states();
                state.with(&facts, "light_level", &active_level.to_string()).ok()
            };
            if let Some(ns) = next_state {
                let _ = level.set_block(host, click.pos, ns, flags);
            }
            level.play_sound(
                host,
                "minecraft:block.lever.click",
                center(click.pos),
                SoundSource::Blocks,
                0.6,
                1.2,
                None,
            );
            let _ = player.action_bar(
                host,
                Text::translate(
                    if has_fe {
                        "create_new_age.sunrise.street_light.level"
                    } else {
                        "create_new_age.sunrise.street_light.unpowered"
                    },
                    vec![Text::literal(desired.to_string())],
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 6. Wrench rotates facing/axis or toggles electrical connector mode (`inert` <-> `pull`).
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if block_id == "create_new_age:electrical_connector"
                    && let Ok(Some(mode)) = state.property(&facts, "mode")
                {
                    let next = if mode == "pull" { "inert" } else { "pull" };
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
                let _ = create_kinetics::refresh(host, level, click.pos);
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

fn tick_energiser_container(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    rate: u64,
) {
    let Some(cap) = level.capability(host, &ITEMS, pos, None) else {
        return;
    };
    let Some(in_res) = cap.resource(host, 0) else {
        ENERGISER_PROGRESS.with_borrow_mut(|m| {
            m.remove(&(dim.to_owned(), pos));
        });
        return;
    };
    if cap.amount(host, 0) == 0 {
        return;
    }
    let Some(in_id) = in_res.item().id(&*host).map(str::to_owned) else {
        return;
    };
    let Some((out_id, cost_fe)) = lookup_energising(&in_id) else {
        return;
    };
    let Some(out_stack) = make_stack(host, &out_id, 1) else {
        return;
    };
    let out_res = ItemResource::of(&out_stack);
    let out_amt = cap.amount(host, 1);
    let out_ok = out_amt == 0
        || (cap.resource(host, 1).as_ref() == Some(&out_res) && out_amt < cap.capacity(host, 1, Some(&out_res)));
    if !out_ok {
        return;
    }

    let cur_prog = ENERGISER_PROGRESS.with_borrow(|m| m.get(&(dim.to_owned(), pos)).copied().unwrap_or(0));
    let need = cost_fe.saturating_sub(cur_prog).min(rate);
    let paid = WORLDS.with_borrow_mut(|worlds| {
        let Some(w) = worlds.get_mut(dim) else {
            return 0;
        };
        if let Some(n) = w.nodes.get_mut(&pos) {
            let take = n.stored_fe.min(need);
            n.stored_fe -= take;
            take
        } else {
            0
        }
    });
    if paid == 0 {
        return;
    }
    let next_prog = cur_prog + paid;
    if next_prog >= cost_fe {
        let done = host.transaction(|host, tx| -> Result<(), ()> {
            let taken = cap.extract_at(host, tx, 0, &in_res, 1).map_err(|_| ())?;
            let ins = cap.insert_at(host, tx, 1, &out_res, 1).map_err(|_| ())?;
            if taken == 1 && ins == 1 {
                Ok(())
            } else {
                Err(())
            }
        });
        if done.is_ok() {
            ENERGISER_PROGRESS.with_borrow_mut(|m| {
                m.remove(&(dim.to_owned(), pos));
            });
            level.play_sound(
                host,
                "minecraft:entity.lightning_bolt.impact",
                center(pos),
                SoundSource::Blocks,
                0.35,
                1.5,
                None,
            );
        } else {
            ENERGISER_PROGRESS.with_borrow_mut(|m| {
                m.insert((dim.to_owned(), pos), cost_fe);
            });
        }
    } else {
        ENERGISER_PROGRESS.with_borrow_mut(|m| {
            m.insert((dim.to_owned(), pos), next_prog);
        });
    }
}

fn sync_neighbor_connections(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    flags: BlockUpdateFlags,
) {
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let Some(bid) = state.block().id(&*host).map(str::to_owned) else {
        return;
    };
    let is_pipe = matches!(
        bid.as_str(),
        "create_new_age:heat_pipe" | "create_new_age:heat_pump"
    );
    let is_post = bid == "create_new_age:lamp_post";
    if !is_pipe && !is_post {
        return;
    }
    let dirs = [
        ("down", [0, -1, 0]),
        ("up", [0, 1, 0]),
        ("north", [0, 0, -1]),
        ("south", [0, 0, 1]),
        ("west", [-1, 0, 0]),
        ("east", [1, 0, 0]),
    ];
    let mut targets = Vec::new();
    for (prop, [dx, dy, dz]) in dirs {
        let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        let nb_id = level.block_state(&*host, nb).and_then(|s| s.block().id(&*host));
        let conn = if is_pipe {
            nb_id.and_then(MachineKind::from_block_id).is_some_and(|k| k.is_heat_node())
        } else {
            matches!(
                nb_id,
                Some(
                    "create_new_age:lamp_post"
                        | "create_new_age:street_light"
                        | "create_new_age:electrical_connector"
                )
            )
        };
        let prop_name = if is_post && prop == "down" {
            "bottom"
        } else if is_post && prop == "up" {
            "top"
        } else {
            prop
        };
        targets.push((prop_name, if conn { "true" } else { "false" }));
    }
    let next_state = {
        let facts = host.block_states();
        let mut s = state;
        let mut changed = false;
        for (p, want) in targets {
            if s.property(&facts, p).ok().flatten() != Some(want)
                && let Ok(u) = s.with(&facts, p, want)
            {
                s = u;
                changed = true;
            }
        }
        changed.then_some(s)
    };
    if let Some(ns) = next_state {
        let _ = level.set_block(host, pos, ns, flags);
    }
}

fn sync_all_connector_wire_tags(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let by_conn: Vec<([i32; 3], Vec<Tag>)> = WORLDS.with_borrow(|worlds| {
        let Some(w) = worlds.get(dim) else {
            return Vec::new();
        };
        let mut map: HashMap<[i32; 3], Vec<Tag>> = HashMap::new();
        for (&p, n) in &w.nodes {
            if n.kind == MachineKind::ElectricalConnector {
                map.entry(p).or_default();
            }
        }
        for l in &w.links {
            let mut c = Compound::new();
            c.insert("dx".into(), Tag::Int(l.b[0] - l.a[0]));
            c.insert("dy".into(), Tag::Int(l.b[1] - l.a[1]));
            c.insert("dz".into(), Tag::Int(l.b[2] - l.a[2]));
            c.insert("block".into(), Tag::String(l.tier.wire_block_id().into()));
            map.entry(l.a).or_default().push(Tag::Compound(c));
        }
        map.into_iter().collect()
    });
    for (pos, tags) in by_conn {
        if let Some(be) = host.block_entity(level, pos) {
            let _ = be.merge_data(host, Compound::from([("WireLinks".into(), Tag::List(tags))]));
            let _ = level.send_block_updated(host, pos);
        }
    }
}

fn scan_magnet_strength(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], axis: &str) -> u32 {
    let mut total = 0u32;
    for [dx, dy, dz] in coil_magnet_ring_offsets(axis) {
        let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(bid) = level
            .block_state(host, p)
            .and_then(|s| s.block().id(host))
        {
            total += magnet_strength(bid);
        }
    }
    total
}

fn engine_opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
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
                if n.kind == MachineKind::StreetLight {
                    saved::put(&mut c, "DesiredLight", Tag::Int(i32::from(n.desired_light)));
                }
                if n.belt_needed > 0 {
                    saved::put(
                        &mut c,
                        "BeltCharged",
                        Tag::Long(n.belt_charged.min(i64::MAX as u64) as i64),
                    );
                    saved::put(
                        &mut c,
                        "BeltNeeded",
                        Tag::Long(n.belt_needed.min(i64::MAX as u64) as i64),
                    );
                    saved::put(&mut c, "BeltSince", Tag::Int(n.belt_since_update as i32));
                    saved::put(
                        &mut c,
                        "BeltCapacitor",
                        Tag::Byte(if n.belt_capacitor { 1 } else { 0 }),
                    );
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
                let node = worlds.entry(dim.clone()).or_default().ensure(pos, kind);
                node.stored_fe = saved::long(c, "Fe").max(0) as u64;
                node.last_synced_fe = node.stored_fe;
                node.heat = saved::int(c, "Heat").max(0) as u32;
                node.fuel_ticks = saved::int(c, "Fuel").max(0) as u32;
                if kind.is_motor() {
                    if c.contains_key(&"TargetRpm".into()) {
                        node.target_rpm = saved::int(c, "TargetRpm");
                    }
                    EXT_CHANGES.with_borrow_mut(|v| v.push((dim.clone(), pos)));
                }
                if kind == MachineKind::StreetLight && c.contains_key(&"DesiredLight".into()) {
                    node.desired_light = saved::int(c, "DesiredLight").clamp(0, 15) as u8;
                }
                node.belt_charged = saved::long(c, "BeltCharged").max(0) as u64;
                node.belt_needed = saved::long(c, "BeltNeeded").max(0) as u64;
                node.belt_since_update = saved::int(c, "BeltSince").max(0) as u32;
                node.belt_capacitor = matches!(
                    c.get(&"BeltCapacitor".into()),
                    Some(Tag::Byte(b)) if *b != 0
                );
            }
        }
        for c in saved::entries(data, "Links") {
            if let (Some((dim, a)), Some(b), Some(tier)) = (
                saved::place(c),
                saved::position(c, "To"),
                saved::text(c, "Wire").and_then(|s| WireTier::from_item(&s)),
            ) {
                if worlds.entry(dim.clone()).or_default().connect(a, b, tier).is_ok() {
                    WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim, a)));
                }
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

/// `(stress_multiplier, extra_energy_capacity)` from a motor extension directly behind `pos`
/// facing the same direction (`MotorBlockEntity.tick`).
fn motor_extension_spec(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> (f32, u64) {
    let facts = host.block_states();
    let Some(motor_dir) = level
        .block_state(host, pos)
        .and_then(|s| s.property(&facts, "facing").ok().flatten())
        .and_then(create_kinetics::parse_direction)
    else {
        return (1.0, 0);
    };
    let off = dir_offset(engine_opposite(motor_dir));
    let nb = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
    let Some(ext_state) = level.block_state(host, nb) else {
        return (1.0, 0);
    };
    let ext_dir = ext_state
        .property(&facts, "facing")
        .ok()
        .flatten()
        .and_then(create_kinetics::parse_direction);
    if ext_dir != Some(motor_dir) {
        return (1.0, 0);
    }
    match ext_state.block().id(host) {
        Some("create_new_age:basic_motor_extension") => (2.0, 64_000),
        Some("create_new_age:advanced_motor_extension") => (8.0, 256_000),
        _ => (1.0, 0),
    }
}
