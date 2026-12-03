//! Create Jetpack native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 port of Create Jetpack:
//! - Air is stored on the jetpack item stack itself (`minecraft:custom_data.Air`), matching
//!   Create's Backtank `Air` and `Capacity` enchantment (`900 + 300 * level`).
//! - Placed jetpack blocks refill beside a turning Create shaft, can be right-click equipped
//!   onto an empty chest slot, and preserve their air when broken.
//! - Dedicated keybindings (`G` engine, `H` hover) + movement input sync + client HUD gauge.

mod engine;
mod placement;
mod saved;

use engine::{
    JetpackRegistry, PlayerJetpackControls, format_air_time, is_jetpack_item, max_air, refill_step,
};
use mod_api::{
    self, BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags, BreakBlockEvent,
    ClientHost, ClientTickPostEvent, Compound, DrawContext, EquipmentSlot, Flow, GuiLayerPlacement,
    Hooks, HostSide, InteractionResult, ItemPart, ItemStack, KeyConflictContext, KeyRegistration,
    LevelRef, MovementInputUpdateEvent, OnBlockPlacedByEvent, PayloadId, PlayerTickPostEvent,
    RegisterGuiLayersEvent, Registrar, RegistrationContext, RightClickItemEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, Text, ToClient, ToServer, UseWithoutItemEvent, Wire,
};
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;

const MOD_ID: &str = "create_jetpack";
const KEY_ENGINE: &str = "toggle_engine";
const KEY_HOVER: &str = "toggle_hover";
const AIR_KEY: &str = "Air";
const CAP_KEY: &str = "CapacityEnchantment";
const JETPACKS_BLOCKS: [&str; 2] = ["create_jetpack:jetpack", "create_jetpack:netherite_jetpack"];

#[derive(Clone, Debug, Wire)]
enum ClientToServer {
    ToggleEngine,
    ToggleHover,
    Input {
        jump: bool,
        sneak: bool,
        sprint: bool,
        forward: i8,
        strafe: i8,
    },
}

#[derive(Clone, Debug, Wire)]
enum ServerToClient {
    State { engine_on: bool, hover_on: bool },
}

static TO_SERVER: OnceLock<ToServer<ClientToServer>> = OnceLock::new();
static TO_CLIENT: OnceLock<ToClient<ServerToClient>> = OnceLock::new();

thread_local! {
    static JETPACKS: RefCell<JetpackRegistry> = RefCell::new(JetpackRegistry::default());
    /// Client mirror of local player's toggles + last sampled movement input.
    static CLIENT_STATE: RefCell<PlayerJetpackControls> = RefCell::new(PlayerJetpackControls::default());
    static LAST_SENT_INPUT: Cell<(bool, bool, bool, i8, i8)> = const { Cell::new((false, false, false, 0, 0)) };
}

fn stack_air(stack: &ItemStack) -> i32 {
    let data = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()));
    match data {
        Some(Tag::Compound(c)) => match c.get(&AIR_KEY.into()) {
            Some(Tag::Int(v)) => (*v).max(0),
            _ => 0,
        },
        _ => 0,
    }
}

fn stack_capacity_level(stack: &ItemStack) -> i32 {
    let ench = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:enchantments".into()));
    match ench {
        Some(Tag::Compound(c)) => {
            let levels = match c.get(&"levels".into()) {
                Some(Tag::Compound(inner)) => inner,
                _ => c,
            };
            match levels.get(&"create:capacity".into()) {
                Some(Tag::Int(v)) => (*v).max(0),
                _ => 0,
            }
        }
        _ => 0,
    }
}

fn set_stack_air(stack: &mut ItemStack, air: i32) {
    let mut custom = match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert(AIR_KEY.into(), Tag::Int(air.max(0)));
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = stack.apply_components(&patch);
}

fn sample_adjacent_create_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut best = 0.0f32;
    for d in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ] {
        let p = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        if let Some(tag) = host.block_entity(level, p).and_then(|be| be.data(host))
            && let Some(Tag::Float(bits)) = tag.get(&"Theory".into())
        {
            let rpm = f32::from_bits(*bits);
            if rpm.abs() > best.abs() {
                best = rpm;
            }
        }
    }
    best
}

fn write_state() -> Compound {
    let players = JETPACKS.with_borrow(|r| {
        saved::list(r.players.iter().map(|(uuid, p)| {
            let id = format!("{uuid:032x}");
            Compound::from([
                ("Player".into(), Tag::String(id.as_str().into())),
                ("Engine".into(), Tag::Int(i32::from(p.engine_on))),
                ("Hover".into(), Tag::Int(i32::from(p.hover_on))),
            ])
        }))
    });
    Compound::from([("Players".into(), players)])
}

fn read_state(data: &Compound) {
    JETPACKS.with_borrow_mut(|r| {
        for c in saved::entries(data, "Players") {
            let uuid = saved::text(c, "Player").and_then(|p| u128::from_str_radix(&p, 16).ok());
            if let Some(uuid) = uuid {
                r.players.insert(
                    uuid,
                    PlayerJetpackControls {
                        engine_on: saved::int(c, "Engine") != 0,
                        hover_on: saved::int(c, "Hover") != 0,
                        ..Default::default()
                    },
                );
            }
        }
    });
}

fn sync_to_client(host: &mut dyn ServerHost, player: mod_api::PlayerRef, st: PlayerJetpackControls) {
    if let Some(ch) = TO_CLIENT.get() {
        let _ = ch.send(
            host,
            player,
            &ServerToClient::State {
                engine_on: st.engine_on,
                hover_on: st.hover_on,
            },
        );
    }
}

fn send_to_server(host: &mut dyn ClientHost, msg: &ClientToServer) {
    if let Some(ch) = TO_SERVER.get() {
        let _ = ch.send(host, msg);
    }
}

struct JetpackPart;

#[mod_api::sunrise_part]
impl ItemPart for JetpackPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let air = stack_air(event.stack);
        let cap = stack_capacity_level(event.stack);
        if let Some(be) = host.block_entity(event.level, event.pos) {
            let data = Compound::from([
                (AIR_KEY.into(), Tag::Int(air)),
                (CAP_KEY.into(), Tag::Int(cap)),
            ]);
            let _ = be.merge_data(host, data);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for JetpackPart {
    /// Right-clicking a placed jetpack with empty hands and empty chest slot equips it directly
    /// with its stored air (1:1 with Create's `BacktankBlock.useItemOn`).
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let player = host.player(click.player)?;
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            return None;
        }
        let living = host.living(player.entity())?;
        let chest_empty = living
            .with_equipment(&*host, EquipmentSlot::Chest, |_| ())
            .is_none();
        if !chest_empty {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let block_id = event.state.block().id(&*host)?.to_owned();
        let air = host
            .block_entity(level, click.pos)
            .and_then(|be| be.data(&*host))
            .and_then(|nbt| match nbt.get(&AIR_KEY.into()) {
                Some(Tag::Int(v)) => Some(*v),
                _ => None,
            })
            .unwrap_or(0);
        let item_key = host.item_key(&mod_api::Identifier::parse(&block_id).ok()?)?;
        let mut stack = ItemStack::new(item_key, 1)?;
        set_stack_air(&mut stack, air);
        if living.set_equipment(host, EquipmentSlot::Chest, Some(stack)) != Ok(true) {
            return None;
        }
        if let Some(air_state) = host.block_state_id("minecraft:air") {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, air_state, flags);
        }
        let pos = [
            f64::from(click.pos[0]) + 0.5,
            f64::from(click.pos[1]) + 0.5,
            f64::from(click.pos[2]) + 0.5,
        ];
        level.play_sound(
            host,
            "minecraft:entity.item.pickup",
            pos,
            SoundSource::Players,
            0.75,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for JetpackPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, air, cap)) = event.subject.with_view(|v| {
            let nbt = v.nbt();
            let air = match nbt.get(&AIR_KEY.into()) {
                Some(Tag::Int(a)) => *a,
                _ => 0,
            };
            let cap = match nbt.get(&CAP_KEY.into()) {
                Some(Tag::Int(c)) => *c,
                _ => 0,
            };
            (v.position(), v.level(), air, cap)
        }) else {
            return;
        };
        let cap_max = max_air(cap);
        if air >= cap_max {
            return;
        }
        let rpm = sample_adjacent_create_rpm(event.subject.host(), level, pos);
        let step = refill_step(rpm);
        if step <= 0 {
            return;
        }
        let next = (air + step).min(cap_max);
        event
            .subject
            .with_view(|mut v| v.set_nbt(AIR_KEY.into(), Some(Tag::Int(next))));
    }
}

fn draw_jetpack_hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(chest) = host
        .living(player.entity())
        .and_then(|l| l.with_equipment(host, EquipmentSlot::Chest, |s| s.project()))
        .flatten()
    else {
        return;
    };
    let Some(id) = chest.item().id(host) else {
        return;
    };
    if !is_jetpack_item(id) {
        return;
    }
    let air = stack_air(&chest);
    let cap_max = max_air(stack_capacity_level(&chest)).max(1);
    let ratio = (air as f32 / cap_max as f32).clamp(0.0, 1.0);
    let (eng, hvr) = CLIENT_STATE.with_borrow(|c| (c.engine_on, c.hover_on));

    let [width, height] = draw.size();
    let box_w = 112.0;
    let box_h = 24.0;
    let x = width - box_w - 8.0;
    let y = height - box_h - 8.0;
    draw.fill([x, y, box_w, box_h], 0x9010_1018);
    draw.fill([x + 4.0, y + 15.0, box_w - 8.0, 5.0], 0xFF28_2830);
    let bar_color = if ratio > 0.25 {
        0xFF55_CCFF
    } else if ratio > 0.1 {
        0xFFFF_AA00
    } else {
        0xFFFF_4444
    };
    draw.fill([x + 4.0, y + 15.0, (box_w - 8.0) * ratio, 5.0], bar_color);

    let time_str = format_air_time(air);
    draw.text(&format!("Air {time_str}"), [x + 4.0, y + 4.0], 0xFFFF_FFFF, true);
    let eng_col = if eng { 0xFF55_FF55 } else { 0xFFFF_5555 };
    let hvr_col = if hvr { 0xFF55_FFFF } else { 0xFF88_8888 };
    draw.text("ENG", [x + 64.0, y + 4.0], eng_col, true);
    draw.text("HVR", [x + 88.0, y + 4.0], hvr_col, true);
}

#[derive(Default)]
struct CreateJetpack;

#[mod_api::sunrise_mod]
impl Hooks for CreateJetpack {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        saved::register(r, "create_jetpack:machines");
        let id = "create_jetpack:copy_components_mechanical_crafting";
        r.register_recipe_type(id);
        r.register_raw_recipe_serializer(id, id);

        for block_id in JETPACKS_BLOCKS {
            let bk = r.block_key(block_id);
            r.block_part(bk, JetpackPart);
            let ik = r.item_key(block_id);
            r.item_part(ik, JetpackPart);
        }
        let be_type = r.block_entity_type("jetpack").blocks(&JETPACKS_BLOCKS).build();
        let _ = r.block_entity_part(&be_type, JetpackPart);

        r.register_key_mapping(
            KeyRegistration::new(KEY_ENGINE, "key.keyboard.g")
                .label("key.create_jetpack.toggle_engine")
                .category("key.categories.create_jetpack")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_HOVER, "key.keyboard.h")
                .label("key.create_jetpack.toggle_hover")
                .category("key.categories.create_jetpack")
                .context(KeyConflictContext::InGame),
        );

        let mut payloads = r.payload_handlers();
        let mut reg = payloads.registrar("1");
        let to_server = reg.play_to_server_typed::<ClientToServer>(
            PayloadId("create_jetpack:control".into()),
            |msg, cx| {
                let player = cx.player().map_err(|e| format!("{e:?}"))?;
                let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
                let uuid = player.uuid();
                let st = JETPACKS.with_borrow_mut(|r| {
                    let s = r.players.entry(uuid).or_default();
                    match msg {
                        ClientToServer::ToggleEngine => {
                            s.engine_on = !s.engine_on;
                            let _ = player.action_bar(
                                host,
                                Text::literal(if s.engine_on {
                                    "Jetpack Engine: Enabled"
                                } else {
                                    "Jetpack Engine: Disabled"
                                }),
                            );
                        }
                        ClientToServer::ToggleHover => {
                            s.hover_on = !s.hover_on;
                            let _ = player.action_bar(
                                host,
                                Text::literal(if s.hover_on {
                                    "Jetpack Hover: Enabled"
                                } else {
                                    "Jetpack Hover: Disabled"
                                }),
                            );
                        }
                        ClientToServer::Input {
                            jump,
                            sneak,
                            sprint,
                            forward,
                            strafe,
                        } => {
                            s.jump_held = jump;
                            s.sneak_held = sneak;
                            s.sprint_held = sprint;
                            s.forward = forward;
                            s.strafe = strafe;
                        }
                    }
                    *s
                });
                if matches!(msg, ClientToServer::ToggleEngine | ClientToServer::ToggleHover) {
                    sync_to_client(host, player, st);
                }
                Ok(())
            },
        );
        let to_client = reg.play_to_client_typed::<ServerToClient>(
            PayloadId("create_jetpack:state".into()),
            |msg, _cx| {
                let ServerToClient::State {
                    engine_on,
                    hover_on,
                } = msg;
                CLIENT_STATE.with_borrow_mut(|c| {
                    c.engine_on = engine_on;
                    c.hover_on = hover_on;
                });
                Ok(())
            },
        );
        let _ = TO_SERVER.set(to_server);
        let _ = TO_CLIENT.set(to_client);
    }

    fn register_gui_layers(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        event.layers.register(
            "create_jetpack:hud".into(),
            GuiLayerPlacement::Above("minecraft:hotbar".into()),
            Box::new(draw_jetpack_hud),
        );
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
        JETPACKS.with_borrow_mut(JetpackRegistry::clear);
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(block_id) = event.state.block().id(&*host).map(str::to_owned) else {
            return Flow::Continue;
        };
        if !is_jetpack_item(&block_id) {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        if player.is_creative(&*host) == Some(true) {
            return Flow::Continue;
        }
        let Some(level) = player.entity().level(&*host) else {
            return Flow::Continue;
        };
        let air = host
            .block_entity(level, event.pos)
            .and_then(|be| be.data(&*host))
            .and_then(|nbt| match nbt.get(&AIR_KEY.into()) {
                Some(Tag::Int(v)) => Some(*v),
                _ => None,
            })
            .unwrap_or(0);
        if air > 0
            && let Some(item_key) = mod_api::Identifier::parse(&block_id)
                .ok()
                .and_then(|id| host.item_key(&id))
            && let Some(mut stack) = ItemStack::new(item_key, 1)
        {
            set_stack_air(&mut stack, air);
            let _ = level.pop_resource(host, event.pos, stack);
            if let Some(air_state) = host.block_state_id("minecraft:air") {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, event.pos, air_state, flags);
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        if !held_id.as_deref().is_some_and(is_jetpack_item) {
            return Flow::Continue;
        }
        if let Some(player) = host.player(click.player) {
            let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
            let (msg, st) = JETPACKS.with_borrow_mut(|reg| {
                let st = reg.players.entry(click.player).or_default();
                let msg = if sneaking {
                    st.hover_on = !st.hover_on;
                    if st.hover_on {
                        "Jetpack Hover: Enabled"
                    } else {
                        "Jetpack Hover: Disabled"
                    }
                } else {
                    st.engine_on = !st.engine_on;
                    if st.engine_on {
                        "Jetpack Engine: Enabled"
                    } else {
                        "Jetpack Engine: Disabled"
                    }
                };
                (msg, *st)
            });
            sync_to_client(host, player, st);
            let _ = player.action_bar(host, Text::literal(msg));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn movement_input_update(
        &self,
        _host: &dyn ClientHost,
        event: &mut MovementInputUpdateEvent<'_>,
    ) {
        let keys = &event.input.key_presses;
        let fwd = if event.input.move_vector[1] > 0.1 {
            1
        } else if event.input.move_vector[1] < -0.1 {
            -1
        } else {
            0
        };
        let strf = if event.input.move_vector[0] > 0.1 {
            1
        } else if event.input.move_vector[0] < -0.1 {
            -1
        } else {
            0
        };
        CLIENT_STATE.with_borrow_mut(|c| {
            c.jump_held = keys.jump;
            c.sneak_held = keys.sneak;
            c.sprint_held = keys.sprint;
            c.forward = fwd;
            c.strafe = strf;
        });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if host
            .mod_key_mapping(MOD_ID, KEY_ENGINE)
            .and_then(|m| m.consume_click(host))
            .unwrap_or(false)
        {
            send_to_server(host, &ClientToServer::ToggleEngine);
        }
        if host
            .mod_key_mapping(MOD_ID, KEY_HOVER)
            .and_then(|m| m.consume_click(host))
            .unwrap_or(false)
        {
            send_to_server(host, &ClientToServer::ToggleHover);
        }

        let Some(player) = host.local_player() else {
            return;
        };
        let chest = host
            .living(player.entity())
            .and_then(|l| l.with_equipment(&*host, EquipmentSlot::Chest, |s| s.project()))
            .flatten();
        let Some(chest) = chest else {
            return;
        };
        if !chest.item().id(&*host).is_some_and(is_jetpack_item) {
            return;
        }

        let input = CLIENT_STATE.with_borrow(|c| {
            (c.jump_held, c.sneak_held, c.sprint_held, c.forward, c.strafe)
        });
        if LAST_SENT_INPUT.get() != input {
            LAST_SENT_INPUT.set(input);
            send_to_server(
                host,
                &ClientToServer::Input {
                    jump: input.0,
                    sneak: input.1,
                    sprint: input.2,
                    forward: input.3,
                    strafe: input.4,
                },
            );
        }

        let creative = player.abilities(&*host).is_some_and(|a| a.instabuild);
        if player.abilities(&*host).is_some_and(|a| a.flying) {
            return;
        }
        let ent = player.entity();
        let on_ground = ent.on_ground(&*host) == Some(true);
        let vel = ent.velocity(&*host).unwrap_or([0.0; 3]);
        let yaw = ent.rotation(&*host).map_or(0.0, |r| r[0]);
        let air = stack_air(&chest);
        let step = CLIENT_STATE.with_borrow_mut(|c| {
            c.step_flight(vel, yaw, on_ground, air, creative)
        });
        if step.active {
            host.set_local_player_velocity(step.velocity);
            if step.velocity[1] > 0.0 {
                host.set_local_player_on_ground(false);
            }
        }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        if player.abilities(&*host).is_some_and(|a| a.flying) {
            return;
        }
        let ent = player.entity();
        let Some(living) = host.living(ent) else {
            return;
        };
        let Some(mut chest) = living
            .with_equipment(&*host, EquipmentSlot::Chest, |s| s.project())
            .flatten()
        else {
            return;
        };
        if !chest.item().id(&*host).is_some_and(is_jetpack_item) {
            return;
        }
        let creative = player.is_creative(&*host) == Some(true);
        let on_ground = ent.on_ground(&*host) == Some(true);
        let air = stack_air(&chest);
        let vel = ent.velocity(&*host).unwrap_or([0.0; 3]);
        let yaw = ent.rotation(&*host).map_or(0.0, |r| r[0]);
        let step = JETPACKS.with_borrow_mut(|r| {
            r.players
                .entry(player.uuid())
                .or_default()
                .step_flight(vel, yaw, on_ground, air, creative)
        });
        if step.active {
            ent.set_velocity(host, step.velocity);
            if step.air_cost > 0 {
                set_stack_air(&mut chest, (air - step.air_cost).max(0));
                let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(chest));
            }
        }
    }
}
