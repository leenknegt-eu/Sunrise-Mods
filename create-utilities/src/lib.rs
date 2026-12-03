//! Create Utilities native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod held;
mod placement;
mod saved;
mod void_chest;

use engine::VoidNetwork;
use mod_api::{
    self, Flow, Hand, Hooks, HostSide, InteractionResult, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Text,
};
use std::cell::RefCell;

thread_local! {
    pub(crate) static VOID_NET: RefCell<VoidNetwork> = RefCell::new(VoidNetwork::default());
}

#[derive(Default)]
struct CreateUtilities;

#[mod_api::sunrise_mod]
impl Hooks for CreateUtilities {
    fn level_tick_pre(&self, host: mod_api::HostSide, event: &mut mod_api::LevelTickPreEvent) {
        if let HostSide::Server(host) = host
            && let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned)
        {
            void_chest::lend(host, event.level, &dim);
        }
    }

    fn level_tick_post(&self, host: mod_api::HostSide, event: &mut mod_api::LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            void_chest::take_back(host, event.level);
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut mod_api::ServerStartedEvent) {
        void_chest::open(host);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _: &mut mod_api::WorldSavedEvent) {
        void_chest::save(host);
    }

    /// A block gone takes its channel with it; the channel keeps its items.
    fn block_changed(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::BlockChangedEvent,
    ) {
        let old = level.state_block(event.old);
        if !old.is_some_and(|b| b.starts_with("createutilities:"))
            || old == level.state_block(event.new)
        {
            return;
        }
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        VOID_NET.with_borrow_mut(|n| n.block_channel.remove(&(dim.to_owned(), pos)));
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        void_chest::register(r);
    }

    fn server_stopped(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        void_chest::close(host);
        VOID_NET.with_borrow_mut(VoidNetwork::clear);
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
        if !block_id.starts_with("createutilities:void_") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));

        // 1. Wrench cycles frequency channel (0..=15) on any Void block.
        if held_id.as_deref() == Some("create:wrench") {
            let ch = VOID_NET.with_borrow_mut(|n| n.cycle_channel(&dim, click.pos));
            level.play_sound(
                host,
                "minecraft:block.end_portal_frame.fill",
                [
                    f64::from(click.pos[0]) + 0.5,
                    f64::from(click.pos[1]) + 0.5,
                    f64::from(click.pos[2]) + 0.5,
                ],
                SoundSource::Blocks,
                0.6,
                1.0 + (ch as f32) * 0.04,
                None,
            );
            let _ = player.tell(host, Text::literal(format!("Void Channel set to #{ch}")));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 2. A stack into the void chest's channel, or out of it with an empty hand.
        if block_id == void_chest::BLOCK {
            let channel = VOID_NET.with_borrow(|n| usize::from(n.channel_of(&dim, click.pos)));
            if void_chest::click(host, level, &dim, channel, player, click.hand) {
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

/// Each block's channel, into the void chests' file.
fn write_blocks(data: &mut mod_api::Compound) {
    VOID_NET.with_borrow(|n| {
        let blocks = n.block_channel.iter().map(|((dim, pos), channel)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Channel", mod_api::Tag::Int(i32::from(*channel)));
            c
        });
        saved::put(data, "Blocks", saved::list(blocks));
    });
}

fn read_blocks(data: &mod_api::Compound) {
    VOID_NET.with_borrow_mut(|n| {
        for c in saved::entries(data, "Blocks") {
            if let Some(place) = saved::place(c) {
                n.block_channel
                    .insert(place, saved::int(c, "Channel") as u8 % 16);
            }
        }
    });
}
