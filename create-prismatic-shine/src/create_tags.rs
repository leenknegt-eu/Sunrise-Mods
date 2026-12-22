//! Adds the port's blocks and items to Create's own tags. A mod can't ship files under
//! `data/create/`, and the game refuses a tag inside a built-in data pack in `data/`.
//!
//! The game keeps one file for a path, the last one pushed, whichever mod pushed it. The members
//! are therefore in a tag of the port's own (`data/createprism/tags/<kind>/create/`), and every port
//! here that adds to one of these tags pushes the same file, which names all of their tags as
//! optional: whichever is kept, all of them count.
//!
//! `/execute if block ... #create:...` doesn't show these members: the command asks the tags
//! read at startup first, and only the world's have them.

/// `(tag file, what is pushed for it)`.
const TAGS: &[(&str, &str)] = &[
    (
        "tags/create:block/casing",
        include_str!("tags/block_casing.json"),
    ),
    (
        "tags/create:block/wrench_pickup",
        include_str!("tags/block_wrench_pickup.json"),
    ),
    (
        "tags/create:item/casing",
        include_str!("tags/item_casing.json"),
    ),
];

/// For `data_pack_files`.
pub fn contribute(files: &mut Vec<(String, Vec<u8>)>) {
    files.extend(
        TAGS.iter()
            .map(|(path, tag)| ((*path).to_owned(), tag.as_bytes().to_vec())),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{Value, from_str};

    #[test]
    fn every_pushed_tag_names_the_ports_own_as_optional() {
        for (path, tag) in TAGS {
            let (kind, name) = path
                .strip_prefix("tags/create:")
                .and_then(|path| path.split_once('/'))
                .unwrap();
            let tag: Value = from_str(tag).unwrap();
            let values = tag["values"].as_array().unwrap();
            assert!(values.iter().all(|value| value["required"] == false));
            let own = format!("#createprism:create/{name}");
            assert!(values.iter().any(|value| value["id"] == own), "{path}");
            let members = format!(
                "{}/data/createprism/tags/{kind}/create/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let members: Value = from_str(&std::fs::read_to_string(members).unwrap()).unwrap();
            assert!(!members["values"].as_array().unwrap().is_empty());
        }
    }
}
