//! Create Crafts & Additions native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers `createaddition:rolling`, `createaddition:charging`, and `createaddition:liquid_burning`
//! recipe types, simulates electrical networks across connectors/wires/accumulators/alternators/
//! electric & servo motors/electric pumps/Tesla coils/light connectors/redstone relays, and
//! implements rolling mill processing, Tesla coil charging, diamond grit sandpaper, and wrench
//! adjustments.

mod create_kinetics;
mod engine;
mod held;
mod placement;
mod rolling_mill;
mod saved;

use engine::{
    ConnectorMode, EnergyGrid, NodeKind, WireKind, WireSpec, alternator_fe_from_rpm,
    beam_segment_quads, catenary_segments, liquid_burner_fuel, next_connector_mode,
    rotate_facing_around_face, rotate_horizontal, rotate_servo_orientation, should_draw_wire_link,
    sync_external_delta,
};
use mod_api::{
    self, BlockChangedEvent, BlockEntityDrawContext, BlockEntityPart,
    BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, ClientHost, Compound,
    Direction, ENERGY, EnergyHandler, EntityInsideEvent, FLUIDS, Flow, FluidKey, Hand, Hooks,
    HostBlockStates, HostSide, HostTransaction, Identifier, InteractionResult, ItemPart, ItemStack,
    LevelHost, LevelRandomHost, LevelRef, LevelTickPostEvent, LevelWriteHost, ModEnergyBuffer,
    ModFluidTanks, NeighborChangedEvent, OnPlaceEvent, Registrar, RegistrationContext,
    ReloadContext, ResourceHandler, RightClickBlockEvent, ServerHost, ServerStoppedEvent,
    SoundSource, Tag, TagMembers, TagsUpdateCause, TagsUpdatedEvent, Text, UseItemEvent,
    UseItemOnEvent, UseOnEvent, fluid_util,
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
    static PENDING_WIRE: RefCell<HashMap<u128, (String, [i32; 3], WireSpec)>> = RefCell::new(HashMap::new());
    static DROPPED_WIRES: RefCell<Vec<(String, [i32; 3], WireKind)>> = const { RefCell::new(Vec::new()) };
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

struct WireConnectorPart;

#[mod_api::sunrise_part]
impl BlockPart for WireConnectorPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for WireConnectorPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let links = event.entity.nbt().get(&WIRE_LINKS_TAG.into())?.clone();
        Some(Compound::from([(WIRE_LINKS_TAG.into(), links)]))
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

const ENERGY_BLOCKS: [(&str, i32, i32, i32); 8] = [
    ("createaddition:modular_accumulator", 4_000_000, 4096, 4096),
    ("createaddition:accumulator", 4_000_000, 4096, 4096),
    ("createaddition:alternator", 20_000, 0, 2048),
    ("createaddition:tesla_coil", 40_000, 4096, 0),
    ("createaddition:electric_motor", 20_000, 2048, 0),
    ("createaddition:servo_motor", 20_000, 2048, 0),
    ("createaddition:electric_pump", 20_000, 2048, 0),
    ("createaddition:creative_energy", 100_000_000, 0, 1_000_000),
];

/// The electric machines' turning parts: the Electric Motor's half shaft (`ElectricMotorRenderer`),
/// the Alternator's two (`AlternatorRenderer`) and the Servo Motor's bearing top
/// (`ServoMotorRenderer`, at rest: its bearing isn't ported).
struct EnergyMachineDraw;

#[mod_api::sunrise_part]
impl BlockPart for EnergyMachineDraw {}

#[mod_api::sunrise_part]
impl BlockEntityPart for EnergyMachineDraw {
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

struct LiquidBurnerPart;

#[mod_api::sunrise_part]
impl BlockPart for LiquidBurnerPart {
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let side = Direction::ALL
            .into_iter()
            .find(|d| d.normal() == click.hit.face);
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side)
            .then_some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for LiquidBurnerPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut burn_left)) = event.subject.with_view(|v| {
            let burn_left = match v.nbt().get(&"BurnTime".into()) {
                Some(Tag::Int(t)) => *t,
                _ => 0,
            };
            (v.position(), v.level(), burn_left)
        }) else {
            return;
        };
        let host = event.subject.host();
        let mut changed = false;
        if burn_left > 0 {
            burn_left -= 1;
            changed = true;
        } else if let Some(cap) = level.capability(host, &FLUIDS, pos, None)
            && cap.amount(host, 0) >= 100
            && let Some(res) = cap.resource(host, 0)
        {
            let fluid_key = res.fluid().key();
            let fluid_id = match res.fluid() {
                mod_api::FluidIdentity::Resolved(k) => k.id(&*host).map(str::to_owned),
                mod_api::FluidIdentity::Unresolved(u) => Some(u.id().as_str().to_owned()),
                _ => None,
            };
            if let Some((ticks, superheated)) = lookup_liquid_fuel(fluid_key, fluid_id.as_deref()) {
                let drained = host
                    .transaction(|host, tx| cap.extract_at(host, tx, 0, &res, 100))
                    .unwrap_or(0);
                if drained >= 100 {
                    burn_left = (ticks / 10).max(1) as i32;
                    changed = true;
                    event.subject.with_view(|mut v| {
                        v.set_nbt(
                            "Superheated".into(),
                            Some(Tag::Byte(if superheated { 1 } else { 0 })),
                        );
                    });
                }
            }
        }
        if changed {
            event.subject.with_view(|mut v| {
                v.set_nbt("BurnTime".into(), Some(Tag::Int(burn_left)));
            });
        }
    }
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
        if let Err(e) = r.block_entity_part(&energy_be, EnergyMachineDraw) {
            log::error!("the electric machines' draw was refused: {e:?}");
        }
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
        let lbb_key = r.block_key("createaddition:liquid_blaze_burner");
        let mut lbb_tanks = ModFluidTanks::default();
        lbb_tanks.tanks = vec![4_000];
        lbb_tanks.faces = std::array::from_fn(|_| vec![0]);
        lbb_tanks.inputs = vec![0];
        lbb_tanks.outputs = vec![0];
        r.block_fluids(&lbb_key, lbb_tanks);
        r.block_part(lbb_key, LiquidBurnerPart);
        let lbb_be = r
            .block_entity_type("liquid_blaze_burner")
            .blocks(&["createaddition:liquid_blaze_burner"])
            .build();
        let _ = r.block_entity_part(&lbb_be, LiquidBurnerPart);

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
        GRIDS.with_borrow_mut(HashMap::clear);
        PENDING_WIRE.with_borrow_mut(HashMap::clear);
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

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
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
        GRIDS.with_borrow_mut(|grids| {
            let grid = grids.entry(dim.clone()).or_default();
            if old_kind.is_some() {
                let dropped = grid.remove_node(pos);
                if !dropped.is_empty() {
                    WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim.clone(), pos)));
                }
                for wire in dropped {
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
        let mut conn_modes: Vec<([i32; 3], ConnectorMode)> = Vec::new();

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
            } else if *kind == NodeKind::RedstoneRelay {
                let powered = level.has_neighbor_signal(host, *pos);
                relay_states.push((*pos, powered));
            } else if kind.is_connector()
                && let Some(st) = level.block_state(&*host, *pos)
            {
                let facts = host.block_states();
                if let Ok(Some(m)) = st.property(&facts, "mode") {
                    conn_modes.push((*pos, ConnectorMode::from_prop(m)));
                }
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
            for (pos, mode) in conn_modes {
                if let Some(node) = grid.nodes.get_mut(&pos) {
                    node.connector_mode = mode;
                }
            }
            grid.tick()
        });

        // Electric Pumps: consume 20 FE to pump up to 100 mB from behind to front.
        let pump_positions: Vec<[i32; 3]> = GRIDS.with_borrow(|grids| {
            grids
                .get(&dim)
                .map(|g| {
                    g.nodes
                        .iter()
                        .filter(|(_, n)| n.kind == NodeKind::ElectricPump && n.stored_fe >= 20)
                        .map(|(&p, _)| p)
                        .collect()
                })
                .unwrap_or_default()
        });
        for pos in pump_positions {
            if try_run_electric_pump(host, level, pos) {
                GRIDS.with_borrow_mut(|grids| {
                    if let Some(g) = grids.get_mut(&dim)
                        && let Some(n) = g.nodes.get_mut(&pos)
                    {
                        n.stored_fe = n.stored_fe.saturating_sub(20);
                    }
                });
            }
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
                    let _ = be.merge_data(
                        host,
                        Compound::from([("energy".into(), Tag::Int(want_fe as i32))]),
                    );
                }
            }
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
                facts.states_of(key).and_then(|r| r.iter().next())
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
            && let Some(spec) = WireSpec::from_spool_item(item_id)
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

        // 3. Tesla Coil charging (preserves full ItemStack components like stored enchantments).
        if block_id == "createaddition:tesla_coil"
            && let Some(ref item_id) = held_id
            && let Some((out_stack, cost_fe)) = lookup_charging(item_id)
        {
            let drained = GRIDS.with_borrow_mut(|grids| {
                grids
                    .get_mut(&dim)
                    .is_some_and(|g| g.drain_component(click.pos, cost_fe))
            });
            if drained {
                if !held::use_one(host, player, click.hand) {
                    return Flow::Continue;
                }
                let _ = player.give_stack(host, out_stack);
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
            } else {
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "createaddition.sunrise.tesla_coil.needs_fe",
                        vec![Text::literal(cost_fe.to_string())],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 4. Modular Accumulator multiblock charge inspection with empty hand.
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

        // 5. Electric & Servo Motor: bare-hand click adjusts target RPM (+16, sneak -16).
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

        // 6. Liquid Blaze Burner: bare-hand status.
        if block_id == "createaddition:liquid_blaze_burner"
            && held_id.is_none()
            && let Some(be) = host.block_entity(level, click.pos)
        {
            let data = be.data(&*host).unwrap_or_default();
            let burn = match data.get(&"BurnTime".into()) {
                Some(Tag::Int(t)) => *t,
                _ => 0,
            };
            let (cur_fluid, cur_mb) = match level.capability(host, &FLUIDS, click.pos, None) {
                Some(cap) => {
                    let amt = cap.amount(host, 0);
                    let fid = (amt > 0)
                        .then(|| {
                            cap.resource(host, 0).and_then(|r| match r.fluid() {
                                mod_api::FluidIdentity::Resolved(k) => {
                                    k.id(&*host).map(str::to_owned)
                                }
                                mod_api::FluidIdentity::Unresolved(u) => {
                                    Some(u.id().as_str().to_owned())
                                }
                                _ => None,
                            })
                        })
                        .flatten();
                    (fid, amt)
                }
                None => (None, 0),
            };
            let msg = if let Some(fid) = cur_fluid {
                Text::translate(
                    "createaddition.sunrise.burner.status",
                    vec![
                        Text::literal(fid),
                        Text::literal(cur_mb.to_string()),
                        Text::literal(burn.to_string()),
                    ],
                )
            } else {
                Text::translate(
                    "createaddition.sunrise.burner.empty",
                    vec![Text::literal(burn.to_string())],
                )
            };
            let _ = player.action_bar(host, msg);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 7. Wrench adjustments on Create Crafts & Additions blocks.
        if held_id.as_deref() == Some("create:wrench") && block_id.starts_with("createaddition:") {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let (updated, mode_key) = {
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
                        let key = match next {
                            "push" => "createaddition.sunrise.connector.mode.push",
                            "pull" => "createaddition.sunrise.connector.mode.pull",
                            _ => "createaddition.sunrise.connector.mode.none",
                        };
                        (state.with(&facts, "mode", next).ok(), Some(key))
                    }
                } else if !sneaking && block_id == "createaddition:servo_motor" {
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
                } else if !sneaking
                    && block_id == "createaddition:rolling_mill"
                    && matches!(click.hit.face, [0, 1, 0] | [0, -1, 0])
                    && let Ok(Some(facing)) = state.property(&facts, "facing")
                {
                    (
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok(),
                        None,
                    )
                } else if !sneaking
                    && block_id != "createaddition:rolling_mill"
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

fn try_run_electric_pump(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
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
            let try_amt = amt.min(100);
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
                    Tag::String(l.spec.kind.spool_item().into()),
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
                saved::text(c, "Spool").and_then(|s| WireSpec::from_spool_item(&s)),
            ) && grids.entry(dim.clone()).or_default().connect(a, b, spec).is_ok()
            {
                WIRE_SYNC_DIRTY.with_borrow_mut(|s| s.push((dim, a)));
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

fn lookup_charging(item_id: &str) -> Option<(ItemStack, u64)> {
    RECIPES.with_borrow(|r| {
        r.charging
            .iter()
            .find(|rec| rec.inputs.iter().any(|i| i == item_id))
            .map(|rec| (rec.output.clone(), rec.energy_fe))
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
