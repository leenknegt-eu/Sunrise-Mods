//! Create: Dragons Plus native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod fan;
mod fan_recipes;
mod held;

use engine::{
    CDP_RECIPE_TYPES, cauldron_drain_step, cauldron_fill_step, facing_offset, rotate_horizontal,
};
use mod_api::{
    self, BlockKey, BlockPart, BlockState, BlockUpdateFlags, Direction, FLUIDS, Flow, FluidKey,
    Hand, Hooks, HostBlockStates, HostSide, Identifier, InteractionResult, ItemStack, LevelSide,
    ModFluidTanks, PlacementSource, RegisterCauldronFluidContentEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, ServerHost, SoundSource, StateForPlacementEvent,
    Text, fluid_util, resource_util,
};
use std::sync::OnceLock;

const FLUID_BLOCKS: [(&str, i32); 3] = [
    ("create_dragons_plus:fluid_hatch", 4_000),
    ("create_dragons_plus:fragile_fluid_tank", 8_000),
    ("create_dragons_plus:levitite_fragile_fluid_tank", 8_000),
];

const FLUID_HATCH_ID: &str = "create_dragons_plus:fluid_hatch";
const CAULDRON_ID: &str = "create_dragons_plus:dragon_breath_cauldron";
const DRAGON_BREATH_FLUID: &str = "create_dragons_plus:dragon_breath";

static WATER: OnceLock<FluidKey> = OnceLock::new();
static CAULDRON_BLOCK: OnceLock<BlockKey> = OnceLock::new();
static DRAGON_BREATH_KEY: OnceLock<FluidKey> = OnceLock::new();

struct FluidHatchPart;

#[mod_api::sunrise_part]
impl BlockPart for FluidHatchPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let facing = match event.context.face {
            Direction::North => "south",
            Direction::South => "north",
            Direction::West => "east",
            Direction::East => "west",
            Direction::Up | Direction::Down => match event.context.source {
                PlacementSource::Player { yaw, .. } => horizontal_from_yaw(yaw),
                PlacementSource::Directional { direction } => match direction {
                    Direction::North => "north",
                    Direction::South => "south",
                    Direction::West => "west",
                    Direction::East => "east",
                    _ => "north",
                },
                _ => "north",
            },
        };
        let mut placed = level.state_with_property(event.state, "facing", facing)?;
        let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
        if let Some(logged) = level.state_with_property(placed, "waterlogged", &water.to_string())
        {
            placed = logged;
        }
        Some(Some(placed))
    }
}

#[mod_api::sunrise_part]
impl mod_api::BlockEntityPart for FluidHatchPart {
    fn block_entity_tick(&self, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let Some((pos, level, state)) = event
            .subject
            .with_view(|v| (v.position(), v.level(), v.state()))
        else {
            return;
        };
        let host = event.subject.host();
        if state.block().id(&*host) != Some(FLUID_HATCH_ID) {
            return;
        }
        let Some((target_pos, target_side)) = hatch_target(&*host, pos, state) else {
            return;
        };
        let Some(hatch) = level.capability(host, &FLUIDS, pos, None) else {
            return;
        };
        if hatch.amount(host, 0) == 0 {
            return;
        }
        let target = level
            .capability(host, &FLUIDS, target_pos, Some(target_side))
            .or_else(|| level.capability(host, &FLUIDS, target_pos, None));
        let Some(target) = target else {
            return;
        };
        let _ = resource_util::move_resources(host, &hatch, &target, |_| true, 1_000, None);
    }
}

#[derive(Default)]
struct DragonsPlus;

#[mod_api::sunrise_mod]
impl Hooks for DragonsPlus {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        #[cfg(not(test))]
        fan::register(r);
        let _ = WATER.set(r.fluid_key("minecraft:water"));
        let _ = CAULDRON_BLOCK.set(r.block_key(CAULDRON_ID));
        let _ = DRAGON_BREATH_KEY.set(r.fluid_key(DRAGON_BREATH_FLUID));

        for id in CDP_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        let ids: Vec<&str> = FLUID_BLOCKS.iter().map(|(id, _)| *id).collect();
        for &(id, cap) in &FLUID_BLOCKS {
            let key = r.block_key(id);
            let mut ft = ModFluidTanks::default();
            ft.tanks = vec![cap];
            ft.faces = std::array::from_fn(|_| vec![0]);
            ft.inputs = vec![0];
            ft.outputs = vec![0];
            r.block_fluids(&key, ft);
        }
        let be_type = r.block_entity_type("dragon_fluid_tank").blocks(&ids).build();
        let _ = r.block_entity_part(&be_type, FluidHatchPart);
    }

    /// `CDPBlocks`' tag datagen: dragon heads join `create:fan_transparent`, so air passes them.
    fn data_pack_files(&self, _: &mut dyn ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        fan_recipes::contribute_transparency(event.files, &["minecraft:dragon_head", "minecraft:dragon_wall_head"]);
    }

    fn tags_updated(&self, cx: &dyn mod_api::ReloadContext, event: &mut mod_api::TagsUpdatedEvent) {
        if matches!(event.cause, mod_api::TagsUpdateCause::ServerDataLoad { .. }) {
            fan_recipes::load(cx, &CDP_RECIPE_TYPES);
        }
    }

    fn register_cauldron_fluid_content(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterCauldronFluidContentEvent<'_>,
    ) {
        if let (Some(&block), Some(&fluid)) = (CAULDRON_BLOCK.get(), DRAGON_BREATH_KEY.get()) {
            event.contents.register(block, fluid, 1_000, Some("level"));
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
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Vanilla cauldron -> Dragon Breath Cauldron with dragon_breath bottle or bucket.
        if block_id == "minecraft:cauldron" {
            let target_level = match held_id.as_deref() {
                Some("minecraft:dragon_breath") => Some(("1", "minecraft:item.bottle.empty")),
                Some("create_dragons_plus:dragon_breath_bucket") => {
                    Some(("4", "minecraft:item.bucket.empty"))
                }
                _ => None,
            };
            if let Some((lvl, sound)) = target_level
                && let Some(item_id) = held_id.as_deref()
                && let Some(key) = host.block_key(CAULDRON_ID)
            {
                let next_state = {
                    let facts = host.block_states();
                    facts
                        .states_of(key)
                        .and_then(|r| r.iter().next())
                        .and_then(|s| s.with(&facts, "level", lvl).ok())
                };
                if let Some(next_state) = next_state
                    && held::empty_one(host, player, click.hand, item_id)
                {
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    level.play_sound(
                        host,
                        sound,
                        center(click.pos),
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

        // 2. Dragon Breath Cauldron filling (dragon_breath) / bottling (glass_bottle) / bucketing.
        if block_id == CAULDRON_ID {
            let cur_level = {
                let facts = host.block_states();
                state
                    .property(&facts, "level")
                    .ok()
                    .flatten()
                    .unwrap_or("1")
                    .to_owned()
            };
            if held_id.as_deref() == Some("minecraft:glass_bottle") {
                if let Some(step) = cauldron_drain_step(&cur_level) {
                    let next_state = match step {
                        Some(n) => {
                            let facts = host.block_states();
                            state.with(&facts, "level", n).ok()
                        }
                        None => host.block_state_id("minecraft:cauldron"),
                    };
                    if let Some(next_state) = next_state
                        && held::use_one(host, player, click.hand)
                    {
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        if let Some(stack) = make_stack(host, "minecraft:dragon_breath", 1) {
                            let _ = player.give_stack(host, stack);
                        }
                        level.play_sound(
                            host,
                            "minecraft:item.bottle.fill_dragonbreath",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.8,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else if held_id.as_deref() == Some("minecraft:dragon_breath") {
                if let Some(next_lvl) = cauldron_fill_step(&cur_level) {
                    let next_state = {
                        let facts = host.block_states();
                        state.with(&facts, "level", next_lvl).ok()
                    };
                    if let Some(next_state) = next_state
                        && held::empty_one(host, player, click.hand, "minecraft:dragon_breath")
                    {
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        level.play_sound(
                            host,
                            "minecraft:item.bottle.empty",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.8,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else if held_id.as_deref() == Some("minecraft:bucket") && cur_level == "4" {
                if let Some(cauldron_state) = host.block_state_id("minecraft:cauldron")
                    && let Some(bucket) =
                        make_stack(host, "create_dragons_plus:dragon_breath_bucket", 1)
                    && held::use_one(host, player, click.hand)
                {
                    let _ = level.set_block(host, click.pos, cauldron_state, flags);
                    let _ = player.give_stack(host, bucket);
                    level.play_sound(
                        host,
                        "minecraft:item.bucket.fill",
                        center(click.pos),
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

        // 3. Fluid container fill/drain & bare-hand inspection via Sunrise `FLUIDS` capability.
        if FLUID_BLOCKS.iter().any(|(id, _)| *id == block_id)
            && held_id.as_deref() != Some("create:wrench")
        {
            let side = Direction::ALL
                .into_iter()
                .find(|d| d.normal() == click.hit.face);
            if held_id.is_some() {
                if fluid_util::interact_with_fluid_handler(
                    host, player, click.hand, level, click.pos, side,
                ) {
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                if block_id == FLUID_HATCH_ID
                    && let Some((target_pos, target_side)) =
                        hatch_target(&*host, click.pos, state)
                    && let Some(target_handler) = level
                        .capability(host, &FLUIDS, target_pos, Some(target_side))
                        .or_else(|| level.capability(host, &FLUIDS, target_pos, None))
                    && fluid_util::interact_with_handler(
                        host,
                        player,
                        click.hand,
                        Some(click.pos),
                        &target_handler,
                    )
                {
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if let Some(handler) = level
                .capability(host, &FLUIDS, click.pos, side)
                .or_else(|| level.capability(host, &FLUIDS, click.pos, None))
            {
                let (mut cur_f, mut cur_amt, mut cap_mb) = read_tank_status(host, &handler);
                if cur_amt == 0
                    && block_id == FLUID_HATCH_ID
                    && let Some((target_pos, target_side)) =
                        hatch_target(&*host, click.pos, state)
                    && let Some(target_handler) = level
                        .capability(host, &FLUIDS, target_pos, Some(target_side))
                        .or_else(|| level.capability(host, &FLUIDS, target_pos, None))
                {
                    (cur_f, cur_amt, cap_mb) = read_tank_status(host, &target_handler);
                }
                let fluid_text = match cur_f {
                    Some(id) => Text::literal(id),
                    None => Text::translate("create_dragons_plus.sunrise.tank_empty", Vec::new()),
                };
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "create_dragons_plus.sunrise.tank_status",
                        vec![
                            fluid_text,
                            Text::literal(cur_amt.to_string()),
                            Text::literal(cap_mb.to_string()),
                        ],
                    ),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 4. Wrench rotation on Fluid Hatch.
        if block_id == FLUID_HATCH_ID && held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .and_then(|f| state.with(&facts, "facing", rotate_horizontal(f)).ok())
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

fn horizontal_from_yaw(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize]
}

fn hatch_target(
    host: &dyn mod_api::Host,
    pos: [i32; 3],
    state: BlockState,
) -> Option<([i32; 3], Direction)> {
    let facing = {
        let facts = host.block_states();
        state.property(&facts, "facing").ok().flatten()?.to_owned()
    };
    let off = facing_offset(&facing)?;
    let target_pos = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
    let side = match facing.as_str() {
        "north" => Direction::South,
        "south" => Direction::North,
        "east" => Direction::West,
        "west" => Direction::East,
        _ => return None,
    };
    Some((target_pos, side))
}

fn read_tank_status(
    host: &mut dyn ServerHost,
    handler: &mod_api::Capability<dyn mod_api::ResourceHandler<mod_api::FluidResource>>,
) -> (Option<String>, u32, u32) {
    let amt = handler.amount(host, 0);
    let cap = handler.capacity(host, 0, None);
    let fluid_id = (amt > 0)
        .then(|| {
            handler
                .resource(host, 0)
                .and_then(|res| res.fluid().key())
                .and_then(|key| key.id(&*host).map(str::to_owned))
        })
        .flatten();
    (fluid_id, amt, cap)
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
