//! Create Ore Excavation native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Loads real `createoreexcavation:vein`, `drilling`, and `extracting` recipes from the datapack.
//! - Deterministic `RandomSpreadStructurePlacement` chunk vein generation respecting dimension/biome
//!   whitelists and priorities.
//! - Vein Finder scans current chunk and nearby radius, reporting vein name and compass direction.
//! - Drilling Machine is a real `BlockEntity` + `ModContainer` (slot 0 = drill bit, slots 1..=9 =
//!   drilled ore outputs accessible by hand, hoppers, and Create funnels/chutes/arms), ticking at
//!   the speed of an adjacent turning Create shaft!

mod create_kinetics;
mod engine;
mod placement;

use engine::{
    COE_RECIPE_TYPES, DrillingSpec, VeinSpec, compass, drill_step, fit_outputs, nearest_vein,
    parse_vein_label, rotate_horizontal, vein_at,
};
use mod_api::{
    self, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockPart, BlockUpdateFlags,
    CanPlaceItemEvent, Compound, Flow, Hand, Hooks, HostBlockStates, HostSide, HostTransaction,
    Identifier, InteractionResult, ItemResource, ItemStack, ModContainer, ModFluidTanks, PlayerRef,
    Registrar, RegistrationContext, ReloadContext, RightClickBlockEvent, RightClickItemEvent,
    ServerHost, SoundSource, Tag, TagsUpdateCause, TagsUpdatedEvent, Text, UseItemOnEvent,
    UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashSet;

const DRILLING_MACHINE: &str = "createoreexcavation:drilling_machine";
const EXTRACTOR: &str = "createoreexcavation:extractor";
const KINETIC_INPUT: &str = "createoreexcavation:kinetic_input";
const DRILL_SLOT: u32 = 0;
const OUTPUT_SLOTS: std::ops::RangeInclusive<u32> = 1..=9;
const PROGRESS_KEY: &str = "Progress";
const EXTRACTOR_TANK_CAP: i32 = 16_000;

#[derive(Clone)]
struct ExtractingSpec {
    vein_id: String,
    drills: HashSet<String>,
    fluid_id: String,
    amount_mb: i32,
    ticks: i32,
    priority: i32,
}

#[derive(Default)]
struct LoadedCoe {
    veins: Vec<VeinSpec>,
    drilling: Vec<DrillingSpec>,
    extracting: Vec<ExtractingSpec>,
    all_drills: HashSet<String>,
}

thread_local! {
    static LOADED: RefCell<LoadedCoe> = RefCell::new(LoadedCoe::default());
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

fn is_drill_item(id: &str) -> bool {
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

fn matching_drilling(vein_id: &str, drill_id: &str) -> Option<(Vec<(String, u32)>, i32)> {
    LOADED.with_borrow(|l| {
        l.drilling
            .iter()
            .filter(|r| r.vein_id == vein_id && r.drills.contains(drill_id))
            .max_by_key(|r| r.priority)
            .map(|r| (r.outputs.clone(), r.ticks))
    })
}

fn matching_extracting(vein_id: &str, drill_id: &str) -> Option<(String, i32, i32)> {
    LOADED.with_borrow(|l| {
        l.extracting
            .iter()
            .filter(|r| r.vein_id == vein_id && r.drills.contains(drill_id))
            .max_by_key(|r| r.priority)
            .map(|r| (r.fluid_id.clone(), r.amount_mb, r.ticks))
    })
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

struct DrillPart;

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
        let stack = click.stack?;
        let item_id = stack.item().id(&*host)?;
        if !is_drill_item(item_id) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        if insert_drill(host, be, player, click.hand, stack) {
            level.play_sound(
                host,
                "minecraft:block.anvil.place",
                center(click.pos),
                SoundSource::Blocks,
                0.5,
                1.4,
                None,
            );
            Some(InteractionResult::Success)
        } else {
            None
        }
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
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        if take_outputs(host, be, player, OUTPUT_SLOTS) {
            return Some(InteractionResult::Success);
        }
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        if sneaking && take_outputs(host, be, player, DRILL_SLOT..=DRILL_SLOT) {
            return Some(InteractionResult::Success);
        }
        let cx = click.pos[0].div_euclid(16);
        let cz = click.pos[2].div_euclid(16);
        let vein_label = LOADED.with_borrow(|l| {
            vein_at(&l.veins, &dim, cx, cz)
                .map(|v| v.label.clone())
                .unwrap_or_else(|| "No vein".into())
        });
        let drill = be
            .item_slot(&*host, DRILL_SLOT)
            .ok()
            .flatten()
            .and_then(|s| s.item().id(&*host).map(str::to_owned))
            .unwrap_or_else(|| "none".into());
        let rpm = create_kinetics::own_or_adjacent_rpm(level, click.pos);
        let _ = player.action_bar(
            host,
            Text::literal(format!("Drill [{vein_label}] | Bit: {drill} | {rpm:.0} RPM")),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DrillPart {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot == DRILL_SLOT as usize)
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let (be, pos, level, progress, tank) = match event.subject.with_view(|v| {
            let nbt = v.nbt();
            let p = match nbt.get(&PROGRESS_KEY.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.handle(), v.position(), v.level(), p, read_first_tank(nbt))
        }) {
            Some(x) => x,
            None => return,
        };
        let (is_extractor, drill_id, dim) = {
            let host = event.subject.host();
            let rpm = create_kinetics::own_or_adjacent_rpm(level, pos);
            let step = drill_step(rpm);
            if step <= 0 {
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
            (block_id == EXTRACTOR, drill_id, dim)
        };
        let step = drill_step(create_kinetics::own_or_adjacent_rpm(level, pos));
        let cx = pos[0].div_euclid(16);
        let cz = pos[2].div_euclid(16);
        let Some(vein_id) =
            LOADED.with_borrow(|l| vein_at(&l.veins, &dim, cx, cz).map(|v| v.id.clone()))
        else {
            return;
        };
        if is_extractor {
            let Some((fluid_id, add_mb, req_ticks)) = matching_extracting(&vein_id, &drill_id) else {
                return;
            };
            let (cur_f, cur_mb) = tank;
            if cur_f.as_deref().is_some_and(|f| f != fluid_id)
                || cur_mb + add_mb > EXTRACTOR_TANK_CAP
            {
                return;
            }
            let next = progress + step;
            if next >= req_ticks {
                let next_mb = (cur_mb + add_mb).min(EXTRACTOR_TANK_CAP);
                let mut t = Compound::new();
                t.insert("Fluid".into(), Tag::String(fluid_id.as_str().into()));
                t.insert("Amount".into(), Tag::Int(next_mb));
                event.subject.with_view(|mut v| {
                    v.set_nbt(PROGRESS_KEY.into(), Some(Tag::Int(0)));
                    v.set_nbt("fluids".into(), Some(Tag::List(vec![Tag::Compound(t)])));
                });
            } else {
                event
                    .subject
                    .with_view(|mut v| v.set_nbt(PROGRESS_KEY.into(), Some(Tag::Int(next))));
            }
            return;
        }
        let Some((outputs, req_ticks)) = matching_drilling(&vein_id, &drill_id) else {
            return;
        };
        let next = progress + step;
        if next >= req_ticks {
            let host = event.subject.host();
            if produce_outputs(host, be, &outputs) {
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
        for id in COE_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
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
        r.block_part(key, DrillPart);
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
        ext_ft.tanks = vec![EXTRACTOR_TANK_CAP];
        ext_ft.faces = std::array::from_fn(|_| vec![0]);
        ext_ft.inputs = vec![];
        ext_ft.outputs = vec![0];
        r.block_fluids(&ext_key, ext_ft);
        r.block_part(ext_key, DrillPart);

        let be = r
            .block_entity_type("drilling_machine")
            .blocks(&[DRILLING_MACHINE, EXTRACTOR, KINETIC_INPUT])
            .build();
        let _ = r.block_entity_part(&be, DrillPart);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, register_part};
            for id in [DRILLING_MACHINE, EXTRACTOR] {
                let _ = register_part(r, id, &be, |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::North);
                    Some(
                        KineticPart::shaft(create_kinetics::axis_of_direction(face))
                            .with_impact(16.0),
                    )
                });
            }
            let _ = register_part(r, KINETIC_INPUT, &be, |_| {
                let mut p = KineticPart::shaft(Axis::Y);
                p.shafts = [true; 6];
                Some(p)
            });
        }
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
            let salt = p
                .and_then(|v| v.get("salt"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let priority = r
                .json
                .get("priority")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
            let biome_whitelist = r
                .json
                .get("biomeWhitelist")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let raw_name = r.json.get("name").and_then(|v| v.as_str());
            let label = parse_vein_label(raw_name, &r.id);
            loaded.veins.push(VeinSpec {
                id: r.id.clone(),
                label,
                biome_whitelist,
                spacing,
                separation,
                salt,
                priority,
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
            let priority = r
                .json
                .get("priority")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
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
            let mut outputs = Vec::new();
            if let Some(arr) = r.json.get("output").and_then(|v| v.as_array()) {
                for entry in arr {
                    if let Some(id) = entry.get("id").and_then(|v| v.as_str()) {
                        let count = entry.get("count").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                        outputs.push((id.to_owned(), count));
                    }
                }
            }
            if !outputs.is_empty() {
                loaded.drilling.push(DrillingSpec {
                    vein_id: vein_id.to_owned(),
                    drills,
                    outputs,
                    ticks,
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
            let priority = r
                .json
                .get("priority")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;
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
                    priority,
                });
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
        if held_id.as_deref() != Some("createoreexcavation:vein_finder") {
            return Flow::Continue;
        }
        if let Some(player) = host.player(click.player)
            && let Some(pos) = player.entity().position(&*host)
            && let Some(dim) = player
                .entity()
                .level(&*host)
                .and_then(|l| l.dimension().id(&*host).map(str::to_owned))
        {
            let cx = (pos[0].floor() as i32).div_euclid(16);
            let cz = (pos[2].floor() as i32).div_euclid(16);
            let msg = LOADED.with_borrow(|l| {
                if let Some(v) = vein_at(&l.veins, &dim, cx, cz) {
                    format!("Vein Finder: {} right here!", v.label)
                } else if let Some((v, dx, dz)) = nearest_vein(&l.veins, &dim, cx, cz, 5) {
                    format!(
                        "Vein Finder: {} detected to the {} (~{} chunks)",
                        v.label,
                        compass(dx, dz),
                        dx.abs().max(dz.abs())
                    )
                } else {
                    "Vein Finder: No ore veins detected nearby".into()
                }
            });
            let _ = player.action_bar(host, Text::literal(msg));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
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
        if !block_id.starts_with("createoreexcavation:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));

        if block_id == "createoreexcavation:sample_drill"
            && held_id.as_deref() != Some("create:wrench")
        {
            let cx = click.pos[0].div_euclid(16);
            let cz = click.pos[2].div_euclid(16);
            let msg = LOADED.with_borrow(|l| {
                vein_at(&l.veins, &dim, cx, cz)
                    .map(|v| format!("Sample Drill: {} ({})", v.label, v.id))
                    .unwrap_or_else(|| "Sample Drill: No ore vein in this chunk".into())
            });
            let _ = player.action_bar(host, Text::literal(msg));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        if held_id.as_deref() == Some("create:wrench") {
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
