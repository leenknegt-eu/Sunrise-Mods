//! Create Ore Excavation native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Loads real `createoreexcavation:vein`, `drilling`, and `extracting` recipes from the datapack.
//! - World-seeded deterministic `RandomSpreadStructurePlacement` chunk vein generation respecting
//!   dimension/biome whitelists, finite vein depletion, output chances, drilling fluids, and
//!   per-vein recipe stress impact (`create_kinetics::refresh`).
//! - Kinetic Sample Drill (`register_part`), Drilling Machine (`ITEMS` + `FLUIDS` input),
//!   Fluid Extractor (`ITEMS` + `FLUIDS` output), Vein Finder, and Vein Atlas screen.

mod create_kinetics;
mod engine;
mod goggles;
mod multiblock;
mod placement;
mod saved;

use engine::{
    COE_RECIPE_TYPES, DrillingOutput, DrillingSpec, VeinSpec, compass_key, drill_step, fit_outputs,
    nearest_vein, parse_vein_label, roll_outputs, rotate_horizontal, stress_impact_per_rpm,
    vein_at_with_biome,
};
use mod_api::client::widgets::{Button, TextField};
use mod_api::fluid_util;
use mod_api::{
    self, BlockEntityPart, BlockEntityRef, BreakBlockEvent, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockUpdateFlags,
    CanPlaceItemEvent, ClientHost, Compound, FLUIDS, Flow, FluidResource, FluidStack, Hand, Hooks,
    HostBlockStates, HostSide, HostTransaction, Identifier, InteractionResult, ItemKey,
    ItemResource, ItemStack, LevelLoadEvent, LevelRef, ModContainer, ModFluidTanks, PayloadId,
    PlayerRef, Registrar, RegistrationContext, ReloadContext, RightClickBlockEvent,
    RightClickItemEvent, ScreenInitPostEvent, ScreenRenderPostEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text, ToClient,
    UseItemOnEvent, UseWithoutItemEvent, Wire, WorldSavedEvent,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, RwLock};

const MOD_ID: &str = "createoreexcavation";
const DRILLING_MACHINE: &str = "createoreexcavation:drilling_machine";
const EXTRACTOR: &str = "createoreexcavation:extractor";
const KINETIC_INPUT: &str = "createoreexcavation:kinetic_input";
const SAMPLE_DRILL: &str = "createoreexcavation:sample_drill";
const DRILL_SLOT: u32 = 0;
const OUTPUT_SLOTS: std::ops::RangeInclusive<u32> = 1..=9;
const PROGRESS_KEY: &str = "Progress";
const STRESS_IMPACT_KEY: &str = "StressImpact";
const SAMPLE_TICKS: i32 = 100;
const TANK_CAP: i32 = 16_000;
const ATLAS_PAGE_SIZE: usize = 8;

#[derive(Clone)]
struct ExtractingSpec {
    vein_id: String,
    drills: HashSet<String>,
    fluid_id: String,
    amount_mb: i32,
    ticks: i32,
    stress: i32,
    priority: i32,
}

#[derive(Default)]
struct LoadedCoe {
    veins: Vec<VeinSpec>,
    drilling: Vec<DrillingSpec>,
    extracting: Vec<ExtractingSpec>,
    all_drills: HashSet<String>,
}

#[derive(Clone, Debug, Wire)]
struct AtlasEntry {
    dim: String,
    cx: i32,
    cz: i32,
    vein_id: String,
    label: String,
    used: u32,
    capacity: u32, // 0 = infinite
}

#[derive(Clone, Debug, Wire)]
enum ToClientMessage {
    OpenAtlas {
        entries: Vec<AtlasEntry>,
        player_dim: String,
        player_cx: i32,
        player_cz: i32,
    },
}

#[derive(Default)]
struct AtlasScreenState {
    entries: Vec<AtlasEntry>,
    filter: String,
    page: usize,
    player_dim: String,
    player_cx: i32,
    player_cz: i32,
}

#[derive(Default)]
struct WorldVeinState {
    /// Mined cycles per `(dim, cx, cz, vein_id)`.
    used: HashMap<(String, i32, i32, String), u32>,
    /// Discovered veins stored for the Vein Atlas.
    discovered: Vec<AtlasEntry>,
}

static DRILL_KEYS: RwLock<Vec<ItemKey>> = RwLock::new(Vec::new());
static TO_CLIENT: OnceLock<ToClient<ToClientMessage>> = OnceLock::new();
static ATLAS_SCREEN: Mutex<Option<AtlasScreenState>> = Mutex::new(None);

thread_local! {
    static LOADED: RefCell<LoadedCoe> = RefCell::new(LoadedCoe::default());
    static WORLD_STATE: RefCell<WorldVeinState> = RefCell::new(WorldVeinState::default());
}

fn atlas_screen() -> MutexGuard<'static, Option<AtlasScreenState>> {
    ATLAS_SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct OreExcavation;

/// `overrides.json` as `data_pack_files` takes it: each file by its key.
fn overrides() -> Vec<(String, Vec<u8>)> {
    let files: mod_api::serde_json::Map<String, mod_api::serde_json::Value> =
        mod_api::serde_json::from_str(include_str!("overrides.json")).unwrap_or_default();
    files
        .into_iter()
        .map(|(key, file)| (key, file.to_string().into_bytes()))
        .collect()
}

fn is_drill_item_id(id: &str) -> bool {
    LOADED.with_borrow(|l| {
        if !l.all_drills.is_empty() {
            l.all_drills.contains(id)
        } else {
            matches!(
                id,
                "createoreexcavation:drill"
                    | "createoreexcavation:diamond_drill"
                    | "createoreexcavation:netherite_drill"
            )
        }
    })
}

fn is_drill_item_key(key: ItemKey) -> bool {
    DRILL_KEYS
        .read()
        .map(|keys| keys.contains(&key))
        .unwrap_or(false)
}

fn vein_at_level(
    host: &dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
) -> Option<VeinSpec> {
    let seed = level.seed(host).unwrap_or(0);
    let cx = pos[0].div_euclid(16);
    let cz = pos[2].div_euclid(16);
    let biome = level.biome_at(host, [cx * 16 + 8, pos[1], cz * 16 + 8]);
    let mut check = |wl: &str| -> bool {
        let Some(ref b) = biome else {
            return match wl.trim_start_matches('#') {
                "minecraft:is_overworld" => dim == "minecraft:overworld",
                "minecraft:is_nether" => dim == "minecraft:the_nether",
                "minecraft:is_end" => dim == "minecraft:the_end",
                _ => dim == "minecraft:overworld",
            };
        };
        if let Some(tag) = wl.strip_prefix('#') {
            level.biome_in_tag(host, b, tag).unwrap_or(false)
        } else if wl.starts_with("minecraft:is_") {
            level.biome_in_tag(host, b, wl).unwrap_or(false)
        } else {
            b == wl
        }
    };
    LOADED.with_borrow(|l| {
        vein_at_with_biome(&l.veins, seed, dim, cx, cz, Some(&mut check)).cloned()
    })
}

fn vein_used(dim: &str, cx: i32, cz: i32, vein_id: &str) -> u32 {
    WORLD_STATE.with_borrow(|ws| {
        ws.used
            .get(&(dim.to_owned(), cx, cz, vein_id.to_owned()))
            .copied()
            .unwrap_or(0)
    })
}

fn vein_is_depleted(vein: &VeinSpec, seed: i64, dim: &str, cx: i32, cz: i32) -> bool {
    let Some(cap) = vein.chunk_capacity(seed, cx, cz) else {
        return false;
    };
    vein_used(dim, cx, cz, &vein.id) >= cap
}

fn record_vein_use(dim: &str, cx: i32, cz: i32, vein: &VeinSpec, seed: i64) -> u32 {
    let cap = vein.chunk_capacity(seed, cx, cz).unwrap_or(0);
    WORLD_STATE.with_borrow_mut(|ws| {
        let key = (dim.to_owned(), cx, cz, vein.id.clone());
        let next = ws.used.get(&key).copied().unwrap_or(0).saturating_add(1);
        ws.used.insert(key, next);
        if let Some(entry) = ws
            .discovered
            .iter_mut()
            .find(|e| e.dim == dim && e.cx == cx && e.cz == cz && e.vein_id == vein.id)
        {
            entry.used = next;
            entry.capacity = cap;
        }
        next
    })
}

fn record_discovered_vein(dim: &str, cx: i32, cz: i32, vein: &VeinSpec, seed: i64) {
    let cap = vein.chunk_capacity(seed, cx, cz).unwrap_or(0);
    let used = vein_used(dim, cx, cz, &vein.id);
    WORLD_STATE.with_borrow_mut(|ws| {
        if let Some(entry) = ws
            .discovered
            .iter_mut()
            .find(|e| e.dim == dim && e.cx == cx && e.cz == cz && e.vein_id == vein.id)
        {
            entry.used = used;
            entry.capacity = cap;
            return;
        }
        ws.discovered.push(AtlasEntry {
            dim: dim.to_owned(),
            cx,
            cz,
            vein_id: vein.id.clone(),
            label: vein.label.clone(),
            used,
            capacity: cap,
        });
    });
}

fn save_world_state() -> Compound {
    WORLD_STATE.with_borrow(|ws| {
        let mut used_list = Vec::new();
        for ((dim, cx, cz, vein_id), count) in &ws.used {
            used_list.push(Tag::Compound(Compound::from([
                ("dim".into(), Tag::String(dim.as_str().into())),
                ("cx".into(), Tag::Int(*cx)),
                ("cz".into(), Tag::Int(*cz)),
                ("vein".into(), Tag::String(vein_id.as_str().into())),
                ("used".into(), Tag::Int(*count as i32)),
            ])));
        }
        let mut disc_list = Vec::new();
        for e in &ws.discovered {
            disc_list.push(Tag::Compound(Compound::from([
                ("dim".into(), Tag::String(e.dim.as_str().into())),
                ("cx".into(), Tag::Int(e.cx)),
                ("cz".into(), Tag::Int(e.cz)),
                ("vein".into(), Tag::String(e.vein_id.as_str().into())),
                ("label".into(), Tag::String(e.label.as_str().into())),
                ("used".into(), Tag::Int(e.used as i32)),
                ("cap".into(), Tag::Int(e.capacity as i32)),
            ])));
        }
        Compound::from([
            ("Used".into(), Tag::List(used_list)),
            ("Discovered".into(), Tag::List(disc_list)),
        ])
    })
}

fn load_world_state(data: &Compound) {
    let mut ws = WorldVeinState::default();
    if let Some(Tag::List(list)) = data.get(&"Used".into()) {
        for item in list {
            if let Tag::Compound(c) = item
                && let (
                    Some(Tag::String(dim)),
                    Some(Tag::Int(cx)),
                    Some(Tag::Int(cz)),
                    Some(Tag::String(vein)),
                    Some(Tag::Int(used)),
                ) = (
                    c.get(&"dim".into()),
                    c.get(&"cx".into()),
                    c.get(&"cz".into()),
                    c.get(&"vein".into()),
                    c.get(&"used".into()),
                )
            {
                ws.used.insert(
                    (dim.to_string_lossy(), *cx, *cz, vein.to_string_lossy()),
                    (*used).max(0) as u32,
                );
            }
        }
    }
    if let Some(Tag::List(list)) = data.get(&"Discovered".into()) {
        for item in list {
            if let Tag::Compound(c) = item
                && let (
                    Some(Tag::String(dim)),
                    Some(Tag::Int(cx)),
                    Some(Tag::Int(cz)),
                    Some(Tag::String(vein)),
                    Some(Tag::String(label)),
                    Some(Tag::Int(used)),
                    Some(Tag::Int(cap)),
                ) = (
                    c.get(&"dim".into()),
                    c.get(&"cx".into()),
                    c.get(&"cz".into()),
                    c.get(&"vein".into()),
                    c.get(&"label".into()),
                    c.get(&"used".into()),
                    c.get(&"cap".into()),
                )
            {
                ws.discovered.push(AtlasEntry {
                    dim: dim.to_string_lossy(),
                    cx: *cx,
                    cz: *cz,
                    vein_id: vein.to_string_lossy(),
                    label: label.to_string_lossy(),
                    used: (*used).max(0) as u32,
                    capacity: (*cap).max(0) as u32,
                });
            }
        }
    }
    WORLD_STATE.with_borrow_mut(|s| *s = ws);
}

fn matching_drilling(vein_id: &str, drill_id: &str) -> Option<DrillingSpec> {
    LOADED.with_borrow(|l| {
        l.drilling
            .iter()
            .filter(|r| r.vein_id == vein_id && r.drills.contains(drill_id))
            .max_by_key(|r| r.priority)
            .cloned()
    })
}

fn matching_extracting(vein_id: &str, drill_id: &str) -> Option<ExtractingSpec> {
    LOADED.with_borrow(|l| {
        l.extracting
            .iter()
            .filter(|r| r.vein_id == vein_id && r.drills.contains(drill_id))
            .max_by_key(|r| r.priority)
            .cloned()
    })
}

fn read_tank_info(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> (Option<String>, i32) {
    let Some(tanks) = level.capability(host, &FLUIDS, pos, None) else {
        return (None, 0);
    };
    let amt = tanks.amount_int(host, 0);
    if amt <= 0 {
        return (None, 0);
    }
    let fluid_id = tanks
        .resource(host, 0)
        .and_then(|r| r.fluid().key())
        .and_then(|k| k.id(&*host).map(str::to_owned));
    (fluid_id, amt)
}

fn update_stress_and_refresh(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    level: LevelRef,
    pos: [i32; 3],
    target_impact: f32,
) {
    let cur = be
        .data(&*host)
        .and_then(|d| match d.get(&STRESS_IMPACT_KEY.into()) {
            Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
            _ => None,
        });
    if cur.is_some_and(|v| (v - target_impact).abs() < 0.01) {
        return;
    }
    let _ = be.merge_data(
        host,
        Compound::from([(STRESS_IMPACT_KEY.into(), Tag::Float(target_impact.to_bits()))]),
    );
    create_kinetics::refresh(host, level, pos);
}

fn format_remaining_text(vein: &VeinSpec, seed: i64, dim: &str, cx: i32, cz: i32) -> Text {
    match vein.chunk_capacity(seed, cx, cz) {
        None => Text::translate("createoreexcavation.sunrise.infinite", vec![]),
        Some(cap) => {
            let used = vein_used(dim, cx, cz, &vein.id);
            if used >= cap {
                Text::translate("createoreexcavation.sunrise.depleted", vec![])
            } else {
                let pct = (((cap - used) as f64 / f64::from(cap)) * 100.0).ceil() as u32;
                Text::literal(format!("{pct}%"))
            }
        }
    }
}

/// The recipe a machine works by goggles: whether its drill fits, its ticks and its drilling.
fn shown_recipe(vein_id: &str, drill: Option<&str>, extractor: bool) -> Option<(bool, i32, Option<DrillingSpec>)> {
    LOADED.with_borrow(|l| {
        let fits = |drills: &HashSet<String>| drill.is_some_and(|d| drills.contains(d));
        // The recipe the machine runs, or without a fitting drill the one it would run.
        if extractor {
            l.extracting
                .iter()
                .filter(|r| r.vein_id == vein_id)
                .max_by_key(|r| (fits(&r.drills), r.priority))
                .map(|r| (fits(&r.drills), r.ticks, None))
        } else {
            l.drilling
                .iter()
                .filter(|r| r.vein_id == vein_id)
                .max_by_key(|r| (fits(&r.drills), r.priority))
                .map(|r| (fits(&r.drills), r.ticks, Some(r.clone())))
        }
    })
}

/// What the goggles show of the machine at `pos`, or `None` while its level can't be read.
fn machine_status(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    kind: goggles::Kind,
    progress: i32,
) -> Option<goggles::Status> {
    let dim = level.dimension().id(&*host)?.to_owned();
    let seed = level.seed(&*host).unwrap_or(0);
    let (cx, cz) = (pos[0].div_euclid(16), pos[2].div_euclid(16));
    let mut status = goggles::Status {
        turning: create_kinetics::own_or_adjacent_rpm(&*host, level, pos) >= 1.0,
        ..Default::default()
    };
    let vein = vein_at_level(&*host, level, &dim, pos);
    if let Some(vein) = &vein {
        status.vein = Some(vein.label.clone());
        status.remaining = vein
            .chunk_capacity(seed, cx, cz)
            .map(|cap| cap.saturating_sub(vein_used(&dim, cx, cz, &vein.id)));
        status.depleted = status.remaining == Some(0);
    }
    if kind == goggles::Kind::SampleDrill {
        status.work = Some(goggles::Work {
            bars: goggles::bars(progress, SAMPLE_TICKS),
            ..Default::default()
        });
        return Some(status);
    }
    status.drill = host
        .block_entity(level, pos)?
        .item_slot(&*host, DRILL_SLOT)
        .ok()
        .flatten()
        .and_then(|s| s.item().id(&*host).map(str::to_owned));
    let (fluid, amount) = read_tank_info(host, level, pos);
    status.fluid = fluid.map(|f| (f, amount));
    let recipe = vein.and_then(|v| {
        shown_recipe(&v.id, status.drill.as_deref(), kind == goggles::Kind::Extractor)
    });
    if let Some((fits, ticks, drilling)) = recipe {
        status.work = Some(goggles::Work {
            bars: goggles::bars(progress, ticks),
            bad_drill: !fits,
            no_fluid: drilling.is_some_and(|spec| !has_drilling_fluid(host, level, pos, &spec)),
        });
    }
    Some(status)
}

/// Looks every [`goggles::STATUS_TICKS`] at what the goggles show of a machine, and sends it on
/// when it changed.
fn keep_status(event: &mut BlockEntityTickEvent<'_>) {
    let Some((pos, level, progress, before)) = event.subject.with_view(|v| {
        let progress = match v.nbt().get(&PROGRESS_KEY.into()) {
            Some(Tag::Int(n)) => *n,
            _ => 0,
        };
        (v.position(), v.level(), progress, goggles::Status::read(v.nbt()))
    }) else {
        return;
    };
    let host = event.subject.host();
    let now = level.game_time(&*host).unwrap_or(0);
    let turn = now + i64::from(pos[0]) + i64::from(pos[2]);
    if turn.rem_euclid(goggles::STATUS_TICKS) != 0 {
        return;
    }
    let kind = match multiblock::block_id_at(&*host, level, pos).as_deref() {
        Some(DRILLING_MACHINE) => goggles::Kind::Drill,
        Some(EXTRACTOR) => goggles::Kind::Extractor,
        Some(SAMPLE_DRILL) => goggles::Kind::SampleDrill,
        _ => return,
    };
    let Some(status) = machine_status(host, level, pos, kind, progress) else {
        return;
    };
    if before.as_ref() == Some(&status) {
        return;
    }
    event.subject.with_view(|mut v| {
        v.set_nbt(goggles::STATUS_KEY.into(), Some(Tag::Compound(status.write())))
    });
    let _ = level.send_block_updated(event.subject.host(), pos);
}

/// What the client needs of a machine: Create's keys, the stress it takes and the goggles' state.
fn machine_update_tag(data: &Compound) -> Compound {
    let own = [STRESS_IMPACT_KEY, goggles::STATUS_KEY]
        .into_iter()
        .filter_map(|key| Some((key.into(), data.get(&key.into())?.clone())))
        .collect();
    create_kinetics::with_synced_keys(data, own)
}

/// `create:wrench` and whatever else Create takes for a wrench.
#[cfg(not(test))]
fn is_wrench(host: &dyn ServerHost, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(host: &dyn ServerHost, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

struct DrillPart;

/// The multiblock's `io_block`: a click on it is a click on the machine under it.
struct IoPart;

#[mod_api::sunrise_part]
impl BlockPart for IoPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let target = multiblock::controller_below(click.pos);
        drill_use_item_on(host, click.dimension.key().id(), click.player, click.hand, click.stack, target)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let target = multiblock::controller_below(click.pos);
        drill_use_without_item(host, click.dimension.key().id(), click.player, target)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for DrillPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        drill_use_item_on(
            host,
            click.dimension.key().id(),
            click.player,
            click.hand,
            click.stack,
            click.pos,
        )
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        drill_use_without_item(host, click.dimension.key().id(), click.player, click.pos)
    }
}

/// A right click with an item on the machine at `pos`: a bucket, or a drill bit to put in.
/// `pos` is the machine's own, which for a multiblock is not the block that was clicked.
fn drill_use_item_on(
    host: &mut dyn ServerHost,
    dim: &str,
    player: u128,
    hand: Hand,
    stack: Option<&ItemStack>,
    pos: [i32; 3],
) -> Option<InteractionResult> {
    let level = host.level(dim)?;
    let player = host.player(player)?;
    if fluid_util::interact_with_fluid_handler(host, player, hand, level, pos, None) {
        return Some(InteractionResult::Success);
    }
    let stack = stack?;
    let item_id = stack.item().id(&*host)?.to_owned();
    if !is_drill_item_id(&item_id) {
        return None;
    }
    let be = host.block_entity(level, pos)?;
    if !insert_drill(host, be, player, hand, stack) {
        return None;
    }
    if let Some(vein) = vein_at_level(&*host, level, dim, pos) {
        let is_ext = level
            .block_state(&*host, pos)
            .and_then(|s| s.block().id(&*host))
            == Some(EXTRACTOR);
        let stress = if is_ext {
            matching_extracting(&vein.id, &item_id).map(|e| stress_impact_per_rpm(e.stress))
        } else {
            matching_drilling(&vein.id, &item_id).map(|d| stress_impact_per_rpm(d.stress))
        };
        if let Some(impact) = stress {
            update_stress_and_refresh(host, be, level, pos, impact);
        }
    }
    level.play_sound(
        host,
        "minecraft:block.anvil.place",
        center(pos),
        SoundSource::Blocks,
        0.5,
        1.4,
        None,
    );
    Some(InteractionResult::Success)
}

/// An empty-handed click on the machine at `pos`: takes its outputs or drill bit, or says what it
/// is doing.
fn drill_use_without_item(
    host: &mut dyn ServerHost,
    dim: &str,
    player: u128,
    pos: [i32; 3],
) -> Option<InteractionResult> {
    let dim = dim.to_owned();
    let level = host.level(&dim)?;
    let be = host.block_entity(level, pos)?;
    let player = host.player(player)?;
    let is_extractor = level
        .block_state(&*host, pos)
        .and_then(|s| s.block().id(&*host))
        == Some(EXTRACTOR);
    if !is_extractor && take_outputs(host, be, player, OUTPUT_SLOTS) {
        return Some(InteractionResult::Success);
    }
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
    if sneaking && take_outputs(host, be, player, DRILL_SLOT..=DRILL_SLOT) {
        update_stress_and_refresh(host, be, level, pos, 16.0);
        return Some(InteractionResult::Success);
    }
    let seed = level.seed(&*host).unwrap_or(0);
    let cx = pos[0].div_euclid(16);
    let cz = pos[2].div_euclid(16);
    let vein = vein_at_level(&*host, level, &dim, pos);
    let vein_text = vein
        .as_ref()
        .map(|v| Text::literal(v.label.clone()))
        .unwrap_or_else(|| Text::translate("createoreexcavation.sunrise.no_vein", vec![]));
    let rem_text = vein
        .as_ref()
        .map(|v| format_remaining_text(v, seed, &dim, cx, cz))
        .unwrap_or_else(|| Text::translate("createoreexcavation.sunrise.none", vec![]));
    let drill_text = be
        .item_slot(&*host, DRILL_SLOT)
        .ok()
        .flatten()
        .and_then(|s| s.item().id(&*host).map(str::to_owned))
        .map(Text::literal)
        .unwrap_or_else(|| Text::translate("createoreexcavation.sunrise.none", vec![]));
    let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, pos);
    if is_extractor {
        let (fluid_id, amt) = read_tank_info(host, level, pos);
        let fluid_text = fluid_id
            .map(Text::literal)
            .unwrap_or_else(|| Text::translate("createoreexcavation.sunrise.none", vec![]));
        let _ = player.action_bar(
            host,
            Text::translate(
                "createoreexcavation.sunrise.extractor_status",
                vec![
                    vein_text,
                    drill_text,
                    fluid_text,
                    Text::literal(amt.to_string()),
                    Text::literal(TANK_CAP.to_string()),
                    Text::literal(format!("{rpm:.0}")),
                ],
            ),
        );
    } else {
        let _ = player.action_bar(
            host,
            Text::translate(
                "createoreexcavation.sunrise.drill_status",
                vec![
                    vein_text,
                    drill_text,
                    Text::literal(format!("{rpm:.0}")),
                    rem_text,
                ],
            ),
        );
    }
    Some(InteractionResult::Success)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DrillPart {
    /// `KineticInputBlockEntityRenderer`: the kinetic input's half shaft, turning.
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if event.block == KINETIC_INPUT
            && create_kinetics::draw_half_shafts(
                host,
                &mut *event.draw,
                event.pos,
                &create_kinetics::ALL_DIRECTIONS,
            )
        {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot == DRILL_SLOT as usize && is_drill_item_key(event.stack.item()))
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(machine_update_tag(event.entity.nbt()))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        keep_status(event);
        let (be, pos, level, progress) = match event.subject.with_view(|v| {
            let nbt = v.nbt();
            let p = match nbt.get(&PROGRESS_KEY.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.handle(), v.position(), v.level(), p)
        }) {
            Some(x) => x,
            None => return,
        };
        let (is_extractor, drill_id, dim, rpm, seed, game_time) = {
            let host = event.subject.host();
            let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, pos);
            if rpm.abs() < 1.0 {
                return;
            }
            let Some(block_id) = level
                .block_state(&*host, pos)
                .and_then(|s| s.block().id(&*host).map(str::to_owned))
            else {
                return;
            };
            let Some(drill_id) = be
                .item_slot(&*host, DRILL_SLOT)
                .ok()
                .flatten()
                .and_then(|s| s.item().id(&*host).map(str::to_owned))
            else {
                return;
            };
            let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
                return;
            };
            let seed = level.seed(&*host).unwrap_or(0);
            let gt = level.game_time(&*host).unwrap_or(0);
            (block_id == EXTRACTOR, drill_id, dim, rpm, seed, gt)
        };
        let step = drill_step(rpm, &drill_id);
        if step <= 0 {
            return;
        }
        let cx = pos[0].div_euclid(16);
        let cz = pos[2].div_euclid(16);
        let vein = {
            let host = event.subject.host();
            vein_at_level(&*host, level, &dim, pos)
        };
        let Some(vein) = vein else {
            return;
        };
        if vein_is_depleted(&vein, seed, &dim, cx, cz) {
            return;
        }
        if is_extractor {
            let Some(spec) = matching_extracting(&vein.id, &drill_id) else {
                return;
            };
            {
                let host = event.subject.host();
                update_stress_and_refresh(host, be, level, pos, stress_impact_per_rpm(spec.stress));
            }
            let next = progress.max(0).saturating_add(step);
            if next >= spec.ticks {
                let host = event.subject.host();
                let inserted = (|| -> Option<bool> {
                    let fk = host.fluid_key(&spec.fluid_id)?;
                    let res = FluidResource::of(&FluidStack::new(fk, 1));
                    let tanks = level.capability(host, &FLUIDS, pos, None)?;
                    let want = spec.amount_mb as u32;
                    let ok = host
                        .transaction(|host, tx| {
                            let got = tanks.insert_at(host, tx, 0, &res, want).map_err(|_| ())?;
                            if got < want {
                                return Err(());
                            }
                            Ok(())
                        })
                        .is_ok();
                    Some(ok)
                })()
                .unwrap_or(false);
                if inserted {
                    record_vein_use(&dim, cx, cz, &vein, seed);
                    event
                        .subject
                        .with_view(|mut v| v.set_nbt(PROGRESS_KEY.into(), Some(Tag::Int(0))));
                }
            } else {
                event
                    .subject
                    .with_view(|mut v| v.set_nbt(PROGRESS_KEY.into(), Some(Tag::Int(next))));
            }
            return;
        }
        let Some(spec) = matching_drilling(&vein.id, &drill_id) else {
            return;
        };
        {
            let host = event.subject.host();
            update_stress_and_refresh(host, be, level, pos, stress_impact_per_rpm(spec.stress));
        }
        let next = progress.max(0).saturating_add(step);
        if next >= spec.ticks {
            let host = event.subject.host();
            if !has_drilling_fluid(host, level, pos, &spec) {
                return;
            }
            let roll_seed = (game_time as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ ((pos[0] as u64) << 32)
                ^ (pos[2] as u64);
            let rolled = roll_outputs(&spec.outputs, roll_seed);
            let produced = if rolled.is_empty() {
                true
            } else {
                produce_outputs(host, be, &rolled)
            };
            if produced && consume_drilling_fluid(host, level, pos, &spec) {
                record_vein_use(&dim, cx, cz, &vein, seed);
                event
                    .subject
                    .with_view(|mut v| v.set_nbt(PROGRESS_KEY.into(), Some(Tag::Int(0))));
            }
        } else {
            event
                .subject
                .with_view(|mut v| v.set_nbt(PROGRESS_KEY.into(), Some(Tag::Int(next))));
        }
    }
}

fn matches_fluid_spec(host: &dyn ServerHost, fluid_id: &str, spec: &DrillingSpec) -> bool {
    if let Some(ref req_id) = spec.fluid_id {
        return fluid_id == req_id;
    }
    if let Some(ref tag) = spec.fluid_tag {
        let tag_clean = tag.trim_start_matches('#');
        if let Some(fk) = host.fluid_key(fluid_id)
            && let Ok(ident) = Identifier::parse(tag_clean)
        {
            let tags = host.tags();
            return tags
                .key(&ident)
                .and_then(|tk| fk.is_in_tag(tags, tk.typed()))
                .unwrap_or(false);
        }
    }
    false
}

fn has_drilling_fluid(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    spec: &DrillingSpec,
) -> bool {
    if spec.fluid_amount <= 0 || (spec.fluid_id.is_none() && spec.fluid_tag.is_none()) {
        return true;
    }
    let (Some(fid), amt) = read_tank_info(host, level, pos) else {
        return false;
    };
    amt >= spec.fluid_amount && matches_fluid_spec(&*host, &fid, spec)
}

fn consume_drilling_fluid(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    spec: &DrillingSpec,
) -> bool {
    if spec.fluid_amount <= 0 || (spec.fluid_id.is_none() && spec.fluid_tag.is_none()) {
        return true;
    }
    let (Some(fid), _) = read_tank_info(host, level, pos) else {
        return false;
    };
    if !matches_fluid_spec(&*host, &fid, spec) {
        return false;
    }
    let Some(fk) = host.fluid_key(&fid) else {
        return false;
    };
    let res = FluidResource::of(&FluidStack::new(fk, 1));
    let Some(tanks) = level.capability(host, &FLUIDS, pos, None) else {
        return false;
    };
    let want = spec.fluid_amount as u32;
    host.transaction(|host, tx| {
        let got = tanks.extract_at(host, tx, 0, &res, want).map_err(|_| ())?;
        if got < want {
            return Err(());
        }
        Ok(())
    })
    .is_ok()
}

struct SampleDrillPart;

#[mod_api::sunrise_part]
impl BlockPart for SampleDrillPart {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let player = host.player(click.player)?;
        let be = host.block_entity(level, click.pos)?;
        let progress = be
            .data(&*host)
            .and_then(|d| match d.get(&PROGRESS_KEY.into()) {
                Some(Tag::Int(p)) => Some(*p),
                _ => None,
            })
            .unwrap_or(0);
        if progress >= SAMPLE_TICKS {
            let seed = level.seed(&*host).unwrap_or(0);
            let cx = click.pos[0].div_euclid(16);
            let cz = click.pos[2].div_euclid(16);
            let msg = if let Some(v) = vein_at_level(&*host, level, &dim, click.pos) {
                record_discovered_vein(&dim, cx, cz, &v, seed);
                Text::translate(
                    "createoreexcavation.sunrise.sample_drill_result",
                    vec![
                        Text::literal(v.label.clone()),
                        format_remaining_text(&v, seed, &dim, cx, cz),
                    ],
                )
            } else {
                Text::translate("createoreexcavation.sunrise.sample_drill_none", vec![])
            };
            let _ = player.action_bar(host, msg);
            return Some(InteractionResult::Success);
        }
        let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, click.pos);
        if rpm.abs() < 1.0 {
            let _ = player.action_bar(
                host,
                Text::translate("createoreexcavation.sunrise.sample_drill_needs_rotation", vec![]),
            );
        } else {
            let pct = ((progress as f32 / SAMPLE_TICKS as f32) * 100.0).floor() as i32;
            let _ = player.action_bar(
                host,
                Text::translate(
                    "createoreexcavation.sunrise.sample_drill_sampling",
                    vec![Text::literal(pct.to_string())],
                ),
            );
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SampleDrillPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(machine_update_tag(event.entity.nbt()))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        keep_status(event);
        let Some((pos, level, progress)) = event.subject.with_view(|v| {
            let p = match v.nbt().get(&PROGRESS_KEY.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.position(), v.level(), p)
        }) else {
            return;
        };
        if progress >= SAMPLE_TICKS {
            return;
        }
        let rpm = {
            let host = event.subject.host();
            create_kinetics::own_or_adjacent_rpm(&*host, level, pos)
        };
        let step = drill_step(rpm, "createoreexcavation:drill");
        if step <= 0 {
            return;
        }
        let next = progress.max(0).saturating_add(step).min(SAMPLE_TICKS);
        event
            .subject
            .with_view(|mut v| v.set_nbt(PROGRESS_KEY.into(), Some(Tag::Int(next))));
        if next >= SAMPLE_TICKS {
            let host = event.subject.host();
            if let Some(dim) = level.dimension().id(&*host).map(str::to_owned)
                && let Some(v) = vein_at_level(&*host, level, &dim, pos)
            {
                let seed = level.seed(&*host).unwrap_or(0);
                record_discovered_vein(&dim, pos[0].div_euclid(16), pos[2].div_euclid(16), &v, seed);
            }
        }
    }
}

fn produce_outputs(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    outputs: &[(String, u32)],
) -> bool {
    let stacks: Vec<ItemStack> = outputs
        .iter()
        .filter_map(|(id, count)| {
            let key = host.item_key(&Identifier::parse(id).ok()?)?;
            ItemStack::new(key, (*count).max(1))
        })
        .collect();
    if stacks.is_empty() {
        return false;
    }
    let ok = host.transaction(|host, tx| -> Result<(), ()> {
        for out in &stacks {
            let mut room = Vec::new();
            for i in OUTPUT_SLOTS {
                room.push(match be.item_slot(&*host, i).map_err(drop)? {
                    None => Some(0),
                    Some(s) => ItemResource::of(&s).matches(out).then(|| s.count()),
                });
            }
            let lim = host.max_stack_size(out.item()).unwrap_or(64);
            let counts = fit_outputs(&room, out.count(), lim).ok_or(())?;
            for (i, count) in OUTPUT_SLOTS.zip(counts) {
                if let Some(count) = count {
                    let mut st = out.clone();
                    st.set_count(count).map_err(drop)?;
                    if be.set_item_slot(host, tx, i, Some(st)) != Ok(true) {
                        return Err(());
                    }
                }
            }
        }
        Ok(())
    });
    if ok.is_ok() {
        let _ = be.set_changed(host);
        true
    } else {
        false
    }
}

fn insert_drill(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let creative = player.is_creative(&*host) == Some(true);
    host.transaction(|host, tx| -> Result<(), ()> {
        if be.item_slot(&*host, DRILL_SLOT).map_err(drop)?.is_some() {
            return Err(());
        }
        let mut one = stack.clone();
        one.set_count(1).map_err(drop)?;
        if be.set_item_slot(host, tx, DRILL_SLOT, Some(one)) != Ok(true) {
            return Err(());
        }
        if !creative && living.set_hand_item(host, hand, stack.clone().shrink(1)) != Ok(true) {
            return Err(());
        }
        Ok(())
    })
    .is_ok()
}

fn take_outputs(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    player: PlayerRef,
    slots: std::ops::RangeInclusive<u32>,
) -> bool {
    let mut any = false;
    for i in slots {
        let taken = host.transaction(|host, tx| -> Result<(), ()> {
            let stack = be.item_slot(&*host, i).map_err(drop)?.ok_or(())?;
            if be.set_item_slot(host, tx, i, None) != Ok(true) {
                return Err(());
            }
            match player.give_stack(host, stack) {
                Ok(None) => Ok(()),
                _ => Err(()),
            }
        });
        any |= taken.is_ok();
    }
    any
}

fn filtered_atlas_entries(s: &AtlasScreenState) -> Vec<&AtlasEntry> {
    let q = s.filter.trim().to_lowercase();
    s.entries
        .iter()
        .filter(|e| {
            q.is_empty()
                || e.label.to_lowercase().contains(&q)
                || e.dim.to_lowercase().contains(&q)
                || format!("{}, {}", e.cx, e.cz).contains(&q)
        })
        .collect()
}

#[mod_api::sunrise_mod]
impl Hooks for OreExcavation {
    /// The jar's loot tables and advancements in other mods' namespaces, in 26.3's form.
    fn data_pack_files(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        event.files.extend(overrides());
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        multiblock::register(r);
        saved::register(r, "createoreexcavation:state");
        for id in COE_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        let initial_drills = vec![
            r.item_key("createoreexcavation:drill"),
            r.item_key("createoreexcavation:diamond_drill"),
            r.item_key("createoreexcavation:netherite_drill"),
        ];
        if let Ok(mut keys) = DRILL_KEYS.write() {
            *keys = initial_drills;
        }

        let key = r.block_key(DRILLING_MACHINE);
        let every: Vec<usize> = (0..=9).collect();
        r.block_container(
            &key,
            ModContainer {
                slots: 10,
                faces: std::array::from_fn(|_| every.clone()),
                inputs: vec![0],
                outputs: (1..=9).collect(),
                insert_rules: Vec::new(),
                menu: None,
            },
        );
        let mut drill_ft = ModFluidTanks::default();
        drill_ft.tanks = vec![TANK_CAP];
        drill_ft.faces = std::array::from_fn(|_| vec![0]);
        drill_ft.inputs = vec![0];
        drill_ft.outputs = vec![];
        r.block_fluids(&key, drill_ft);

        let ext_key = r.block_key(EXTRACTOR);
        r.block_container(
            &ext_key,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![],
                insert_rules: Vec::new(),
                menu: None,
            },
        );
        let mut ext_ft = ModFluidTanks::default();
        ext_ft.tanks = vec![TANK_CAP];
        ext_ft.faces = std::array::from_fn(|_| vec![0]);
        ext_ft.inputs = vec![];
        ext_ft.outputs = vec![0];
        r.block_fluids(&ext_key, ext_ft);

        let io_key = r.block_key(multiblock::IO_BLOCK);
        r.block_part(io_key, IoPart);

        let be = r
            .block_entity_type("drilling_machine")
            .blocks(&[DRILLING_MACHINE, EXTRACTOR, KINETIC_INPUT])
            .build();
        let _ = r.block_entity_part(&be, DrillPart);

        let sample_be = r
            .block_entity_type("sample_drill")
            .blocks(&[SAMPLE_DRILL])
            .build();
        let _ = r.block_entity_part(&sample_be, SampleDrillPart);

        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, Cog, KineticPart, register_part};
            for id in [DRILLING_MACHINE, EXTRACTOR] {
                let _ = register_part(r, id, &be, |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::North);
                    let impact = match q.data.get(&STRESS_IMPACT_KEY.into()) {
                        Some(Tag::Float(bits)) => {
                            let v = f32::from_bits(*bits);
                            if v.is_finite() && v >= 0.0 { v } else { 16.0 }
                        }
                        _ => 16.0,
                    };
                    Some(
                        KineticPart::shaft(create_kinetics::axis_of_direction(face))
                            .with_impact(impact),
                    )
                });
            }
            let _ = register_part(r, KINETIC_INPUT, &be, |_| {
                let mut p = KineticPart::shaft(Axis::Y);
                p.shafts = [true; 6];
                Some(p)
            });
            let _ = register_part(r, SAMPLE_DRILL, &sample_be, |_| {
                Some(
                    KineticPart::shaft(Axis::Y)
                        .with_cog(Cog::Small)
                        .with_impact(4.0),
                )
            });
        }

        #[cfg(not(test))]
        goggles::register();

        let mut payloads = r.payload_handlers();
        let mut view = payloads.registrar("1");
        let to_client = view.play_to_client_typed::<ToClientMessage>(
            PayloadId("createoreexcavation:atlas".into()),
            |msg, cx| {
                let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
                match msg {
                    ToClientMessage::OpenAtlas {
                        entries,
                        player_dim,
                        player_cx,
                        player_cz,
                    } => {
                        *atlas_screen() = Some(AtlasScreenState {
                            entries,
                            filter: String::new(),
                            page: 0,
                            player_dim,
                            player_cx,
                            player_cz,
                        });
                        host.mod_screen_open(MOD_ID);
                    }
                }
                Ok(())
            },
        );
        let _ = TO_CLIENT.set(to_client);
    }

    fn level_load(&self, host: &mut dyn ServerHost, event: &mut LevelLoadEvent) {
        saved::open(host, event.dimension, load_world_state);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        saved::save(host, save_world_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        WORLD_STATE.with_borrow_mut(|ws| *ws = WorldVeinState::default());
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if !matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            return;
        }
        let mut loaded = LoadedCoe::default();
        for r in cx.recipes_of_type("createoreexcavation:vein").iter() {
            let p = r.json.get("placement");
            let spacing = p
                .and_then(|v| v.get("spacing"))
                .and_then(|v| v.as_i64())
                .unwrap_or(128) as i32;
            let separation = p
                .and_then(|v| v.get("separation"))
                .and_then(|v| v.as_i64())
                .unwrap_or(8) as i32;
            let salt = p.and_then(|v| v.get("salt")).and_then(|v| v.as_i64()).unwrap_or(0);
            let priority = r.json.get("priority").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let biome_whitelist = r
                .json
                .get("biomeWhitelist")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let raw_name = r.json.get("name").and_then(|v| v.as_str());
            let label = parse_vein_label(raw_name, &r.id);
            let amount_min = r
                .json
                .get("amountMultiplierMin")
                .and_then(|v| v.as_f64())
                .unwrap_or(10.0);
            let amount_max = r
                .json
                .get("amountMultiplierMax")
                .and_then(|v| v.as_f64())
                .unwrap_or(30.0);
            let finite = r
                .json
                .get("finite")
                .and_then(|v| v.as_str())
                .unwrap_or("default")
                != "never";
            loaded.veins.push(VeinSpec {
                id: r.id.clone(),
                label,
                biome_whitelist,
                spacing,
                separation,
                salt,
                priority,
                amount_min,
                amount_max,
                finite,
            });
        }
        for r in cx.recipes_of_type("createoreexcavation:drilling").iter() {
            let Some(vein_id) = r.json.get("veinId").and_then(|v| v.as_str()) else {
                continue;
            };
            let ticks = r
                .json
                .get("ticks")
                .and_then(|v| v.as_i64())
                .unwrap_or(600)
                .max(20) as i32;
            let stress = r.json.get("stress").and_then(|v| v.as_i64()).unwrap_or(256) as i32;
            let priority = r.json.get("priority").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let mut drills = HashSet::new();
            if let Some(drill_val) = r.json.get("drill") {
                if let Ok(Some(resolved)) = cx.recipe_ingredient(&drill_val.to_string()) {
                    for item in &resolved.items {
                        drills.insert(item.clone());
                        loaded.all_drills.insert(item.clone());
                    }
                } else if let Some(s) = drill_val.as_str().filter(|s| !s.starts_with('#')) {
                    drills.insert(s.to_owned());
                    loaded.all_drills.insert(s.to_owned());
                }
            }
            let fluid_obj = r.json.get("fluid");
            let fluid_amount = fluid_obj
                .and_then(|f| f.get("amount"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
            let fluid_id = fluid_obj
                .and_then(|f| f.get("ingredient"))
                .and_then(|i| i.get("fluid"))
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            let fluid_tag = fluid_obj
                .and_then(|f| f.get("ingredient"))
                .and_then(|i| i.get("tag"))
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            let mut outputs = Vec::new();
            if let Some(arr) = r.json.get("output").and_then(|v| v.as_array()) {
                for entry in arr {
                    if let Some(id) = entry.get("id").and_then(|v| v.as_str()) {
                        let count = entry.get("count").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                        let chance = entry.get("chance").and_then(|v| v.as_f64()).unwrap_or(1.0);
                        outputs.push(DrillingOutput {
                            id: id.to_owned(),
                            count,
                            chance,
                        });
                    }
                }
            }
            if !outputs.is_empty() {
                loaded.drilling.push(DrillingSpec {
                    vein_id: vein_id.to_owned(),
                    drills,
                    outputs,
                    fluid_id,
                    fluid_tag,
                    fluid_amount,
                    ticks,
                    stress,
                    priority,
                });
            }
        }
        for r in cx.recipes_of_type("createoreexcavation:extracting").iter() {
            let Some(vein_id) = r.json.get("veinId").and_then(|v| v.as_str()) else {
                continue;
            };
            let ticks = r
                .json
                .get("ticks")
                .and_then(|v| v.as_i64())
                .unwrap_or(20)
                .max(10) as i32;
            let stress = r.json.get("stress").and_then(|v| v.as_i64()).unwrap_or(256) as i32;
            let priority = r.json.get("priority").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let mut drills = HashSet::new();
            if let Some(drill_val) = r.json.get("drill") {
                if let Ok(Some(resolved)) = cx.recipe_ingredient(&drill_val.to_string()) {
                    for item in &resolved.items {
                        drills.insert(item.clone());
                        loaded.all_drills.insert(item.clone());
                    }
                } else if let Some(s) = drill_val.as_str().filter(|s| !s.starts_with('#')) {
                    drills.insert(s.to_owned());
                    loaded.all_drills.insert(s.to_owned());
                }
            }
            if let Some(out) = r.json.get("output")
                && let Some(fid) = out
                    .get("id")
                    .or_else(|| out.get("fluid"))
                    .and_then(|v| v.as_str())
            {
                let amt = out.get("amount").and_then(|v| v.as_i64()).unwrap_or(500) as i32;
                loaded.extracting.push(ExtractingSpec {
                    vein_id: vein_id.to_owned(),
                    drills,
                    fluid_id: fid.to_owned(),
                    amount_mb: amt.max(1),
                    ticks,
                    stress,
                    priority,
                });
            }
        }
        if let Ok(mut keys) = DRILL_KEYS.write() {
            let mut updated = Vec::new();
            for id in &loaded.all_drills {
                if let Ok(ident) = Identifier::parse(id)
                    && let Some(k) = cx.item_key(&ident)
                {
                    updated.push(k);
                }
            }
            if !updated.is_empty() {
                *keys = updated;
            }
        }
        LOADED.with_borrow_mut(|l| *l = loaded);
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(pos) = player.entity().position(&*host) else {
            return Flow::Continue;
        };
        let Some(level) = player.entity().level(&*host) else {
            return Flow::Continue;
        };
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return Flow::Continue;
        };
        let seed = level.seed(&*host).unwrap_or(0);
        let cx = (pos[0].floor() as i32).div_euclid(16);
        let cz = (pos[2].floor() as i32).div_euclid(16);
        let ipos = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];

        match held_id.as_deref() {
            Some("createoreexcavation:vein_finder") => {
                let msg = if let Some(v) = vein_at_level(&*host, level, &dim, ipos)
                    && !vein_is_depleted(&v, seed, &dim, cx, cz)
                {
                    record_discovered_vein(&dim, cx, cz, &v, seed);
                    let rem = format_remaining_text(&v, seed, &dim, cx, cz);
                    Text::translate(
                        "createoreexcavation.sunrise.vein_finder_here",
                        vec![Text::literal(v.label), rem],
                    )
                } else {
                    LOADED.with_borrow(|l| {
                        if let Some((v, dx, dz)) = nearest_vein(
                            &l.veins,
                            seed,
                            &dim,
                            cx,
                            cz,
                            5,
                            |v, vx, vz| vein_is_depleted(v, seed, &dim, vx, vz),
                            |v, vx, vz| {
                                if let Some(b) = level.biome_at(&*host, [vx * 16 + 8, ipos[1], vz * 16 + 8])
                                    && !v.biome_whitelist.is_empty()
                                {
                                    let wl = &v.biome_whitelist;
                                    if let Some(tag) = wl.strip_prefix('#') {
                                        level.biome_in_tag(&*host, &b, tag).unwrap_or(false)
                                    } else if wl.starts_with("minecraft:is_") {
                                        level.biome_in_tag(&*host, &b, wl).unwrap_or(false)
                                    } else {
                                        b == *wl
                                    }
                                } else {
                                    v.matches_dimension(&dim)
                                }
                            },
                        ) {
                            let vx = cx + dx;
                            let vz = cz + dz;
                            record_discovered_vein(&dim, vx, vz, v, seed);
                            let dist = dx.abs().max(dz.abs());
                            let rem = format_remaining_text(v, seed, &dim, vx, vz);
                            Text::translate(
                                "createoreexcavation.sunrise.vein_finder_near",
                                vec![
                                    Text::literal(v.label.clone()),
                                    Text::translate(compass_key(dx, dz), vec![]),
                                    Text::literal(dist.to_string()),
                                    rem,
                                ],
                            )
                        } else {
                            Text::translate("createoreexcavation.sunrise.vein_finder_none", vec![])
                        }
                    })
                };
                let _ = player.action_bar(host, msg);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            Some("createoreexcavation:vein_atlas") => {
                if let Some(v) = vein_at_level(&*host, level, &dim, ipos) {
                    record_discovered_vein(&dim, cx, cz, &v, seed);
                }
                let entries = WORLD_STATE.with_borrow(|ws| ws.discovered.clone());
                if let Some(chan) = TO_CLIENT.get() {
                    let _ = chan.send(
                        host,
                        player,
                        &ToClientMessage::OpenAtlas {
                            entries,
                            player_dim: dim,
                            player_cx: cx,
                            player_cz: cz,
                        },
                    );
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            _ => {}
        }
        Flow::Continue
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        let filter_val = atlas_screen()
            .as_ref()
            .map(|s| s.filter.clone())
            .unwrap_or_default();
        let x = (event.screen.rect[2] / 2.0 - 150.0).floor();
        let filter_hint = host
            .translate("createoreexcavation.sunrise.atlas.filter")
            .unwrap_or_else(|| "Filter veins...".into());
        let id = event.widgets.add_text_field(
            TextField::new([x, 34.0, 300.0, 18.0], 64)
                .value(filter_val)
                .hint(Text::literal(filter_hint))
                .on_change(|text, _host| {
                    if let Some(s) = atlas_screen().as_mut() {
                        s.filter = text.to_owned();
                        s.page = 0;
                    }
                }),
        );
        event.widgets.set_initial_focus(id);

        let y_btn = event.screen.rect[3] - 32.0;
        event.widgets.add_button(Button::new(
            [x, y_btn, 70.0, 20.0],
            Text::translate("createoreexcavation.sunrise.atlas.prev", vec![]),
            |_state, _host| {
                if let Some(s) = atlas_screen().as_mut() {
                    s.page = s.page.saturating_sub(1);
                }
            },
        ));
        event.widgets.add_button(Button::new(
            [x + 80.0, y_btn, 70.0, 20.0],
            Text::translate("createoreexcavation.sunrise.atlas.next", vec![]),
            |_state, _host| {
                if let Some(s) = atlas_screen().as_mut() {
                    let total = filtered_atlas_entries(s).len();
                    let max_page = total.saturating_sub(1) / ATLAS_PAGE_SIZE;
                    if s.page < max_page {
                        s.page += 1;
                    }
                }
            },
        ));
        event.widgets.add_button(Button::new(
            [x + 230.0, y_btn, 70.0, 20.0],
            Text::translate("createoreexcavation.sunrise.atlas.close", vec![]),
            |_state, host| {
                host.close_screen();
            },
        ));
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        let guard = atlas_screen();
        let Some(s) = guard.as_ref() else {
            return;
        };
        let draw = &mut *event.draw;
        let [width, _height] = draw.size();
        let x = (width / 2.0 - 150.0).floor();
        let title = host
            .translate("createoreexcavation.sunrise.atlas.title")
            .unwrap_or_else(|| "Ore Vein Atlas".into());
        let centred = (width - draw.text_width(&title)) / 2.0;
        draw.text(&title, [centred, 14.0], 0xFFFF_FFFF, true);

        let filtered = filtered_atlas_entries(s);
        if filtered.is_empty() {
            let empty = host
                .translate("createoreexcavation.sunrise.atlas.empty")
                .unwrap_or_else(|| {
                    "No ore veins discovered yet. Use a Sample Drill or Vein Finder!".into()
                });
            draw.text(&empty, [x, 66.0], 0xFFA0_A0A0, false);
            return;
        }
        let start = s.page * ATLAS_PAGE_SIZE;
        let mut y = 62.0;
        for entry in filtered.iter().skip(start).take(ATLAS_PAGE_SIZE) {
            draw.fill([x, y, 300.0, 20.0], 0x9000_0000);
            let rem = if entry.capacity == 0 {
                host.translate("createoreexcavation.sunrise.infinite")
                    .unwrap_or_else(|| "Infinite".into())
            } else if entry.used >= entry.capacity {
                host.translate("createoreexcavation.sunrise.depleted")
                    .unwrap_or_else(|| "Depleted".into())
            } else {
                let pct = (((entry.capacity - entry.used) as f64 / f64::from(entry.capacity))
                    * 100.0)
                    .ceil() as u32;
                format!("{pct}%")
            };
            let dist = if entry.dim == s.player_dim {
                format!(" ({}ch)", (entry.cx - s.player_cx).abs().max((entry.cz - s.player_cz).abs()))
            } else {
                format!(" ({})", entry.dim)
            };
            let line = format!("{} [{}, {}]{dist}", entry.label, entry.cx, entry.cz);
            draw.text(&line, [x + 4.0, y + 6.0], 0xFFFF_FFFF, false);
            let rw = draw.text_width(&rem);
            let color = if entry.capacity > 0 && entry.used >= entry.capacity {
                0xFFFF_5555
            } else {
                0xFF55_FFFF
            };
            draw.text(&rem, [x + 296.0 - rw, y + 6.0], color, false);
            y += 22.0;
        }
        let total_pages = (filtered.len() + ATLAS_PAGE_SIZE - 1) / ATLAS_PAGE_SIZE;
        let page_str = format!("{}/{total_pages}", s.page + 1);
        draw.text(&page_str, [x + 170.0, y + 6.0], 0xFFC0_C0C0, false);
    }

    /// A machine or a part of a multiblock being broken takes the rest of its cube apart.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        let Some(id) = event.state.block().id(&*host).map(str::to_owned) else {
            return Flow::Continue;
        };
        if !multiblock::is_part(&id) && id != DRILLING_MACHINE && id != EXTRACTOR {
            return Flow::Continue;
        }
        let Some(level) = host
            .players()
            .acting_player()
            .and_then(|p| p.entity().level(&*host))
        else {
            return Flow::Continue;
        };
        multiblock::broken(host, level, event.pos, &id);
        Flow::Continue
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
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        if !block_id.starts_with("createoreexcavation:") {
            return Flow::Continue;
        }
        if click.stack.is_some_and(|s| is_wrench(&*host, s)) {
            let sneaking = host
                .player(click.player)
                .and_then(|p| p.entity().is_shift_key_down(&*host))
                == Some(true);
            let machine = block_id == DRILLING_MACHINE || block_id == EXTRACTOR;
            let formed = machine && multiblock::is_formed(&*host, level, click.pos, None);
            if machine && sneaking {
                // Sneak and wrench: forms the 3x3x3 multiblock from casings, or takes it apart.
                let key = if formed {
                    multiblock::unform(host, level, click.pos, None);
                    "createoreexcavation.sunrise.multiblock_unformed"
                } else {
                    match multiblock::form(host, level, click.pos) {
                        Ok(()) => "createoreexcavation.sunrise.multiblock_formed",
                        Err(reason) => reason,
                    }
                };
                if let Some(player) = host.player(click.player) {
                    let _ = player.action_bar(host, Text::translate(key, vec![]));
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if formed {
                // Turning a formed machine would pull its shaft off the input behind it.
                if let Some(player) = host.player(click.player) {
                    let _ = player.action_bar(
                        host,
                        Text::translate("createoreexcavation.sunrise.multiblock_locked", vec![]),
                    );
                }
                *event.cancellation_result = InteractionResult::Fail;
                return Flow::Cancel;
            }
            let next_state = {
                let facts = host.block_states();
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .and_then(|f| state.with(&facts, "facing", rotate_horizontal(f)).ok())
            };
            if let Some(next_state) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, flags);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ModEntry;
    use std::path::Path;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new(MOD_ID, Box::new(OreExcavation))]
    }

    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }

    #[test]
    fn the_client_gets_a_machines_stress_and_status() {
        let status = goggles::Status { turning: true, ..Default::default() };
        let data = Compound::from([
            (STRESS_IMPACT_KEY.into(), Tag::Float(4.0_f32.to_bits())),
            (PROGRESS_KEY.into(), Tag::Int(7)),
            (goggles::STATUS_KEY.into(), Tag::Compound(status.write())),
        ]);
        let sent = machine_update_tag(&data);
        assert_eq!(sent.get(&STRESS_IMPACT_KEY.into()), data.get(&STRESS_IMPACT_KEY.into()));
        assert_eq!(goggles::Status::read(&sent), Some(status));
        assert!(sent.get(&PROGRESS_KEY.into()).is_none());
    }

    #[test]
    fn the_goggles_show_the_recipe_that_runs_or_else_the_one_that_would() {
        let spec = |drill: &str, ticks, priority| DrillingSpec {
            vein_id: "v".into(),
            drills: HashSet::from([drill.to_owned()]),
            outputs: Vec::new(),
            fluid_id: None,
            fluid_tag: None,
            fluid_amount: 0,
            ticks,
            stress: 256,
            priority,
        };
        LOADED.with_borrow_mut(|l| l.drilling = vec![spec("a", 100, 0), spec("b", 200, 5)]);
        let shown = |drill| shown_recipe("v", drill, false).map(|(fits, ticks, _)| (fits, ticks));
        assert_eq!(shown(Some("a")), Some((true, 100)));
        assert_eq!(shown(Some("c")), Some((false, 200)));
        assert_eq!(shown(None), Some((false, 200)));
        assert!(shown_recipe("other", Some("a"), false).is_none());
        assert!(shown_recipe("v", Some("a"), true).is_none());
    }

    #[test]
    fn drills_and_machines_have_tiered_templates_and_shapes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/createoreexcavation/sunrise");
        let dd: mod_api::serde_json::Value = mod_api::serde_json::from_str(
            &std::fs::read_to_string(root.join("item/diamond_drill.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(dd["template"], "minecraft:diamond_pickaxe");
        let nd: mod_api::serde_json::Value = mod_api::serde_json::from_str(
            &std::fs::read_to_string(root.join("item/netherite_drill.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(nd["template"], "minecraft:netherite_pickaxe");

        for block in ["drilling_machine", "extractor", "sample_drill"] {
            let b: mod_api::serde_json::Value = mod_api::serde_json::from_str(
                &std::fs::read_to_string(root.join(format!("block/{block}.json"))).unwrap(),
            )
            .unwrap();
            assert!(b.get("shapes").is_some(), "{block} missing shapes");
        }
    }

    #[test]
    fn lang_file_contains_only_sunrise_keys() {
        let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(
            &std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets/createoreexcavation/lang/en_us.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let obj = v.as_object().unwrap();
        assert!(obj.keys().all(|k| k.starts_with("createoreexcavation.sunrise.")));
        assert!(obj.contains_key("createoreexcavation.sunrise.atlas.title"));
    }
}

#[cfg(test)]
mod overrides_tests {
    #[test]
    fn the_overrides_parse_and_are_keyed_for_the_hook() {
        let files = super::overrides();
        assert!(!files.is_empty());
        assert!(
            files
                .iter()
                .all(|(key, _)| key.contains('/') && key.contains(':'))
        );
    }
}
