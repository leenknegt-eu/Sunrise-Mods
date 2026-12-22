//! Create Crafts & Additions native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers `createaddition:rolling`, `createaddition:charging`, and `createaddition:liquid_burning`
//! recipe types, simulates electrical networks across connectors/wires/accumulators/alternators/
//! electric & servo motors/electric pumps/Tesla coils/light connectors/redstone relays, and
//! implements rolling mill processing, Tesla coil charging, diamond grit sandpaper, and wrench
//! adjustments. What Create asks of these blocks goes through `create::api`.

mod accumulator;
mod burner;
mod burner_draw;
mod connector;
mod create_kinetics;
mod engine;
mod figures;
mod held;
mod old_blocks;
mod placement;
mod rolling_mill;
mod saved;
mod tesla;

use engine::{
    ConnectorMode, EnergyGrid, Foreign, NodeKind, WireKind, alternator_fe_from_rpm,
    beam_segment_quads, catenary_segments, liquid_burner_fuel, next_connector_mode,
    rotate_facing_around_face, rotate_horizontal, rotate_servo_orientation, should_draw_wire_link,
    sync_external_delta,
};
use mod_api::{
    self, BlockChangedEvent, BlockEntityDrawContext, BlockEntityPart,
    BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, ChunkLoadEvent, ClientHost,
    Compound,
    Direction, ENERGY, EnergyHandler, EntityInsideEvent, FLUIDS, Flow, FluidKey, Hand, Hooks,
    HostBlockStates, HostSide, HostTransaction, Identifier, InteractionResult, ItemPart, ItemStack,
    LevelHost, LevelRandomHost, LevelRef, LevelTickPostEvent, LevelWriteHost, ModEnergyBuffer,
    NeighborChangedEvent, OnPlaceEvent, Registrar, RegistrationContext,
    ReloadContext, ResourceHandler, RightClickBlockEvent, ServerHost, ServerStoppedEvent,
    SoundSource, Tag, TagMembers, TagsUpdateCause, TagsUpdatedEvent, Text, UseItemEvent,
    UseOnEvent,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

const RECIPE_TYPES: [&str; 3] = [
    "createaddition:rolling",
    "createaddition:charging",
    "createaddition:liquid_burning",
];

#[derive(Clone)]
struct ChargingRecipeEntry {
    inputs: HashSet<String>,
    output: ItemStack,
    energy_fe: u64,
    max_rate: u64,
}

#[derive(Clone)]
struct LiquidFuelEntry {
    fluid_keys: Vec<FluidKey>,
    burn_time: u32,
    superheated: bool,
}

#[derive(Default)]
struct LoadedRecipes {
    charging: Vec<ChargingRecipeEntry>,
    liquid_burning: Vec<LiquidFuelEntry>,
    polishing: Vec<(HashSet<String>, ItemStack)>,
}

thread_local! {
    static GRIDS: RefCell<HashMap<String, EnergyGrid>> = RefCell::new(HashMap::new());
    static PENDING_WIRE: RefCell<HashMap<u128, (String, [i32; 3], WireKind)>> = RefCell::new(HashMap::new());
    static DROPPED_WIRES: RefCell<Vec<(String, [i32; 3], WireKind)>> = const { RefCell::new(Vec::new()) };
    /// Blocks of the grid that came into the world since the last tick, whose block entities may
    /// hold what they kept while a contraption carried them; true for those it put down.
    static ARRIVED: RefCell<Vec<(String, [i32; 3], bool)>> = const { RefCell::new(Vec::new()) };
    /// Wires a contraption picked an end of up, with that end.
    static LIFTED: RefCell<Vec<(String, [i32; 3], engine::WireLink)>> = const { RefCell::new(Vec::new()) };
    static BARBED_HITS: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
    static ACC_SHAPE_UPDATES: RefCell<Vec<(String, [i32; 3])>> = const { RefCell::new(Vec::new()) };
    static WIRE_SYNC_DIRTY: RefCell<Vec<(String, [i32; 3])>> = const { RefCell::new(Vec::new()) };
    static RECIPES: RefCell<LoadedRecipes> = RefCell::new(LoadedRecipes::default());
}

const WIRE_LINKS_TAG: &str = "WireLinks";

const WIRE_ENDPOINT_BLOCKS: [&str; 5] = [
    "createaddition:connector",
    "createaddition:connector_old",
    "createaddition:large_connector",
    "createaddition:small_light_connector",
    "createaddition:redstone_relay",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ConnectorWireLink {
    delta: [i32; 3],
    kind: WireKind,
    color: u32,
}

impl ConnectorWireLink {
    fn color_for_segment(self, segment_idx: usize) -> u32 {
        match self.kind {
            WireKind::Festive => self.kind.segment_color(segment_idx),
            _ => self.color,
        }
    }
}

fn encode_wire_links_tag(pos: [i32; 3], links: &[([i32; 3], WireKind)]) -> Tag {
    let entries = links
        .iter()
        .map(|&(other, kind)| {
            Tag::Compound(Compound::from([
                ("dx".into(), Tag::Int(other[0] - pos[0])),
                ("dy".into(), Tag::Int(other[1] - pos[1])),
                ("dz".into(), Tag::Int(other[2] - pos[2])),
                ("kind".into(), Tag::String(kind.as_str().into())),
                ("color".into(), Tag::Int((kind.color() & 0xFF_FFFF) as i32)),
            ]))
        })
        .collect();
    Tag::List(entries)
}

fn decode_wire_links(nbt: &Compound) -> Vec<ConnectorWireLink> {
    let Some(Tag::List(list)) = nbt.get(&WIRE_LINKS_TAG.into()) else {
        return Vec::new();
    };
    let mut seen: HashSet<[i32; 3]> = HashSet::new();
    let mut out = Vec::new();
    for entry in list {
        let Tag::Compound(c) = entry else {
            continue;
        };
        let (Some(Tag::Int(dx)), Some(Tag::Int(dy)), Some(Tag::Int(dz))) = (
            c.get(&"dx".into()),
            c.get(&"dy".into()),
            c.get(&"dz".into()),
        ) else {
            continue;
        };
        let delta = [*dx, *dy, *dz];
        if delta == [0, 0, 0] || !seen.insert(delta) {
            continue;
        }
        let kind = match c.get(&"kind".into()) {
            Some(Tag::String(s)) => WireKind::parse(&s.to_string_lossy()).unwrap_or(WireKind::Copper),
            _ => WireKind::Copper,
        };
        let color = match c.get(&"color".into()) {
            Some(Tag::Int(v)) => (*v as u32) & 0xFF_FFFF,
            _ => kind.color(),
        };
        out.push(ConnectorWireLink { delta, kind, color });
    }
    out
}

fn decode_drawable_wire_links(nbt: &Compound) -> Vec<ConnectorWireLink> {
    decode_wire_links(nbt)
        .into_iter()
        .filter(|link| should_draw_wire_link([0, 0, 0], link.delta))
        .collect()
}

fn draw_double_sided_quad(
    draw: &mut dyn BlockEntityDrawContext,
    sprite: &str,
    corners: [[f32; 3]; 4],
    uv: [f32; 4],
    tint: u32,
) {
    draw.quad(sprite, corners, uv, tint);
    draw.quad(
        sprite,
        [corners[0], corners[3], corners[2], corners[1]],
        uv,
        tint,
    );
}

/// `keys` of a block entity's data, as far as it has them.
fn kept(data: &Compound, keys: &[&str]) -> Compound {
    keys.iter()
        .filter_map(|&k| Some((k.into(), data.get(&k.into())?.clone())))
        .collect()
}

/// The grid of a dimension.
fn with_grid<R>(dim: &str, f: impl FnOnce(&mut EnergyGrid) -> R) -> R {
    GRIDS.with_borrow_mut(|grids| match grids.get_mut(dim) {
        Some(grid) => f(grid),
        None => f(grids.entry(dim.to_owned()).or_default()),
    })
}

struct WireConnectorPart;

#[mod_api::sunrise_part]
impl BlockPart for WireConnectorPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for WireConnectorPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(kept(event.entity.nbt(), &[WIRE_LINKS_TAG, connector::FLOW]))
    }

    fn block_entity_render_bounding_box(
        &self,
        _host: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let links = decode_drawable_wire_links(event.entity.nbt());
        if links.is_empty() {
            return;
        }
        let [mut min_x, mut min_y, mut min_z, mut max_x, mut max_y, mut max_z] = *event.bounds;
        for link in links {
            let dx = link.delta[0] as f32;
            let dy = link.delta[1] as f32;
            let dz = link.delta[2] as f32;
            min_x = min_x.min(dx - 1.0);
            min_y = min_y.min(dy - 2.0);
            min_z = min_z.min(dz - 1.0);
            max_x = max_x.max(dx + 2.0);
            max_y = max_y.max(dy + 2.0);
            max_z = max_z.max(dz + 2.0);
        }
        *event.bounds = [min_x, min_y, min_z, max_x, max_y, max_z];
    }

    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntitySubmitEvent<'_>,
    ) {
        if !WIRE_ENDPOINT_BLOCKS.contains(&event.block) {
            return;
        }
        let links = decode_drawable_wire_links(event.entity.nbt());
        if links.is_empty() {
            return;
        }
        let tex = host
            .block_state_id("minecraft:white_concrete")
            .and_then(|sid| host.block_sprites(&[sid]).pop().flatten())
            .and_then(|sp| {
                sp.sides
                    .iter()
                    .flat_map(|faces| faces.iter())
                    .next()
                    .map(|f| f.texture.clone())
            })
            .unwrap_or_else(|| "minecraft:block/white_concrete".to_owned());

        let draw = &mut *event.draw;
        draw.level_light();
        let half = 0.035_f32;
        let uv = [0.0, 0.0, 16.0, 16.0];
        let mut drew = false;
        for link in links {
            let target_rel = [
                link.delta[0] as f32,
                link.delta[1] as f32,
                link.delta[2] as f32,
            ];
            for (seg_idx, (p0, p1)) in catenary_segments(target_rel, 12).into_iter().enumerate() {
                let tint = link.color_for_segment(seg_idx);
                let (q1, q2) = beam_segment_quads(p0, p1, half);
                draw_double_sided_quad(draw, &tex, q1, uv, tint);
                draw_double_sided_quad(draw, &tex, q2, uv, tint);
                drew = true;
            }
        }
        if drew {
            draw.keep();
        }
    }
}

/// Block, capacity, and the most FE a tick it takes and gives (the config defaults).
const ENERGY_BLOCKS: [(&str, i32, i32, i32); 8] = [
    ("createaddition:modular_accumulator", 2_000_000, 5_000, 5_000),
    ("createaddition:accumulator", 2_000_000, 5_000, 5_000),
    ("createaddition:alternator", 5_000, 0, 5_000),
    ("createaddition:tesla_coil", 40_000, 10_000, 0),
    ("createaddition:electric_motor", 5_000, 5_000, 0),
    ("createaddition:servo_motor", 5_000, 5_000, 0),
    (PUMP, 5_000, 5_000, 0),
    ("createaddition:creative_energy", 100_000_000, 0, 1_000_000),
];

const PUMP: &str = "createaddition:electric_pump";

/// What the machines' clients read of their data, beside Create's keys.
const MACHINE_KEYS: [&str; 5] = [
    "TargetRpm",
    "Powered",
    accumulator::STORED,
    accumulator::CAPACITY,
    tesla::TIME,
];

/// The electric machines' turning parts: the Electric Motor's half shaft (`ElectricMotorRenderer`),
/// the Alternator's two (`AlternatorRenderer`) and the Servo Motor's bearing top
/// (`ServoMotorRenderer`, at rest: its bearing isn't ported).
struct EnergyMachineDraw;

#[mod_api::sunrise_part]
impl BlockPart for EnergyMachineDraw {}

#[mod_api::sunrise_part]
impl BlockEntityPart for EnergyMachineDraw {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let data = event.entity.nbt();
        Some(create_kinetics::with_synced_keys(data, kept(data, &MACHINE_KEYS)))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let draw = &mut *event.draw;
        let drew = match event.block {
            "createaddition:electric_motor" | "createaddition:alternator" => {
                create_kinetics::draw_half_shafts(
                    host,
                    draw,
                    event.pos,
                    &create_kinetics::ALL_DIRECTIONS,
                )
            }
            "createaddition:servo_motor" => {
                let facing = create_kinetics::state_facing(host, event.state)
                    .unwrap_or(mod_api::Direction::North);
                let state = format!(
                    "create:part_bearing_top[facing={}]",
                    create_kinetics::direction_name(facing)
                );
                create_kinetics::draw_state(host, draw, &state, event.pos)
            }
            _ => false,
        };
        if drew {
            create_kinetics::keep_unless_flashing(draw, event.pos);
        }
    }
}

struct BarbedWirePart;

#[mod_api::sunrise_part]
impl BlockPart for BarbedWirePart {
    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        BARBED_HITS.with_borrow_mut(|v| {
            v.push((event.dimension.to_owned(), event.entity as u32));
        });
    }
}

struct RedstoneRelayPart;

#[mod_api::sunrise_part]
impl BlockPart for RedstoneRelayPart {
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        update_relay_powered(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        update_relay_powered(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
    }
}

fn update_relay_powered(level: &mut dyn LevelWriteHost, pos: [i32; 3], state: BlockState) {
    let Some(has_signal) = level.has_neighbor_signal(pos) else {
        return;
    };
    let cur = {
        let facts = level.block_states();
        state.property(&facts, "powered").ok().flatten() == Some("true")
    };
    if has_signal != cur {
        let val = if has_signal { "true" } else { "false" };
        let _ = level.set_block_property(
            pos,
            "powered",
            val,
            BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
        );
    }
}

struct DiamondGritSandpaperPart;

#[mod_api::sunrise_part]
impl ItemPart for DiamondGritSandpaperPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        let living = host.living(player.entity())?;
        let other_hand = match event.hand {
            Hand::Main => Hand::Off,
            Hand::Off => Hand::Main,
        };
        let other_stack = living
            .with_hand_item(&*host, other_hand, |s| s.project())
            .flatten()?;
        let other_id = other_stack.item().id(&*host)?.to_owned();
        let output = lookup_polishing(&other_id)?;

        // Consume 1 from other hand and give polished result.
        if living.set_hand_item(host, other_hand, other_stack.shrink(1)) != Ok(true) {
            return None;
        }
        let _ = player.give_stack(host, output);
        damage_sandpaper_in_hand(host, player, event.hand);
        if let Some(level) = player.level(&*host)
            && let Some(pos) = player.entity().block_position(&*host)
        {
            level.play_sound(
                host,
                "minecraft:item.axe.scrape",
                center(pos),
                SoundSource::Players,
                0.8,
                1.1,
                None,
            );
        }
        Some(InteractionResult::Success)
    }

    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let state = level.block_state(&*host, event.pos)?;
        let block_id = state.block().id(&*host)?.to_owned();
        let (next_id, sound) = scrape_copper_block(&block_id)?;
        let next_key = host.block_key(next_id)?;
        let next_state = {
            let facts = host.block_states();
            let mut next = facts.states_of(next_key)?.iter().next()?;
            for prop in ["facing", "half", "hinge", "open", "powered", "lit", "type", "waterlogged", "axis"] {
                if let Ok(Some(val)) = state.property(&facts, prop)
                    && let Ok(updated) = next.with(&facts, prop, val)
                {
                    next = updated;
                }
            }
            next
        };
        let _ = level.set_block(
            host,
            event.pos,
            next_state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
        damage_sandpaper_in_hand(host, player, event.hand);
        level.play_sound(
            host,
            sound,
            center(event.pos),
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }
}

fn damage_sandpaper_in_hand(host: &mut dyn ServerHost, player: mod_api::PlayerRef, hand: Hand) {
    if player.is_creative(&*host) == Some(true) {
        return;
    }
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let Some(Some(mut paper)) = living.with_hand_item(&*host, hand, |s| s.project()) else {
        return;
    };
    let max_dmg = 1024;
    let next_dmg = paper.damage().saturating_add(1);
    if next_dmg >= max_dmg {
        let _ = living.set_hand_item(host, hand, None);
    } else {
        let patch = Compound::from([("minecraft:damage".into(), Tag::Int(next_dmg as i32))]);
        if paper.apply_components(&patch).is_ok() {
            let _ = living.set_hand_item(host, hand, Some(paper));
        }
    }
}

fn scrape_copper_block(id: &str) -> Option<(&'static str, &'static str)> {
    if let Some(unwaxed) = id.strip_prefix("minecraft:waxed_") {
        let target = match unwaxed {
            "copper_block" => "minecraft:copper_block",
            "exposed_copper" => "minecraft:exposed_copper",
            "weathered_copper" => "minecraft:weathered_copper",
            "oxidized_copper" => "minecraft:oxidized_copper",
            "cut_copper" => "minecraft:cut_copper",
            "exposed_cut_copper" => "minecraft:exposed_cut_copper",
            "weathered_cut_copper" => "minecraft:weathered_cut_copper",
            "oxidized_cut_copper" => "minecraft:oxidized_cut_copper",
            _ => return None,
        };
        return Some((target, "minecraft:item.axe.wax_off"));
    }
    let target = match id {
        "minecraft:oxidized_copper" => "minecraft:weathered_copper",
        "minecraft:weathered_copper" => "minecraft:exposed_copper",
        "minecraft:exposed_copper" => "minecraft:copper_block",
        "minecraft:oxidized_cut_copper" => "minecraft:weathered_cut_copper",
        "minecraft:weathered_cut_copper" => "minecraft:exposed_cut_copper",
        "minecraft:exposed_cut_copper" => "minecraft:cut_copper",
        _ => return None,
    };
    Some((target, "minecraft:item.axe.scrape"))
}

#[derive(Default)]
struct CraftsAndAdditions;

#[mod_api::sunrise_mod]
impl Hooks for CraftsAndAdditions {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        connector::register(r);
        placement::register(r);
        rolling_mill::register(r);
        saved::register(r, "createaddition:machines");
        for id in RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        // Create gives a block a kinetic part or a value box, never both, nor to blocks sharing a
        // block entity type: the pump, which has a value box, has its own.
        let energy_block_ids: Vec<&str> = ENERGY_BLOCKS
            .iter()
            .map(|(id, ..)| *id)
            .filter(|id| *id != PUMP)
            .collect();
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
        if let Err(e) = r.block_entity_part(&energy_be, EnergyMachineDraw) {
            log::error!("the electric machines' draw was refused: {e:?}");
        }
        let pump_be = r.block_entity_type("electric_pump").blocks(&[PUMP]).build();
        #[cfg(test)]
        let _ = pump_be;
        #[cfg(not(test))]
        with_create(r, &pump_be);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{KineticPart, PartQuery, register_part};
            use engine::{ELECTRIC_STRESS_PER_RPM, motor_generated_rpm};

            fn facing_of(q: &PartQuery<'_>) -> mod_api::Direction {
                q.property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::North)
            }

            /// The motor's saved state: whether it runs (`active`) and its target RPM.
            fn generated_of(q: &PartQuery<'_>) -> f32 {
                let running =
                    matches!(q.data.get(&"Powered".into()), Some(Tag::Byte(b)) if *b != 0);
                let rpm = match q.data.get(&"TargetRpm".into()) {
                    Some(Tag::Int(v)) => *v,
                    _ => 32,
                };
                motor_generated_rpm(q.property("facing").unwrap_or("north"), running, rpm)
            }

            // `AlternatorBlock`: shaft ends at both ends of its facing's axis
            // (`hasShaftTowards`), applying `max_stress / 256` (64) SU per RPM.
            fn alternator_part(q: &PartQuery<'_>) -> Option<KineticPart> {
                let axis = create_kinetics::axis_of_direction(facing_of(q));
                Some(KineticPart::shaft(axis).with_impact(ELECTRIC_STRESS_PER_RPM))
            }

            // `ElectricMotorBlock`: one shaft end, on its facing. While `active` it drives its
            // target RPM, signed along its axis, with `max_stress / 256` (64) SU per RPM.
            fn electric_motor_part(q: &PartQuery<'_>) -> Option<KineticPart> {
                let face = facing_of(q);
                Some(
                    KineticPart::half(face)
                        .generating(generated_of(q), ELECTRIC_STRESS_PER_RPM),
                )
            }

            // `ServoMotorBlock.hasShaftTowards` is false on every face: it drives no shaft, only
            // its own bearing (not ported), but it is still Create's generator on its facing's
            // axis at the same 64 SU per RPM.
            fn servo_motor_part(q: &PartQuery<'_>) -> Option<KineticPart> {
                let face = facing_of(q);
                let mut part = KineticPart::shaft(create_kinetics::axis_of_direction(face))
                    .generating(generated_of(q), ELECTRIC_STRESS_PER_RPM);
                part.shafts = [false; 6];
                Some(part)
            }

            for (block, part) in [
                (
                    "createaddition:alternator",
                    alternator_part as fn(&PartQuery<'_>) -> Option<KineticPart>,
                ),
                ("createaddition:electric_motor", electric_motor_part),
                ("createaddition:servo_motor", servo_motor_part),
            ] {
                if let Err(e) = register_part(r, block, &energy_be, part) {
                    log::error!("{block} kinetic part refused: {e:?}");
                }
            }
        }
        burner::register(r);

        let barbed = r.block_key("createaddition:barbed_wire");
        r.block_part(barbed, BarbedWirePart);
        let relay = r.block_key("createaddition:redstone_relay");
        r.block_part(relay, RedstoneRelayPart);
        let wire_be = r
            .block_entity_type("wire_connector")
            .blocks(&WIRE_ENDPOINT_BLOCKS)
            .build();
        let _ = r.block_entity_part(&wire_be, WireConnectorPart);
        let sandpaper = r.item_key("createaddition:diamond_grit_sandpaper");
        r.item_part(sandpaper, DiamondGritSandpaperPart);
    }

    fn level_load(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(
        &self,
        host: &mut dyn ServerHost,
        _event: &mut mod_api::WorldSavedEvent,
    ) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        old_blocks::forget();
        GRIDS.with_borrow_mut(HashMap::clear);
        PENDING_WIRE.with_borrow_mut(HashMap::clear);
        ARRIVED.with_borrow_mut(Vec::clear);
        LIFTED.with_borrow_mut(Vec::clear);
        SHOWN.with_borrow_mut(HashMap::clear);
        burner::forget();
        tesla::forget();
        DROPPED_WIRES.with_borrow_mut(Vec::clear);
        BARBED_HITS.with_borrow_mut(Vec::clear);
        ACC_SHAPE_UPDATES.with_borrow_mut(Vec::clear);
        WIRE_SYNC_DIRTY.with_borrow_mut(Vec::clear);
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if !matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            return;
        }
        let mut loaded = LoadedRecipes::default();
        rolling_mill::load(cx);

        // Charging recipes (preserve full ItemStack components like stored enchantments).
        for recipe in cx.recipes_of_type("createaddition:charging").iter() {
            let energy_fe = recipe
                .json
                .get("energy")
                .and_then(|v| v.as_u64())
                .unwrap_or(1000);
            let max_rate = recipe
                .json
                .get("max_charge_rate")
                .and_then(|v| v.as_u64())
                .unwrap_or(u64::MAX);
            let ing = recipe.json.get("ingredients").and_then(|v| v.as_array());
            let res = recipe.json.get("results").and_then(|v| v.as_array());
            if let (Some(ings), Some(ress)) = (ing, res)
                && let (Some(i0), Some(r0)) = (ings.first(), ress.first())
                && let Ok(Some(output)) = cx.recipe_result(&r0.to_string())
            {
                let inputs: HashSet<String> = cx
                    .recipe_ingredient(&i0.to_string())
                    .ok()
                    .flatten()
                    .map(|ing| ing.items.clone())
                    .unwrap_or_else(|| {
                        i0.as_str()
                            .filter(|s| !s.starts_with('#'))
                            .map(|s| HashSet::from([s.to_owned()]))
                            .unwrap_or_default()
                    });
                if !inputs.is_empty() {
                    loaded.charging.push(ChargingRecipeEntry {
                        inputs,
                        output,
                        energy_fe,
                        max_rate,
                    });
                }
            }
        }

        // Liquid burning recipes (resolve fluid tags from ReloadContext).
        let tags = cx.tags();
        for recipe in cx.recipes_of_type("createaddition:liquid_burning").iter() {
            let burn_time = recipe
                .json
                .get("burn_time")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            if burn_time == 0 {
                continue;
            }
            let superheated = recipe
                .json
                .get("superheated")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let Some(ings) = recipe.json.get("ingredients").and_then(|v| v.as_array()) else {
                continue;
            };
            let mut fluid_keys = Vec::new();
            for ing in ings {
                if let Some(tag_name) = ing.get("tag").and_then(|v| v.as_str()) {
                    let norm = tag_name.strip_prefix('#').unwrap_or(tag_name);
                    if let Ok(ident) = Identifier::parse(norm)
                        && let Some(tag_key) = tags.key(&ident)
                        && let TagMembers::Members(members) =
                            tags.fluids(tag_key.typed::<FluidKey>())
                    {
                        fluid_keys.extend(members);
                    }
                } else if let Some(fid) = ing.get("fluid").and_then(|v| v.as_str())
                    && let Some(fk) = cx.fluid_key(fid)
                {
                    fluid_keys.push(fk);
                }
            }
            if !fluid_keys.is_empty() {
                loaded.liquid_burning.push(LiquidFuelEntry {
                    fluid_keys,
                    burn_time,
                    superheated,
                });
            }
        }

        // Sandpaper polishing recipes (for diamond_grit_sandpaper).
        for recipe in cx.recipes_of_type("create:sandpaper_polishing").iter() {
            let ing = recipe.json.get("ingredients").and_then(|v| v.as_array());
            let res = recipe.json.get("results").and_then(|v| v.as_array());
            if let (Some(ings), Some(ress)) = (ing, res)
                && let (Some(i0), Some(r0)) = (ings.first(), ress.first())
                && let Ok(Some(ing_res)) = cx.recipe_ingredient(&i0.to_string())
                && let Ok(Some(output)) = cx.recipe_result(&r0.to_string())
            {
                loaded.polishing.push((ing_res.items.clone(), output));
            }
        }

        RECIPES.with_borrow_mut(|r| *r = loaded);
    }

    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        old_blocks::chunk_loaded(event);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if old_blocks::placing(pos) {
            return;
        }
        let old_id = level.state_block(event.old);
        let new_id = level.state_block(event.new);

        if old_id == Some("createaddition:modular_accumulator")
            || new_id == Some("createaddition:modular_accumulator")
        {
            ACC_SHAPE_UPDATES.with_borrow_mut(|v| {
                v.push((dim.clone(), pos));
                v.push((dim.clone(), [pos[0], pos[1] + 1, pos[2]]));
                v.push((dim.clone(), [pos[0], pos[1] - 1, pos[2]]));
            });
        }

        let old_kind = old_id.and_then(NodeKind::from_block_id);
        let new_kind = new_id.and_then(NodeKind::from_block_id);
        if old_kind == new_kind {
            return;
        }
        // A contraption picks its blocks up and puts them down as a piston moves them.
        let carried = event.flags.contains(BlockUpdateFlags::MOVE_BY_PISTON);
        with_grid(&dim, |grid| {
            if old_kind.is_some() {
                SHOWN.with_borrow_mut(|s| s.remove(&(dim.clone(), pos)));
                let cut = grid.remove_node(pos);
                if !cut.is_empty() {
                    WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim.clone(), pos)));
                }
                for wire in cut {
                    if carried {
                        LIFTED.with_borrow_mut(|l| l.push((dim.clone(), pos, wire)));
                    } else {
                        DROPPED_WIRES.with_borrow_mut(|d| d.push((dim.clone(), pos, wire.kind)));
                    }
                }
            }
            if let Some(kind) = new_kind {
                grid.ensure_node(pos, kind);
                ARRIVED.with_borrow_mut(|a| a.push((dim.clone(), pos, carried)));
            }
        });
        if old_kind == Some(NodeKind::TeslaCoil) {
            tesla::removed(&dim, pos);
        }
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

        for chunk in old_blocks::loaded(&dim) {
            for pos in old_blocks::find(&*host, level, chunk, &[PUMP]) {
                upgrade_pump(host, level, &dim, pos);
            }
        }
        settle_lifted_wires(&dim);
        welcome_arrived(host, level, &dim);

        // Drop spools for broken connectors/relays.
        let drops = DROPPED_WIRES
            .with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, wire) in drops {
            held::drop_at(host, level, pos, wire.spool_item(), 1);
        }

        // Sync catenary wire targets onto connector/relay BEs when links change.
        let wire_dirty = WIRE_SYNC_DIRTY
            .with_borrow_mut(|d| d.extract_if(.., |(at, _)| *at == dim).collect::<Vec<_>>());
        if !wire_dirty.is_empty() {
            sync_all_connector_wire_tags(host, level, &dim);
        }

        // Update modular accumulator multiblock top/bottom blockstate properties.
        let acc_updates: HashSet<[i32; 3]> = ACC_SHAPE_UPDATES
            .with_borrow_mut(|v| v.extract_if(.., |(at, _)| *at == dim).map(|(_, p)| p).collect());
        for pos in acc_updates {
            update_accumulator_shape(host, level, pos);
        }

        // Barbed wire slows and damages entities walking inside it (`BarbedWireBlock.entityInside`).
        let hits = BARBED_HITS
            .with_borrow_mut(|v| v.extract_if(.., |(at, _)| *at == dim).collect::<Vec<_>>());
        for (_, eid) in hits {
            if let Some(ent) = host.entity(eid)
                && host.living(ent).is_some()
            {
                if let Some(vel) = ent.delta_movement(&*host) {
                    let _ =
                        ent.set_delta_movement(host, [vel[0] * 0.25, vel[1] * 0.05, vel[2] * 0.25]);
                }
                let _ = ent.hurt(host, "minecraft:sweet_berry_bush", 2.0, None, None);
            }
        }

        // Gather tracked nodes in this dimension to inspect external FE changes, connector modes,
        // redstone relays, motors, and alternators.
        let tracked_nodes: Vec<([i32; 3], NodeKind, u64)> = GRIDS.with_borrow(|grids| {
            grids
                .get(&dim)
                .map(|g| {
                    g.nodes
                        .iter()
                        .map(|(&p, n)| (p, n.kind, n.last_synced_fe))
                        .collect()
                })
                .unwrap_or_default()
        });

        let mut external_buffers: Vec<([i32; 3], u64)> = Vec::new();
        let mut alt_gen: Vec<([i32; 3], u64)> = Vec::new();
        let mut motor_powered: Vec<([i32; 3], bool)> = Vec::new();
        let mut relay_states: Vec<([i32; 3], bool)> = Vec::new();
        let mut conn_modes: Vec<([i32; 3], ConnectorMode, Direction)> = Vec::new();
        let mut pump_speeds: Vec<([i32; 3], i32)> = Vec::new();

        for (pos, kind, _) in &tracked_nodes {
            if kind.is_energy_buffer()
                && let Some(cap) = level.capability(host, &ENERGY, *pos, None)
            {
                external_buffers.push((*pos, cap.amount(host) as u64));
            }
            if *kind == NodeKind::Alternator {
                // The alternator's own speed (`getSpeed`: 0 while its network is overstressed).
                let rpm = create_kinetics::speed(host, level, *pos).unwrap_or(0.0);
                alt_gen.push((*pos, alternator_fe_from_rpm(rpm)));
            } else if *kind == NodeKind::ElectricMotor {
                // `ElectricMotorBlock.POWERED`: a redstone signal at the motor stops it.
                motor_powered.push((*pos, level.has_neighbor_signal(host, *pos)));
            } else if *kind == NodeKind::ElectricPump {
                motor_powered.push((*pos, level.has_neighbor_signal(host, *pos)));
                if let Some(rpm) = pump_rpm(host, level, *pos) {
                    pump_speeds.push((*pos, rpm));
                }
            } else if *kind == NodeKind::RedstoneRelay {
                let powered = level.has_neighbor_signal(host, *pos);
                relay_states.push((*pos, powered));
            } else if kind.is_connector()
                && let Some(st) = level.block_state(&*host, *pos)
            {
                let facing = connector::facing_of(&*host, st);
                let facts = host.block_states();
                if let Ok(Some(m)) = st.property(&facts, "mode")
                    && let Some(facing) = facing
                {
                    conn_modes.push((*pos, ConnectorMode::from_prop(m), facing));
                }
            }
        }

        // Another mod's energy blocks, asked what they would give or take.
        let mut foreign: Vec<([i32; 3], Foreign)> = Vec::new();
        for &(pos, mode, facing) in &conn_modes {
            let on = engine::add(pos, facing.normal());
            let known = with_grid(&dim, |g| g.nodes.contains_key(&on));
            if mode == ConnectorMode::None || known {
                continue;
            }
            let rate = with_grid(&dim, |g| g.nodes.get(&pos).map_or(0, |n| n.kind.connector_rate_fe()));
            let (supply_fe, room_fe) = connector::foreign(host, level, on, facing, rate as u32);
            if supply_fe > 0 || room_fe > 0 {
                foreign.push((pos, Foreign { supply_fe, room_fe }));
            }
        }

        let (light_updates, motor_updates) = GRIDS.with_borrow_mut(|grids| {
            let Some(grid) = grids.get_mut(&dim) else {
                return (Vec::new(), Vec::new());
            };
            for (pos, buf_fe) in external_buffers {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    let cap = node.kind.capacity_fe();
                    node.stored_fe =
                        sync_external_delta(node.stored_fe, cap, node.last_synced_fe, buf_fe);
                }
            }
            for (pos, fe) in alt_gen {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    node.generation_fe_per_tick = fe;
                }
            }
            for (pos, powered) in motor_powered {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    node.motor_powered = powered;
                }
            }
            for (pos, powered) in relay_states {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    node.enabled = powered;
                }
            }
            for &(pos, mode, facing) in &conn_modes {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    node.connector_mode = mode;
                    node.facing = facing.normal();
                }
            }
            for (pos, rpm) in pump_speeds {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    node.motor_target_rpm = rpm;
                }
            }
            grid.foreign = foreign.into_iter().collect();
            grid.tick()
        });
        let foreign_moves = with_grid(&dim, |g| std::mem::take(&mut g.foreign_moves));
        for (pos, moved) in foreign_moves {
            if let Some((_, _, facing)) = conn_modes.iter().find(|c| c.0 == pos) {
                let on = engine::add(pos, facing.normal());
                connector::move_foreign(host, level, on, *facing, moved);
            }
        }

        // Electric Pumps move fluid from behind them to in front while they run.
        let pumps: Vec<([i32; 3], u32)> = with_grid(&dim, |g| {
            g.nodes
                .iter()
                .filter(|(_, n)| n.kind == NodeKind::ElectricPump && n.motor_running)
                .map(|(&p, n)| (p, engine::pump_mb_per_tick(n.motor_target_rpm)))
                .collect()
        });
        for (pos, mb) in pumps {
            try_run_electric_pump(host, level, pos, mb);
        }
        let coils: Vec<([i32; 3], u64)> = with_grid(&dim, |g| {
            g.nodes
                .iter()
                .filter(|(_, n)| n.kind == NodeKind::TeslaCoil)
                .map(|(&p, n)| (p, n.stored_fe))
                .collect()
        });
        for (pos, stored) in coils {
            tesla::tick(host, level, &dim, pos, stored);
        }

        // Push updated grid FE directly into Sunrise `SimpleEnergyHandler` `"energy"` NBT so
        // `max_insert: 0` / `max_extract: 0` external limits stay intact and FE is never duplicated.
        let post_sync: Vec<([i32; 3], u64)> = GRIDS.with_borrow_mut(|grids| {
            grids
                .get_mut(&dim)
                .map(|g| {
                    g.nodes
                        .iter_mut()
                        .filter(|(_, n)| n.kind.is_energy_buffer())
                        .map(|(&p, n)| {
                            let capped = n.stored_fe.min(n.kind.capacity_fe()).min(i32::MAX as u64);
                            n.last_synced_fe = capped;
                            (p, capped)
                        })
                        .collect()
                })
                .unwrap_or_default()
        });
        for (pos, want_fe) in post_sync {
            if let Some(be) = host.block_entity(level, pos) {
                let cur = level
                    .capability(host, &ENERGY, pos, None)
                    .map(|c| c.amount(host) as u64);
                if cur != Some(want_fe) {
                    // No client reads it: goggles read what `show` sends.
                    let _ = be.merge_data_quiet(
                        host,
                        Compound::from([("energy".into(), Tag::Int(want_fe as i32))]),
                    );
                }
            }
        }

        if level.game_time(&*host).unwrap_or(0) % SHOW_TICKS == 0 {
            show(host, level, &dim);
        }

        // Refresh Electric/Servo Motors in Create's kinetic network whenever power state or reload changes.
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
                let next = {
                    let facts = host.block_states();
                    let val = if powered { "true" } else { "false" };
                    state.with(&facts, "powered", val).ok()
                };
                if let Some(next) = next {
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
        if block_id == "create:blaze_burner"
            && held_id.as_deref() == Some("createaddition:straw")
            && let Some(key) = host.block_key("createaddition:liquid_blaze_burner")
        {
            let next = {
                let facts = host.block_states();
                let facing = state.property(&facts, "facing").ok().flatten().unwrap_or("north");
                facts
                    .states_of(key)
                    .and_then(|r| r.iter().next())
                    .and_then(|s| s.with(&facts, "blaze", "smouldering").ok())
                    .and_then(|s| s.with(&facts, "facing", facing).ok())
            };
            if let Some(next) = next {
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
                let _ = player.tell(
                    host,
                    Text::translate("createaddition.sunrise.straw.installed", vec![]),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 2. Spool wiring between connectors & relays.
        if let (Some(kind), Some(item_id)) = (NodeKind::from_block_id(&block_id), &held_id)
            && kind.is_wire_endpoint()
            && let Some(spec) = WireKind::parse(item_id)
        {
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
                            WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim.clone(), prev_pos)));
                            let item = item_id.clone();
                            if held::use_one(host, player, click.hand)
                                && player.is_creative(&*host) != Some(true)
                                && item != "createaddition:spool"
                                && let Some(spool) = make_stack(host, "createaddition:spool", 1)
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
                                Text::translate("createaddition.sunrise.wire.connected", vec![]),
                            );
                        }
                        Err(e) => {
                            let key = match e {
                                engine::ConnectError::SamePosition => {
                                    "createaddition.sunrise.wire.same_position"
                                }
                                engine::ConnectError::TooFar { .. } => {
                                    "createaddition.sunrise.wire.too_far"
                                }
                                engine::ConnectError::AlreadyConnected => {
                                    "createaddition.sunrise.wire.already_connected"
                                }
                                engine::ConnectError::Full => "createaddition.sunrise.wire.full",
                                engine::ConnectError::WrongWire => {
                                    "createaddition.sunrise.wire.wrong_wire"
                                }
                            };
                            let _ = player.tell(host, Text::translate(key, vec![]));
                        }
                    }
                }
                _ => {
                    PENDING_WIRE.with_borrow_mut(|m| {
                        m.insert(click.player, (dim.clone(), click.pos, spec));
                    });
                    let _ = player.tell(
                        host,
                        Text::translate("createaddition.sunrise.wire.start", vec![]),
                    );
                }
            }
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 3. Modular Accumulator multiblock charge inspection with empty hand.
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
                Text::translate(
                    "createaddition.sunrise.accumulator.status",
                    vec![
                        Text::literal(blocks.to_string()),
                        Text::literal(stored.to_string()),
                        Text::literal(cap.to_string()),
                        Text::literal(pct.to_string()),
                    ],
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 4. Electric & Servo Motor: bare-hand click adjusts target RPM (+16, sneak -16).
        if held_id.is_none()
            && matches!(
                block_id.as_str(),
                "createaddition:electric_motor" | "createaddition:servo_motor"
            )
        {
            let kind = NodeKind::from_block_id(&block_id).unwrap_or(NodeKind::ElectricMotor);
            let (rpm, running, stored) = GRIDS.with_borrow_mut(|grids| {
                let grid = grids.entry(dim.clone()).or_default();
                let node = grid.ensure_node(click.pos, kind);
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
            let key = if running {
                "createaddition.sunrise.motor.status_running"
            } else {
                "createaddition.sunrise.motor.status_idle"
            };
            let _ = player.action_bar(
                host,
                Text::translate(
                    key,
                    vec![Text::literal(rpm.to_string()), Text::literal(stored.to_string())],
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 5. The wrench. Sneaking, it picks the block up (`IWrenchable.onSneakWrenched`): Create's
        // own handling only does that for Create's blocks and those in `create:wrench_pickup`,
        // which another mod's data can't add to.
        if sneaking
            && wrench_picks_up(&block_id)
            && let Some(stack) = click.stack.filter(|stack| is_wrench(&*host, stack))
            && player.may_build(&*host) == Some(true)
        {
            pick_up(host, level, player, click.pos, stack);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        if !sneaking
            && click.stack.is_some_and(|stack| is_wrench(&*host, stack))
            && block_id.starts_with("createaddition:")
        {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let (updated, mode_key) = {
                let facts = host.block_states();
                if matches!(
                    block_id.as_str(),
                    "createaddition:connector"
                        | "createaddition:large_connector"
                        | "createaddition:small_light_connector"
                ) {
                    let cur = state.property(&facts, "mode").ok().flatten().unwrap_or("none");
                    let next = next_connector_mode(cur);
                    let key = match next {
                        "push" => "createaddition.sunrise.connector.mode.push",
                        "pull" => "createaddition.sunrise.connector.mode.pull",
                        _ => "createaddition.sunrise.connector.mode.none",
                    };
                    (state.with(&facts, "mode", next).ok(), Some(key))
                } else if block_id == "createaddition:servo_motor" {
                    if let (Ok(Some(facing)), Ok(Some(roll))) = (
                        state.property(&facts, "facing"),
                        state.property(&facts, "roll"),
                    ) && let Some((next_facing, next_roll)) =
                        rotate_servo_orientation(facing, roll, click.hit.face)
                    {
                        let next = state
                            .with(&facts, "facing", next_facing)
                            .ok()
                            .and_then(|s| s.with(&facts, "roll", next_roll).ok());
                        (next, None)
                    } else {
                        (None, None)
                    }
                } else if block_id == "createaddition:rolling_mill"
                    && matches!(click.hit.face, [0, 1, 0] | [0, -1, 0])
                    && let Ok(Some(facing)) = state.property(&facts, "facing")
                {
                    (
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok(),
                        None,
                    )
                } else if block_id != "createaddition:rolling_mill"
                    && let Ok(Some(facing)) = state.property(&facts, "facing")
                    && let Some(next_facing) = rotate_facing_around_face(facing, click.hit.face)
                {
                    (state.with(&facts, "facing", next_facing).ok(), None)
                } else {
                    (None, None)
                }
            };
            if let Some(next_state) = updated {
                let _ = level.set_block(host, click.pos, next_state, flags);
                if let Some(key) = mode_key {
                    let _ = player.tell(host, Text::translate(key, vec![]));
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

/// Whether a sneaking wrench picks this block up: those upstream makes `IWrenchable`.
fn wrench_picks_up(block: &str) -> bool {
    matches!(
        block.strip_prefix("createaddition:"),
        Some(
            "alternator"
                | "barbed_wire"
                | "connector"
                | "connector_old"
                | "digital_adapter"
                | "electric_motor"
                | "electric_pump"
                | "large_connector"
                | "liquid_blaze_burner"
                | "modular_accumulator"
                | "redstone_relay"
                | "rolling_mill"
                | "servo_motor"
                | "small_light_connector"
                | "tesla_coil"
        )
    )
}

/// The block's drops go to the player, or nowhere in creative, and the block goes.
fn pick_up(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: mod_api::PlayerRef,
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
        let at = center(pos);
        level.play_sound(host, sound, at, SoundSource::Blocks, 0.25, 0.75 * pitch, None);
    }
}

fn update_accumulator_shape(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    if state.block().id(&*host) != Some("createaddition:modular_accumulator") {
        return;
    }
    let above = level
        .block_state(&*host, [pos[0], pos[1] + 1, pos[2]])
        .and_then(|s| s.block().id(&*host))
        == Some("createaddition:modular_accumulator");
    let below = level
        .block_state(&*host, [pos[0], pos[1] - 1, pos[2]])
        .and_then(|s| s.block().id(&*host))
        == Some("createaddition:modular_accumulator");
    let top_val = if above { "false" } else { "true" };
    let bot_val = if below { "false" } else { "true" };
    let next = {
        let facts = host.block_states();
        state
            .with(&facts, "top", top_val)
            .ok()
            .and_then(|s| s.with(&facts, "bottom", bot_val).ok())
    };
    if let Some(next) = next
        && next != state
    {
        let _ = level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS);
    }
}

/// Gives an Electric Pump an earlier version placed its block entity, which had another type then.
/// Its energy was saved with the grid; its speed could not be set.
fn upgrade_pump(host: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3]) {
    if !old_blocks::give_entity(host, level, pos) {
        return;
    }
    let energy = with_grid(dim, |grid| {
        grid.ensure_node(pos, NodeKind::ElectricPump);
        grid.nodes.get_mut(&pos).map_or_else(Compound::new, synced_buffer)
    });
    if let Some(be) = host.block_entity(level, pos) {
        let _ = be.merge_data_quiet(host, energy);
    }
}

/// What a new block entity's energy store is to hold for `node`: with it empty, the grid would
/// take the node's energy for drained.
fn synced_buffer(node: &mut engine::EnergyNode) -> Compound {
    node.last_synced_fe = node.stored_fe.min(node.kind.capacity_fe());
    let fe = i32::try_from(node.last_synced_fe).unwrap_or(i32::MAX);
    Compound::from([("energy".into(), Tag::Int(fe))])
}

fn try_run_electric_pump(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    most: u32,
) -> bool {
    let Some(state) = level.block_state(&*host, pos) else {
        return false;
    };
    let facing = {
        let facts = host.block_states();
        state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .and_then(create_kinetics::parse_direction)
    };
    let Some(facing) = facing else {
        return false;
    };
    let n = facing.normal();
    let src_pos = [pos[0] - n[0], pos[1] - n[1], pos[2] - n[2]];
    let dst_pos = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    let Some(src_cap) = level.capability(host, &FLUIDS, src_pos, Some(facing)) else {
        return false;
    };
    let Some(dst_cap) =
        level.capability(host, &FLUIDS, dst_pos, Some(create_kinetics::opposite(facing)))
    else {
        return false;
    };
    let mut moved = false;
    for idx in 0..src_cap.size(host) {
        let amt = src_cap.amount(host, idx);
        if amt == 0 {
            continue;
        }
        if let Some(res) = src_cap.resource(host, idx) {
            let try_amt = amt.min(most);
            if host
                .transaction(|host, tx| -> Result<(), ()> {
                    let took = src_cap
                        .extract_at(host, tx, idx, &res, try_amt)
                        .map_err(|_| ())?;
                    if took == 0 {
                        return Err(());
                    }
                    let put = dst_cap.insert(host, tx, &res, took).map_err(|_| ())?;
                    if put < took {
                        return Err(());
                    }
                    Ok(())
                })
                .is_ok()
            {
                moved = true;
                break;
            }
        }
    }
    moved
}

/// The grids as saved: each block with its energy, each wire with its spool.
fn write_state() -> Compound {
    GRIDS.with_borrow(|grids| {
        let nodes = grids.iter().flat_map(|(dim, g)| {
            g.nodes.iter().map(move |(&pos, n)| {
                let mut c = saved::at(dim, pos);
                saved::put(&mut c, "Block", Tag::String(n.kind.block_id().into()));
                saved::put(&mut c, "Energy", Tag::Long(n.stored_fe as i64));
                if n.kind.is_motor() {
                    saved::put(&mut c, "MotorRpm", Tag::Int(n.motor_target_rpm));
                    saved::put(
                        &mut c,
                        "MotorRunning",
                        Tag::Byte(if n.motor_running { 1 } else { 0 }),
                    );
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
                    Tag::String(l.kind.spool_item().into()),
                );
                c
            })
        });
        Compound::from([
            ("Nodes".into(), saved::list(nodes)),
            ("Wires".into(), saved::list(wires)),
        ])
    })
}

fn read_state(data: &Compound) {
    GRIDS.with_borrow_mut(|grids| {
        for c in saved::entries(data, "Nodes") {
            if let (Some((dim, pos)), Some(kind)) = (
                saved::place(c),
                saved::text(c, "Block").and_then(|b| NodeKind::from_block_id(&b)),
            ) {
                let node = grids.entry(dim).or_default().ensure_node(pos, kind);
                node.stored_fe = saved::long(c, "Energy").max(0) as u64;
                node.last_synced_fe = node.stored_fe;
                if kind.is_motor() {
                    if let Some(Tag::Int(rpm)) = c.get(&"MotorRpm".into()) {
                        node.motor_target_rpm = (*rpm).clamp(-256, 256);
                    }
                    if let Some(Tag::Byte(running)) = c.get(&"MotorRunning".into()) {
                        node.motor_running = *running != 0;
                    }
                    node.motor_sync_pending = true;
                }
            }
        }
        for c in saved::entries(data, "Wires") {
            if let (Some((dim, a)), Some(b), Some(spec)) = (
                saved::place(c),
                saved::position(c, "To"),
                saved::text(c, "Spool").and_then(|s| WireKind::parse(&s)),
            ) && grids.entry(dim.clone()).or_default().restore_link(a, b, spec)
            {
                WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim, a)));
            }
        }
    });
}

/// How often goggles' figures are looked at, and sent where they changed.
const SHOW_TICKS: i64 = 10;

thread_local! {
    /// The figures each block's clients have.
    static SHOWN: RefCell<HashMap<(String, [i32; 3]), Compound>> = RefCell::new(HashMap::new());
}

/// Sends what goggles show of the grid's blocks, where it changed.
fn show(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let long = |v: u64| Tag::Long(v.min(i64::MAX as u64) as i64);
    let figures: Vec<([i32; 3], Compound)> = with_grid(dim, |g| {
        let mut out = Vec::new();
        let mut groups: HashMap<[i32; 3], (u64, u64)> = HashMap::new();
        for (&pos, node) in &g.nodes {
            let data = match node.kind {
                NodeKind::ModularAccumulator => {
                    let (stored, capacity) = *groups.entry(pos).or_insert_with(|| {
                        let (stored, capacity, _) = g.accumulator_stats(pos);
                        (stored, capacity)
                    });
                    for block in g.accumulator_multiblock(pos) {
                        groups.insert(block, (stored, capacity));
                    }
                    Compound::from([
                        (accumulator::STORED.into(), long(stored)),
                        (accumulator::CAPACITY.into(), long(capacity)),
                    ])
                }
                kind if kind.is_wire_endpoint() => {
                    Compound::from([(connector::FLOW.into(), long(node.flow_fe))])
                }
                NodeKind::TeslaCoil => {
                    Compound::from([(tesla::TIME.into(), Tag::Long(tesla::time_left(dim, pos)))])
                }
                _ => continue,
            };
            out.push((pos, data));
        }
        out
    });
    for (pos, data) in figures {
        let key = (dim.to_owned(), pos);
        if SHOWN.with_borrow(|s| s.get(&key) == Some(&data)) {
            continue;
        }
        if let Some(be) = host.block_entity(level, pos)
            && be.merge_data(host, data.clone()).is_ok()
        {
            SHOWN.with_borrow_mut(|s| s.insert(key, data));
        }
    }
}

/// Wires whose one end a contraption picked up drop as a spool at the end that stayed; those it
/// carries both ends of stay in the ends' block entities.
fn settle_lifted_wires(dim: &str) {
    let lifted =
        LIFTED.with_borrow_mut(|l| l.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
    for (_, end, wire) in lifted {
        let other = if wire.a == end { wire.b } else { wire.a };
        if with_grid(dim, |g| g.nodes.contains_key(&other)) {
            DROPPED_WIRES.with_borrow_mut(|d| d.push((dim.to_owned(), other, wire.kind)));
        }
    }
}

/// Takes up what blocks new to the grid kept in their block entities while a contraption carried
/// them: a motor's speed, and the wires between connectors it put down together.
fn welcome_arrived(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let arrived =
        ARRIVED.with_borrow_mut(|a| a.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
    let mut landed: Vec<connector::Landed> = Vec::new();
    for (_, pos, carried) in arrived {
        let Some(data) = host.block_entity(level, pos).and_then(|be| be.data(&*host)) else {
            continue;
        };
        with_grid(dim, |g| {
            if let Some(node) = g.nodes.get_mut(&pos)
                && node.kind.is_motor()
                && let Some(rpm) = saved_rpm(&data)
            {
                node.motor_target_rpm = rpm;
                node.motor_sync_pending = true;
            }
        });
        if carried {
            let wires = decode_wire_links(&data);
            landed.push((pos, wires.into_iter().map(|w| (w.delta, w.kind)).collect()));
        }
    }
    for (a, b, kind) in connector::rejoin(&landed) {
        if with_grid(dim, |g| g.restore_link(a, b, kind)) {
            WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim.to_owned(), a)));
        }
    }
}

/// A motor's target speed as its block entity keeps it.
fn saved_rpm(data: &Compound) -> Option<i32> {
    match data.get(&"TargetRpm".into()) {
        Some(Tag::Int(rpm)) => Some((*rpm).clamp(-256, 256)),
        _ => None,
    }
}

/// The speed set on an Electric Pump's value box.
#[cfg(not(test))]
fn pump_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<i32> {
    create::api::settings::get_value(host, level, pos)
}

#[cfg(test)]
fn pump_rpm(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> Option<i32> {
    None
}

#[cfg(not(test))]
fn is_wrench(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(_host: &dyn mod_api::Host, _stack: &ItemStack) -> bool {
    false
}

/// The line a machine adds under Create's: `key`, then its FE a tick
/// (`AlternatorBlockEntity.addToGoggleTooltip`, `ElectricMotorBlockEntity.addToGoggleTooltip`).
fn rate_lines(key: &str, fe: u64) -> Vec<(u8, Text)> {
    use figures::{styled, translate};
    let rate = format!("{}⚡/t ", figures::short(fe as i64));
    vec![
        (0, styled(translate(key), "gray")),
        (
            1,
            Text::literal("")
                .append(styled(Text::literal(rate), "aqua"))
                .append(styled(translate("create.gui.goggles.at_current_speed"), "dark_gray")),
        ),
    ]
}

/// The pump's value box, the displays, the belts and the goggle lines.
#[cfg(not(test))]
fn with_create(r: &mut dyn Registrar, pump: &mod_api::BlockEntityTypeKey) {
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};
    use create::api::settings::{ScrollValueSpec, ValueBoxPlacement, register_scroll_value};

    // `ElectricPumpBlockEntity.addBehaviours`: on the four sides along the pump.
    let sides = ValueBoxPlacement::centred().with_side_active(|side, q| {
        let facing = q
            .properties
            .iter()
            .find(|(name, _)| *name == "facing")
            .and_then(|(_, value)| create_kinetics::parse_direction(value));
        facing.is_none_or(|f| f != side && create_kinetics::opposite(f) != side)
    });
    let speed = ScrollValueSpec::new("Speed", 0, 256, 32, 1)
        .with_milestone(32)
        .with_placement(sides);
    if let Err(e) = register_scroll_value(r, PUMP, pump, speed) {
        log::error!("the Electric Pump's speed setting was refused: {e}");
    }
    accumulator::register();
    tesla::register();

    fn motor(q: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let fe = engine::electric_motor_fe_per_tick(saved_rpm(q.data).unwrap_or(32));
        let own = rate_lines("createaddition.tooltip.energy.consumption", fe);
        lines.extend(own.into_iter().map(|(i, text)| for_goggles(text, i)));
        true
    }
    fn alternator(q: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let Some(rpm) = create_kinetics::client_speed(q.host(), q.level(), q.pos()) else {
            return false;
        };
        let own = rate_lines("createaddition.tooltip.energy.production", alternator_fe_from_rpm(rpm));
        lines.extend(own.into_iter().map(|(i, text)| for_goggles(text, i)));
        true
    }
    for (block, lines) in [
        ("createaddition:electric_motor", motor as create::api::goggles::GoggleTooltipFn),
        ("createaddition:alternator", alternator),
    ] {
        if let Err(e) = register_goggle_tooltip(block, lines) {
            log::error!("{block}'s goggle lines were refused: {e}");
        }
    }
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

fn lookup_charging(item_id: &str) -> Option<ChargingRecipeEntry> {
    RECIPES.with_borrow(|r| {
        r.charging
            .iter()
            .find(|rec| rec.inputs.iter().any(|i| i == item_id))
            .cloned()
    })
}

fn lookup_polishing(item_id: &str) -> Option<ItemStack> {
    RECIPES.with_borrow(|r| {
        r.polishing
            .iter()
            .find(|(inputs, _)| inputs.iter().any(|i| i == item_id))
            .map(|(_, out)| out.clone())
    })
}

fn lookup_liquid_fuel(fluid_key: Option<FluidKey>, fluid_id: Option<&str>) -> Option<(u32, bool)> {
    if let Some(fk) = fluid_key
        && let Some(hit) = RECIPES.with_borrow(|r| {
            r.liquid_burning
                .iter()
                .find(|rec| rec.fluid_keys.contains(&fk))
                .map(|rec| (rec.burn_time, rec.superheated))
        })
    {
        return Some(hit);
    }
    fluid_id.and_then(liquid_burner_fuel)
}

fn sync_all_connector_wire_tags(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let by_conn = GRIDS.with_borrow(|grids| {
        grids
            .get(dim)
            .map(EnergyGrid::endpoint_wire_links)
            .unwrap_or_default()
    });
    for (pos, links) in by_conn {
        let new_tag = encode_wire_links_tag(pos, &links);
        if let Some(be) = host.block_entity(level, pos) {
            let already_matches = be
                .data(&*host)
                .and_then(|d| d.get(&WIRE_LINKS_TAG.into()).cloned())
                == Some(new_tag.clone());
            if !already_matches {
                let _ = be.merge_data(host, Compound::from([(WIRE_LINKS_TAG.into(), new_tag)]));
                let _ = level.send_block_updated(host, pos);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pump of an earlier version gets an empty block entity; what the grid saved of it stays.
    #[test]
    fn a_pump_given_its_block_entity_keeps_its_energy() {
        let mut grid = EnergyGrid::default();
        for saved in [0, 700, 5_000, 20_000] {
            let pump = grid.ensure_node([0, 64, 0], NodeKind::ElectricPump);
            // As `read_state` leaves it. An earlier version's pump held up to 20,000 FE.
            (pump.stored_fe, pump.last_synced_fe) = (saved, saved);
            let data = synced_buffer(pump);
            let Some(Tag::Int(buffer)) = data.get(&"energy".into()) else { panic!("energy") };
            let cap = pump.kind.capacity_fe();
            assert_eq!(*buffer as u64, saved.min(cap));
            let after = sync_external_delta(pump.stored_fe, cap, pump.last_synced_fe, *buffer as u64);
            assert_eq!(after, saved.min(cap));
        }
    }

    /// Create's wrench leaves another mod's block alone, so each block it should pick up is named.
    #[test]
    fn a_sneaking_wrench_picks_up_every_machine_and_no_plain_block() {
        for block in WIRE_ENDPOINT_BLOCKS.into_iter().chain(ENERGY_BLOCKS.map(|b| b.0)) {
            let made_by_hand = !matches!(
                block,
                "createaddition:accumulator" | "createaddition:creative_energy"
            );
            assert_eq!(wrench_picks_up(block), made_by_hand, "{block}");
        }
        assert!(wrench_picks_up("createaddition:barbed_wire"));
        assert!(!wrench_picks_up("createaddition:electrum_block"));
        assert!(!wrench_picks_up("create:barbed_wire"));
    }

    #[test]
    fn wire_links_nbt_round_trip_and_deduplication() {
        let origin = [10, 64, 20];
        let encoded = encode_wire_links_tag(
            origin,
            &[
                ([5, 64, 20], WireKind::Copper),
                ([15, 64, 20], WireKind::Gold),
                ([10, 68, 20], WireKind::Electrum),
                ([10, 64, 28], WireKind::Festive),
            ],
        );
        let nbt = Compound::from([(WIRE_LINKS_TAG.into(), encoded)]);
        let all = decode_wire_links(&nbt);
        assert_eq!(all.len(), 4);
        assert_eq!(
            all[0],
            ConnectorWireLink {
                delta: [-5, 0, 0],
                kind: WireKind::Copper,
                color: WireKind::Copper.color(),
            }
        );
        assert_eq!(
            all[1],
            ConnectorWireLink {
                delta: [5, 0, 0],
                kind: WireKind::Gold,
                color: WireKind::Gold.color(),
            }
        );
        assert_eq!(
            all[2],
            ConnectorWireLink {
                delta: [0, 4, 0],
                kind: WireKind::Electrum,
                color: WireKind::Electrum.color(),
            }
        );
        assert_eq!(
            all[3],
            ConnectorWireLink {
                delta: [0, 0, 8],
                kind: WireKind::Festive,
                color: WireKind::Festive.color(),
            }
        );

        // Only positive lexicographical deltas are drawn from `origin`.
        let drawable = decode_drawable_wire_links(&nbt);
        assert_eq!(drawable.len(), 3);
        assert!(drawable.iter().all(|l| l.delta != [-5, 0, 0]));

        // Duplicate entries and zero-delta self-links are filtered out safely.
        let dup = Compound::from([(
            WIRE_LINKS_TAG.into(),
            Tag::List(vec![
                Tag::Compound(Compound::from([
                    ("dx".into(), Tag::Int(0)),
                    ("dy".into(), Tag::Int(0)),
                    ("dz".into(), Tag::Int(0)),
                    ("kind".into(), Tag::String("copper".into())),
                ])),
                Tag::Compound(Compound::from([
                    ("dx".into(), Tag::Int(4)),
                    ("dy".into(), Tag::Int(0)),
                    ("dz".into(), Tag::Int(0)),
                    ("kind".into(), Tag::String("electrum".into())),
                    ("color".into(), Tag::Int(WireKind::Electrum.color() as i32)),
                ])),
                Tag::Compound(Compound::from([
                    ("dx".into(), Tag::Int(4)),
                    ("dy".into(), Tag::Int(0)),
                    ("dz".into(), Tag::Int(0)),
                    ("kind".into(), Tag::String("copper".into())),
                ])),
                Tag::Int(42),
            ]),
        )]);
        let deduped = decode_drawable_wire_links(&dup);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].kind, WireKind::Electrum);
        assert_eq!(deduped[0].color, WireKind::Electrum.color());

        assert!(decode_wire_links(&Compound::new()).is_empty());
    }

    #[test]
    fn motor_running_and_rpm_survive_saved_state_round_trip() {
        GRIDS.with_borrow_mut(HashMap::clear);
        let dim = "minecraft:overworld";
        let pos = [4, 64, -8];
        GRIDS.with_borrow_mut(|grids| {
            let grid = grids.entry(dim.to_owned()).or_default();
            let motor = grid.ensure_node(pos, NodeKind::ElectricMotor);
            motor.stored_fe = 90;
            motor.motor_target_rpm = -128;
            motor.motor_running = true;
        });

        let saved = write_state();
        GRIDS.with_borrow_mut(HashMap::clear);
        read_state(&saved);

        GRIDS.with_borrow(|grids| {
            let motor = &grids[dim].nodes[&pos];
            assert_eq!(motor.stored_fe, 90);
            assert_eq!(motor.motor_target_rpm, -128);
            assert!(motor.motor_running);
            assert!(motor.motor_sync_pending);
        });
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createaddition", Box::new(super::CraftsAndAdditions))]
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
