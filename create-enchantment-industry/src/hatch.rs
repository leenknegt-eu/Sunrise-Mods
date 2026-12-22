//! The Experience Hatch (`ExperienceHatchBlock`): a bare hand puts the player's experience in the
//! tank it is on, a sneaking one takes it out. Its box sets how much a click moves.

use crate::machine::Machine;
use crate::rules::{next_level_xp, total_level_xp};
use crate::{addons, legacy, tank};
use mod_api::{
    BlockEntityTickEvent, BlockPart, Direction, FLUIDS, FluidResource, FluidStack, HostBlockStates, HostSide,
    HostTransaction, InteractionResult, PlayerRef, ResourceHandler, Tag,
    UseWithoutItemEvent,
};

pub const HATCH: &str = "create_enchantment_industry:experience_hatch";
/// `POINTS_PER_SCROLL`.
pub const POINTS: i32 = 10;
/// Experience an older version's hatch held itself.
const KEPT: &str = "KeptExperience";

/// How much one click moves of `available`; the box's 0 is all.
pub fn moved(setting: i32, available: u32) -> u32 {
    match setting {
        ..=0 => available,
        setting => available.min((setting.min(100) * POINTS) as u32),
    }
}

/// `ExperienceHelper.getExperienceForPlayer`: the points a player's levels stand for. The game's
/// own total isn't lowered when they are spent.
pub fn points(level: i32, progress: f32) -> u32 {
    let level = level.clamp(0, 21_863);
    let progress = progress.clamp(0.0, 1.0) * next_level_xp(level) as f32;
    total_level_xp(level).saturating_add(progress.round() as i32).max(0) as u32
}

fn beside([x, y, z]: [i32; 3], facing: &str) -> [i32; 3] {
    match facing {
        "south" => [x, y, z + 1],
        "west" => [x - 1, y, z],
        "east" => [x + 1, y, z],
        _ => [x, y, z - 1],
    }
}

/// Fills the tank at `pos` with experience, or drains it; how much went.
fn transfer(machine: &mut Machine<'_>, pos: [i32; 3], amount: u32, fill: bool) -> u32 {
    let Some(fluid) = machine.host.fluid_key(tank::EXPERIENCE) else {
        return 0;
    };
    let level = machine.level;
    let Some(handler) = level.capability(machine.host, &FLUIDS, pos, None::<Direction>) else {
        return 0;
    };
    let resource = FluidResource::of(&FluidStack::new(fluid, 1));
    let mut moved = 0;
    let _ = machine.host.transaction(|host, tx| {
        moved = if fill {
            handler.insert(host, tx, &resource, amount)
        } else {
            handler.extract(host, tx, &resource, amount)
        }
        .unwrap_or(0);
        if moved > 0 { Ok(()) } else { Err(()) }
    });
    moved
}

fn click(
    machine: &mut Machine<'_>,
    facing: &str,
    player: PlayerRef,
) -> Option<InteractionResult> {
    let host = &*machine.host;
    if player.is_fake(host) == Some(true) {
        return Some(InteractionResult::Success);
    }
    let sneaking = player.is_secondary_use_active(host) == Some(true);
    let experience = player.experience(host)?;
    let has = points(experience.level, experience.progress);
    let data = machine.data().unwrap_or_default();
    let setting = tank::int(&data, crate::blaze::VALUE).unwrap_or(0);
    let target = beside(machine.pos, facing);
    if !sneaking {
        let filled = transfer(machine, target, moved(setting, has), true);
        if filled == 0 {
            return None;
        }
        player.give_experience_points(machine.host, -(filled as i32));
        return Some(InteractionResult::Success);
    }
    // What the hatch itself still holds goes first.
    let kept = tank::int(&data, KEPT).unwrap_or(0).max(0) as u32;
    let out = if kept > 0 {
        let out = moved(setting, kept);
        if !machine.merge([(KEPT, Tag::Int((kept - out) as i32))]) {
            return None;
        }
        out
    } else {
        transfer(machine, target, moved(setting, i32::MAX as u32), false)
    };
    if out == 0 {
        return None;
    }
    player.give_experience_points(machine.host, out as i32);
    Some(InteractionResult::Success)
}

/// Older versions' hatches held their experience themselves: it is kept for the next player to
/// take out, and falls out when the hatch is broken.
pub fn tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((level, pos, data)) = event
        .subject
        .with_view(|v| (v.level(), v.position(), v.nbt().clone()))
    else {
        return;
    };
    let held = tank::experience(&data, 0).unwrap_or(0);
    let fresh = data.get(&"fluids".into()).is_none();
    let old = legacy::take(level.dimension_id(), pos, held, fresh).unwrap_or(held);
    if old > 0 || held > 0 {
        let kept = tank::int(&data, KEPT).unwrap_or(0).saturating_add(old as i32);
        event.subject.with_view(|mut v| {
            v.set_nbt(KEPT.into(), Some(Tag::Int(kept)));
            v.set_nbt("fluids".into(), None);
        });
    }
}

/// What a broken hatch gives back.
pub fn kept(data: &mod_api::Compound) -> u32 {
    tank::int(data, KEPT).unwrap_or(0).max(0) as u32
}

pub struct Hatch;

#[mod_api::sunrise_part]
impl BlockPart for Hatch {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let at = event.click;
        let host = match host {
            HostSide::Server(host) => host,
            HostSide::Client(host) => {
                let wrench = at.stack.is_some_and(|stack| addons::is_wrench(&*host, stack));
                return (!wrench).then_some(InteractionResult::Success);
            }
        };
        if at.stack.is_some_and(|stack| addons::is_wrench(&*host, stack)) {
            return None;
        }
        let facing = {
            let facts = host.block_states();
            event.state.property(&facts, "facing").ok().flatten()?.to_owned()
        };
        let level = host.level(at.dimension.key().id())?;
        let player = host.player(at.player)?;
        click(&mut Machine { host, level, pos: at.pos }, &facing, player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_says_how_much_a_click_moves() {
        assert_eq!(moved(0, 1234), 1234);
        assert_eq!(moved(5, 1234), 50);
        assert_eq!(moved(100, 1234), 1000);
        assert_eq!(moved(100, 7), 7);
        assert_eq!(moved(i32::MAX, 5000), 1000, "a saved value is kept sane");
    }

    #[test]
    fn a_players_points_are_their_levels_and_not_the_games_total() {
        assert_eq!(points(0, 0.0), 0);
        assert_eq!(points(1, 0.0), 7);
        assert_eq!(points(30, 0.0), 1395);
        assert_eq!(points(30, 0.5), 1395 + 56);
    }

    #[test]
    fn a_hatch_reaches_the_block_it_faces() {
        assert_eq!(beside([0, 5, 0], "east"), [1, 5, 0]);
        assert_eq!(beside([0, 5, 0], "north"), [0, 5, -1]);
    }
}
