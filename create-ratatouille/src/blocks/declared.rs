//! The parts of blocks whose machine logic is blocked: their placement facing and the wrench
//! behaviour their upstream block class has.
//!
//! Upstream's `HorizontalKineticBlock`/`DirectionalKineticBlock` placement is ported for the
//! oven fan, squeeze basin, mechanical demolder and spreader; Create's `IWrenchable` rotation
//! and sneak pickup for the oven, oven fan, compost tower and squeeze basin (and the
//! irrigation tower, whose part lives with its machine).

use mod_api::*;

/// The state property a block turns on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    /// No facing property (the oven, the compost tower).
    None,
    /// `facing` with the four horizontal values.
    Horizontal,
    /// `facing` with all six values.
    All,
}

/// How a placed block gets its facing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// It keeps its default state.
    None,
    /// `HorizontalKineticBlock`: the block faces the player (`thresher`, `oven_fan`,
    /// `mechanical_demolder` fallback).
    FacesPlayer,
    /// `getStateForPlacement` of the basin and the irrigation tower: the look direction, or
    /// its opposite when sneaking.
    LookOrOpposite,
    /// `DirectionalKineticBlock` (`spreader`): the nearest looking direction, or its opposite
    /// when not sneaking. The shaft/chute preference of upstream is not ported.
    NearestLook,
}

/// What a right click with an item does on the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickPolicy {
    /// The block's own `useItemOn` is vanilla's, so Create's wrench reaches `IWrenchable`
    /// (`oven`, `compost_tower`).
    Wrench,
    /// The block's `useItemOn` swallows every item click but passes a sneaking one
    /// (`OvenFanBlock#useItemOn`: shift passes, a placement-helper item places, anything
    /// else is `SUCCESS`). Its wrench works only while sneaking.
    WrenchOnShift,
    /// The block's `useItemOn` swallows every click, wrench included
    /// (`SqueezeBasinBlock#useItemOn`).
    Swallow,
    /// The block's `useItemOn` is vanilla's and it is not `IWrenchable`, so the wrench item
    /// does only its `create:wrench_pickup` path, which these blocks are not in
    /// (`mechanical_demolder`, `spreader`).
    Pass,
}

/// One inert block's part.
#[derive(Clone, Copy, Debug)]
pub struct Declared {
    pub facing: Facing,
    pub placement: Placement,
    pub click: ClickPolicy,
}

/// The horizontal direction a yaw faces, as `Direction.fromYRot`.
fn look(yaw: f32) -> &'static str {
    crate::blocks::look_direction(yaw)
}

/// The horizontal direction `facing` turns to clockwise around Y
/// (`Direction.getClockWise(Axis.Y)`): north → east → south → west.
pub fn clockwise(facing: &str) -> &str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        "west" => "north",
        other => other,
    }
}

/// The nearest whole direction to a look, as `Direction.orderedByNearest`'s first.
pub fn nearest(yaw: f32, pitch: f32) -> &'static str {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let dx = -yaw.sin() * pitch.cos();
    let dy = -pitch.sin();
    let dz = yaw.cos() * pitch.cos();
    let (ax, ay, az) = (dx.abs(), dy.abs(), dz.abs());
    if ay >= ax && ay >= az {
        if dy >= 0.0 { "up" } else { "down" }
    } else if ax >= az {
        if dx >= 0.0 { "east" } else { "west" }
    } else if dz >= 0.0 {
        "south"
    } else {
        "north"
    }
}

/// The facing a placement gives `declared`.
pub fn placement_facing(
    declared: Placement,
    yaw: f32,
    pitch: f32,
    sneaking: bool,
) -> Option<&'static str> {
    match declared {
        Placement::None => None,
        Placement::FacesPlayer => Some(crate::blocks::opposite(look(yaw))),
        Placement::LookOrOpposite => Some(if sneaking {
            crate::blocks::opposite(look(yaw))
        } else {
            look(yaw)
        }),
        Placement::NearestLook => {
            let nearest = nearest(yaw, pitch);
            Some(if sneaking {
                nearest
            } else {
                crate::blocks::opposite(nearest)
            })
        }
    }
}

fn is_wrench_stack(host: &dyn Host, stack: &ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench_stack(host, stack);
    #[cfg(test)]
    return stack.item().id(host) == Some("create:wrench");
}

/// `IWrenchable` for a block of ours: a sneaking wrench gives the block back and removes it;
/// any other wrench turns a horizontal `facing` when the clicked face is the top or bottom,
/// and otherwise answers like upstream (used, nothing turned).
pub fn wrench(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    facing: Facing,
) -> Option<InteractionResult> {
    let stack = click.stack?.clone();
    let player = host.player(click.player)?;
    // `WrenchItem.useOn`: `if (player == null || !player.mayBuild()) return super.useOn`.
    if player.may_build(&*host) != Some(true) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let pos = click.pos;
    if player.entity().is_shift_key_down(&*host) == Some(true) {
        // IWrenchable.onSneakWrenched: drops to the player unless creative, the block gone
        // without drops, then the remove sounds.
        if player.game_mode(&*host) != Some(GameMode::Creative) {
            let drops = level
                .block_drops(host, pos, Some(&stack), Some(player.entity()))
                .ok()
                .flatten()
                .unwrap_or_default();
            for drop in drops {
                let _ = player.give_stack(host, drop);
            }
        }
        let _ = level.destroy_block(host, pos, false, Some(&stack), Some(player.entity()), false);
        let pitch = random(host, level) * 0.5 + 0.5;
        for name in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
            sound(host, level, name, pos, 0.25, 0.75 * pitch);
        }
        return Some(InteractionResult::Success);
    }
    // IWrenchable.onWrenched: getRotatedBlockState turns a HORIZONTAL_FACING about the
    // clicked face's axis, so only a top/bottom click turns it.
    if facing != Facing::None && click.hit.face[1] != 0 {
        let state = level.block_state(&*host, pos)?;
        let states = host.block_states();
        let current = state.property(&states, "facing").ok().flatten()?;
        let next = clockwise(current);
        if next != current
            && let Some(next_state) = state.with(&states, "facing", next).ok()
        {
            let written = level.set_block(
                host,
                pos,
                next_state,
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
            if written == Ok(true) {
                let pitch = random(host, level) + 0.5;
                sound(host, level, "create:wrench_rotate", pos, 0.25, 1.25 * pitch);
            }
        }
    }
    Some(InteractionResult::Success)
}

/// Whether the clicking player sneaks, as the block's `useItemOn` reads it.
fn player_sneaks(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    host.player(click.player)
        .and_then(|player| player.entity().is_shift_key_down(&*host))
        == Some(true)
}

fn random(host: &mut dyn ServerHost, level: LevelRef) -> f32 {
    level.with_random(host, |r| r.next_float()).unwrap_or(0.5)
}

fn sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    name: &str,
    pos: [i32; 3],
    volume: f32,
    pitch: f32,
) {
    let at = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, name, at, SoundSource::Blocks, volume, pitch, None);
}

#[crate::engine::part]
impl BlockPart for Declared {
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let (yaw, pitch, sneaking) = match event.context.source {
            PlacementSource::Player {
                yaw,
                pitch,
                sneaking,
            } => (yaw, pitch, sneaking),
            _ => (0.0, 0.0, false),
        };
        let facing = placement_facing(self.placement, yaw, pitch, sneaking)?;
        level
            .state_with_property(event.state, "facing", facing)
            .map(Some)
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        match self.click {
            ClickPolicy::Wrench => {
                let stack = click.stack?;
                if !is_wrench_stack(&*host, stack) {
                    return None;
                }
                wrench(host, &click, self.facing)
            }
            ClickPolicy::WrenchOnShift => {
                if !player_sneaks(host, click) {
                    // The block's own `useItemOn` answers SUCCESS: no wrench, no placement.
                    return Some(InteractionResult::Success);
                }
                let stack = click.stack?;
                if !is_wrench_stack(&*host, stack) {
                    return None;
                }
                wrench(host, &click, self.facing)
            }
            ClickPolicy::Swallow => Some(InteractionResult::Success),
            ClickPolicy::Pass => None,
        }
    }
}

/// The six inert blocks' parts, by their upstream classes' placement and click behaviour.
pub fn register(registrar: &mut dyn Registrar) {
    let blocks: [(&str, Declared); 6] = [
        // OvenBlock: no facing, IWrenchable, vanilla use.
        (
            "ratatouille:oven",
            Declared {
                facing: Facing::None,
                placement: Placement::None,
                click: ClickPolicy::Wrench,
            },
        ),
        // OvenFanBlock: HorizontalKineticBlock (faces the player), IWrenchable, its own
        // useItemOn.
        (
            "ratatouille:oven_fan",
            Declared {
                facing: Facing::Horizontal,
                placement: Placement::FacesPlayer,
                click: ClickPolicy::WrenchOnShift,
            },
        ),
        // CompostTowerBlock: no facing, IWrenchable, vanilla use.
        (
            "ratatouille:compost_tower",
            Declared {
                facing: Facing::None,
                placement: Placement::None,
                click: ClickPolicy::Wrench,
            },
        ),
        // SqueezeBasinBlock: HorizontalDirectionalBlock, its own placement and useItemOn.
        (
            "ratatouille:squeeze_basin",
            Declared {
                facing: Facing::Horizontal,
                placement: Placement::LookOrOpposite,
                click: ClickPolicy::Swallow,
            },
        ),
        // MechanicalDemolderBlock: HorizontalKineticBlock, not IWrenchable.
        (
            "ratatouille:mechanical_demolder",
            Declared {
                facing: Facing::Horizontal,
                placement: Placement::FacesPlayer,
                click: ClickPolicy::Pass,
            },
        ),
        // SpreaderBlock: DirectionalKineticBlock, its own placement, not IWrenchable.
        (
            "ratatouille:spreader",
            Declared {
                facing: Facing::All,
                placement: Placement::NearestLook,
                click: ClickPolicy::Pass,
            },
        ),
    ];
    for (id, declared) in blocks {
        let key = registrar.block_key(id);
        registrar.block_part(key, declared);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clockwise_turns_around_y() {
        assert_eq!(clockwise("north"), "east");
        assert_eq!(clockwise("east"), "south");
        assert_eq!(clockwise("south"), "west");
        assert_eq!(clockwise("west"), "north");
        assert_eq!(clockwise("up"), "up");
    }

    #[test]
    fn the_nearest_direction_is_the_dominant_look_axis() {
        assert_eq!(nearest(0.0, 0.0), "south");
        assert_eq!(nearest(180.0, 0.0), "north");
        assert_eq!(nearest(90.0, 0.0), "west");
        assert_eq!(nearest(-90.0, 0.0), "east");
        // Positive pitch looks down, as `Entity.getXRot` does.
        assert_eq!(nearest(0.0, 90.0), "down");
        assert_eq!(nearest(0.0, -90.0), "up");
    }

    #[test]
    fn placements_follow_upstream() {
        // HorizontalKineticBlock: facing the player.
        assert_eq!(
            placement_facing(Placement::FacesPlayer, 0.0, 0.0, false),
            Some("north")
        );
        // Basin/irrigation: the look, or away from it while sneaking.
        assert_eq!(
            placement_facing(Placement::LookOrOpposite, 0.0, 0.0, false),
            Some("south")
        );
        assert_eq!(
            placement_facing(Placement::LookOrOpposite, 0.0, 0.0, true),
            Some("north")
        );
        // Spreader: the nearest look, reversed unless sneaking.
        assert_eq!(
            placement_facing(Placement::NearestLook, 0.0, 90.0, false),
            Some("up")
        );
        assert_eq!(
            placement_facing(Placement::NearestLook, 0.0, 90.0, true),
            Some("down")
        );
        assert_eq!(placement_facing(Placement::None, 0.0, 0.0, false), None);
    }
}
