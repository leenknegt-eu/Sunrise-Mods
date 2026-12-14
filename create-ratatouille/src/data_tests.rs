//! The shipped declaration files, checked against what the upstream jar registers.

#[cfg(test)]
mod tests {
    use mod_api::serde_json::Value;
    use std::collections::BTreeSet;

    fn read(path: &str) -> Value {
        let root = env!("CARGO_MANIFEST_DIR");
        let text = std::fs::read_to_string(format!("{root}/data/ratatouille/{path}"))
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        mod_api::serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn names(dir: &str) -> BTreeSet<String> {
        let root = env!("CARGO_MANIFEST_DIR");
        std::fs::read_dir(format!("{root}/data/ratatouille/sunrise/{dir}"))
            .unwrap()
            .map(|entry| {
                let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                name.trim_end_matches(".json").to_owned()
            })
            .collect()
    }

    /// CRFluids 1.4.1: seven standard fluids get a source, block and bucket; `cocoa_liquor`
    /// is a standard fluid with neither, and `compost_fluid` is virtual.
    #[test]
    fn the_world_fluids_are_the_seven_the_jar_registers() {
        let expected: BTreeSet<String> = [
            "bio_gas",
            "cake_batter",
            "compost_residue_fluid",
            "compost_tea",
            "egg_yolk",
            "melon_juice_fluid",
            "mince_meat",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let declared = names("fluid");
        assert_eq!(
            declared,
            expected
                .iter()
                .cloned()
                .chain(["cocoa_liquor".to_owned(), "compost_fluid".to_owned()])
                .collect()
        );
        let world: BTreeSet<String> = declared
            .iter()
            .filter(|name| {
                read(&format!("sunrise/fluid/{name}.json"))
                    .get("world")
                    .is_some()
            })
            .cloned()
            .collect();
        assert_eq!(world, expected);
    }

    /// The creative tab lists every block, item and bucket once, and no item that isn't
    /// declared (a virtual fluid has no bucket).
    #[test]
    fn the_creative_tab_lists_declared_content_only() {
        let tab = read("sunrise/creative_tab/base.json");
        let listed: Vec<String> = tab["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let unique: BTreeSet<&String> = listed.iter().collect();
        assert_eq!(unique.len(), listed.len(), "duplicate tab entries");

        let blocks = names("block");
        let items = names("item");
        let buckets: BTreeSet<String> = names("fluid")
            .into_iter()
            .filter(|name| {
                read(&format!("sunrise/fluid/{name}.json"))
                    .get("world")
                    .is_some()
            })
            .map(|name| format!("{name}_bucket"))
            .collect();
        for id in &listed {
            let path = id.strip_prefix("ratatouille:").unwrap();
            assert!(
                blocks.contains(path) || items.contains(path) || buckets.contains(path),
                "{id} is listed but not declared"
            );
        }
        for decl in blocks.iter().chain(&items).chain(&buckets) {
            assert!(
                listed.contains(&format!("ratatouille:{decl}")),
                "{decl} is declared but not listed"
            );
        }
    }

    /// The jar's blockstate files hold these states, and so do the declarations.
    #[test]
    fn every_block_declares_the_states_the_jar_has() {
        let expected: [(&str, &[&str]); 9] = [
            ("oven", &["is_2x2"]),
            ("oven_fan", &["facing"]),
            ("compost_tower", &["is_2x2"]),
            ("squeeze_basin", &["casing", "facing"]),
            ("mechanical_demolder", &["facing"]),
            ("spreader", &["facing"]),
            ("thresher", &["facing"]),
            ("irrigation_tower", &["facing"]),
            ("frozen_block", &[]),
        ];
        for (block, properties) in expected {
            let decl = read(&format!("sunrise/block/{block}.json"));
            let declared: BTreeSet<&str> = decl
                .get("state_properties")
                .and_then(Value::as_object)
                .map(|o| o.keys().map(String::as_str).collect())
                .unwrap_or_default();
            assert_eq!(declared, properties.iter().copied().collect(), "{block}");
        }
    }
}
