//! Create Railways Navigator for Sunrise, beside `create-sunrise`.
//!
//! `engine` holds the timetable, delay prediction, layouts, and route tracking with no game types.
//! `railway` reads Create's live trains and stations (`create::api::trains`) and keeps the saved
//! routes and station tags, `displays` is the boards and the station clock, and `navigator` is the
//! item, lectern, screens, route HUD, and notifications.

mod displays;
mod engine;
mod held;
mod navigator;
mod railway;
mod saved;

use mod_api::{
    BlockChangedEvent, ClientHost, Flow, Hooks, HostSide, LevelHost, LevelLoadEvent,
    LevelTickPostEvent, Registrar, RegistrationContext, RenderGuiPostEvent, ScreenInitPostEvent,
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
    }

    fn block_changed(&self, host: &dyn LevelHost, event: &mut BlockChangedEvent) {
        displays::block_changed(host, event);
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
        if dim != "minecraft:overworld" {
            return;
        }
        let now = event.level.game_time(&*host).unwrap_or(0);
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
