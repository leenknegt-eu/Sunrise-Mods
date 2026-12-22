//! The item tags the mod reads, as id sets refreshed on every tag reload, so names and
//! block rules can test membership with or without a host.

use crate::ids;
use mod_api::*;
use std::collections::HashSet;
use std::sync::{LazyLock, RwLock};

#[derive(Debug, Default)]
pub struct ItemTags {
    pub sandwich_bread: HashSet<String>,
    pub burger_buns: HashSet<String>,
}

static TAGS: LazyLock<RwLock<ItemTags>> = LazyLock::new(|| RwLock::new(ItemTags::default()));

fn members(context: &dyn ReloadContext, tag: &str) -> HashSet<String> {
    let mut members = HashSet::new();
    let _ = context.visit_registry_entries("minecraft:item", &mut |id| {
        if let Some(entry) = context.registry_entry("minecraft:item", id)
            && context.registry_entry_in_tag(&entry, tag) == Some(true)
        {
            members.insert(id.to_owned());
        }
        std::ops::ControlFlow::Continue(())
    });
    members
}

/// Rebuild the sets from the current tags (`TagsUpdatedEvent`).
pub fn refresh(context: &dyn ReloadContext) {
    let next = ItemTags {
        sandwich_bread: members(context, ids::SANDWICH_BREAD),
        burger_buns: members(context, ids::BURGER_BUNS),
    };
    let mut current = TAGS
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *current = next;
}

/// Whether the tag `tag` has any bound members in the last snapshot.
pub fn tag_has_members(tag: &str) -> bool {
    let tags = TAGS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    match tag {
        t if t == ids::SANDWICH_BREAD => !tags.sandwich_bread.is_empty(),
        t if t == ids::BURGER_BUNS => !tags.burger_buns.is_empty(),
        _ => false,
    }
}

/// Whether the item `id` is in the item tag `tag` (a full tag id).
pub fn item_in_tag(id: &str, tag: &str) -> bool {
    let tags = TAGS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    match tag {
        t if t == ids::SANDWICH_BREAD => tags.sandwich_bread.contains(id),
        t if t == ids::BURGER_BUNS => tags.burger_buns.contains(id),
        _ => false,
    }
}

/// Whether `item` is in the item tag `tag`, with a host to name the item.
pub fn item_key_in_tag(host: &dyn Host, item: ItemKey, tag: &str) -> bool {
    item.id(host).is_some_and(|id| item_in_tag(id, tag))
}

/// Runs `test` with `snapshot` as the tags. One at a time: the snapshot is the process's.
#[cfg(test)]
pub fn with_tags(snapshot: ItemTags, test: impl FnOnce()) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *TAGS
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = snapshot;
    test();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_reads_the_refreshed_sets() {
        let snapshot = ItemTags {
            sandwich_bread: ["a:bread".to_owned()].into_iter().collect(),
            burger_buns: ["a:bun".to_owned()].into_iter().collect(),
        };
        with_tags(snapshot, || {
            assert!(item_in_tag("a:bread", ids::SANDWICH_BREAD));
            assert!(!item_in_tag("a:bun", ids::SANDWICH_BREAD));
            assert!(item_in_tag("a:bun", ids::BURGER_BUNS));
            assert!(!item_in_tag("a:other", ids::BURGER_BUNS));
            assert!(!item_in_tag("a:bread", "a:unknown"));
            assert!(tag_has_members(ids::SANDWICH_BREAD));
            assert!(!tag_has_members("a:unknown"));
        });
    }
}
