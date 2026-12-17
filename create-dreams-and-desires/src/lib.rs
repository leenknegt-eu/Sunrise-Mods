//! Create: Dreams & Desires native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod fan;
mod fan_recipes;
mod machines;
mod placement;

use engine::{DNDESIRES_RECIPE_TYPES, cycle_axis, omni_shaft_property, rotate_horizontal};
use mod_api::{
    self, BlockUpdateFlags, Direction, Flow, Hand, Hooks, HostBlockStates, HostSide,
    InteractionResult, Registrar, RegistrationContext, ReloadContext, RightClickBlockEvent,
    SoundSource, TagsUpdateCause, TagsUpdatedEvent, Text,
};

#[derive(Default)]
struct DreamsAndDesires;

fn clicked_face(face: [i32; 3]) -> Direction {
    match face {
        [0, -1, 0] => Direction::Down,
        [0, 1, 0] => Direction::Up,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        _ => Direction::East,
    }
}

#[mod_api::sunrise_mod]
impl Hooks for DreamsAndDesires {
    fn standalone_models(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, &machines::PARTIAL_MODELS);
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, &machines::PARTIAL_MODELS);
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        #[cfg(not(test))]
        fan::register(r);
        placement::register(r);
        machines::register(r);
        for id in DNDESIRES_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
    }

    /// Upstream's `create:fan_transparent` entries (its sails and catalyst tags), which a Sunrise
    /// addon cannot ship in Create's namespace.
    fn data_pack_files(&self, _: &mut dyn mod_api::ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        fan_recipes::contribute_transparency(event.files, &fan::FAN_TRANSPARENT);
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            machines::load(cx);
            fan_recipes::load(cx, &fan::FANS.map(fan::Fan::id));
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
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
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
        if !block_id.starts_with("dndesires:") {
            return Flow::Continue;
        }

        // Bare-hand click on Cog Cranks, Creative Gear Motor, Omni Speed Controller, or Multimeter.
        if held_id.is_none() {
            if matches!(
                block_id.as_str(),
                "dndesires:cog_crank" | "dndesires:large_cog_crank"
            ) && machines::crank_click(host, level, click.pos)
            {
                level.play_sound(
                    host,
                    "minecraft:block.wood.click",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    0.7,
                    1.1,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if block_id == "dndesires:creative_gear_motor"
                && let Some(player) = host.player(click.player)
            {
                let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
                if let Some(rpm) =
                    machines::cycle_creative_motor(host, level, click.pos, sneaking)
                {
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "dndesires.sunrise.creative_gear_motor",
                            vec![Text::literal(rpm.to_string())],
                        ),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
            if block_id == "dndesires:omni_speed_controller"
                && let Some(player) = host.player(click.player)
            {
                let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
                if let Some(ratio) =
                    machines::cycle_omni_speed_controller(host, level, click.pos, sneaking)
                {
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "dndesires.sunrise.omni_speed_controller",
                            vec![Text::literal(format!("{ratio:.1}"))],
                        ),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
            if block_id == "dndesires:multimeter"
                && let Some(player) = host.player(click.player)
            {
                let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, click.pos);
                let msg = if let Some(s) = create_kinetics::stress(level, click.pos) {
                    let key = if s.overstressed {
                        "dndesires.sunrise.multimeter_stress_over"
                    } else {
                        "dndesires.sunrise.multimeter_stress"
                    };
                    Text::translate(
                        key,
                        vec![
                            Text::literal(format!("{rpm:.0}")),
                            Text::literal(format!("{:.0}", s.impact)),
                            Text::literal(format!("{:.0}", s.capacity)),
                        ],
                    )
                } else {
                    Text::translate(
                        "dndesires.sunrise.multimeter",
                        vec![Text::literal(format!("{rpm:.0}"))],
                    )
                };
                let _ = player.action_bar(host, msg);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        if held_id.as_deref() != Some("create:wrench") {
            return Flow::Continue;
        }

        // Wrench on omni_gearbox toggles the clicked face's shaft boolean (or opposite when sneaking).
        if block_id == "dndesires:omni_gearbox" {
            let sneaking = host
                .player(click.player)
                .and_then(|p| p.entity().is_shift_key_down(&*host))
                == Some(true);
            let raw_dir = clicked_face(click.hit.face);
            let target_dir = if sneaking {
                create_kinetics::opposite(raw_dir)
            } else {
                raw_dir
            };
            let prop = omni_shaft_property(target_dir);
            let toggled = {
                let facts = host.block_states();
                let cur = state.property(&facts, prop).ok().flatten() == Some("true");
                let next_val = if cur { "false" } else { "true" };
                state.with(&facts, prop, next_val).ok().map(|ns| (ns, !cur))
            };
            if let Some((next_state, enabled)) = toggled {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, flags);
                let _ = create_kinetics::refresh(host, level, click.pos);
                if let Some(player) = host.player(click.player) {
                    let state_key = if enabled {
                        "dndesires.sunrise.enabled"
                    } else {
                        "dndesires.sunrise.disabled"
                    };
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "dndesires.sunrise.omni_gearbox_toggle",
                            vec![
                                Text::literal(prop.to_owned()),
                                Text::translate(state_key, vec![]),
                            ],
                        ),
                    );
                }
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
        }

        let next_state = {
            let facts = host.block_states();
            if let Ok(Some(axis)) = state.property(&facts, "axis") {
                if matches!(axis, "x" | "y" | "z") {
                    state.with(&facts, "axis", cycle_axis(axis)).ok()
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
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, next_state, flags);
            let _ = create_kinetics::refresh(host, level, click.pos);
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
mod tests {
    use std::path::Path;

    #[test]
    fn kinetic_and_machine_blocks_have_shapes_and_tool_templates() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/dndesires/sunrise");
        for block in [
            "omni_gearbox",
            "omni_speed_controller",
            "powered_flywheel",
            "industrial_fan",
            "stirling_engine",
            "multimeter",
            "gold_mixer",
            "hydraulic_press",
            "smart_hopper",
            "fluid_hatch",
            "fluid_gauge",
            "roll_table",
            "spud_sentry",
        ] {
            let b: mod_api::serde_json::Value = mod_api::serde_json::from_str(
                &std::fs::read_to_string(root.join(format!("block/{block}.json"))).unwrap(),
            )
            .unwrap();
            assert!(b.get("shapes").is_some(), "{block} missing shapes");
        }
        let og: mod_api::serde_json::Value = mod_api::serde_json::from_str(
            &std::fs::read_to_string(root.join("block/omni_gearbox.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(og["default_state"]["north_shaft"], "true");
        assert_eq!(og["default_state"]["south_shaft"], "true");

        let saw: mod_api::serde_json::Value = mod_api::serde_json::from_str(
            &std::fs::read_to_string(root.join("item/handheld_saw.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(saw["template"], "minecraft:diamond_axe");
    }

    #[test]
    fn lang_file_contains_only_sunrise_keys() {
        let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(
            &std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/dndesires/lang/en_us.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let obj = v.as_object().unwrap();
        assert!(obj.keys().all(|k| k.starts_with("dndesires.sunrise.")));
        assert!(obj.contains_key("dndesires.sunrise.omni_gearbox_toggle"));
    }
}
