//! Create Jetpack native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 port of Create Jetpack:
//! - Air is stored on the jetpack item stack itself (`minecraft:custom_data.Air`), matching
//!   Create's Backtank `Air` and `Capacity` enchantment (`900 + 300 * level`).
//! - Placed jetpack blocks refill beside a turning Create shaft (when not waterlogged), emit
//!   comparator signals, preserve full item components (enchantments, trims, custom names, damage)
//!   across place/break/pickup, and right-click equip onto an empty chest slot.
//! - Dedicated keybindings (`G` engine, `H` hover), movement input sync, thruster particles,
//!   elytra boost, fall-damage reset, item air bar, worn 3D back layer, and client HUD gauge.

mod create_kinetics;
mod engine;
mod placement;
mod saved;

use engine::{
    JetpackRegistry, PlayerJetpackControls, comparator_signal, fill_tick, format_air_time,
    is_jetpack_item, item_bar_width, max_air, reset_inputs_on_unequip, warnings,
};
use mod_api::{
    self, AnalogOutputEvent, BlockDropsEvent, BlockEntityDrawContext, BlockEntityPart,
    BlockEntityTickEvent, BlockPart, BlockUpdateFlags, BreakBlockEvent, ClientHost,
    ClientTickPostEvent, CloneItemStackEvent, Compound, Direction, DrawContext, EntityRenderLayer,
    EntityRenderState, EquipmentSlot, Flow, FrameModel, GuiLayerPlacement, HasAnalogOutputEvent,
    Hooks, Host, HostBlockStates, HostSide, Identifier, InteractionResult, ItemBarEvent,
    ItemDisplayContext, ItemKey, ItemPart, ItemStack, KeyConflictContext, KeyRegistration,
    LayerTarget, LevelHost, LevelRandomHost, MovementInputUpdateEvent, NeighbourUpdate,
    OnBlockPlacedByEvent, PackPosition, PackRegistration, PackSource, PackType, ParticleKey,
    ParticleOptions, PayloadId, PlayerLoggedInEvent,
    PlayerModel, PlayerTickPostEvent, RegisterEntityLayersEvent, RegisterGuiLayersEvent, Registrar,
    RegistrationContext, RightClickItemEvent, ServerHost, ServerStoppedEvent, SoundSource,
    StockLayerDraw, Tag, Text, ToClient, ToServer, UseWithoutItemEvent, Wire,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

const MOD_ID: &str = "create_jetpack";
const KEY_ENGINE: &str = "toggle_engine";
const KEY_HOVER: &str = "toggle_hover";
const AIR_KEY: &str = "Air";
/// The worn jetpack's air, under Create's own key (`AllDataComponents.BACKTANK_AIR`) so that
/// Create's diving helmet, extendo grip and other `#create:pressurized_air_sources` users draw
/// from it: `BacktankUtil` reads the stack's `create:backtank_air`.
const ITEM_AIR_KEY: &str = "create:backtank_air";
const CAP_KEY: &str = "CapacityEnchantment";
const TIMER_KEY: &str = "Timer";
const COMP_KEY: &str = "ItemComponents";
const DMG_KEY: &str = "ItemDamage";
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

#[derive(Clone)]
struct SavedJetpackBlock {
    air: i32,
    components: Option<Compound>,
    damage: Option<u32>,
}

static TO_SERVER: OnceLock<ToServer<ClientToServer>> = OnceLock::new();
static TO_CLIENT: OnceLock<ToClient<ServerToClient>> = OnceLock::new();
static PARTICLE_FLAME: OnceLock<ParticleKey> = OnceLock::new();
static PARTICLE_SMOKE: OnceLock<ParticleKey> = OnceLock::new();
static WORN_ITEMS: OnceLock<[ItemKey; 2]> = OnceLock::new();

thread_local! {
    static JETPACKS: RefCell<JetpackRegistry> = RefCell::new(JetpackRegistry::default());
    /// Client mirror of local player's toggles + last sampled movement input.
    static CLIENT_STATE: RefCell<PlayerJetpackControls> = RefCell::new(PlayerJetpackControls::default());
    static LAST_SENT_INPUT: Cell<(bool, bool, bool, i8, i8)> = const { Cell::new((false, false, false, 0, 0)) };
    /// Saved jetpack BE data captured during `break_block` for `block_drops`.
    static BREAKING: RefCell<HashMap<(String, [i32; 3]), SavedJetpackBlock>> = RefCell::new(HashMap::new());
}

fn stack_air(stack: &ItemStack) -> i32 {
    let data = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()));
    match data {
        Some(Tag::Compound(c)) => match c.get(&ITEM_AIR_KEY.into()) {
            Some(Tag::Int(v)) => (*v).max(0),
            // Jetpacks from before the shared key kept it as `Air`.
            None => match c.get(&AIR_KEY.into()) {
                Some(Tag::Int(v)) => (*v).max(0),
                _ => 0,
            },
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
    custom.insert(ITEM_AIR_KEY.into(), Tag::Int(air.max(0)));
    custom.remove(&AIR_KEY.into());
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = stack.apply_components(&patch);
}

fn saved_block_from_nbt(nbt: &Compound) -> SavedJetpackBlock {
    let air = match nbt.get(&AIR_KEY.into()) {
        Some(Tag::Int(v)) => (*v).max(0),
        _ => 0,
    };
    let components = match nbt.get(&COMP_KEY.into()) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    };
    let damage = match nbt.get(&DMG_KEY.into()) {
        Some(Tag::Int(d)) if *d >= 0 => Some(*d as u32),
        _ => None,
    };
    SavedJetpackBlock {
        air,
        components,
        damage,
    }
}

fn apply_saved_block_to_stack(stack: &mut ItemStack, saved: &SavedJetpackBlock) {
    if let Some(ref comps) = saved.components {
        let _ = stack.apply_components(comps);
    }
    if let Some(dmg) = saved.damage {
        stack.set_damage(dmg);
    }
    set_stack_air(stack, saved.air);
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

fn sync_to_client(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    st: PlayerJetpackControls,
) {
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

/// `BacktankUtil.sendWarning`: a sound and a subtitle when the tank is down to a tenth or empty.
fn warn_air(host: &mut dyn ServerHost, player: mod_api::PlayerRef, warns: &[engine::Warning]) {
    if warns.is_empty() {
        return;
    }
    let Some(name) = player.name(&*host).map(str::to_owned) else {
        return;
    };
    for w in warns {
        if let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host)) {
            level.play_sound(
                host,
                "minecraft:block.note_block.bass",
                at,
                SoundSource::Players,
                1.0,
                0.625,
                None,
            );
        }
        let color = if *w == engine::Warning::Depleted {
            "red"
        } else {
            "gold"
        };
        let commands = host.commands();
        commands.run_command(&format!("title {name} times 10 40 10"));
        commands.run_command(&format!(
            "title {name} subtitle {{\"text\":\"\u{26A0} \",\"color\":\"{color}\",\"extra\":[{{\"translate\":\"{}\",\"color\":\"gray\"}}]}}",
            w.key()
        ));
        commands.run_command(&format!("title {name} title \"\""));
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
            let mut data = Compound::from([
                (AIR_KEY.into(), Tag::Int(air)),
                (CAP_KEY.into(), Tag::Int(cap)),
            ]);
            if let Some(comps) = event.stack.components()
                && !comps.as_nbt().is_empty()
            {
                data.insert(COMP_KEY.into(), Tag::Compound(comps.as_nbt().clone()));
            }
            if let Some(dmg) = event.stack.damage_component() {
                data.insert(DMG_KEY.into(), Tag::Int(dmg as i32));
            }
            let _ = be.merge_data(host, data);
        }
    }

    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let air = stack_air(event.stack);
        let max = max_air(stack_capacity_level(event.stack));
        *event.bar = Some((item_bar_width(air, max), 0xEFEFEF));
    }
}

#[mod_api::sunrise_part]
impl BlockPart for JetpackPart {
    /// Right-clicking a placed jetpack with empty hands and empty chest slot equips it directly
    /// with its stored air and components (1:1 with Create's `BacktankBlock.useItemOn`).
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
        let saved_block = host
            .block_entity(level, click.pos)
            .and_then(|be| be.data(&*host))
            .map(|nbt| saved_block_from_nbt(&nbt))
            .unwrap_or(SavedJetpackBlock {
                air: 0,
                components: None,
                damage: None,
            });
        let item_key = host.item_key(&Identifier::parse(&block_id).ok()?)?;
        let mut stack = ItemStack::new(item_key, 1)?;
        apply_saved_block_to_stack(&mut stack, &saved_block);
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

    fn clone_item_stack(
        &self,
        host: &dyn Host,
        event: &mut CloneItemStackEvent<'_>,
    ) -> Option<ItemStack> {
        if !event.include_data {
            return None;
        }
        let block_id = event.state.block().id(host)?;
        let item_key = host.item_key(&Identifier::parse(block_id).ok()?)?;
        let level = host.level(event.dimension.key().id())?;
        let be = host.block_entity(level, [event.pos.x, event.pos.y, event.pos.z])?;
        let nbt = be.data(host)?;
        let saved_block = saved_block_from_nbt(&nbt);
        let mut stack = ItemStack::new(item_key, 1)?;
        apply_saved_block_to_stack(&mut stack, &saved_block);
        Some(stack)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(be) = level.block_entity(pos) else {
            return;
        };
        let Some(nbt) = level.block_entity_data(be) else {
            return;
        };
        let air = match nbt.get(&AIR_KEY.into()) {
            Some(Tag::Int(a)) => *a,
            _ => 0,
        };
        let cap = match nbt.get(&CAP_KEY.into()) {
            Some(Tag::Int(c)) => *c,
            _ => 0,
        };
        event.output = comparator_signal(air, max_air(cap));
    }
}

/// The backtank shaft input partial the placed jetpack draws on top: upstream's visual picks
/// the netherite backtank shaft for the netherite jetpack block, the copper one otherwise.
fn backtank_shaft_partial(block: &str) -> &'static str {
    if block == JETPACKS_BLOCKS[1] {
        "part_netherite_backtank_shaft"
    } else {
        "part_copper_backtank_shaft"
    }
}

/// The spin axis and pivot of a backtank's cogs as `BacktankRenderer` draws them: the model
/// faces north with its axle at x/z 11/16 and y 6.5/16, quarter-turned clockwise (seen from
/// above) to the block's facing.
fn backtank_cog_pose(facing: Direction) -> ([f32; 3], [f32; 3]) {
    let turns = match facing {
        Direction::East => 1,
        Direction::South => 2,
        Direction::West => 3,
        _ => 0,
    };
    let turn = |v: [f32; 2]| (0..turns).fold(v, |[x, z], _| [-z, x]);
    let [ax, az] = turn([1.0, 0.0]);
    let [px, pz] = turn([0.0, 11.0 / 16.0 - 0.5]);
    ([ax, 0.0, az], [px + 0.5, 6.5 / 16.0, pz + 0.5])
}

/// The cogs blockstate on a backtank's back, turned to the block's `facing`.
fn backtank_cogs_state(facing: Direction) -> String {
    format!(
        "create:part_copper_backtank_cogs[facing={}]",
        create_kinetics::direction_name(facing)
    )
}

#[mod_api::sunrise_part]
impl BlockEntityPart for JetpackPart {
    /// `BacktankRenderer`: the shaft input on top turns at the block's speed (the registered
    /// `half(Up)` kinetic part), and the cogs on the back at a quarter of it, turned to the
    /// block's facing.
    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let pos = event.pos;
        let facing = create_kinetics::state_facing(host, event.state).unwrap_or(Direction::North);
        let rpm = create_kinetics::client_rpm(host, pos);
        let draw = &mut *event.draw;
        let mut drew = create_kinetics::draw_create_partial(
            host,
            draw,
            pos,
            backtank_shaft_partial(event.block),
            Direction::Up,
            create_kinetics::TurnAxis::Y,
            false,
            rpm,
        );
        let (axis, pivot) = backtank_cog_pose(facing);
        draw.spin(axis, pivot, rpm / 4.0, 0.0);
        drew |= create_kinetics::draw_state(host, draw, &backtank_cogs_state(facing), pos);
        draw.still();
        if drew {
            create_kinetics::keep_unless_flashing(draw, pos);
        }
    }

    /// `BacktankBlockEntity.tick`: a turning, dry jetpack takes in air, a little at a time.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, state, air, cap, timer)) = event.subject.with_view(|v| {
            let nbt = v.nbt();
            let int = |key: &str| match nbt.get(&key.into()) {
                Some(Tag::Int(a)) => *a,
                _ => 0,
            };
            (
                v.position(),
                v.level(),
                v.state(),
                int(AIR_KEY),
                int(CAP_KEY),
                int(TIMER_KEY),
            )
        }) else {
            return;
        };
        let waterlogged = {
            let host = event.subject.host();
            let facts = host.block_states();
            state.property(&facts, "waterlogged").ok().flatten() == Some("true")
        };
        if waterlogged || (timer <= 0 && air >= max_air(cap)) {
            return;
        }
        let rpm = {
            let host = event.subject.host();
            create_kinetics::own_or_adjacent_rpm(&*host, level, pos)
        };
        let Some((next_air, next_timer)) = fill_tick(air, timer, cap, rpm, false) else {
            return;
        };
        event.subject.with_view(|mut v| {
            if next_air != air {
                v.set_nbt(AIR_KEY.into(), Some(Tag::Int(next_air)));
            }
            v.set_nbt(TIMER_KEY.into(), Some(Tag::Int(next_timer)));
        });
        if comparator_signal(next_air, max_air(cap)) != comparator_signal(air, max_air(cap)) {
            let host = event.subject.host();
            let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
        }
    }
}

struct JetpackPlayerLayer;

impl EntityRenderLayer for JetpackPlayerLayer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        model: Option<&dyn FrameModel>,
        draw: &mut dyn BlockEntityDrawContext,
        _stock: &mut dyn StockLayerDraw,
    ) -> Result<(), String> {
        let Some(chest) = entity.chest_equipment() else {
            return Ok(());
        };
        let Some(items) = WORN_ITEMS.get() else {
            return Ok(());
        };
        if chest.item() != items[0] && chest.item() != items[1] {
            return Ok(());
        }
        let body = model.and_then(|m| m.part("body"));
        if let Some(b) = body
            && !b.visible
        {
            return Ok(());
        }
        draw.push();
        draw.translate([0.0, 1.05, -0.22]);
        if let Some(b) = body
            && b.local_pose[3] != 0.0
        {
            draw.rotate_about(
                [1.0, 0.0, 0.0],
                -b.local_pose[3].to_degrees(),
                [0.0, 0.45, 0.22],
            );
        }
        draw.scale([0.75, 0.75, 0.75]);
        let _ = draw.item(chest, ItemDisplayContext::None, None, 0);
        draw.pop();
        Ok(())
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

    let font = Identifier::parse_namespaced("minecraft:default").expect("vanilla font");
    let air_text = Text::translate(
        "create_jetpack.sunrise.hud.air",
        vec![Text::literal(format_air_time(air))],
    );
    let _ = draw.text_with_font(&font, &air_text, [x + 4.0, y + 4.0], 0xFFFF_FFFF, true);
    let eng_col = if eng { 0xFF55_FF55 } else { 0xFFFF_5555 };
    let hvr_col = if hvr { 0xFF55_FFFF } else { 0xFF88_8888 };
    let _ = draw.text_with_font(
        &font,
        &Text::translate("create_jetpack.sunrise.hud.engine", Vec::new()),
        [x + 64.0, y + 4.0],
        eng_col,
        true,
    );
    let _ = draw.text_with_font(
        &font,
        &Text::translate("create_jetpack.sunrise.hud.hover", Vec::new()),
        [x + 88.0, y + 4.0],
        hvr_col,
        true,
    );
}

#[derive(Default)]
struct CreateJetpack;

#[mod_api::sunrise_mod]
impl Hooks for CreateJetpack {
    /// A hidden, always-active data pack adding the worn jetpacks to
    /// `#create:pressurized_air_sources`: a mod may not ship files in Create's namespace
    /// itself, and this is how the jar overrides of other ports reach another namespace.
    fn add_pack_finders(
        &self,
        _context: &mut dyn mod_api::PackDiscoveryContext,
        event: &mut mod_api::AddPackFindersEvent<'_>,
    ) {
        if event.packs.pack_type() != PackType::ServerData {
            return;
        }
        let Ok(location) =
            Identifier::parse("create_jetpack:data/create_jetpack/datapacks/jetpack_pressurized_air")
        else {
            return;
        };
        let mut pack = PackRegistration::new(
            location,
            PackType::ServerData,
            Text::literal("Jetpacks as Create pressurized air sources"),
        );
        pack.source = PackSource::BuiltIn;
        pack.always_active = true;
        pack.position = PackPosition::Top;
        pack.hidden = true;
        let _ = event.packs.add_pack_finders(pack);
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        saved::register(r, "create_jetpack:machines");
        let _ = PARTICLE_FLAME.set(r.particle_key("minecraft:flame"));
        let _ = PARTICLE_SMOKE.set(r.particle_key("minecraft:smoke"));
        let _ = WORN_ITEMS.set([
            r.item_key("create_jetpack:jetpack"),
            r.item_key("create_jetpack:netherite_jetpack"),
        ]);

        for block_id in JETPACKS_BLOCKS {
            let ik = r.item_key(block_id);
            r.item_part(ik, JetpackPart);
        }
        let be_type = r
            .block_entity_type("jetpack")
            .blocks(&JETPACKS_BLOCKS)
            .build();
        let _ = r.block_entity_part(&be_type, JetpackPart);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{KineticPart, register_part};
            for block_id in JETPACKS_BLOCKS {
                let _ = register_part(r, block_id, &be_type, |_| {
                    Some(KineticPart::half(Direction::Up).with_impact(4.0))
                });
            }
        }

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
                                Text::translate(
                                    if s.engine_on {
                                        "create_jetpack.sunrise.engine.on"
                                    } else {
                                        "create_jetpack.sunrise.engine.off"
                                    },
                                    Vec::new(),
                                ),
                            );
                        }
                        ClientToServer::ToggleHover => {
                            s.hover_on = !s.hover_on;
                            let _ = player.action_bar(
                                host,
                                Text::translate(
                                    if s.hover_on {
                                        "create_jetpack.sunrise.hover.on"
                                    } else {
                                        "create_jetpack.sunrise.hover.off"
                                    },
                                    Vec::new(),
                                ),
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
                if matches!(
                    msg,
                    ClientToServer::ToggleEngine | ClientToServer::ToggleHover
                ) {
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

    fn register_entity_layers(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterEntityLayersEvent<'_>,
    ) {
        let layer = Arc::new(JetpackPlayerLayer);
        let _ = event
            .layers
            .add(LayerTarget::Player(PlayerModel::Wide), layer.clone());
        let _ = event
            .layers
            .add(LayerTarget::Player(PlayerModel::Slim), layer);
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

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        let st = JETPACKS.with_borrow_mut(|r| *r.players.entry(event.player).or_default());
        if let Some(player) = host.player(event.player) {
            sync_to_client(host, player, st);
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
        JETPACKS.with_borrow_mut(JetpackRegistry::clear);
        BREAKING.with_borrow_mut(HashMap::clear);
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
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
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return Flow::Continue;
        };
        if let Some(nbt) = host
            .block_entity(level, event.pos)
            .and_then(|be| be.data(&*host))
        {
            let saved_block = saved_block_from_nbt(&nbt);
            if saved_block.air > 0
                || saved_block.components.is_some()
                || saved_block.damage.is_some()
            {
                BREAKING.with_borrow_mut(|b| b.insert((dim, event.pos), saved_block));
            }
        }
        Flow::Continue
    }

    fn block_drops(&self, host: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let Some(block_id) = host.state_block(event.state) else {
            return Flow::Continue;
        };
        if !is_jetpack_item(block_id) {
            return Flow::Continue;
        }
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(saved_block) = BREAKING.with_borrow_mut(|b| b.remove(&(dim, pos))) else {
            return Flow::Continue;
        };
        let Some(items) = WORN_ITEMS.get() else {
            return Flow::Continue;
        };
        let item_key = if block_id == "create_jetpack:netherite_jetpack" {
            items[1]
        } else {
            items[0]
        };
        let found = event
            .drops
            .iter()
            .position(|d| d.stack().map(|s| s.item()) == Some(item_key));
        if let Some(mut drop) = found.and_then(|i| event.drops.get_mut(i))
            && let Some(mut stack) = drop.stack().and_then(|s| s.project())
        {
            apply_saved_block_to_stack(&mut stack, &saved_block);
            let _ = drop.set_stack(stack);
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
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        // Normal right-click equips/swaps the jetpack into the chest armor slot via `equippable`.
        if !sneaking {
            return Flow::Continue;
        }
        let (key, st) = JETPACKS.with_borrow_mut(|reg| {
            let st = reg.players.entry(click.player).or_default();
            st.engine_on = !st.engine_on;
            let key = if st.engine_on {
                "create_jetpack.sunrise.engine.on"
            } else {
                "create_jetpack.sunrise.engine.off"
            };
            (key, *st)
        });
        sync_to_client(host, player, st);
        let _ = player.action_bar(host, Text::translate(key, Vec::new()));
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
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
        let living = host.living(player.entity());
        let chest = living
            .and_then(|l| l.with_equipment(&*host, EquipmentSlot::Chest, |s| s.project()))
            .flatten();
        let wearing = chest
            .as_ref()
            .and_then(|c| c.item().id(&*host))
            .is_some_and(is_jetpack_item);
        if !wearing {
            CLIENT_STATE.with_borrow_mut(reset_inputs_on_unequip);
            if LAST_SENT_INPUT.get() != (false, false, false, 0, 0) {
                LAST_SENT_INPUT.set((false, false, false, 0, 0));
                send_to_server(
                    host,
                    &ClientToServer::Input {
                        jump: false,
                        sneak: false,
                        sprint: false,
                        forward: 0,
                        strafe: 0,
                    },
                );
            }
            return;
        }
        let Some(chest) = chest else {
            return;
        };

        let input = CLIENT_STATE.with_borrow(|c| {
            (
                c.jump_held,
                c.sneak_held,
                c.sprint_held,
                c.forward,
                c.strafe,
            )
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
        let gliding = living.and_then(|l| l.is_gliding(&*host)) == Some(true);
        let vel = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
        let [yaw, pitch] = ent.rotation(&*host).unwrap_or([0.0, 0.0]);
        let air = stack_air(&chest);
        let max = max_air(stack_capacity_level(&chest));
        let step = CLIENT_STATE.with_borrow_mut(|c| {
            if gliding {
                c.step_elytra_boost(vel, yaw, pitch, air, max, creative)
            } else {
                c.step_flight(vel, yaw, on_ground, air, max, creative)
            }
        });
        if step.active {
            let _ = ent.set_delta_movement(host, step.velocity);
            if !gliding && step.velocity[1] > 0.0 {
                let _ = ent.set_on_ground(host, false);
            }
        }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        let uuid = player.uuid();
        let ent = player.entity();
        let Some(living) = host.living(ent) else {
            return;
        };
        let chest = living
            .with_equipment(&*host, EquipmentSlot::Chest, |s| s.project())
            .flatten();
        let Some(mut chest) = chest.filter(|c| c.item().id(&*host).is_some_and(is_jetpack_item))
        else {
            JETPACKS.with_borrow_mut(|r| {
                if let Some(st) = r.players.get_mut(&uuid) {
                    reset_inputs_on_unequip(st);
                }
            });
            return;
        };
        if player.abilities(&*host).is_some_and(|a| a.flying) {
            return;
        }
        let creative = player.is_creative(&*host) == Some(true);
        let on_ground = ent.on_ground(&*host) == Some(true);
        let gliding = living.is_gliding(&*host) == Some(true);
        let air = stack_air(&chest);
        let max = max_air(stack_capacity_level(&chest));
        let vel = ent.delta_movement(&*host).unwrap_or([0.0; 3]);
        let [yaw, pitch] = ent.rotation(&*host).unwrap_or([0.0, 0.0]);
        let step = JETPACKS.with_borrow_mut(|r| {
            let st = r.players.entry(uuid).or_default();
            if gliding {
                st.step_elytra_boost(vel, yaw, pitch, air, max, creative)
            } else {
                st.step_flight(vel, yaw, on_ground, air, max, creative)
            }
        });
        if step.active {
            let _ = ent.set_delta_movement(host, step.velocity);
            let _ = ent.sync_velocity(host);
            let _ = ent.reset_fall_distance(host);
            if step.air_cost > 0 {
                let left = (air - step.air_cost).max(0);
                set_stack_air(&mut chest, left);
                let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(chest));
                warn_air(host, player, &warnings(air, left, max));
            }
            if let Some(level) = ent.level(&*host)
                && let Some(pos) = ent.position(&*host)
            {
                let emit = [pos[0], pos[1] + 0.4, pos[2]];
                if let Some(&flame) = PARTICLE_FLAME.get() {
                    level.send_particles(
                        host,
                        &ParticleOptions::simple(flame),
                        None,
                        emit,
                        [0.15, 0.05, 0.15],
                        0.03,
                        2,
                    );
                }
                if let Some(&smoke) = PARTICLE_SMOKE.get() {
                    level.send_particles(
                        host,
                        &ParticleOptions::simple(smoke),
                        None,
                        emit,
                        [0.12, 0.04, 0.12],
                        0.02,
                        1,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    #[test]
    fn the_netherite_jetpack_draws_the_netherite_backtank_shaft() {
        assert_eq!(
            backtank_shaft_partial("create_jetpack:jetpack"),
            "part_copper_backtank_shaft"
        );
        assert_eq!(
            backtank_shaft_partial("create_jetpack:netherite_jetpack"),
            "part_netherite_backtank_shaft"
        );
    }

    #[test]
    fn backtank_cogs_quarter_turn_clockwise_from_north() {
        // North: axle along x at the back (z 11/16), as modelled.
        let (axis, pivot) = backtank_cog_pose(Direction::North);
        assert!(close(axis, [1.0, 0.0, 0.0]));
        assert!(close(pivot, [0.5, 0.40625, 0.6875]));
        // East: a quarter turn puts the axle along z and the cogs on the west side.
        let (axis, pivot) = backtank_cog_pose(Direction::East);
        assert!(close(axis, [0.0, 0.0, 1.0]));
        assert!(close(pivot, [0.3125, 0.40625, 0.5]));
        // South: half a turn, the cogs on the north side.
        let (axis, pivot) = backtank_cog_pose(Direction::South);
        assert!(close(axis, [-1.0, 0.0, 0.0]));
        assert!(close(pivot, [0.5, 0.40625, 0.3125]));
        // West: three quarters, the cogs on the east side.
        let (axis, pivot) = backtank_cog_pose(Direction::West);
        assert!(close(axis, [0.0, 0.0, -1.0]));
        assert!(close(pivot, [0.6875, 0.40625, 0.5]));
    }

    #[test]
    fn backtank_cogs_state_names_the_facing() {
        assert_eq!(
            backtank_cogs_state(Direction::North),
            "create:part_copper_backtank_cogs[facing=north]"
        );
        assert_eq!(
            backtank_cogs_state(Direction::West),
            "create:part_copper_backtank_cogs[facing=west]"
        );
    }

    /// `copy_components_mechanical_crafting`: the jetpack takes the backtank's
    /// own components (its `create:backtank_air` and enchantments, Capacity
    /// among them) through Create's `copy_from`. Create leaves a recipe out
    /// unless the symbol is one non-space character of `key`, in the pattern
    /// exactly once, and the result is one item (docs/addon-api.md section 13).
    #[test]
    fn the_mechanical_crafting_recipes_copy_the_backtank() {
        use mod_api::serde_json::{self, Value};
        for (json, backtank, result) in [
            (
                include_str!("../data/create_jetpack/recipe/jetpack.json"),
                "create:copper_backtank",
                "create_jetpack:jetpack",
            ),
            (
                include_str!("../data/create_jetpack/recipe/netherite_jetpack.json"),
                "create:netherite_backtank",
                "create_jetpack:netherite_jetpack",
            ),
        ] {
            let recipe: Value = serde_json::from_str(json).unwrap();
            assert_eq!(recipe["type"], "create:mechanical_crafting");
            let symbol = recipe["copy_from"].as_str().expect("copy_from");
            let mut chars = symbol.chars();
            let c = chars.next().unwrap();
            assert!(chars.next().is_none() && c != ' ', "{symbol:?}");
            assert_eq!(recipe["key"][symbol], backtank);
            let cells: usize = recipe["pattern"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row.as_str().unwrap().matches(c).count())
                .sum();
            assert_eq!(cells, 1, "{result}: the backtank's symbol must be in one cell");
            assert_eq!(recipe["result"]["id"], result);
            assert_eq!(recipe["result"]["count"], 1);
        }
        // What the copied air lands under is what the jetpack reads.
        assert_eq!(ITEM_AIR_KEY, "create:backtank_air");
    }
}
