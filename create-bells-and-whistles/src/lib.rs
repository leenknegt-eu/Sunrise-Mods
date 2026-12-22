//! Create: Bells & Whistles native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod placement;

use engine::{headlight_placement, wrench_target};
use mod_api::{
    self, BlockPart, BlockState, BlockUpdateFlags, Direction, Flow, Hand, Hooks, Host,
    HostBlockStates, HostSide, InteractionResult, ItemStack, LevelSide, PlacementSource,
    RightClickBlockEvent, SoundSource, StateForPlacementEvent,
};

#[cfg(not(test))]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

struct HeadlightPart;

#[mod_api::sunrise_part]
impl BlockPart for HeadlightPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let yaw = match event.context.source {
            PlacementSource::Player { yaw, .. } => yaw,
            _ => 0.0,
        };
        let clicked = match event.context.face {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
        };
        let (face, facing) = headlight_placement(clicked, yaw);
        let state = level
            .state_with_property(event.state, "face", face)
            .unwrap_or(event.state);
        let state = level
            .state_with_property(state, "facing", facing)
            .unwrap_or(state);
        Some(Some(state))
    }
}

#[derive(Default)]
struct BellsAndWhistles;

fn step_attaches_toward(properties: &[(String, String)], support: Direction) -> bool {
    let facing = match support {
        Direction::North => "south",
        Direction::South => "north",
        Direction::West => "east",
        Direction::East => "west",
        _ => return false,
    };
    properties
        .iter()
        .any(|(key, value)| key == "facing" && value == facing)
}

#[test]
fn steps_attach_only_to_their_backing_block() {
    for (facing, expected) in [
        ("north", Direction::South),
        ("south", Direction::North),
        ("west", Direction::East),
        ("east", Direction::West),
    ] {
        let properties = [
            ("facing".into(), facing.into()),
            ("waterlogged".into(), "true".into()),
        ];
        for support in Direction::ALL {
            assert_eq!(
                step_attaches_toward(&properties, support),
                support == expected
            );
        }
    }
    assert!(!step_attaches_toward(&[], Direction::North));
}

#[mod_api::sunrise_mod]
impl Hooks for BellsAndWhistles {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        let headlight = r.block_key("bellsandwhistles:headlight");
        r.block_part(headlight, HeadlightPart);
        #[cfg(not(test))]
        for metal in ["andesite", "brass", "copper"] {
            for step in ["bogie_steps", "door_step"] {
                create::api::contraptions::register_attachment(
                    r,
                    &format!("bellsandwhistles:{metal}_{step}"),
                    step_attaches_toward,
                )
                .expect("valid Bells & Whistles step id");
            }
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        if !click.stack.is_some_and(|s| is_wrench(&*host, s)) {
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
        if !block_id.starts_with("bellsandwhistles:") {
            return Flow::Continue;
        }
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let next_state = {
            let facts = host.block_states();
            wrench_target(&block_id, sneaking, |p| {
                state.property(&facts, p).ok().flatten()
            })
            .and_then(|(prop, val)| state.with(&facts, prop, val).ok())
        };
        if let Some(next_state) = next_state {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, next_state, flags);
            level.play_sound(
                host,
                "minecraft:block.lever.click",
                [
                    f64::from(click.pos[0]) + 0.5,
                    f64::from(click.pos[1]) + 0.5,
                    f64::from(click.pos[2]) + 0.5,
                ],
                SoundSource::Blocks,
                0.7,
                1.2,
                None,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("bellsandwhistles", Box::new(super::BellsAndWhistles))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
