//! Create: Copycats+ native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Manages material application, wrench extraction, connected-texture toggling, break-block
//! material refunds, `copycat_box` / `copycat_catwalk` placement, and dynamic light emission
//! across all 43 placeable Copycats+ block shapes.

mod engine;
mod held;
mod jar_recipes;
mod saved;

use engine::{COPYCAT_BLOCKS, CopycatStore, is_copycat_block};
use mod_api::{
    self, BlockChangedEvent, BlockPart, BlockUpdateFlags, Flow, Hand, Hooks, Host, HostBlockStates,
    HostSide, Identifier, InteractionResult, ItemStack, LevelHost, LightEmissionEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Text,
};
use std::cell::RefCell;

thread_local! {
    static DROPS: RefCell<Vec<(String, [i32; 3], String)>> = const { RefCell::new(Vec::new()) };
    static STORE: RefCell<CopycatStore> = RefCell::new(CopycatStore::default());
}

#[derive(Default)]
struct CopycatsPlus;

/// `FeatureEnabledCondition`: every feature is on by default, and `invert` turns the answer.
struct FeatureEnabled;

impl mod_api::LoadCondition for FeatureEnabled {
    fn test(&self, args: &mod_api::serde_json::Value) -> Result<bool, mod_api::ConditionError> {
        Ok(args["invert"] != true)
    }
}

#[mod_api::sunrise_mod]
impl Hooks for CopycatsPlus {
    fn level_tick_post(&self, host: mod_api::HostSide, event: &mut mod_api::LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let gone =
            DROPS.with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, id) in gone {
            held::drop_at(host, event.level, pos, &id, 1);
        }
    }

    /// The jar's recipes name this condition, and the game refuses a load with an unknown one.
    fn register_load_conditions(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterLoadConditionsEvent<'_>,
    ) {
        if let Ok(name) = mod_api::Identifier::parse("copycats:feature_enabled") {
            let _ = event.conditions.register(name, FeatureEnabled);
        }
    }

    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("copycats", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        saved::register(r, "copycats:machines");
        for block_id in COPYCAT_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, CopycatBlockPart);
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
        DROPS.with_borrow_mut(Vec::clear);
        STORE.with_borrow_mut(CopycatStore::clear);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let old_is_cc = level.state_block(event.old).is_some_and(is_copycat_block);
        let new_is_cc = level.state_block(event.new).is_some_and(is_copycat_block);
        if old_is_cc && !new_is_cc {
            let dim = event.dimension.key().id();
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            // The material was taken from a player: it drops in the level's next tick.
            if let Some(entry) = STORE.with_borrow_mut(|s| s.remove(dim, pos)) {
                DROPS.with_borrow_mut(|d| d.push((dim.to_owned(), pos, entry.material_id)));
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

        // 1. copycat_box / copycat_catwalk multi-board placement.
        if matches!(
            held_id.as_deref(),
            Some("copycats:copycat_box" | "copycats:copycat_catwalk")
        ) {
            let target_pos = [
                click.pos[0] + click.hit.face[0],
                click.pos[1] + click.hit.face[1],
                click.pos[2] + click.hit.face[2],
            ];
            let is_air = level
                .block_state(&*host, target_pos)
                .and_then(|s| s.block().id(&*host).map(str::to_owned))
                .is_some_and(|n| {
                    matches!(
                        n.as_str(),
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    )
                });
            if is_air {
                if let Some(key) = host.block_key("copycats:copycat_board") {
                    let facts = host.block_states();
                    if let Some(next) = facts.states_of(key).and_then(|r| r.iter().next()) {
                        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                        if !held::use_one(host, player, click.hand) {
                            return Flow::Continue;
                        }
                        let _ = level.set_block(host, target_pos, next, flags);
                        level.play_sound(
                            host,
                            "minecraft:block.iron.place",
                            center(target_pos),
                            SoundSource::Blocks,
                            0.8,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        }

        if !is_copycat_block(&block_id) {
            return Flow::Continue;
        }

        // 2. Wrench extracts material (or toggles CT when sneaking).
        if held_id.as_deref() == Some("create:wrench") {
            if sneaking {
                if let Some(ct) = STORE.with_borrow_mut(|s| s.toggle_ct(&dim, click.pos)) {
                    let msg = if ct {
                        "Copycat Connected Textures: Enabled"
                    } else {
                        "Copycat Connected Textures: Disabled"
                    };
                    let _ = player.tell(host, Text::literal(msg));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if let Some(entry) = STORE.with_borrow_mut(|s| s.remove(&dim, click.pos)) {
                if player.is_creative(&*host) != Some(true) {
                    if let Some(stack) = make_stack(host, &entry.material_id, 1) {
                        let _ = player.give_stack(host, stack);
                    }
                }
                let _ = level.check_light(host, click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.stone.break",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.1,
                    None,
                );
                let _ = player.tell(
                    host,
                    Text::literal(format!("Removed copycat material: {}", entry.material_id)),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }

        // 3. Applying a held block item as copycat material.
        if let Some(ref item_id) = held_id {
            if host.block_key(item_id).is_some() {
                let applied = STORE.with_borrow_mut(|s| s.apply(&dim, click.pos, item_id));
                if applied {
                    if !held::use_one(host, player, click.hand) {
                        STORE.with_borrow_mut(|s| s.remove(&dim, click.pos));
                        return Flow::Continue;
                    }
                    let _ = level.check_light(host, click.pos);
                    level.play_sound(
                        host,
                        "minecraft:block.stone.place",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.75,
                        1.0,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::literal(format!("Applied copycat material: {item_id}")),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        } else if let Some(entry) = STORE.with_borrow(|s| s.get(&dim, click.pos).cloned()) {
            // Bare-hand inspection reports the current material.
            let _ = player.tell(
                host,
                Text::literal(format!(
                    "Copycat material: {} (light {}, CT {})",
                    entry.material_id,
                    entry.light_level,
                    if entry.ct_enabled { "on" } else { "off" }
                )),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        Flow::Continue
    }
}

struct CopycatBlockPart;

#[mod_api::sunrise_part]
impl BlockPart for CopycatBlockPart {
    fn light_emission(&self, _host: &dyn Host, event: &mut LightEmissionEvent) -> Option<u8> {
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let light = STORE.with_borrow(|s| s.light_at(dim, pos));
        (light > 0).then_some(light)
    }
}

fn write_state() -> mod_api::Compound {
    let blocks = STORE.with_borrow(|s| {
        saved::list(s.iter().map(|((dim, pos), e)| {
            let mut c = saved::at(dim, *pos);
            saved::put(
                &mut c,
                "Material",
                mod_api::Tag::String(e.material_id.as_str().into()),
            );
            saved::put(
                &mut c,
                "Connected",
                mod_api::Tag::Int(i32::from(e.ct_enabled)),
            );
            c
        }))
    });
    mod_api::Compound::from([("Blocks".into(), blocks)])
}

fn read_state(data: &mod_api::Compound) {
    STORE.with_borrow_mut(|s| {
        for c in saved::entries(data, "Blocks") {
            if let (Some((dim, pos)), Some(material)) =
                (saved::place(c), saved::text(c, "Material"))
                && s.apply(&dim, pos, &material)
                && saved::int(c, "Connected") == 0
            {
                s.toggle_ct(&dim, pos);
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
