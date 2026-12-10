//! The block loot tables, generated from the block list at load.
//!
//! The jar is All Rights Reserved, so its loot tables are not shipped or
//! converted: each block's table is written here from the port's own rules - a
//! casing or scaffolding drops itself, an encased form drops the Create kinetic
//! block it wraps - in the engine's `condition` form (`condition` with a
//! `type`, not the vanilla `conditions` array the engine never reads).

use crate::content;
use mod_api::DataPackFilesEvent;

/// The item a block of ours drops.
pub fn drop_of(id: &str) -> Option<String> {
    for (suffix, drop) in [
        ("_encased_large_cogwheel", "create:large_cogwheel"),
        ("_encased_cogwheel", "create:cogwheel"),
        ("_encased_shaft", "create:shaft"),
    ] {
        if id.ends_with(suffix) {
            return Some(drop.to_owned());
        }
    }
    id.starts_with("crystal_clear:").then(|| id.to_owned())
}

/// The loot table of one block, or `None` when it has none.
pub fn loot_table(id: &str) -> Option<String> {
    let drop = drop_of(id)?;
    let path = id.strip_prefix("crystal_clear:")?;
    Some(format!(
        "{{\"type\":\"minecraft:block\",\"pools\":[{{\"rolls\":1,\"condition\":{{\"type\":\"minecraft:survives_explosion\"}},\"entries\":[{{\"type\":\"minecraft:item\",\"name\":\"{drop}\"}}]}}],\"random_sequence\":\"crystal_clear:blocks/{path}\"}}"
    ))
}

/// For `data_pack_files`: contribute every block's table.
pub fn contribute(event: &mut DataPackFilesEvent<'_>) {
    for id in content::ALL_BLOCKS {
        let Some(table) = loot_table(id) else {
            continue;
        };
        let path = id.strip_prefix("crystal_clear:").unwrap_or(id);
        event.files.push((
            format!("loot_table/crystal_clear:blocks/{path}"),
            table.into_bytes(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::Value;

    fn parsed(id: &str) -> Value {
        mod_api::serde_json::from_str(&loot_table(id).unwrap()).unwrap()
    }

    #[test]
    fn a_casing_and_a_scaffolding_drop_themselves() {
        assert_eq!(
            drop_of("crystal_clear:andesite_glass_casing"),
            Some("crystal_clear:andesite_glass_casing".into())
        );
        assert_eq!(
            drop_of("crystal_clear:brass_clear_glass_scaffolding"),
            Some("crystal_clear:brass_clear_glass_scaffolding".into())
        );
    }

    #[test]
    fn an_encased_form_drops_its_create_kinetic_block() {
        assert_eq!(
            drop_of("crystal_clear:andesite_glass_encased_shaft"),
            Some("create:shaft".into())
        );
        assert_eq!(
            drop_of("crystal_clear:train_clear_glass_encased_cogwheel"),
            Some("create:cogwheel".into())
        );
        // The large form is matched before the small one.
        assert_eq!(
            drop_of("crystal_clear:brass_glass_encased_large_cogwheel"),
            Some("create:large_cogwheel".into())
        );
    }

    #[test]
    fn every_block_has_a_table_in_the_engines_condition_form() {
        for id in content::ALL_BLOCKS {
            let table = parsed(id);
            let pool = &table["pools"][0];
            // The engine reads `condition` with a `type`; the vanilla
            // `conditions` array is silently ignored.
            assert_eq!(pool["condition"]["type"], "minecraft:survives_explosion");
            assert!(pool["conditions"].is_null(), "{id}");
            assert_eq!(pool["entries"][0]["name"], drop_of(id).unwrap().as_str());
            assert_eq!(
                table["random_sequence"],
                format!("crystal_clear:blocks/{}", id.strip_prefix("crystal_clear:").unwrap())
            );
        }
        assert_eq!(loot_table("minecraft:stone"), None);
    }
}
