//! Create: Enchantment Industry native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers `create_enchantment_industry:grinding` & `infusing` recipe types, implements
//! `BlockPart::enchant_power_bonus` for Brass (+3) and Creative (+15) Bookshelves, liquid XP
//! storage & hatching (`experience_hatch`), experience lantern illumination, blaze enchanter/forger
//! fueling, super experience nugget consumption, and `create:wrench` adjustments.

mod engine;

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
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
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
                player.play_sound(
                    host,
                    "minecraft:entity.experience_orb.pickup",
                    SoundSource::Players,
                    0.8,
                    1.2,
                );
                let _ = player.tell(host, Text::literal("Absorbed Super Experience Nugget (+100 XP)"));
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
                if added > 0 {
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
            if block_id == "create_enchantment_industry:experience_lantern" {
                let next_state = {
                    let facts = host.block_states();
                    let cur: u32 = state
                        .property(&facts, "light")
                        .ok()
                        .flatten()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    let next = (cur + 3) % 16;
                    state.with(&facts, "light", &next.to_string()).ok()
                };
                if let Some(next_state) = next_state {
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 3. Wrench rotation & Blaze Enchanter/Forger heat cycling.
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

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}
