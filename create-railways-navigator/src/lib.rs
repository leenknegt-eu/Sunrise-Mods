//! Create Railways Navigator for Sunrise, beside `create-sunrise`.
//!
//! `engine` holds the timetable and the connection search with no game types. `railway` reads the
//! trains and stations Create saves with the world, `displays` is the boards and the station
//! clock, and `navigator` the item, its lectern and the screens.

mod displays;
mod engine;
mod navigator;
mod railway;

use mod_api::{
    ClientHost, Hooks, HostSide, LevelTickPostEvent, Registrar, RegistrationContext,
    ScreenInitPostEvent, ScreenRenderPostEvent, ServerHost, ServerStoppedEvent,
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

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        railway::forget();
    }

    /// Create keeps the whole railway with the overworld.
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        if event.level.dimension().id(&*host) != Some("minecraft:overworld") {
            return;
        }
        let now = event.level.game_time(&*host).unwrap_or(0);
        if now % railway::REFRESH_TICKS == 0 {
            railway::refresh(host, now);
        }
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        navigator::screen_init(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        navigator::screen_render(host, event);
    }
}
