//! Upstream's server config (`DCServerConfig`): one key, `mechanicalCutter.basinProcessing`.
//!
//! The engine hands the file's text back when it loads or reloads; the value is parsed here.
//! Until a file loads, the default answers.

use std::sync::atomic::{AtomicBool, Ordering};

/// The server config's default text: upstream's section, key, comment and default.
pub const SERVER_DEFAULT: &str = "\
[mechanicalCutter]
\t# Whether the Mechanical Cutter also processes items placed in a Basin two blocks
\t# below it, the same way Create's own Mechanical Press does. Disable this to keep
\t# the Cutter limited to belt/depot and world item processing only.
\tbasinProcessing = true
";

static BASIN_PROCESSING: AtomicBool = AtomicBool::new(true);

/// Registers the server config, read on load and reload.
pub fn register(r: &mut dyn mod_api::Registrar) {
    use mod_api::{ConfigEvent, ConfigKind, ConfigSpec};
    use std::sync::Arc;
    let listener = Arc::new(
        |event: ConfigEvent<'_>, snapshot: &mod_api::ConfigSnapshot| {
            if matches!(event, ConfigEvent::Loading(_) | ConfigEvent::Reloading(_)) {
                set_server(&snapshot.text);
            }
            Ok(())
        },
    );
    if let Err(e) = r.register_config(
        ConfigSpec::new(ConfigKind::Server, SERVER_DEFAULT),
        Some(listener),
    ) {
        log::error!("delightfulcreators: the server config was refused: {e:?}");
    }
}

/// Reads a loaded file's text.
pub fn set_server(text: &str) {
    BASIN_PROCESSING.store(read_basin_processing(text), Ordering::Relaxed);
}

/// `mechanicalCutter.basinProcessing`: whether the Cutter processes a basin two below it.
pub fn basin_processing() -> bool {
    BASIN_PROCESSING.load(Ordering::Relaxed)
}

/// The `basinProcessing` value under `[mechanicalCutter]`, as NeoForge's TOML spec reads it;
/// a missing or unreadable value keeps upstream's default, `true`.
fn read_basin_processing(text: &str) -> bool {
    let mut section = String::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if section == "mechanicalCutter" && key.trim() == "basinProcessing" {
            match value.trim() {
                "true" => return true,
                "false" => return false,
                _ => {}
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_reads_from_its_section_and_defaults_to_true() {
        assert!(read_basin_processing(SERVER_DEFAULT));
        assert!(!read_basin_processing(
            "[mechanicalCutter]\n\t# a comment\n\tbasinProcessing = false\n"
        ));
        assert!(!read_basin_processing(
            "[mechanicalCutter]\nbasinProcessing = false # trailing\n"
        ));
        // Another section's key, an unreadable value and an empty file keep the default.
        assert!(read_basin_processing("[other]\nbasinProcessing = false\n"));
        assert!(read_basin_processing(
            "[mechanicalCutter]\nbasinProcessing = maybe\n"
        ));
        assert!(read_basin_processing(""));
    }

    /// The global is process-wide; one test touches it.
    #[test]
    fn a_loaded_file_sets_the_value() {
        set_server("[mechanicalCutter]\nbasinProcessing = false\n");
        assert!(!basin_processing());
        set_server(SERVER_DEFAULT);
        assert!(basin_processing());
    }
}
