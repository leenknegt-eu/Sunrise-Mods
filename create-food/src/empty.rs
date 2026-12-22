//! The empty containers: plate, small plate, bowl, large bowl and bottle.
//!
//! Upstream's `EmptyPlateBlock`, `EmptySmallPlateBlock`, `EmptyBowlBlock`,
//! `EmptyLargeBowlBlock` and `EmptyBottleBlock` hold a `stack_size` of empty
//! containers and turn into one another with shift-click; using a registered
//! food on one swaps in its display block, and an empty hand takes the
//! containers back. The bottle cycles its glass shape and stands a drink back
//! up.

use crate::content_data::{self, DisplayDef};
use crate::display::{self, DisplayKind};
use crate::{convert, util};
use mod_api::{
    BlockPart, Host, HostBlockStates, HostSide, InteractionResult, ItemStack, Registrar,
    ServerHost, SoundSource, UseItemOnEvent, UseWithoutItemEvent,
};

/// Which empty container this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyKind {
    Plate,
    SmallPlate,
    Bowl,
    LargeBowl,
    Bottle,
}

/// One empty container's behaviour.
pub struct EmptyPart {
    pub kind: EmptyKind,
}

/// The display family an empty container accepts, in upstream's search order.
/// A bowl tries `Bowl` (stacking servings) before `BowlFood` (soups and stews).
pub fn accepted(kind: EmptyKind) -> &'static [DisplayKind] {
    match kind {
        EmptyKind::Plate => &[DisplayKind::Plate],
        EmptyKind::SmallPlate => &[DisplayKind::SmallPlate],
        EmptyKind::Bowl => &[DisplayKind::Bowl, DisplayKind::BowlFood],
        EmptyKind::LargeBowl => &[DisplayKind::LargeBowl],
        EmptyKind::Bottle => &[DisplayKind::Bottle],
    }
}

/// The form shift-clicking an empty container turns it into (`nextBlock`).
pub fn next_form(kind: EmptyKind) -> Option<&'static str> {
    match kind {
        EmptyKind::Plate => Some("createfood:small_plate_block"),
        EmptyKind::SmallPlate => Some("createfood:bowl_block"),
        EmptyKind::Bowl => Some("createfood:large_bowl_block"),
        EmptyKind::LargeBowl => Some("createfood:plate_block"),
        EmptyKind::Bottle => None,
    }
}

/// The first display block of `item` in `kinds`, as `FoodBlock.Registry.getAllBlocks`
/// finds one in registration order.
pub fn display_for(item: &str, kinds: &[DisplayKind]) -> Option<&'static DisplayDef> {
    for kind in kinds {
        if let Some(found) = content_data::DISPLAY
            .iter()
            .find(|d| d.item == item && d.kind == *kind)
        {
            return Some(found);
        }
    }
    None
}

/// Registers one empty container.
pub fn register(r: &mut dyn Registrar, kind: EmptyKind, block: &str) {
    let key = r.block_key(block);
    r.block_part(key, EmptyPart { kind });
}

fn held_id(host: &dyn Host, stack: &ItemStack) -> String {
    util::item_id(host, stack).unwrap_or_default()
}

#[mod_api::sunrise_part]
impl BlockPart for EmptyPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack;
        match host {
            HostSide::Client(h) => {
                let single = util::prop(&*h, event.state, "stack_size").is_none_or(|v| v == "1");
                let sneaking = h
                    .player(click.player)
                    .and_then(|p| p.entity().is_shift_key_down(&*h))
                    == Some(true);
                // The bottle cycles only with an empty hand; the other
                // containers cycle on any shift-click while holding one.
                if sneaking
                    && single
                    && (self.kind != EmptyKind::Bottle || stack.is_none())
                {
                    return Some(InteractionResult::Success);
                }
                let Some(stack) = stack else {
                    return Some(InteractionResult::Pass);
                };
                let id = held_id(&*h, stack);
                if self.kind == EmptyKind::LargeBowl
                    && single
                    && convert::holds_drink(&*h, Some(stack))
                {
                    return Some(InteractionResult::Success);
                }
                if single && display_for(&id, accepted(self.kind)).is_some() {
                    Some(InteractionResult::Success)
                } else {
                    Some(InteractionResult::Pass)
                }
            }
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                let single = util::prop(host, event.state, "stack_size").is_none_or(|v| v == "1");
                let sneaking = host
                    .player(click.player)
                    .and_then(|p| p.entity().is_shift_key_down(host))
                    == Some(true);
                if sneaking && single && (self.kind != EmptyKind::Bottle || stack.is_none()) {
                    if self.kind == EmptyKind::Bottle {
                        let vessel = util::prop(host, event.state, "vessel")
                            .unwrap_or_else(|| "standard".to_owned());
                        let next = next_vessel(&vessel);
                        let _ = util::set_prop(host, level, click.pos, "vessel", next);
                        level.play_sound(
                            host,
                            "minecraft:block.glass.place",
                            centre(click.pos),
                            SoundSource::Blocks,
                            0.8,
                            1.2,
                            None,
                        );
                    } else if let Some(next) = next_form(self.kind) {
                        place(host, level, click.pos, event.state, next, None);
                        level.play_sound(
                            host,
                            "minecraft:block.wood.place",
                            centre(click.pos),
                            SoundSource::Blocks,
                            0.8,
                            1.0,
                            None,
                        );
                    }
                    return Some(InteractionResult::Success);
                }
                let Some(stack) = stack else {
                    return Some(InteractionResult::Pass);
                };
                if !single {
                    return Some(InteractionResult::Pass);
                }
                // A lone large bowl is a fluid tank; a bucket or bottle pours in
                // or takes out first, as `EmptyLargeBowlBlock` does.
                if self.kind == EmptyKind::LargeBowl
                    && let Some(player) = host.player(click.player)
                {
                    let side = mod_api::Direction::ALL
                        .into_iter()
                        .find(|d| d.normal() == click.hit.face);
                    if mod_api::fluid_util::interact_with_fluid_handler(
                        host,
                        player,
                        click.hand,
                        level,
                        click.pos,
                        side,
                    ) || convert::exchange(host, click)
                    {
                        return Some(InteractionResult::Success);
                    }
                }
                let id = held_id(host, stack);
                if let Some(def) = display_for(&id, accepted(self.kind)) {
                    place(host, level, click.pos, event.state, def.block, Some(def.kind));
                    let Some(player) = host.player(click.player) else {
                        return Some(InteractionResult::Success);
                    };
                    util::shrink_hand_unless_creative(host, player, click.hand, stack, 1);
                    if self.kind == EmptyKind::Bottle {
                        if let Some(bottle) = util::stack_of(host, "minecraft:glass_bottle", 1) {
                            util::give(host, player, bottle);
                        }
                    } else if self.kind == EmptyKind::Bowl
                        && !matches!(def.kind, DisplayKind::Bowl)
                        && let Some(bowl) = util::stack_of(host, "minecraft:bowl", 1)
                    {
                        util::give(host, player, bowl);
                    }
                    level.play_sound(
                        host,
                        "minecraft:block.item_frame.add_item",
                        centre(click.pos),
                        SoundSource::Blocks,
                        1.0,
                        1.0,
                        None,
                    );
                    return Some(InteractionResult::Success);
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
        match host {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                let player = host.player(click.player)?;
                let sneaking = player.entity().is_shift_key_down(host) == Some(true);
                // A large bowl holding fluid refuses to be picked up or stacked on.
                if self.kind == EmptyKind::LargeBowl
                    && let Some(tank) = level.capability(host, &mod_api::FLUIDS, click.pos, None)
                    && tank.amount(host, 0) > 0
                {
                    return Some(InteractionResult::Success);
                }
                if self.kind == EmptyKind::Bottle {
                    if let Some(bottle) = util::stack_of(host, "minecraft:glass_bottle", 1) {
                        let facing = display::facing(host, event.state);
                        util::drop_at_block(
                            host,
                            level,
                            click.pos,
                            bottle,
                            util::step_back(&facing),
                        );
                    }
                    level.remove_block(host, click.pos, false);
                    level.play_sound(
                        host,
                        "minecraft:block.item_frame.remove_item",
                        centre(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        0.8,
                        None,
                    );
                    return Some(InteractionResult::Success);
                }
                let current = util::stack_size(host, event.state);
                let to_remove = if sneaking { current } else { 1 };
                if let Some(bowls) = util::stack_of(
                    host,
                    "minecraft:bowl",
                    u32::try_from(to_remove).unwrap_or(1),
                ) {
                    let facing = display::facing(host, event.state);
                    util::drop_at_block(host, level, click.pos, bowls, util::step_back(&facing));
                }
                if to_remove >= current {
                    level.remove_block(host, click.pos, false);
                } else {
                    let _ = util::set_prop(
                        host,
                        level,
                        click.pos,
                        "stack_size",
                        &(current - to_remove).to_string(),
                    );
                }
                level.play_sound(
                    host,
                    "minecraft:block.item_frame.remove_item",
                    centre(click.pos),
                    SoundSource::Blocks,
                    0.8,
                    0.8,
                    None,
                );
                Some(InteractionResult::Success)
            }
        }
    }
}

/// The next glass shape, `BottleVessel.next`.
pub fn next_vessel(vessel: &str) -> &'static str {
    const ORDER: [&str; 6] = ["standard", "mug", "jar", "tall", "goblet", "juice"];
    let index = ORDER.iter().position(|v| *v == vessel).unwrap_or(0);
    ORDER[(index + 1) % ORDER.len()]
}

/// Sets the block at `pos` to `block`, keeping facing and giving a display block its
/// first serving.
fn place(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    current: mod_api::BlockState,
    block: &str,
    kind: Option<DisplayKind>,
) {
    let Some(key) = host.block_key(block) else {
        return;
    };
    let Some(mut state) = host.block_state_default(key) else {
        return;
    };
    let facts = host.block_states();
    let facing = util::prop(host, current, "facing").unwrap_or_else(|| "north".to_owned());
    if let Ok(with) = state.with(&facts, "facing", &facing) {
        state = with;
    }
    if kind.is_some() && let Ok(with) = state.with(&facts, "stack_size", "1") {
        state = with;
    }
    let _ = level.set_block(
        host,
        pos,
        state,
        mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
    );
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
    fn forms_cycle_plate_small_bowl_large() {
        assert_eq!(next_form(EmptyKind::Plate), Some("createfood:small_plate_block"));
        assert_eq!(next_form(EmptyKind::SmallPlate), Some("createfood:bowl_block"));
        assert_eq!(next_form(EmptyKind::Bowl), Some("createfood:large_bowl_block"));
        assert_eq!(next_form(EmptyKind::LargeBowl), Some("createfood:plate_block"));
        assert_eq!(next_form(EmptyKind::Bottle), None);
    }

    #[test]
    fn vessels_cycle_through_every_shape() {
        let mut vessel = "standard";
        let mut seen = vec![vessel];
        for _ in 0..5 {
            vessel = next_vessel(vessel);
            seen.push(vessel);
        }
        assert_eq!(vessel, "juice");
        assert_eq!(next_vessel(vessel), "standard");
        assert_eq!(seen.len(), 6);
    }

    #[test]
    fn a_bowl_takes_stacking_servings_before_soup() {
        assert_eq!(accepted(EmptyKind::Bowl), &[DisplayKind::Bowl, DisplayKind::BowlFood]);
        assert_eq!(accepted(EmptyKind::Plate), &[DisplayKind::Plate]);
    }

    #[test]
    fn every_display_block_is_findable_by_its_item() {
        for def in content_data::DISPLAY {
            assert!(
                display_for(def.item, &[def.kind]).is_some(),
                "{} not found",
                def.item
            );
        }
    }
}
