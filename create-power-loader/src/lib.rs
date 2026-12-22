//! Create: Power Loader native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod held;
mod moving;
mod placement;
mod saved;
mod station;

use core::ops::ControlFlow;
use engine::{
    GRACE_TICKS, Plan, UPDATE_TICKS, chunk_load_radius, cycle_facing, filled_loader_for_empty,
    is_active_loader_block, loaded_chunks, plan, ticket_delta,
};
use mod_api::{
    self, BlockChangedEvent, BlockState, BlockUpdateFlags, EntityRef, Flow, Hand, Hooks, HostBlockStates,
    HostSide, InteractionResult, ItemInteractMobEvent, ItemPart, LevelHost, LevelRef,
    LevelTickPostEvent, NeighbourUpdate, RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag,
    Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

static TICKETS: std::sync::OnceLock<mod_api::TicketController> = std::sync::OnceLock::new();

#[derive(Clone, Debug)]
struct LoaderEntry {
    block: String,
    chunks: Vec<[i32; 2]>,
    synced: bool,
    /// Whether it loads by its speed, or by the train at its station (`canLoadChunks`,
    /// `isLoaderActive`): what comparators read. Not saved: `None` until it is known.
    active: Option<bool>,
    /// For how long it has not turned fast enough (`chunkUnloadCooldown`).
    stopped: i32,
    /// The station it is attached to.
    station: Option<[i32; 3]>,
}

impl LoaderEntry {
    fn new(block: String, chunks: Vec<[i32; 2]>, station: Option<[i32; 3]>) -> Self {
        Self { block, chunks, synced: false, active: None, stopped: 0, station }
    }

    /// The chunks it holds next under `plan`, at one look every [`UPDATE_TICKS`].
    fn next_chunks(&mut self, pos: [i32; 3], plan: Plan) -> Vec<[i32; 2]> {
        match plan {
            Plan::Load(radius) => {
                self.stopped = 0;
                loaded_chunks(pos, radius)
            }
            Plan::Stop if self.stopped < GRACE_TICKS => {
                self.stopped += UPDATE_TICKS;
                self.chunks.clone()
            }
            Plan::Stop | Plan::Release => Vec::new(),
            Plan::Wait => self.chunks.clone(),
        }
    }
}

thread_local! {
    static RELEASED: RefCell<Vec<(String, [i32; 3], Vec<[i32; 2]>)>> = const { RefCell::new(Vec::new()) };
    static LOADERS: RefCell<HashMap<(String, [i32; 3]), LoaderEntry>> =
        RefCell::new(HashMap::new());
}

struct GhastCaptureItem;

#[mod_api::sunrise_part]
impl ItemPart for GhastCaptureItem {
    fn item_interact_mob(
        &self,
        host: HostSide,
        event: &mut ItemInteractMobEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.kind != "minecraft:ghast" {
            return None;
        }
        let item_id = match host {
            HostSide::Server(ref h) => event.stack.item().id(&**h).map(str::to_owned),
            HostSide::Client(ref h) => event.stack.item().id(&**h).map(str::to_owned),
        }?;
        let filled_id = filled_loader_for_empty(&item_id)?;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?;
        let level = player.level(&*host)?;
        let target_id = u32::try_from(event.entity).ok()?;
        let mut ghast: Option<EntityRef> = None;
        let _ = level.visit_all_entities(&*host, &mut |e| {
            if e.id() == target_id {
                ghast = Some(e);
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        let ghast = ghast?;
        if ghast.is_alive(&*host) == Some(false) {
            return None;
        }
        let sound_pos = ghast
            .position(&*host)
            .or_else(|| player.entity().position(&*host));
        let filled_stack = held::stack(&*host, filled_id, 1)?;
        if !ghast.discard(host) {
            return None;
        }
        let creative = player.is_creative(&*host) == Some(true);
        if creative {
            let _ = player.give_stack(host, filled_stack);
        } else {
            if !held::use_one(host, player, event.hand) {
                return None;
            }
            if let Ok(Some(leftover)) = player.give_stack(host, filled_stack)
                && let Some(pos) = sound_pos
            {
                let block_pos = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                let _ = level.pop_resource(host, block_pos, leftover);
            }
        }
        if let Some(pos) = sound_pos {
            level.play_sound(
                host,
                "minecraft:block.respawn_anchor.charge",
                pos,
                SoundSource::Players,
                0.8,
                1.2,
                None,
            );
        }
        let _ = player.action_bar(
            host,
            Text::translate("create_power_loader.sunrise.ghast_captured", vec![]),
        );
        Some(InteractionResult::Success)
    }
}

/// The chunk loaders' partial models: each core, attached or not, active or not, and the station
/// attachment (`CPLPartialModels`).
const PARTIAL_MODELS: [&str; 9] = [
    "create_power_loader:block/andesite_chunk_loader/core_active",
    "create_power_loader:block/andesite_chunk_loader/core_inactive",
    "create_power_loader:block/andesite_chunk_loader/core_attached_active",
    "create_power_loader:block/andesite_chunk_loader/core_attached_inactive",
    "create_power_loader:block/brass_chunk_loader/core_active",
    "create_power_loader:block/brass_chunk_loader/core_inactive",
    "create_power_loader:block/brass_chunk_loader/core_attached_active",
    "create_power_loader:block/brass_chunk_loader/core_attached_inactive",
    "create_power_loader:block/station_attachment",
];

/// The core a loader shows (`getCorePartial`).
fn core_model(brass: bool, attached: bool, active: bool) -> &'static str {
    let i = usize::from(brass) * 4 + usize::from(attached) * 2 + usize::from(!active);
    PARTIAL_MODELS[i]
}

/// The core's turning speed for a loader turning at `rpm` (`AbstractChunkLoaderRenderer`: a
/// sixteenth of it, at most half an RPM while idle, between 0.1 and 8 either way).
fn core_rpm(rpm: f32, active: bool) -> f32 {
    let mut speed = rpm / 16.0;
    if !active {
        speed = speed.clamp(-0.5, 0.5);
    }
    if speed > 0.0 {
        speed.clamp(0.1, 8.0)
    } else if speed < 0.0 {
        speed.clamp(-8.0, 0.1)
    } else {
        speed
    }
}

/// `AbstractChunkLoaderRenderer`: the half shaft behind the loader (or, attached to a station,
/// the attachment) at its speed, and the core turning slowly about its facing, active while
/// the loader's speed loads chunks, or attached, while the server says it does.
struct LoaderDraw;

/// Whether an attached loader loads chunks, in its block entity's data (`CoreActive`).
const CORE_ACTIVE: &str = "CoreActive";

fn core_active(data: &mod_api::Compound) -> bool {
    matches!(data.get(&CORE_ACTIVE.into()), Some(Tag::Byte(b)) if *b != 0)
}

#[mod_api::sunrise_part]
impl mod_api::BlockPart for LoaderDraw {
    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `getAnalogOutputSignal`: full while it loads chunks.
    fn analog_output(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        let at = (event.dimension.key().id().to_owned(), [event.pos.x, event.pos.y, event.pos.z]);
        let active = LOADERS.with_borrow(|m| m.get(&at).and_then(|e| e.active));
        event.output = if active == Some(true) { 15 } else { 0 };
    }
}

#[mod_api::sunrise_part]
impl mod_api::BlockEntityPart for LoaderDraw {
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<mod_api::Compound> {
        let data = event.entity.nbt();
        let active = Tag::Byte(i8::from(core_active(data)));
        let own = mod_api::Compound::from([(CORE_ACTIVE.into(), active)]);
        Some(create_kinetics::with_synced_keys(data, own))
    }

    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let pos = event.pos;
        let facing = create_kinetics::state_facing(host, event.state).unwrap_or(mod_api::Direction::Up);
        let attached =
            create_kinetics::state_property(host, event.state, "attached").as_deref() == Some("true");
        let brass = event.block == "create_power_loader:brass_chunk_loader";
        let rpm = create_kinetics::client_rpm(host, pos);
        let active = if attached {
            core_active(event.entity.nbt())
        } else {
            chunk_load_radius(event.block, rpm).is_some()
        };
        let axis = create_kinetics::TurnAxis::of(facing);
        let back = create_kinetics::opposite(facing);
        let draw = &mut *event.draw;
        let shaft = if attached {
            create_kinetics::draw_model_turning(draw, pos, PARTIAL_MODELS[8], Some(back), axis, false, rpm)
        } else {
            create_kinetics::draw_half_shaft(host, draw, pos, back, rpm)
        };
        let core = create_kinetics::draw_model_turning(
            draw,
            pos,
            core_model(brass, attached, active),
            Some(facing),
            axis,
            false,
            core_rpm(rpm, active),
        );
        if shaft || core {
            create_kinetics::keep_unless_flashing(draw, pos);
        }
    }
}

#[derive(Default)]
struct PowerLoader;

#[mod_api::sunrise_mod]
impl Hooks for PowerLoader {
    fn standalone_models(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, &PARTIAL_MODELS);
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, &PARTIAL_MODELS);
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        station::register_placement(r);
        placement::register(r);
        let _ = TICKETS.set(r.register_ticket_controller("loaders", None));
        moving::register(r);
        saved::register(r, "create_power_loader:machines");
        for empty_item in [
            "create_power_loader:empty_andesite_chunk_loader",
            "create_power_loader:empty_brass_chunk_loader",
        ] {
            let key = r.item_key(empty_item);
            r.item_part(key, GhastCaptureItem);
        }
        let loader_be = r
            .block_entity_type("chunk_loader")
            .blocks(&[
                "create_power_loader:andesite_chunk_loader",
                "create_power_loader:brass_chunk_loader",
            ])
            .build();
        if let Err(e) = r.block_entity_part(&loader_be, LoaderDraw) {
            log::error!("the chunk loaders' draw was refused: {e:?}");
        }
        #[cfg(not(test))]
        {
            use create::api::kinetics::{KineticPart, register_part};
            for loader in [
                "create_power_loader:andesite_chunk_loader",
                "create_power_loader:brass_chunk_loader",
            ] {
                let part = register_part(r, loader, &loader_be, |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::Up);
                    let mut part = KineticPart::half(create_kinetics::opposite(face)).with_impact(16.0);
                    if q.property("attached") == Some("true") {
                        // `hasShaftTowards`: the station has the place of the shaft.
                        part.shafts = [false; 6];
                    }
                    Some(part)
                });
                if let Err(e) = part {
                    log::error!("{loader} was refused as a kinetic part: {e}");
                }
                if let Err(e) = create::api::goggles::register_goggle_tooltip(loader, too_slow) {
                    log::error!("the goggle tooltip of {loader} was refused: {e}");
                }
            }
        }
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
        moving::forget();
        RELEASED.with_borrow_mut(Vec::clear);
        LOADERS.with_borrow_mut(HashMap::clear);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::ServerTickEvent<'_>) {
        if let mod_api::ServerTickPhase::ServerTickEnd { world_running, .. } = event.phase {
            moving::finish_tick(host, world_running);
        }
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let old_l = level
            .state_block(event.old)
            .is_some_and(is_active_loader_block);
        let new_l = level
            .state_block(event.new)
            .filter(|n| is_active_loader_block(n))
            .map(str::to_owned);
        if old_l && new_l.is_none() {
            if let Some(entry) = LOADERS.with_borrow_mut(|m| m.remove(&(dim.clone(), pos))) {
                // Let go in the level's next tick, where the level can be written.
                RELEASED.with_borrow_mut(|r| r.push((dim, pos, entry.chunks)));
            }
        } else if let Some(bid) = new_l {
            LOADERS.with_borrow_mut(|m| {
                let entry = m
                    .entry((dim, pos))
                    .or_insert_with(|| LoaderEntry::new(String::new(), Vec::new(), None));
                entry.block = bid;
                entry.synced = false;
            });
        } else if [event.old, event.new].iter().any(|s| level.state_block(*s) == Some(station::STATION)) {
            // `neighborChanged`: the loaders beside a station look at it again.
            LOADERS.with_borrow_mut(|m| {
                for side in station::SIDES {
                    if let Some(entry) = m.get_mut(&(dim.clone(), station::step(pos, side))) {
                        entry.synced = false;
                    }
                }
            });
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
        let entries: Vec<([i32; 3], LoaderEntry)> = LOADERS.with_borrow(|m| {
            m.iter()
                .filter(|((d, _), _)| d == &dim)
                .map(|((_, p), e)| (*p, e.clone()))
                .collect()
        });
        let released =
            RELEASED.with_borrow_mut(|r| r.extract_if(.., |(d, ..)| *d == dim).collect::<Vec<_>>());
        for (_, pos, chunks) in released {
            hold(host, level, pos, &chunks, false);
        }
        let now = level.game_time(&*host).unwrap_or(0);
        let due = now.rem_euclid(i64::from(UPDATE_TICKS)) == 0;
        // The railway is read once, and only for a loader at a station.
        let mut trains = None;
        for (pos, mut entry) in entries {
            if entry.synced && !due {
                continue;
            }
            let state = level.block_state(&*host, pos);
            if let Some(state) = state {
                let actual_id = state.block().id(&*host).map(str::to_owned).unwrap_or_default();
                if !is_active_loader_block(&actual_id) {
                    hold(host, level, pos, &entry.chunks, false);
                    LOADERS.with_borrow_mut(|m| m.remove(&(dim.clone(), pos)));
                    continue;
                }
                entry.block = actual_id;
                entry.station = station::station_of(&*host, level, pos, state);
                attach(host, level, pos, state, entry.station.is_some());
            } else if entry.station.is_none() {
                // On server restart, re-assert previously active chunk tickets immediately so
                // unloaded loader chunks wake up on the first tick.
                if !entry.synced && !entry.chunks.is_empty() {
                    hold(host, level, pos, &entry.chunks, true);
                }
                continue;
            }
            let train = entry.station.map(|at| {
                let trains = trains.get_or_insert_with(station::with_trains);
                trains.as_ref().map(|t| t.contains(&(dim.clone(), at)))
            });
            let rpm = if train.is_none() {
                create_kinetics::own_or_adjacent_rpm(&*host, level, pos)
            } else {
                0.0
            };
            let next = plan(&entry.block, rpm, train);
            let want = entry.next_chunks(pos, next);
            let (added, removed) = ticket_delta(&entry.chunks, &want, !entry.synced);
            hold(host, level, pos, &added, true);
            hold(host, level, pos, &removed, false);
            let was = entry.active;
            entry.active = match next {
                Plan::Wait => was,
                _ => Some(matches!(next, Plan::Load(_))),
            };
            entry.chunks = want;
            // A station's loader the railway isn't there for yet looks again next tick.
            entry.synced = next != Plan::Wait;
            let (active, attached) = (entry.active, entry.station.is_some());
            LOADERS.with_borrow_mut(|m| m.insert((dim.clone(), pos), entry));
            if let Some(state) = level.block_state(&*host, pos)
                && let Some(active) = active
            {
                show_active(host, level, pos, attached && active);
                if was != Some(active) {
                    let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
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
        if !block_id.starts_with("create_power_loader:") {
            return Flow::Continue;
        }
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        if click.stack.is_some_and(|s| is_wrench(&*host, s)) {
            if sneaking {
                return Flow::Continue;
            }
            let next_state = {
                let facts = host.block_states();
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .and_then(|f| state.with(&facts, "facing", cycle_facing(f)).ok())
            };
            if let Some(next_state) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.wood.place",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    0.7,
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }

        // Only inspect with an empty hand; holding any block/shaft/item lets normal placement run.
        if click.stack.is_some() {
            return Flow::Continue;
        }

        if !is_active_loader_block(&block_id) {
            let _ = player.tell(
                host,
                Text::translate("create_power_loader.sunrise.empty", vec![]),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, click.pos);
        let attached = station::station_of(&*host, level, click.pos, state).is_some();
        let active = LOADERS
            .with_borrow(|m| m.get(&(dim.clone(), click.pos)).and_then(|e| e.active))
            .unwrap_or(false);
        let msg = match chunk_load_radius(&block_id, rpm) {
            _ if attached => Text::translate(
                if active {
                    "create_power_loader.sunrise.station_active"
                } else {
                    "create_power_loader.sunrise.station_idle"
                },
                vec![],
            ),
            Some(r) => {
                let side = r * 2 + 1;
                Text::translate(
                    "create_power_loader.sunrise.active",
                    vec![
                        Text::literal(side.to_string()),
                        Text::literal(side.to_string()),
                        Text::literal(format!("{rpm:.1}")),
                    ],
                )
            }
            None => Text::translate(
                "create_power_loader.sunrise.idle",
                vec![
                    Text::literal(format!("{:.0}", engine::slowest_rpm())),
                    Text::literal(format!("{rpm:.1}")),
                ],
            ),
        };
        let _ = player.tell(host, msg);
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}

/// Keeps the `attached` property as the station behind the loader has it.
fn attach(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState, attached: bool) {
    let is = station::property(&*host, state, "attached").as_deref() == Some("true");
    if is == attached {
        return;
    }
    let next = {
        let facts = host.block_states();
        state.with(&facts, "attached", if attached { "true" } else { "false" })
    };
    if let Ok(next) = next {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, next, flags);
    }
}

/// Tells the clients whether an attached loader loads chunks, when that changed.
fn show_active(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], active: bool) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    if entity.data(&*host).is_none_or(|data| core_active(&data) == active) {
        return;
    }
    let shown = Tag::Byte(i8::from(active));
    let _ = entity.merge_data(host, mod_api::Compound::from([(CORE_ACTIVE.into(), shown)]));
    let _ = level.send_block_updated(host, pos);
}

/// `KineticBlockEntity.addToTooltip`: a loader that turns, but too slowly, says so.
#[cfg(not(test))]
fn too_slow(q: &create::api::goggles::TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
    use create::api::goggles::for_goggles;
    let rpm = create_kinetics::client_rpm(q.host(), q.pos()).abs();
    if rpm == 0.0 || rpm >= engine::slowest_rpm() {
        return false;
    }
    let colored = |text: Text, color: &str| {
        let mut style = mod_api::text::TextStyle::default();
        style.color = Some(color.into());
        text.with_style(style)
    };
    let name = q.state.block().id(q.host()).unwrap_or_default().replace(':', ".");
    let name = Text::translate(format!("block.{name}"), vec![]);
    lines.push(for_goggles(
        colored(Text::translate("create.tooltip.speedRequirement", vec![]), "gold"),
        0,
    ));
    lines.push(for_goggles(
        colored(Text::translate("create.gui.contraptions.not_fast_enough", vec![name]), "gray"),
        0,
    ));
    true
}

/// `create:wrench` and whatever else Create takes for a wrench.
#[cfg(not(test))]
fn is_wrench(host: &dyn ServerHost, stack: &mod_api::ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(host: &dyn ServerHost, stack: &mod_api::ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

/// Takes or lets go the loader's tickets on `chunks`.
fn hold(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], chunks: &[[i32; 2]], on: bool) {
    let Some(&tickets) = TICKETS.get() else {
        return;
    };
    for &chunk in chunks {
        if let Some(chunk) = level.chunk_ref(&*host, chunk) {
            chunk.set_mod_forced(host, tickets, mod_api::TicketOwner::Block(pos), on, false);
        }
    }
}

fn write_state() -> mod_api::Compound {
    let loaders = LOADERS.with_borrow(|m| {
        saved::list(
            m.iter()
                .filter(|(_, entry)| is_active_loader_block(&entry.block))
                .map(|((dim, pos), entry)| {
                    let mut c = saved::at(dim, *pos);
                    saved::put(&mut c, "Block", Tag::String(entry.block.as_str().into()));
                    let flat = entry.chunks.iter().flatten().copied().collect();
                    saved::put(&mut c, "Chunks", Tag::IntArray(flat));
                    if let Some(at) = entry.station {
                        saved::put(&mut c, "Station", Tag::IntArray(at.to_vec()));
                    }
                    c
                }),
        )
    });
    mod_api::Compound::from([("Loaders".into(), loaders)])
}

fn read_state(data: &mod_api::Compound) {
    LOADERS.with_borrow_mut(|m| {
        for c in saved::entries(data, "Loaders") {
            if let (Some(place), Some(block)) = (saved::place(c), saved::text(c, "Block"))
                && is_active_loader_block(&block)
            {
                let chunks = match c.get(&"Chunks".into()) {
                    Some(Tag::IntArray(v)) => v.chunks_exact(2).map(|c| [c[0], c[1]]).collect(),
                    _ => Vec::new(),
                };
                m.insert(place, LoaderEntry::new(block, chunks, saved::position(c, "Station")));
            }
        }
    });
}

#[cfg(test)]
mod draw_tests {
    use super::*;

    #[test]
    fn the_core_turns_a_sixteenth_as_fast_within_its_bounds() {
        assert_eq!(core_rpm(0.0, false), 0.0);
        assert_eq!(core_rpm(32.0, true), 2.0);
        assert_eq!(core_rpm(256.0, true), 8.0);
        assert_eq!(core_rpm(256.0, false), 0.5);
        assert_eq!(core_rpm(0.5, true), 0.1);
        assert_eq!(core_rpm(-32.0, true), -2.0);
    }

    #[test]
    fn each_loader_state_has_its_core() {
        assert_eq!(core_model(false, false, true), PARTIAL_MODELS[0]);
        assert_eq!(core_model(false, true, false), PARTIAL_MODELS[3]);
        assert_eq!(core_model(true, false, false), PARTIAL_MODELS[5]);
        assert_eq!(core_model(true, true, true), PARTIAL_MODELS[6]);
    }
}

#[cfg(test)]
mod loader_tests {
    use super::*;
    use mod_api::{Compound, ModEntry};

    const BRASS: &str = "create_power_loader:brass_chunk_loader";

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_power_loader", Box::new(PowerLoader))]
    }

    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }

    #[test]
    fn a_loader_that_stops_keeps_its_chunks_for_the_grace_period() {
        let mut entry = LoaderEntry::new(BRASS.into(), Vec::new(), None);
        entry.chunks = entry.next_chunks([0; 3], Plan::Load(1));
        assert_eq!(entry.chunks.len(), 9);
        for _ in 0..GRACE_TICKS / UPDATE_TICKS {
            assert_eq!(entry.next_chunks([0; 3], Plan::Stop).len(), 9);
        }
        assert!(entry.next_chunks([0; 3], Plan::Stop).is_empty());
        // Turning again in between starts the period anew.
        entry.chunks = entry.next_chunks([0; 3], Plan::Load(0));
        assert_eq!(entry.next_chunks([0; 3], Plan::Stop).len(), 1);
        assert!(entry.next_chunks([0; 3], Plan::Release).is_empty());
    }

    #[test]
    fn loaders_are_saved_with_their_station_and_old_saves_still_read() {
        let place = |x| ("minecraft:overworld".to_owned(), [x, 64, 0]);
        LOADERS.with_borrow_mut(|m| {
            m.clear();
            let station = Some([1, 64, 1]);
            m.insert(place(1), LoaderEntry::new(BRASS.into(), vec![[0, 0], [1, 0]], station));
        });
        let saved = write_state();
        LOADERS.with_borrow_mut(HashMap::clear);
        read_state(&saved);
        let read = LOADERS.with_borrow(|m| m[&place(1)].clone());
        assert_eq!((read.chunks, read.station), (vec![[0, 0], [1, 0]], Some([1, 64, 1])));
        assert!(!read.synced && read.active.is_none());

        let mut old = saved::at("minecraft:overworld", [2, 64, 0]);
        saved::put(&mut old, "Block", Tag::String(BRASS.into()));
        saved::put(&mut old, "Chunks", Tag::IntArray(vec![5, 6]));
        read_state(&Compound::from([("Loaders".into(), saved::list([old].into_iter()))]));
        let read = LOADERS.with_borrow(|m| m[&place(2)].clone());
        assert_eq!((read.chunks, read.station), (vec![[5, 6]], None));
    }
}
