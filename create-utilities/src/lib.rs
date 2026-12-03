//! Create Utilities native mod for Sunrise, compatible with `create-sunrise`.

mod engine;

use engine::VoidNetwork;
use mod_api::{
    self, Flow, Hand, Hooks, HostSide, Identifier, InteractionResult, ItemStack,
    RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Text,
};
use std::cell::RefCell;

thread_local! {
    static VOID_NET: RefCell<VoidNetwork> = RefCell::new(VoidNetwork::default());
}

#[derive(Default)]
struct CreateUtilities;

#[mod_api::sunrise_mod]
impl Hooks for CreateUtilities {
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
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
        let block_id = state.block().id(&*host).map(str::to_owned).unwrap_or_default();
        if !block_id.starts_with("createutilities:void_") {
            return Flow::Continue;
        }
        let held_id = click.stack.and_then(|s| s.item().id(&*host).map(str::to_owned));

        // 1. Wrench cycles frequency channel (0..=15) on any Void block.
        if held_id.as_deref() == Some("create:wrench") {
            let ch = VOID_NET.with_borrow_mut(|n| n.cycle_channel(&dim, click.pos));
            level.play_sound(
                host,
                "minecraft:block.end_portal_frame.fill",
                [f64::from(click.pos[0]) + 0.5, f64::from(click.pos[1]) + 0.5, f64::from(click.pos[2]) + 0.5],
                SoundSource::Blocks,
                0.6,
                1.0 + (ch as f32) * 0.04,
                None,
            );
            let _ = player.tell(host, Text::literal(format!("Void Channel set to #{ch}")));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 2. Void Chest cross-dimensional item deposit / withdrawal on shared channel.
        if block_id == "createutilities:void_chest" {
            let ch = VOID_NET.with_borrow(|n| n.channel_of(&dim, click.pos));
            if let Some(ref item_id) = held_id {
                VOID_NET.with_borrow_mut(|n| n.store_item(ch, item_id, 1));
                let _ = player.tell(host, Text::literal(format!("Stored {item_id} in Void Channel #{ch}")));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            } else if let Some((out_id, count)) = VOID_NET.with_borrow_mut(|n| n.take_item(ch)) {
                if let Some(stack) = make_stack(host, &out_id, count) {
                    let _ = player.give_stack(host, stack);
                }
                let _ = player.tell(host, Text::literal(format!("Retrieved {count}x {out_id} from Void Channel #{ch}")));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}
