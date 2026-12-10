//! Bite blocks: cakes, pies, pizzas, cheese and gyro meat.
//!
//! Upstream's `CakeFoodBlock` extends vanilla's `CakeBlock` (7 servings) while
//! `PieBlock`, `PizzaBlock`, `CheeseBlock` and `GyroMeatBlock` extend its
//! `BiteBlock` (4 servings). Eating a serving feeds the slice item's own food
//! and effects; a knife takes a slice without eating it. A plain cake takes a
//! candle on top, which is [`crate::candle`]'s.

use crate::content_data;
use crate::candle;
use crate::util;
use mod_api::{
    BlockPart, HostSide, InteractionResult, Registrar, ServerHost, SoundSource,
    UseItemOnEvent, UseWithoutItemEvent,
};

/// One bite block's behaviour.
pub struct BitePart {
    pub block: &'static str,
    pub slice: &'static str,
    pub max_bites: u8,
}

/// The next `bites` value after one serving is taken: `None` removes the block.
pub fn next_bites(bites: u8, max_bites: u8) -> Option<u8> {
    (bites + 1 < max_bites).then_some(bites + 1)
}

/// A comparator's reading: the servings left.
pub fn comparator(bites: u8, max_bites: u8) -> i32 {
    i32::from(max_bites) - i32::from(bites)
}

/// Registers one bite block.
pub fn register(r: &mut dyn Registrar, def: &content_data::BiteDef) {
    let key = r.block_key(def.block);
    r.block_part(
        key,
        BitePart {
            block: def.block,
            slice: def.slice,
            max_bites: def.max_bites,
        },
    );
}

impl BitePart {
    /// Advances the bite counter, or removes the block at its last bite.
    fn advance(
        &self,
        host: &mut dyn ServerHost,
        level: mod_api::LevelRef,
        pos: [i32; 3],
        _state: mod_api::BlockState,
        bites: u8,
    ) {
        match next_bites(bites, self.max_bites) {
            Some(next) => {
                util::set_prop(host, level, pos, "bites", &next.to_string());
            }
            None => {
                level.remove_block(host, pos, false);
            }
        }
    }

    fn eat(
        &self,
        host: &mut dyn ServerHost,
        level: mod_api::LevelRef,
        pos: [i32; 3],
        state: mod_api::BlockState,
        player: mod_api::PlayerRef,
        bites: u8,
    ) -> InteractionResult {
        if player.can_eat(host, false) != Some(true) {
            return InteractionResult::Pass;
        }
        if let Some(slice) = util::stack_of(host, self.slice, 1) {
            util::eat(host, player, &slice);
        }
        self.advance(host, level, pos, state, bites);
        level.play_sound(
            host,
            "minecraft:entity.generic.eat",
            centre(pos),
            SoundSource::Players,
            0.8,
            0.8,
            None,
        );
        InteractionResult::Success
    }
}

#[mod_api::sunrise_part]
impl BlockPart for BitePart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let facts_state = event.state;
        match host {
            HostSide::Client(host) => {
                let knife = util::in_tag(host, stack, "c:tools/knife");
                let candle = candle::would_place(host, self.block, facts_state, stack);
                (knife || candle).then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                if util::in_tag(host, stack, "c:tools/knife") {
                    let bites = util::prop(host, event.state, "bites")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    let facing = crate::display::facing(host, event.state);
                    if let Some(slice) = util::stack_of(host, self.slice, 1) {
                        util::drop_at_block(
                            host,
                            level,
                            click.pos,
                            slice,
                            util::step_back(&facing),
                        );
                    }
                    self.advance(host, level, click.pos, event.state, bites);
                    level.play_sound(
                        host,
                        "minecraft:block.wool.break",
                        centre(click.pos),
                        SoundSource::Players,
                        0.8,
                        0.8,
                        None,
                    );
                    return Some(InteractionResult::Success);
                }
                let Some(player) = host.player(click.player) else {
                    return Some(InteractionResult::Pass);
                };
                if candle::try_place(host, level, click.pos, self.block, event.state, stack, click.hand, player) {
                    return Some(InteractionResult::Consume);
                }
                Some(InteractionResult::Pass)
            }
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = match &host {
            HostSide::Client(host) => host.player(click.player),
            HostSide::Server(host) => host.player(click.player),
        }?;
        match host {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                let bites = util::prop(host, event.state, "bites")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                Some(self.eat(host, level, click.pos, event.state, player, bites))
            }
        }
    }

    /// `BiteBlock.canSurvive`: a pie or pizza needs a solid floor (cakes are
    /// vanilla `CakeBlock`s and do not).
    fn can_survive(
        &self,
        level: mod_api::LevelSide,
        event: &mut mod_api::CanSurviveEvent,
    ) -> Option<bool> {
        if self.max_bites != 4 {
            return None;
        }
        let level = match level {
            mod_api::LevelSide::Server(level) => level,
            mod_api::LevelSide::Client(level) => level,
        };
        Some(util::supported_below(level, [event.pos.x, event.pos.y, event.pos.z]))
    }

    /// `BiteBlock.updateShape`: the support gone, the block becomes air.
    fn update_shape(
        &self,
        level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::UpdateShapeEvent,
    ) -> Option<mod_api::BlockState> {
        if self.max_bites != 4 {
            return None;
        }
        let survives = util::supported_below(level, [event.pos.x, event.pos.y, event.pos.z]);
        if !util::support_lost(event.direction, survives) {
            return None;
        }
        util::air_state(level)
    }

    fn analog_output(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        let _ = level;
        let facts = level.block_states();
        let bites = event
            .state
            .property(&facts, "bites")
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        event.output = comparator(bites, self.max_bites);
    }
}

fn centre(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servings_advance_until_the_last() {
        assert_eq!(next_bites(0, 7), Some(1));
        assert_eq!(next_bites(5, 7), Some(6));
        assert_eq!(next_bites(6, 7), None);
        assert_eq!(next_bites(3, 4), None);
    }

    #[test]
    fn a_comparator_reads_the_servings_left() {
        assert_eq!(comparator(0, 7), 7);
        assert_eq!(comparator(6, 7), 1);
        assert_eq!(comparator(0, 4), 4);
    }

    #[test]
    fn every_bite_block_has_a_slice() {
        for def in content_data::BITES {
            assert!(!def.slice.is_empty(), "{} has no slice", def.block);
        }
    }
}
