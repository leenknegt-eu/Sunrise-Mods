//! The jar's data files, converted in memory from the player's own copy of it.
//!
//! The upstream licence is treated as all rights reserved, so nothing converted is
//! shipped: a reload listener reads the jar's files from the pack stack, [`convert`]
//! rewrites the ones 26.3 no longer reads as they are, and `data_pack_files` adds the
//! results under their own paths, above the jar's originals. The world's own data packs
//! still override both.

use crate::convert;
use mod_api::{
    AddServerReloadListenersEvent, DataPackFilesEvent, FileToIdConverter, Identifier,
    ReloadResourceError, ServerReloadContext, ServerReloadListener,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// The mod's namespace: the jar's files, and the mod's own.
pub const NAMESPACE: &str = "create_ltab";

/// What the listeners converted, by kind, waiting for the tables' build that follows
/// them. Each listener owns one kind's entry and replaces it on every prepare.
/// A static, not mod state: the hooks of one reload need not run on the same object.
static CONVERTED: Mutex<BTreeMap<Kind, Vec<(String, Vec<u8>)>>> = Mutex::new(BTreeMap::new());

fn converted() -> MutexGuard<'static, BTreeMap<Kind, Vec<(String, Vec<u8>)>>> {
    CONVERTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One directory of the jar that needs converting, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Predicate,
    LootTable,
    ProcessorList,
    TemplatePool,
    Function,
    Recipe,
}

impl Kind {
    /// Every kind, in the order the listeners are registered.
    pub const ALL: [Kind; 6] = [
        Kind::Predicate,
        Kind::LootTable,
        Kind::ProcessorList,
        Kind::TemplatePool,
        Kind::Function,
        Kind::Recipe,
    ];

    /// The data-pack folder, as a contributed file's key names it.
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Predicate => "predicate",
            Kind::LootTable => "loot_table",
            Kind::ProcessorList => "worldgen/processor_list",
            Kind::TemplatePool => "worldgen/template_pool",
            Kind::Function => "function",
            Kind::Recipe => "recipe",
        }
    }

    /// The listener name: the mod's namespace, so a log line names the port.
    pub fn listener(self) -> &'static str {
        match self {
            Kind::Predicate => "create_ltab:predicates",
            Kind::LootTable => "create_ltab:loot_tables",
            Kind::ProcessorList => "create_ltab:processor_lists",
            Kind::TemplatePool => "create_ltab:template_pools",
            Kind::Function => "create_ltab:functions",
            Kind::Recipe => "create_ltab:recipes",
        }
    }

    /// The file converter. Functions have none: `data_pack_files` writes every
    /// contributed file as `<kind>/<id>.json`, so a `.mcfunction` cannot be delivered
    /// (the run's log says `function/... is not JSON, skipped`), and its converter is
    /// kept for when the API can carry one.
    fn converter(self) -> Option<FileToIdConverter> {
        match self {
            Kind::Function => None,
            other => FileToIdConverter::json(other.folder()).ok(),
        }
    }

    /// Whether this file is the jar's to convert: its own namespace, and for the one
    /// recipe the jar adds, the id it is written under.
    pub fn keep(self, id: &Identifier) -> bool {
        match self {
            Kind::Recipe => id.namespace() == "create" && id.path() == "potion_of_luck1",
            _ => id.namespace() == NAMESPACE,
        }
    }

    /// The converted bytes, or `None` when the file already loads as it is.
    pub fn convert(self, bytes: &[u8]) -> Option<Vec<u8>> {
        match self {
            Kind::Predicate => convert::predicate(bytes),
            Kind::LootTable => convert::loot_table(bytes),
            Kind::ProcessorList | Kind::TemplatePool => convert::block_states(bytes),
            Kind::Function => convert::function(bytes),
            Kind::Recipe => convert::recipe(bytes),
        }
    }
}

/// A reload listener over one converted kind.
struct JarFiles {
    kind: Kind,
}

impl ServerReloadListener for JarFiles {
    /// The tables are built between the prepares and the applies, so the result is left
    /// where `data_pack_files` finds it.
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        log::warn!("create_ltab: prepare {}", self.kind.folder());
        let mut files = Vec::new();
        for id in context.list() {
            if !self.kind.keep(id) {
                continue;
            }
            let Some(bytes) = context.read(id) else {
                continue;
            };
            match self.kind.convert(bytes) {
                Some(converted) => files.push((
                    format!("{}/{}:{}", self.kind.folder(), id.namespace(), id.path()),
                    converted,
                )),
                None => log::debug!(
                    "create_ltab: {}:{} needs no conversion",
                    id.namespace(),
                    id.path()
                ),
            }
        }
        log::warn!(
            "create_ltab: prepared {} of the jar's {} files",
            files.len(),
            self.kind.folder()
        );
        converted().insert(self.kind, files);
        Ok(Box::new(|| {}))
    }
}

/// Registers one listener per converted kind.
pub fn listen(event: &mut AddServerReloadListenersEvent<'_>) {
    log::warn!("create_ltab: registering listeners");
    for kind in Kind::ALL {
        let (Some(converter), Ok(name)) = (kind.converter(), Identifier::parse(kind.listener()))
        else {
            continue;
        };
        let listener = Arc::new(JarFiles { kind });
        if let Err(error) = event.listeners.add_listener(name, converter, listener) {
            log::error!("create_ltab: {} won't load: {error}", kind.listener());
        }
    }
}

/// The tags upstream names that 26.3 no longer has. The game treats a missing tag as
/// empty, which 26.3 only does for entries marked optional, so an empty tag of the same
/// name keeps upstream's references binding (they join nothing, as a missing tag does).
const MISSING_TAGS: &[(&str, &str)] = &[(
    "tags/worldgen/biome/minecraft:has_closer_water_fog",
    r#"{"values":[]}"#,
)];

/// Adds the converted files to the load.
pub fn contribute(event: &mut DataPackFilesEvent<'_>) {
    let converted = converted();
    log::warn!(
        "create_ltab: contributing {} kinds: {:?}",
        converted.len(),
        converted
            .iter()
            .map(|(kind, files)| (kind.folder(), files.len()))
            .collect::<Vec<_>>()
    );
    for files in converted.values() {
        event.files.extend(files.iter().cloned());
    }
    drop(converted);
    for (key, text) in MISSING_TAGS {
        event
            .files
            .push(((*key).to_owned(), text.as_bytes().to_vec()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_jars_files_are_kept() {
        let id = |text: &str| Identifier::parse(text).unwrap();
        assert!(Kind::Predicate.keep(&id("create_ltab:random_chance")));
        assert!(!Kind::Predicate.keep(&id("minecraft:random_chance")));
        assert!(Kind::Recipe.keep(&id("create:potion_of_luck1")));
        assert!(!Kind::Recipe.keep(&id("create:crushing/andesite")));
        assert!(!Kind::Recipe.keep(&id("create_ltab:potion_of_luck1")));
    }

    #[test]
    fn every_kind_has_a_folder_and_only_json_kinds_a_converter() {
        for kind in Kind::ALL {
            assert_eq!(kind.converter().is_none(), kind == Kind::Function, "{kind:?}");
            assert!(!kind.folder().is_empty());
            assert!(Identifier::parse(kind.listener()).is_ok());
        }
    }

    #[test]
    fn contributed_files_use_the_pack_key_form() {
        // `<kind>/<namespace>:<path>`, as `data_packs` splits it back into a file path.
        let key = format!(
            "{}/{}:{}",
            Kind::ProcessorList.folder(),
            NAMESPACE,
            "mossify_70"
        );
        assert_eq!(key, "worldgen/processor_list/create_ltab:mossify_70");
        let (kind_and_namespace, path) = key.split_once(':').unwrap();
        let (kind, namespace) = kind_and_namespace.rsplit_once('/').unwrap();
        assert_eq!(
            (kind, namespace, path),
            ("worldgen/processor_list", "create_ltab", "mossify_70")
        );
    }
}
