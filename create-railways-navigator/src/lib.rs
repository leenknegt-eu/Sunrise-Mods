//! Create Railways Navigator for Sunrise, beside `create-sunrise`.
//!
//! `engine` holds the timetable, delay prediction, layouts, and route tracking with no game types.
//! `dispatch` decides the two schedule conditions, with no game types either. `railway` reads
//! Create's live trains and stations (`create::api::trains`) and keeps the saved routes and station
//! tags, `displays` is the boards and the station clock, `anchor` is the penalty anchor, and
//! `navigator` is the item, lectern, screens, route HUD, and notifications. `wrench` picks blocks up.

mod anchor;
mod dispatch;
mod displays;
mod engine;
mod held;
mod navigator;
mod old_blocks;
mod railway;
mod saved;
mod wrench;

use mod_api::{
    BlockChangedEvent, ChunkLoadEvent, ClientHost, Flow, Hooks, HostSide, LevelHost, LevelLoadEvent,
    LevelTickPostEvent, Registrar, RegistrationContext, RenderGuiPostEvent, RightClickBlockEvent,
    ScreenInitPostEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
    ServerHost, ServerStoppedEvent, WorldSavedEvent,
};

#[derive(Default)]
struct RailwaysNavigator;

#[mod_api::sunrise_mod]
impl Hooks for RailwaysNavigator {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        railway::register(r);
        displays::register(r);
        anchor::register(r);
        navigator::register(r);
    }

    fn level_load(&self, host: &mut dyn ServerHost, event: &mut LevelLoadEvent<'_>) {
        railway::open_saved(host, event.dimension);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        railway::save_persisted(host);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        railway::forget();
        navigator::forget();
        old_blocks::forget();
    }

    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        old_blocks::chunk_loaded(event);
    }

    fn block_changed(&self, host: &dyn LevelHost, event: &mut BlockChangedEvent) {
        displays::block_changed(host, event);
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        wrench::right_click_block(host, event)
    }

    /// Create ticks the whole railway with the overworld.
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        displays::sync_borders(host, event.level, &dim);
        for chunk in old_blocks::loaded(&dim) {
            anchor::upgrade_chunk(host, event.level, chunk);
        }
        if dim != "minecraft:overworld" {
            return;
        }
        let now = event.level.game_time(&*host).unwrap_or(0);
        railway::tick(now);
        if now % railway::REFRESH_TICKS == 0 {
            railway::refresh(&*host, now);
            navigator::tick_tracking(host, event.level, now);
        }
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        navigator::screen_init(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        navigator::screen_render(host, event);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        navigator::screen_mouse_pressed(host, event)
    }

    fn screen_mouse_scrolled_pre(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        navigator::screen_scrolled(event)
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        navigator::render_hud(host, event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ModEntry;
    use mod_api::testing::with_mods;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new(
            "createrailwaysnavigator",
            Box::new(RailwaysNavigator),
        )]
    }

    /// The game refuses to start over a part attached to one block twice.
    #[test]
    fn the_registration_is_not_refused() {
        with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
