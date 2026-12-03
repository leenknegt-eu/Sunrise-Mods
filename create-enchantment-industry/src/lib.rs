//! Create: Enchantment Industry native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers `create_enchantment_industry:grinding` & `infusing` recipe types, implements
//! `BlockPart::enchant_power_bonus` for Brass (+3) and Creative (+15) Bookshelves, liquid XP
//! storage & hatching (`experience_hatch`), experience lantern illumination, blaze enchanter/forger
//! fueling, super experience nugget consumption, and `create:wrench` adjustments.

mod engine;
mod held;
mod placement;
mod saved;

use engine::{
    CEI_RECIPE_TYPES, XpStore, bookshelf_power, lantern_light_from_xp, next_blaze_state,
    rotate_horizontal, xp_value_of_item,
};
use mod_api::{
    self, BlockPart, BlockUpdateFlags, EnchantPowerBonusEvent, Flow, Hand, Hooks, Host,
    HostBlockStates, HostSide, InteractionResult, Registrar, RegistrationContext,
    RightClickBlockEvent, RightClickItemEvent, ServerHost, ServerStoppedEvent, SoundSource, Text,
};
use std::cell::RefCell;

const MACHINE_XP_CAP_MB: u32 = 8000;

thread_local! {
    static XP: RefCell<XpStore> = RefCell::new(XpStore::default());
}

#[derive(Default)]
struct EnchantmentIndustry;

#[mod_api::sunrise_mod]
impl Hooks for EnchantmentIndustry {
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
        if !old.is_some_and(|b| b.starts_with("create_enchantment_industry:"))
            || old == level.state_block(event.new)
        {
            return;
        }
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if XP.with_borrow_mut(|s| s.remove(dim, pos)) {
            saved::changed();
        }
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        saved::register(r, "create_enchantment_industry:machines");
        for id in CEI_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        for shelf in [
            "create_enchantment_industry:brass_bookshelf",
            "create_enchantment_industry:creative_bookshelf",
        ] {
            let key = r.block_key(shelf);
            r.block_part(key, CeiBookshelfPart);
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        XP.with_borrow_mut(XpStore::clear);
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        if held_id.as_deref() == Some("create_enchantment_industry:super_experience_nugget") {
            if let Some(player) = host.player(click.player) {
                // `ExperienceNuggetItem`: 3 points.
                if !held::use_one(host, player, click.hand) {
                    return Flow::Continue;
                }
                let _ = player.give_experience_points(host, 3);
                player.play_sound(
                    host,
                    "minecraft:entity.experience_orb.pickup",
                    SoundSource::Players,
                    0.8,
                    1.2,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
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
        if !block_id.starts_with("create_enchantment_industry:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Feeding liquid XP / XP nuggets into Experience Hatch, Lantern, Enchanter, Printer, Forger.
        if let Some(ref item_id) = held_id {
            if let Some(xp_val) = xp_value_of_item(item_id) {
                let added =
                    XP.with_borrow_mut(|s| s.deposit(&dim, click.pos, xp_val, MACHINE_XP_CAP_MB));
                // Only what fits whole is taken: no part of an item is lost.
                if added > 0 && added < xp_val {
                    XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, added));
                    return Flow::Continue;
                }
                if added > 0 {
                    if !held::empty_one(host, player, click.hand, item_id) {
                        XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, added));
                        return Flow::Continue;
                    }
                    saved::changed();
                    let total = XP.with_borrow(|s| s.amount(&dim, click.pos));
                    if block_id == "create_enchantment_industry:experience_lantern" {
                        let light_str = lantern_light_from_xp(total);
                        let next_state = {
                            let facts = host.block_states();
                            state.with(&facts, "light", light_str).ok()
                        };
                        if let Some(next_state) = next_state {
                            let _ = level.set_block(host, click.pos, next_state, flags);
                        }
                    }
                    level.play_sound(
                        host,
                        "minecraft:entity.experience_orb.pickup",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        1.1,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::literal(format!("Stored +{added} mB Liquid XP (total: {total} mB)")),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 2. Bare-hand interaction on Experience Hatch withdraws XP; on Lantern cycles brightness.
        if held_id.is_none() {
            if block_id == "create_enchantment_industry:experience_hatch" {
                let taken = XP.with_borrow_mut(|s| s.withdraw(&dim, click.pos, 100));
                if taken > 0 {
                    let _ = player.give_experience_points(host, taken as i32);
                    saved::changed();
                    level.play_sound(
                        host,
                        "minecraft:entity.experience_orb.pickup",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        1.3,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::literal(format!("Withdrew {taken} mB Liquid Experience")),
                    );
                } else {
                    let _ = player.tell(host, Text::literal("Experience Hatch is empty"));
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if sneaking {
                    if let Ok(Some(blaze)) = state.property(&facts, "blaze") {
                        state.with(&facts, "blaze", next_blaze_state(blaze)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

struct CeiBookshelfPart;

#[mod_api::sunrise_part]
impl BlockPart for CeiBookshelfPart {
    fn enchant_power_bonus(&self, host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        if let Some(id) = event.state.block().id(host) {
            if let Some(power) = bookshelf_power(id) {
                event.power = power;
            }
        }
    }
}

fn write_state() -> mod_api::Compound {
    let tanks = XP.with_borrow(|s| {
        saved::list(s.iter().map(|((dim, pos), amount)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Amount", mod_api::Tag::Int(*amount as i32));
            c
        }))
    });
    mod_api::Compound::from([("Tanks".into(), tanks)])
}

fn read_state(data: &mod_api::Compound) {
    XP.with_borrow_mut(|s| {
        for c in saved::entries(data, "Tanks") {
            if let Some((dim, pos)) = saved::place(c) {
                s.deposit(&dim, pos, saved::int(c, "Amount").max(0) as u32, u32::MAX);
            }
        }
    });
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}
