//! Create: Dragons Plus native mod for Sunrise, compatible with `create-sunrise`.

mod coloring;
mod engine;
mod exchange;
mod fan;
mod fan_recipes;
mod filter;
mod hatch;
mod held;
mod polishing;
mod tank;

use engine::{
    CDP_RECIPE_TYPES, cauldron_drain_step, cauldron_fill_step, rotate_horizontal,
};
use mod_api::{
    self, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockKey,
    BlockPart, BlockUpdateFlags, ClientHost, Compound, Direction, FLUIDS, Flow, FluidKey, Hand,
    Hooks, HostBlockStates, HostSide, Identifier, InteractionResult, ItemStack, LevelRandomHost,
    LevelTickPreEvent, ModFluidTanks, PreRemoveSideEffectsEvent,
    RegisterCauldronFluidContentEvent, Registrar, RegistrationContext, RightClickBlockEvent,
    ServerHost, ServerStoppedEvent, SoundSource, Text, fluid_util,
};
use std::sync::OnceLock;

const FLUID_HATCH_ID: &str = hatch::HATCH;
const CAULDRON_ID: &str = "create_dragons_plus:dragon_breath_cauldron";
const DRAGON_BREATH_FLUID: &str = "create_dragons_plus:dragon_breath";

static WATER: OnceLock<FluidKey> = OnceLock::new();
static CAULDRON_BLOCK: OnceLock<BlockKey> = OnceLock::new();
static DRAGON_BREATH_KEY: OnceLock<FluidKey> = OnceLock::new();

#[cfg(not(test))]
pub fn is_wrench(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
pub fn is_wrench(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

struct FluidHatchEntityPart;

#[mod_api::sunrise_part]
impl BlockPart for FluidHatchEntityPart {}

#[mod_api::sunrise_part]
impl mod_api::BlockEntityPart for FluidHatchEntityPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, state)) = event
            .subject
            .with_view(|v| (v.position(), v.level(), v.state()))
        else {
            return;
        };
        let host = event.subject.host();
        let Some(block_id) = state.block().id(&*host).map(str::to_owned) else {
            return;
        };
        let nbt = host
            .block_entity(level, pos)
            .and_then(|e| e.data(&*host))
            .unwrap_or_default();
        if block_id == hatch::HATCH {
            hatch::settle(host, level, pos, state, &nbt);
        } else if tank::TANKS.contains(&block_id.as_str()) {
            tank::sync(host, level, pos, &nbt);
        }
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        if filter::saved(event.entity.nbt()).is_some() {
            filter::drop_filter(event);
        }
        tank::forget_pos([event.pos.x, event.pos.y, event.pos.z]);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let nbt = event.entity.nbt();
        let mut out = Compound::new();
        if let Some(val) = nbt.get(&filter::FILTER.into()) {
            out.insert(filter::FILTER.into(), val.clone());
        }
        if let Some(val) = nbt.get(&tank::FLUIDS.into()) {
            out.insert(tank::FLUIDS.into(), val.clone());
        }
        Some(out)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let id = event.state.block().id(host).unwrap_or_default();
        if id == hatch::HATCH {
            if let Some(facing) = hatch::facing(host, event.state) {
                filter::draw(host, event, &[filter::hatch_slot(facing)]);
            }
        } else if tank::TANKS.contains(&id) {
            tank::draw(host, event);
        }
    }
}

#[derive(Default)]
struct DragonsPlus;

#[mod_api::sunrise_mod]
impl Hooks for DragonsPlus {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        #[cfg(not(test))]
        fan::register(r);
        #[cfg(not(test))]
        tank::register_goggles();

        let water = r.fluid_key("minecraft:water");
        let _ = WATER.set(water);
        let _ = hatch::WATER.set(water);
        let _ = CAULDRON_BLOCK.set(r.block_key(CAULDRON_ID));
        let _ = DRAGON_BREATH_KEY.set(r.fluid_key(DRAGON_BREATH_FLUID));

        for id in CDP_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }

        let hatch_key = r.block_key(hatch::HATCH);
        let _ = r.block_part(hatch_key, hatch::HatchBlock);

        for id in tank::TANKS {
            let key = r.block_key(id);
            let _ = r.block_part(key, tank::TankBlock);
            let mut ft = ModFluidTanks::default();
            ft.tanks = vec![tank::CAPACITY as i32];
            ft.faces = std::array::from_fn(|_| vec![0]);
            ft.inputs = vec![0];
            ft.outputs = vec![0];
            r.block_fluids(&key, ft);
        }

        for colour in coloring::Colour::all() {
            let key = r.block_key(&colour.fluid());
            let _ = r.block_part(key, coloring::Liquid(Some(colour)));
        }
        let breath_key = r.block_key(DRAGON_BREATH_FLUID);
        let _ = r.block_part(breath_key, coloring::Liquid(None));

        let be_blocks = [hatch::HATCH, tank::TANKS[0], tank::TANKS[1]];
        let be_type = r.block_entity_type("dragon_fluid_tank").blocks(&be_blocks).build();
        let _ = r.block_entity_part(&be_type, FluidHatchEntityPart);
    }

    /// `CDPBlocks`' tag datagen: dragon heads join `create:fan_transparent`, so air passes them.
    fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        fan_recipes::contribute_transparency(event.files, &["minecraft:dragon_head", "minecraft:dragon_wall_head"]);
        let there = polishing::known().filter(|id| host.block_key(id).is_some());
        polishing::contribute(event.files, &there.map(str::to_owned).collect());
    }

    fn tags_updated(&self, cx: &dyn mod_api::ReloadContext, event: &mut mod_api::TagsUpdatedEvent) {
        if matches!(event.cause, mod_api::TagsUpdateCause::ServerDataLoad { .. }) {
            fan_recipes::load(cx, &CDP_RECIPE_TYPES);
            exchange::load(cx);
        }
    }

    fn level_tick_pre(&self, host: HostSide, event: &mut LevelTickPreEvent) {
        if let HostSide::Server(host) = host {
            #[cfg(not(test))]
            coloring::tick(host, event.level, fan::harm);
            #[cfg(test)]
            let _ = (host, event.level);
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        coloring::forget();
        tank::forget();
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

        // 3. Fluid container fill/drain & bare-hand inspection for Fragile Fluid Tanks.
        if tank::TANKS.contains(&block_id.as_str())
            && !click.stack.as_ref().is_some_and(|s| is_wrench(&*host, s))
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
            } else if let Some(handler) = level
                .capability(host, &FLUIDS, click.pos, side)
                .or_else(|| level.capability(host, &FLUIDS, click.pos, None))
            {
                let (cur_f, cur_amt, cap_mb) = read_tank_status(host, &handler);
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

        // 4. Fluid Hatch filter slot click and wrench rotation.
        if block_id == FLUID_HATCH_ID {
            let local = [
                click.hit.point[0] - f64::from(click.pos[0]),
                click.hit.point[1] - f64::from(click.pos[1]),
                click.hit.point[2] - f64::from(click.pos[2]),
            ];
            if !filter::keeps_filter(&*host, click.stack)
                && hatch::facing(&*host, state).is_some_and(|f| hatch::on_slot(f, local))
                && let Some(entity) = host.block_entity(level, click.pos)
                && filter::click(host, level, player, entity, click.hand, click.stack)
            {
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if click.stack.as_ref().is_some_and(|s| is_wrench(&*host, s)) {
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
        }

        Flow::Continue
    }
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

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_dragons_plus", Box::new(super::DragonsPlus))]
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
