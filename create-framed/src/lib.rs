//! Create: Framed native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Declares all 489 colored, tinted, and reinforced framed glass blocks, panes, doors, and
//! trapdoors, with `create:wrench` horizontal rotation support.

mod placement;

use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, Host, HostBlockStates, HostSide, InteractionResult,
    ItemStack, RightClickBlockEvent, SoundSource,
};

#[cfg(not(test))]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn rotate_horizontal_axis(axis: &str) -> &'static str {
    match axis {
        "x" => "z",
        _ => "x",
    }
}

pub fn door_other_half_offset(half: &str) -> Option<[i32; 3]> {
    match half {
        "lower" => Some([0, 1, 0]),
        "upper" => Some([0, -1, 0]),
        _ => None,
    }
}

#[derive(Default)]
struct CreateFramed;

/// `overrides.json` as `data_pack_files` takes it: each file by its key.
fn overrides() -> Vec<(String, Vec<u8>)> {
    let files: mod_api::serde_json::Map<String, mod_api::serde_json::Value> =
        mod_api::serde_json::from_str(include_str!("overrides.json")).unwrap_or_default();
    files
        .into_iter()
        .map(|(key, file)| (key, file.to_string().into_bytes()))
        .collect()
}

#[mod_api::sunrise_mod]
impl Hooks for CreateFramed {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
    }

    /// The jar's loot tables and advancements in other mods' namespaces, in 26.3's form. A mod's
    /// `data/` may not hold them (`tools/upgrade-jar-data`).
    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        event.files.extend(overrides());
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
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        if !block_id.starts_with("createframed:") {
            return Flow::Continue;
        }
        let facts = host.block_states();
        let facing = state.property(&facts, "facing").ok().flatten().map(str::to_owned);
        let axis = state.property(&facts, "axis").ok().flatten().map(str::to_owned);
        let half = state.property(&facts, "half").ok().flatten().map(str::to_owned);

        let (next_state, other_half) = if let Some(ref f) = facing {
            let rotated = rotate_horizontal(f);
            let next = state.with(&facts, "facing", rotated).ok();
            let other = half
                .as_deref()
                .and_then(door_other_half_offset)
                .and_then(|off| {
                    let other_pos = [
                        click.pos[0] + off[0],
                        click.pos[1] + off[1],
                        click.pos[2] + off[2],
                    ];
                    let other_state = level.block_state(&*host, other_pos)?;
                    if other_state.block().id(&*host) != Some(block_id.as_str()) {
                        return None;
                    }
                    let next_other = other_state.with(&facts, "facing", rotated).ok()?;
                    Some((other_pos, next_other))
                });
            (next, other)
        } else if let Some(ref a) = axis {
            let rotated = rotate_horizontal_axis(a);
            (state.with(&facts, "axis", rotated).ok(), None)
        } else {
            (None, None)
        };

        if let Some(next_state) = next_state {
            if let Some((other_pos, next_other)) = other_half {
                // Update both door halves with KNOWN_SHAPE so vanilla double-block validation
                // doesn't break the opposite half mid-update.
                let safe_flags = BlockUpdateFlags::KNOWN_SHAPE | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, safe_flags);
                let _ = level.set_block(host, other_pos, next_other, safe_flags);
            } else {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, flags);
            }
            let sound = if block_id.contains("cardboard") || block_id.contains("karpboard") {
                "minecraft:block.wood.place"
            } else {
                "minecraft:block.glass.place"
            };
            level.play_sound(
                host,
                sound,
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
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn rotates_framed_doors_trapdoors_and_cardboard() {
        assert_eq!(super::rotate_horizontal("north"), "east");
        assert_eq!(super::rotate_horizontal("east"), "south");
        assert_eq!(super::rotate_horizontal("south"), "west");
        assert_eq!(super::rotate_horizontal("west"), "north");
        assert_eq!(super::rotate_horizontal_axis("x"), "z");
        assert_eq!(super::rotate_horizontal_axis("z"), "x");
        assert_eq!(super::door_other_half_offset("lower"), Some([0, 1, 0]));
        assert_eq!(super::door_other_half_offset("upper"), Some([0, -1, 0]));
        assert_eq!(super::door_other_half_offset("invalid"), None);
    }

    #[test]
    fn every_block_has_a_loot_table() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/createframed");
        let blocks = std::fs::read_dir(data.join("sunrise/block")).unwrap();
        for entry in blocks {
            let name = entry.unwrap().file_name();
            assert!(
                data.join("loot_table/blocks").join(&name).exists(),
                "{name:?} has no loot table"
            );
        }
    }

    #[test]
    fn block_definitions_have_fixed_templates_visibility_and_light() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/createframed/sunrise/block");
        let mut doors = 0usize;
        let mut trapdoors = 0usize;
        let mut tinted_full = 0usize;
        let mut radon = 0usize;
        for entry in std::fs::read_dir(&dir).expect("read block dir") {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap();
            let v: mod_api::serde_json::Value =
                mod_api::serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if name.ends_with("_door") {
                assert_eq!(v["template"], "minecraft:oak_door", "{name}");
                assert_eq!(v["default_state"]["visible"], "true", "{name}");
                // The oak door template supplies the vanilla door shapes; an override would have to
                // know Create's sliding-door geometry, which the port does not have.
                assert!(v.get("shapes").is_none(), "{name} should keep the oak door shapes");
                doors += 1;
            } else if name.ends_with("_trapdoor") {
                assert_eq!(v["template"], "minecraft:oak_trapdoor", "{name}");
                trapdoors += 1;
            } else if name.starts_with("framed_radon_lamp_") {
                assert_eq!(v["properties"]["light"], 15, "{name}");
                radon += 1;
            } else if name.contains("tinted") && !name.ends_with("_pane") {
                assert_eq!(v["template"], "minecraft:tinted_glass", "{name}");
                tinted_full += 1;
            }
        }
        assert_eq!(doors, 33);
        assert_eq!(trapdoors, 33);
        assert_eq!(tinted_full, 4);
        assert_eq!(radon, 16);
    }
}

#[cfg(test)]
mod overrides_tests {
    #[test]
    fn the_overrides_parse_and_are_keyed_for_the_hook() {
        let files = super::overrides();
        assert!(!files.is_empty());
        assert!(
            files
                .iter()
                .all(|(key, _)| key.contains('/') && key.contains(':'))
        );
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createframed", Box::new(super::CreateFramed))]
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
