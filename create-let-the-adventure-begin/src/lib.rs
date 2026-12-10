//! Create: Let The Adventure Begin native mod for Sunrise, compatible with
//! `create-sunrise`.
//!
//! The upstream is a data pack: 62 structures (28 jigsaw structure definitions) with
//! their template pools and NBT pieces, structure sets, two processor lists, loot tables,
//! advancements, functions, enchantments and one Create mixing recipe. The pack's files
//! are read from the player's own copy of the jar (`[[jar]]`), which the licence rule
//! keeps the only copy: nothing upstream is committed here.
//!
//! 26.3 still reads most of the pack as 1.21.1 wrote it. The parts it does not are
//! converted in memory at load time ([`convert`], [`jar_data`]): predicates' `condition`
//! key, processor and inline pool block states written as `Name`/`Properties`, functions'
//! old gamerule names, the jar's one recipe with an old ingredient form, and a vanilla
//! biome tag upstream names that 26.3 removed.

mod convert;
mod jar_data;

use mod_api::{self, Hooks};

#[derive(Default)]
struct LetTheAdventureBegin;

#[mod_api::sunrise_mod]
impl Hooks for LetTheAdventureBegin {
    fn register(
        &self,
        _r: &mut dyn mod_api::Registrar,
        _context: &mod_api::RegistrationContext,
    ) {
        log::warn!("create_ltab: register");
    }

    /// The jar's data is read and converted here, before the world's tables are built.
    fn add_server_reload_listeners(
        &self,
        _context: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_data::listen(event);
    }

    /// Adds the converted files above the jar's originals; the world's packs still win.
    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_data::contribute(event);
    }
}
