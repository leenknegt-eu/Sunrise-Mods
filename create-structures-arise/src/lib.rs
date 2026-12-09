//! Create: Structures Arise native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The upstream is mostly data: 28 Create-themed jigsaw structures with their template
//! pools, structure sets, biome tags and advancements. The converted data is committed in
//! `data/`; the structure NBT files and the other raw upstream files stay in the player's
//! own copy of the jar (`[[jar]]`).
//!
//! Its Java adds a server config that changes structure placement. Sunrise has no hook at a
//! structure start, but it lets a native mod contribute data-pack files, so the config's
//! switches and multipliers are applied to the structure sets as they load
//! ([`structure_sets`]). The parts of the upstream config that need a start-time check
//! (per-world biome and dimension lists, terrain sampling, brass-age block replacement)
//! are accepted by the config parser but have no effect here; see the README.

mod config;
mod structure_sets;

use mod_api::{
    self, ConfigEvent, ConfigKind, ConfigSnapshot, ConfigSpec, DataPackFilesEvent, Hooks,
    Registrar, RegistrationContext, ServerHost,
};
use std::sync::{Mutex, PoisonError};

/// The last loaded text of the server config, for `data_pack_files`.
static CONFIG_TEXT: Mutex<Option<String>> = Mutex::new(None);
/// Where the config file was read from, so an edited file is read fresh on the next load.
static CONFIG_PATH: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

fn remember(event: &ConfigEvent<'_>, snapshot: &ConfigSnapshot) {
    if matches!(
        event,
        ConfigEvent::Loading(_) | ConfigEvent::Reloading(_) | ConfigEvent::Unloading(_)
    ) {
        *CONFIG_TEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some(snapshot.text.clone());
        *CONFIG_PATH.lock().unwrap_or_else(PoisonError::into_inner) = Some(snapshot.path.clone());
    }
}

/// The loaded config, or the defaults before it loads.
fn settings() -> config::Settings {
    // The file on disk is the newest text; the listener's copy is the fallback.
    let path = CONFIG_PATH
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let text = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .or_else(|| {
            CONFIG_TEXT
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        });
    text.map_or_else(config::Settings::defaults, |text| {
        config::Settings::from_text(&text)
    })
}

#[derive(Default)]
struct StructuresArise;

#[mod_api::sunrise_mod]
impl Hooks for StructuresArise {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        // Upstream's file name and COMMON kind; the placement it changes is server-side.
        let spec = ConfigSpec::new(ConfigKind::Common, config::Settings::default_text())
            .file("create_structures_arise-server.toml");
        let listener = std::sync::Arc::new(
            |event: ConfigEvent<'_>, snapshot: &ConfigSnapshot| -> Result<(), String> {
                remember(&event, snapshot);
                Ok(())
            },
        );
        if let Err(error) = r.register_config(spec, Some(listener)) {
            log::error!("create_structures_arise: the server config is not registered: {error}");
        }
    }

    /// The structure sets, rewritten from the config before the world loads them.
    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.extend(structure_sets::files(&settings()));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_default_config_names_every_committed_structure_set() {
        let settings = super::config::Settings::defaults();
        assert_eq!(settings.structures.len(), super::structure_sets::SETS.len());
        for (name, _) in super::structure_sets::SETS {
            assert!(settings.structures.contains_key(*name), "{name}");
        }
    }

    #[test]
    fn without_a_loaded_config_the_defaults_apply() {
        assert_eq!(super::settings(), super::config::Settings::defaults());
    }
}
