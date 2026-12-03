//! Create Utilities native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod held;
mod placement;
mod saved;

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
    fn level_tick_post(&self, host: mod_api::HostSide, event: &mut mod_api::LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let now = event.level.game_time(&*host).unwrap_or(0);
        saved::load(host, &dim, read_state);
        saved::flush(host, &dim, now, write_state);
    }

    /// A block gone takes its state with it; what it held drops in the level's next tick.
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
        if VOID_NET
            .with_borrow_mut(|n| n.block_channel.remove(&(dim.to_owned(), pos)))
            .is_some()
        {
            saved::changed();
        }
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        saved::register(r, "createutilities:machines");
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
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
            saved::changed();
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

        // 2. Void Chest cross-dimensional item deposit / withdrawal on shared channel.
        if block_id == "createutilities:void_chest" {
            let ch = VOID_NET.with_borrow(|n| n.channel_of(&dim, click.pos));
            if let Some(ref item_id) = held_id {
                // The network keeps plain items only: one with a name, enchantments or contents
                // would lose them.
                let plain = click.stack.is_some_and(|s| {
                    held::stack(host, item_id, s.count()).is_some_and(|plain| plain == *s)
                });
                if !plain || !held::use_one(host, player, click.hand) {
                    return Flow::Continue;
                }
                if player.is_creative(&*host) != Some(true) {
                    VOID_NET.with_borrow_mut(|n| n.store_item(ch, item_id, 1));
                    saved::changed();
                }
                let _ = player.tell(
                    host,
                    Text::literal(format!("Stored {item_id} in Void Channel #{ch}")),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            } else if let Some((out_id, count)) = VOID_NET.with_borrow_mut(|n| n.take_item(ch)) {
                saved::changed();
                if let Some(stack) = make_stack(host, &out_id, count) {
                    let _ = player.give_stack(host, stack);
                }
                let _ = player.tell(
                    host,
                    Text::literal(format!(
                        "Retrieved {count}x {out_id} from Void Channel #{ch}"
                    )),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

/// The channels and what they hold; a channel's items outlive its chests.
fn write_state() -> mod_api::Compound {
    VOID_NET.with_borrow(|n| {
        let blocks = n.block_channel.iter().map(|((dim, pos), channel)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Channel", mod_api::Tag::Int(i32::from(*channel)));
            c
        });
        let items = n.channel_items.iter().flat_map(|(channel, items)| {
            items.iter().map(move |(id, count)| {
                mod_api::Compound::from([
                    ("Channel".into(), mod_api::Tag::Int(i32::from(*channel))),
                    ("Item".into(), mod_api::Tag::String(id.as_str().into())),
                    ("Count".into(), mod_api::Tag::Int(*count as i32)),
                ])
            })
        });
        mod_api::Compound::from([
            ("Blocks".into(), saved::list(blocks)),
            ("Items".into(), saved::list(items)),
        ])
    })
}

fn read_state(data: &mod_api::Compound) {
    VOID_NET.with_borrow_mut(|n| {
        for c in saved::entries(data, "Blocks") {
            if let Some(place) = saved::place(c) {
                n.block_channel
                    .insert(place, saved::int(c, "Channel") as u8 % 16);
            }
        }
        for c in saved::entries(data, "Items") {
            if let Some(item) = saved::text(c, "Item") {
                let count = saved::int(c, "Count").max(0) as u32;
                n.store_item(saved::int(c, "Channel") as u8 % 16, &item, count);
            }
        }
    });
}

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}
