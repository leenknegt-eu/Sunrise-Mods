//! Create: New Age native mod for Sunrise, compatible with `create-sunrise`.

mod belt;
mod blocks;
mod create_kinetics;
mod engine;
mod goggles;
mod heat;
mod held;
mod machines;
mod old_blocks;
mod placement;
mod power;
mod saved;

use engine::{CNA_RECIPE_TYPE, MachineKind, WireTier, catenary_segments};
use mod_api::{
    self, BlockChangedEvent, BlockEntityPart, BlockEntityRenderBoundingBoxEvent,
    BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, BlockUpdateFlags, ChunkLoadEvent,
    ClientHost, Compound, Direction, Flow, Hand, Hooks, HostBlockStates, HostSide,
    InteractionResult, ItemPart, ItemStack, LevelHost, LevelRef, LevelTickPostEvent, ModContainer,
    ModEnergyBuffer, PlayerRef, Registrar, RegistrationContext, ReloadContext,
    RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag, TagsUpdateCause,
    TagsUpdatedEvent, Text, UseItemEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// The blocks that hold energy, and whether other mods may put it in and take it out.
const ENERGY_BLOCKS: [(MachineKind, bool, bool); 9] = [
    (MachineKind::CarbonBrushes, false, true),
    (MachineKind::ElectricalConnector, true, false),
    (MachineKind::BasicEnergiser, true, true),
    (MachineKind::AdvancedEnergiser, true, true),
    (MachineKind::ReinforcedEnergiser, true, true),
    (MachineKind::BasicMotor, true, false),
    (MachineKind::AdvancedMotor, true, false),
    (MachineKind::ReinforcedMotor, true, false),
    (MachineKind::StreetLight, true, false),
];

#[cfg(not(test))]
const ENERGISERS: [&str; 3] = [
    "create_new_age:basic_energiser",
    "create_new_age:advanced_energiser",
    "create_new_age:reinforced_energiser",
];

const STREET_LIGHT: &str = "create_new_age:street_light";

const PURE_KINETIC_BLOCKS: [&str; 2] =
    ["create_new_age:generator_coil", "create_new_age:stirling_engine"];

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

const WIRES: [WireTier; 4] = [
    WireTier::Copper,
    WireTier::OverchargedIron,
    WireTier::OverchargedGolden,
    WireTier::OverchargedDiamond,
];

thread_local! {
    /// The connector each player's wire is bound to.
    static PENDING_WIRE: RefCell<HashMap<u128, (String, [i32; 3], WireTier)>> = RefCell::new(HashMap::new());
    static ENERGISING: RefCell<Vec<(String, String, u64)>> = const { RefCell::new(Vec::new()) };
    /// Working rods a player broke.
    static BROKEN_RODS: RefCell<Vec<(String, [i32; 3])>> = const { RefCell::new(Vec::new()) };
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

/// Draws the machines, and sends their clients what is drawn and shown of them.
struct MachinePart;

#[mod_api::sunrise_part]
impl BlockPart for MachinePart {}

/// Where a wire hangs from its block: a street light's from its foot (`getConnectionPoint`).
fn wire_point(low: bool) -> [f32; 3] {
    [0.5, if low { 1.0 / 16.0 } else { 0.5 }, 0.5]
}

fn wires_of(data: &Compound) -> &[Tag] {
    match data.get(&machines::WIRE_LINKS.into()) {
        Some(Tag::List(wires)) => wires,
        _ => &[],
    }
}

fn draw_wires(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) -> bool {
    let data = event.entity.nbt();
    let from = wire_point(event.block == STREET_LIGHT);
    let draw = &mut *event.draw;
    let mut drew = false;
    for wire in wires_of(data) {
        let Tag::Compound(wire) = wire else {
            continue;
        };
        let way = ["dx", "dy", "dz"].map(|k| match wire.get(&k.into()) {
            Some(Tag::Int(v)) => *v as f32,
            _ => 0.0,
        });
        let low = matches!(wire.get(&"low".into()), Some(Tag::Byte(b)) if *b != 0);
        let point = wire_point(low);
        let to = std::array::from_fn(|i| way[i] + point[i]);
        let block = match wire.get(&"block".into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => WireTier::Copper.wire_block_id().to_owned(),
        };
        let texture = host
            .block_state_id(&block)
            .and_then(|sid| host.block_sprites(&[sid]).pop().flatten())
            .and_then(|sprites| {
                sprites.sides.iter().flat_map(|f| f.iter()).next().map(|f| f.texture.clone())
            });
        let Some(texture) = texture else {
            continue;
        };
        let half = 0.045_f32;
        for (p, q) in catenary_segments(from, to, 8) {
            let (vx, vz) = (q[0] - p[0], q[2] - p[2]);
            let len = vx.hypot(vz).max(1e-4);
            let (px, pz) = (-vz / len * half, vx / len * half);
            let flat = [
                [p[0] - px, p[1], p[2] - pz],
                [p[0] + px, p[1], p[2] + pz],
                [q[0] + px, q[1], q[2] + pz],
                [q[0] - px, q[1], q[2] - pz],
            ];
            let upright = [
                [p[0], p[1] - half, p[2]],
                [p[0], p[1] + half, p[2]],
                [q[0], q[1] + half, q[2]],
                [q[0], q[1] - half, q[2]],
            ];
            for corners in [flat, upright] {
                draw.quad(&texture, corners, [0.0, 0.0, 16.0, 16.0], 0xFF_FFFF);
            }
            drew = true;
        }
    }
    drew
}

#[mod_api::sunrise_part]
impl BlockEntityPart for MachinePart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        // A kinetic machine's speed keys (Create's) ride in this tag, which the game sends in place
        // of Create's.
        let data = event.entity.nbt();
        let own = goggles::KEYS
            .into_iter()
            .chain([machines::WIRE_LINKS])
            .filter_map(|key| Some((key.into(), data.get(&key.into())?.clone())))
            .collect();
        Some(create_kinetics::with_synced_keys(data, own))
    }

    fn block_entity_render_bounding_box(
        &self,
        _host: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        if !wires_of(event.entity.nbt()).is_empty() {
            *event.bounds = [-17.0, -17.0, -17.0, 17.0, 17.0, 17.0];
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        if matches!(event.block, "create_new_age:electrical_connector" | STREET_LIGHT) {
            if draw_wires(host, event) {
                event.draw.keep();
            }
        } else if draw_kinetic(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }
}

/// The wires: used sneaking on nothing, one forgets the connector it is bound to
/// (`ElectricWireItem.use`).
struct WirePart;

#[mod_api::sunrise_part]
impl ItemPart for WirePart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        let bound = PENDING_WIRE.with_borrow(|m| m.contains_key(&event.player));
        if !bound || player.entity().is_shift_key_down(&*host) != Some(true) {
            return None;
        }
        PENDING_WIRE.with_borrow_mut(|m| m.remove(&event.player));
        say(host, player, "create_new_age.sunrise.wire.unbound", Vec::new());
        if let Some(level) = player.level(&*host)
            && let Some(at) = player.entity().block_position(&*host)
        {
            machines::play(host, level, "minecraft:item.lead.untied", at);
        }
        Some(InteractionResult::Success)
    }
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, key: &str, args: Vec<Text>) {
    let _ = player.action_bar(host, Text::translate(key, args));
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
        blocks::register(r);
        placement::register(r);
        saved::register(r, "create_new_age:machines");
        r.register_recipe_type(CNA_RECIPE_TYPE);
        r.register_raw_recipe_serializer(CNA_RECIPE_TYPE, CNA_RECIPE_TYPE);

        for (kind, takes, gives) in ENERGY_BLOCKS {
            let key = r.block_key(kind.block_id());
            let capacity = kind.energy_capacity() as i32;
            r.block_energy(
                &key,
                ModEnergyBuffer {
                    capacity,
                    max_insert: if takes { capacity } else { 0 },
                    max_extract: if gives { capacity } else { 0 },
                    insert_faces: [takes; 6],
                    extract_faces: [gives; 6],
                },
            );
        }
        belt::register();
        let acceptor = r.block_key(blocks::ACCEPTOR);
        r.block_container(
            &acceptor,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: Vec::new(),
                insert_rules: Vec::new(),
                menu: None,
            },
        );
        for wire in WIRES {
            let item = r.item_key(wire.item_id());
            r.item_part(item, WirePart);
        }

        // Create gives a block a kinetic part or a value box, never both, nor to blocks sharing a
        // block entity type: those with a value box have their own.
        let energy_ids: Vec<&str> = ENERGY_BLOCKS
            .iter()
            .map(|(kind, ..)| kind.block_id())
            .filter(|id| *id != STREET_LIGHT)
            .collect();
        let energy_be = r.block_entity_type("energy_machine").blocks(&energy_ids).build();
        let kinetic_be = r.block_entity_type("kinetic_machine").blocks(&PURE_KINETIC_BLOCKS).build();
        let heat_be =
            r.block_entity_type("heat_reactor_machine").blocks(&HEAT_AND_REACTOR_BLOCKS).build();
        let light_be = r.block_entity_type("street_light").blocks(&[STREET_LIGHT]).build();
        let extension_be = r.block_entity_type("motor_extension").blocks(&blocks::EXTENSIONS).build();
        for kind in [&energy_be, &kinetic_be, &heat_be, &light_be] {
            if let Err(e) = r.block_entity_part(kind, MachinePart) {
                log::error!("the machines' draw was refused: {e:?}");
            }
        }
        #[cfg(test)]
        let _ = extension_be;
        #[cfg(not(test))]
        with_create(r, &light_be, &extension_be);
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
        saved::open(host, event.dimension, machines::read_state);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut mod_api::WorldSavedEvent) {
        saved::save(host, machines::write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        old_blocks::forget();
        machines::forget();
        PENDING_WIRE.with_borrow_mut(HashMap::clear);
        BROKEN_RODS.with_borrow_mut(Vec::clear);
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

    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        old_blocks::chunk_loaded(event);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        if old_blocks::placing([event.pos.x, event.pos.y, event.pos.z]) {
            return;
        }
        let kind = |state| level.state_block(state).and_then(MachineKind::from_block_id);
        let (old, new) = (kind(event.old), kind(event.new));
        if old != new {
            // A contraption picks its blocks up and puts them down as a piston moves them.
            let carried = event.flags.contains(BlockUpdateFlags::MOVE_BY_PISTON);
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            machines::changed(event.dimension.key().id(), pos, old, new, carried);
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
        for chunk in old_blocks::loaded(&dim) {
            machines::upgrade_chunk(host, level, &dim, chunk);
        }
        let broken = BROKEN_RODS.with_borrow_mut(|b| machines::of_dim(b, &dim, |e| &e.0));
        machines::tick(host, level, &dim, broken.into_iter().map(|(_, pos)| pos).collect());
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
        let pos = click.pos;
        let (Some(level), Some(player)) = (host.level(&dim), host.player(click.player)) else {
            return Flow::Continue;
        };
        let Some(block) = level
            .block_state(&*host, pos)
            .and_then(|state| state.block().id(&*host))
            .filter(|id| id.starts_with("create_new_age:"))
            .map(str::to_owned)
        else {
            return Flow::Continue;
        };
        let kind = MachineKind::from_block_id(&block);
        if let Some(kind) = kind {
            machines::with_world(&dim, |w| {
                w.ensure(pos, kind);
            });
        }
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let done = match (kind, click.stack) {
            (Some(kind), None) if kind.is_motor() => {
                turn_motor(host, level, &dim, pos, player, if sneaking { -16 } else { 16 })
            }
            (_, None) => false,
            (kind, Some(stack)) => {
                let wire = stack.item().id(&*host).and_then(WireTier::from_item);
                if let Some(tier) = wire {
                    kind.is_some_and(MachineKind::is_wired)
                        && use_wire(host, level, &dim, pos, (click.player, player), click.hand, tier)
                } else {
                    is_wrench(&*host, stack)
                        && player.may_build(&*host) == Some(true)
                        && use_wrench(host, level, &dim, pos, player, stack, &block, click.hit.face, sneaking)
                }
            }
        };
        if !done {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}

/// Create's value box can't be on a kinetic block of another mod, so an empty hand sets a motor.
fn turn_motor(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
    by: i32,
) -> bool {
    let Some((rpm, runs, stored)) = machines::turn_motor(host, level, dim, pos, by) else {
        return false;
    };
    let key = if runs {
        "create_new_age.sunrise.motor.running"
    } else {
        "create_new_age.sunrise.motor.idle"
    };
    let figures = vec![Text::literal(rpm.to_string()), Text::literal(goggles::long(stored as i64))];
    say(host, player, key, figures);
    true
}

/// `ElectricWireItem.useOn`: the first connector binds the wire, the next one joins the two.
fn use_wire(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    (id, player): (u128, PlayerRef),
    hand: Hand,
    tier: WireTier,
) -> bool {
    let bound = PENDING_WIRE.with_borrow_mut(|m| m.remove(&id)).filter(|(at, from, with)| {
        // Upstream keeps it in the item: another wire is not bound.
        at == dim && *with == tier && machines::with_world(dim, |w| w.nodes.contains_key(from))
    });
    let Some((_, from, _)) = bound else {
        PENDING_WIRE.with_borrow_mut(|m| m.insert(id, (dim.to_owned(), pos, tier)));
        machines::play(host, level, "minecraft:item.lead.tied", pos);
        say(host, player, "create_new_age.sunrise.wire.start", Vec::new());
        return true;
    };
    match machines::with_world(dim, |w| w.connect(from, pos, tier)) {
        Ok(()) => {
            if !held::use_one(host, player, hand) {
                machines::with_world(dim, |w| w.links.pop());
                return false;
            }
            machines::wires_changed(dim);
            machines::play(host, level, "minecraft:item.lead.tied", pos);
            let fe = Text::literal(tier.max_transfer_fe().to_string());
            say(host, player, "create_new_age.sunrise.wire.linked", vec![fe]);
        }
        Err(key) => {
            if key == engine::TOO_FAR {
                // The wire stays bound to where it was.
                PENDING_WIRE.with_borrow_mut(|m| m.insert(id, (dim.to_owned(), from, tier)));
            }
            say(host, player, key, Vec::new());
        }
    }
    true
}

/// What a wrench does (`IWrenchable`); false when it does nothing.
#[expect(clippy::too_many_arguments)]
fn use_wrench(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    player: PlayerRef,
    wrench: &ItemStack,
    block: &str,
    face: [i32; 3],
    sneaking: bool,
) -> bool {
    let property = |name: &str| {
        let facts = host.block_states();
        let state = level.block_state(&*host, pos)?;
        state.property(&facts, name).ok().flatten().map(str::to_owned)
    };
    if sneaking {
        // A working rod can't be taken.
        if !blocks::wrenches(block) || property("lit").as_deref() == Some("true") {
            return false;
        }
        pick_up(host, level, player, pos, wrench);
        return true;
    }
    if MachineKind::from_block_id(block).is_some_and(MachineKind::is_motor) {
        let Some(wants) = machines::flip_motor(host, level, dim, pos) else {
            return false;
        };
        let key = if wants {
            "create_new_age.sunrise.motor.with_signal"
        } else {
            "create_new_age.sunrise.motor.without_signal"
        };
        say(host, player, key, Vec::new());
        return true;
    }
    let Some(face) = engine::DIRECTIONS.into_iter().find(|d| engine::dir_offset(*d) == face) else {
        return false;
    };
    let post = |dir: Direction| machines::is_post(&*host, level, engine::offset(pos, dir));
    let Some((name, value)) = blocks::wrenched(block, property, face, post) else {
        return false;
    };
    machines::set_property(host, level, pos, name, value);
    let _ = create_kinetics::refresh(host, level, pos);
    machines::play(host, level, "create:wrench_rotate", pos);
    true
}

/// The block's drops go to the player, or nowhere in creative, and the block goes. Create's own
/// handling only does that for its blocks and those in `create:wrench_pickup`, which another mod's
/// data can't add to.
fn pick_up(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: [i32; 3],
    wrench: &ItemStack,
) {
    if player.is_creative(&*host) != Some(true) {
        let drops = level.block_drops(host, pos, Some(wrench), Some(player.entity()));
        for drop in drops.ok().flatten().unwrap_or_default() {
            let _ = player.give_stack(host, drop);
        }
    }
    let _ = level.destroy_block(host, pos, false, None, None, false);
    let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) * 0.5 + 0.5;
    for sound in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
        level.play_sound(host, sound, center(pos), SoundSource::Blocks, 0.25, 0.75 * pitch, None);
    }
}

#[cfg(not(test))]
fn is_wrench(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(_host: &dyn mod_api::Host, _stack: &ItemStack) -> bool {
    false
}

/// The value boxes, the heater under a boiler and the goggle lines.
#[cfg(not(test))]
fn with_create(
    r: &mut dyn Registrar,
    light: &mod_api::BlockEntityTypeKey,
    extension: &mod_api::BlockEntityTypeKey,
) {
    use create::api::settings::{ScrollValueSpec, ValueBoxPlacement, register_scroll_value};

    let sides = ValueBoxPlacement::centred()
        .with_south_offset([0.5, 9.0 / 16.0, 12.5 / 16.0])
        .with_side_active(|side, _| engine::axis_of(side) != 1);
    let level = ScrollValueSpec::new("Light Level", 0, 15, 15, 1)
        .with_milestone(5)
        .with_requires_wrench(true)
        .with_placement(sides);
    if let Err(e) = register_scroll_value(r, STREET_LIGHT, light, level) {
        log::error!("the street light's setting was refused: {e}");
    }

    // Upstream's advanced one steps by 8 from 1, and so can't be set back to 100%.
    for (block, most, step) in [(0, 1), (1, 4)].map(|(i, step)| (blocks::EXTENSIONS[i], blocks::MOST_STRESS[i], step)) {
        let around = ValueBoxPlacement::centred()
            .with_south_offset([0.5, 0.5, 13.5 / 16.0])
            .with_side_active(|side, q| {
                let facing = q
                    .properties
                    .iter()
                    .find(|(name, _)| *name == "facing")
                    .and_then(|(_, value)| create_kinetics::parse_direction(value));
                facing.is_none_or(|f| {
                    engine::axis_of(f) != engine::axis_of(side)
                        && (engine::axis_of(f) == 1 || side != Direction::Down)
                })
            });
        let stress = ScrollValueSpec::new("Stress Capacity Multiplier", step, most, 100, step)
            .with_milestone(100 / step)
            .with_formatter(|percent| format!("{percent}%"))
            .with_clipboard_key("Stress Multiplier")
            .with_placement(around);
        if let Err(e) = register_scroll_value(r, block, extension, stress) {
            log::error!("{block}'s setting was refused: {e}");
        }
    }

    // `HeatLevel.ordinal() - 1`: a seething heater is hotter than any burner.
    if let Err(e) = create::api::boiler::register_heater("create_new_age:heater", |q| {
        match q.property("blaze") {
            Some("smouldering") => 0.0,
            Some("fading") => 1.0,
            Some("kindled") => 2.0,
            Some("seething") => 3.0,
            _ => -1.0,
        }
    }) {
        log::error!("the heater was refused under boilers: {e}");
    }
    goggles::register();
}

#[cfg(not(test))]
fn lookup_energising(item_id: &str) -> Option<(String, u64)> {
    let from_dp = ENERGISING.with_borrow(|list| {
        list.iter()
            .find(|(i, _, _)| i == item_id)
            .map(|(_, o, e)| (o.clone(), *e))
    });
    from_dp.or_else(|| engine::builtin_energising(item_id).map(|(o, e)| (o.to_owned(), e)))
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

#[cfg(not(test))]
fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = mod_api::Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_new_age", Box::new(super::CreateNewAge))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
