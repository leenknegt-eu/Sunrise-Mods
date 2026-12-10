//! Candle cakes: a plain cake takes a candle on top, and the candle cake can be
//! lit and eaten.
//!
//! Upstream's `CakeFoodBlock.useItemOn` swaps the cake for its `CakeCandleBlock`
//! when a candle is used on an unbitten cake; `CakeCandleBlock` lights with flint
//! and steel or a fire charge, and eating a slice drops the candle and leaves the
//! cake at bite 1.

use crate::content_data;
use crate::util;
use mod_api::{
    BlockPart, Host, HostBlockStates, HostSide, InteractionResult, ItemStack,
    Registrar, ServerHost, SoundSource, UseItemOnEvent, UseWithoutItemEvent,
};

/// One candle cake's behaviour.
pub struct CandlePart {
    pub cake: &'static str,
    pub candle: &'static str,
    pub smoke: mod_api::ParticleKey,
    pub flame: mod_api::ParticleKey,
}

/// The candle cake a candle makes of `cake`, if any.
pub fn candle_for(cake: &str, candle_item: &str) -> Option<&'static content_data::CandleDef> {
    content_data::CANDLES
        .iter()
        .find(|c| c.cake == cake && c.candle == candle_item)
}

/// Registers one candle cake.
pub fn register(
    r: &mut dyn Registrar,
    def: &content_data::CandleDef,
    smoke: mod_api::ParticleKey,
    flame: mod_api::ParticleKey,
) {
    let key = r.block_key(def.block);
    r.block_part(
        key,
        CandlePart {
            cake: def.cake,
            candle: def.candle,
            smoke,
            flame,
        },
    );
}

/// Whether using `stack` on the cake block would place a candle (client
/// prediction answers the same as the server).
pub fn would_place(host: &dyn Host, cake: &str, state: mod_api::BlockState, stack: &ItemStack) -> bool {
    let bites = util::prop(host, state, "bites").unwrap_or_else(|| "0".to_owned());
    if bites != "0" {
        return false;
    }
    candle_for(cake, &util::item_id(host, stack).unwrap_or_default()).is_some()
}

/// Places the candle on the cake, keeping the cake's facing. Returns whether it did.
#[allow(clippy::too_many_arguments)]
pub fn try_place(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    cake: &str,
    state: mod_api::BlockState,
    stack: &ItemStack,
    hand: mod_api::Hand,
    player: mod_api::PlayerRef,
) -> bool {
    let Some(item) = util::item_id(host, stack) else {
        return false;
    };
    if !would_place(host, cake, state, stack) {
        return false;
    }
    let Some(def) = candle_for(cake, &item) else {
        return false;
    };
    let Some(block) = host.block_key(def.block) else {
        return false;
    };
    let Some(mut next) = host.block_state_default(block) else {
        return false;
    };
    let facts = host.block_states();
    if let Some(facing) = util::prop(host, state, "facing")
        && let Ok(with) = next.with(&facts, "facing", &facing)
    {
        next = with;
    }
    if let Ok(with) = next.with(&facts, "lit", "false") {
        next = with;
    }
    let _ = level.set_block(
        host,
        pos,
        next,
        mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
    );
    util::shrink_hand(host, player, hand, stack, 1);
    true
}

#[mod_api::sunrise_part]
impl BlockPart for CandlePart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let game: &dyn Host = match &host {
            HostSide::Client(h) => *h,
            HostSide::Server(h) => *h,
        };
        let lit = util::prop(game, event.state, "lit").unwrap_or_else(|| "false".to_owned());
        let held = util::item_id(game, stack).unwrap_or_default();
        let lights = held == "minecraft:flint_and_steel" || held == "minecraft:fire_charge";
        if lit == "false" && lights {
            match host {
                HostSide::Client(_) => Some(InteractionResult::Success),
                HostSide::Server(host) => {
                    let level = host.level(click.dimension.key().id())?;
                    util::set_prop(host, level, click.pos, "lit", "true");
                    level.play_sound(
                        host,
                        if held == "minecraft:fire_charge" {
                            "minecraft:item.firecharge.use"
                        } else {
                            "minecraft:item.flintandsteel.use"
                        },
                        [
                            f64::from(click.pos[0]) + 0.5,
                            f64::from(click.pos[1]) + 0.5,
                            f64::from(click.pos[2]) + 0.5,
                        ],
                        SoundSource::Blocks,
                        1.0,
                        1.0,
                        None,
                    );
                    if held == "minecraft:fire_charge"
                        && let Some(player) = host.player(click.player)
                    {
                        util::shrink_hand(host, player, click.hand, stack, 1);
                    }
                    Some(InteractionResult::Success)
                }
            }
        } else {
            Some(InteractionResult::Pass)
        }
    }

    /// `CakeCandleBlock.animateTick`: a lit candle smokes now and then and
    /// always shows a small flame.
    fn animate_tick(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::AnimateTickEvent<'_>,
    ) {
        if util::prop(host, event.state, "lit").as_deref() != Some("true") {
            return;
        }
        let pos = event.pos;
        let at = [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 1.0,
            f64::from(pos.z) + 0.5,
        ];
        let random = &mut *event.random;
        if random.next_int_bound(4) == 0 {
            let options = mod_api::ParticleOptions::simple(self.smoke);
            let _ = host.add_particle(&options, at, [0.0; 3]);
        }
        let options = mod_api::ParticleOptions::simple(self.flame);
        let _ = host.add_particle(&options, at, [0.0; 3]);
    }

    /// `CakeCandleBlock.canSurvive`: a solid floor.
    fn can_survive(
        &self,
        level: mod_api::LevelSide,
        event: &mut mod_api::CanSurviveEvent,
    ) -> Option<bool> {
        let level = match level {
            mod_api::LevelSide::Server(level) => level,
            mod_api::LevelSide::Client(level) => level,
        };
        Some(util::supported_below(level, [event.pos.x, event.pos.y, event.pos.z]))
    }

    /// `CakeCandleBlock.updateShape`: the support gone, the block becomes air.
    fn update_shape(
        &self,
        level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::UpdateShapeEvent,
    ) -> Option<mod_api::BlockState> {
        let survives = util::supported_below(level, [event.pos.x, event.pos.y, event.pos.z]);
        if !util::support_lost(event.direction, survives) {
            return None;
        }
        util::air_state(level)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = match &host {
            HostSide::Client(h) => h.player(click.player),
            HostSide::Server(h) => h.player(click.player),
        }?;
        match host {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                if player.can_eat(host, false) != Some(true) {
                    return Some(InteractionResult::Pass);
                }
                // Eat the cake's slice, as the parent cake would.
                if let Some(slice) = crate::content_data::BITES
                    .iter()
                    .find(|b| b.block == self.cake)
                    .and_then(|b| util::stack_of(host, b.slice, 1))
                {
                    util::eat(host, player, &slice);
                }
                if let Some(candle) = util::stack_of(host, self.candle, 1) {
                    let _ = level.pop_resource(host, click.pos, candle);
                }
                if let Some(cake_key) = host.block_key(self.cake)
                    && let Some(mut cake) = host.block_state_default(cake_key)
                {
                    let facts = host.block_states();
                    if let Some(facing) = util::prop(host, event.state, "facing")
                        && let Ok(with) = cake.with(&facts, "facing", &facing)
                    {
                        cake = with;
                    }
                    if let Ok(with) = cake.with(&facts, "bites", "1") {
                        cake = with;
                    }
                    let _ = level.set_block(
                        host,
                        click.pos,
                        cake,
                        mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
                    );
                }
                level.play_sound(
                    host,
                    "minecraft:entity.generic.eat",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Players,
                    0.8,
                    0.8,
                    None,
                );
                Some(InteractionResult::Success)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_candle_cake_names_a_plain_cake() {
        for def in content_data::CANDLES {
            assert!(
                content_data::BITES.iter().any(|b| b.block == def.cake),
                "{} has no cake {}",
                def.block,
                def.cake
            );
            assert!(def.candle.starts_with("minecraft:"));
        }
    }

    #[test]
    fn a_cake_finds_its_candle() {
        let def = candle_for("createfood:cream_cake", "minecraft:red_candle").unwrap();
        assert_eq!(def.block, "createfood:cream_cake_red_candle");
        assert!(candle_for("createfood:cream_cake", "minecraft:diamond").is_none());
    }
}
