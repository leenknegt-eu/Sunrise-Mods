//! Create: Design n' Decor native mod for Sunrise, compatible with `create-sunrise`.

mod belt_connector;
mod boiler;
mod create_kinetics;
mod engine;
mod held;
mod machines;
mod placement;
mod redstone;
mod text_plate;

use engine::{recolor_container, wrench_dndecor};
use mod_api::{
    self, BlockUpdateFlags, ClientHost, Flow, Hand, Hooks, Host, HostBlockStates, HostSide,
    InteractionResult, ItemStack, RightClickBlockEvent, ScreenInitPostEvent, ScreenRenderPostEvent,
    ServerHost, ServerStoppedEvent, SoundSource, TagsUpdatedEvent,
};

#[cfg(not(test))]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

#[derive(Default)]
struct DesignNDecor;

#[mod_api::sunrise_mod]
impl Hooks for DesignNDecor {
    fn standalone_models(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        crate::create_kinetics::register_models(event, machines::partial_models());
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        crate::create_kinetics::resolve_models(&*host, machines::partial_models());
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        machines::register(r);
        boiler::register(r);
        redstone::register(r);
        text_plate::register(r);
        belt_connector::register(r);
    }

    fn tags_updated(&self, _host: &dyn mod_api::ReloadContext, event: &mut TagsUpdatedEvent) {
        if event.cause.should_update_static_data() {
            machines::reset_recipe_cache();
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        machines::forget_world_state();
        machines::reset_recipe_cache();
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        text_plate::screen_init(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        text_plate::screen_render(host, event);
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
        if !block_id.starts_with("dndecor:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        if click.stack.is_some_and(|s| is_wrench(&*host, s)) {
            // Boilers grow and shrink with their structure blocks, and a smallest one that is
            // wrenched while sneaking is picked up.
            if boiler::handles(&block_id) {
                let Some(result) =
                    boiler::wrench(host, level, player, click.pos, state, sneaking, click.stack)
                else {
                    return Flow::Continue;
                };
                *event.cancellation_result = result;
                return Flow::Cancel;
            }
            // The cogwheels act as Create's and take Create's wrench rules.
            if crate::machines::acts_as_create(&block_id) {
                return Flow::Continue;
            }
            let next_state = {
                let facts = host.block_states();
                wrench_dndecor(&block_id, sneaking, |p| {
                    state.property(&facts, p).ok().flatten()
                })
                .and_then(|(prop, val)| state.with(&facts, prop, val).ok())
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // Storage containers: dye, sandpaper, water and sponges change the colour, used up by none.
        if !sneaking
            && let Some(ref item) = held_id
            && let Some(new_id) = recolor_container(&block_id, item)
            && let Some(key) = host.block_key(&new_id)
        {
            let next_state = {
                let facts = host.block_states();
                facts
                    .states_of(key)
                    .and_then(|r| r.iter().next())
                    .map(|mut s| {
                        for prop in ["axis", "large"] {
                            if let Ok(Some(v)) = state.property(&facts, prop)
                                && let Ok(u) = s.with(&facts, prop, v)
                            {
                                s = u;
                            }
                        }
                        s
                    })
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                let sound = if item.ends_with("_dye") {
                    "minecraft:item.dye.use"
                } else if item == "create:sand_paper" {
                    "create:sanding_short"
                } else {
                    "minecraft:entity.axolotl.splash"
                };
                level.play_sound(
                    host,
                    sound,
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    0.8,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("dndecor", Box::new(super::DesignNDecor))]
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
