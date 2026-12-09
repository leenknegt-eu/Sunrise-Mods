//! Create: Oxidized native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Supplies 63 `create:filling` copper oxidation recipes (water, 250 mB per step), run by
//! `create-sunrise`'s Spout: the upstream set for 15 block families, plus the six families
//! added to Minecraft since (bars, chain, lantern, lightning rod, chest, golem statue).

use mod_api::{self, Hooks};

pub const OXIDIZING_RECIPE_COUNT: usize = 63;

#[derive(Default)]
struct CreateOxidized;

#[mod_api::sunrise_mod]
impl Hooks for CreateOxidized {}

#[cfg(test)]
mod tests {
    use super::OXIDIZING_RECIPE_COUNT;
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::path::{Path, PathBuf};

    #[derive(Debug, PartialEq)]
    enum Json {
        Null,
        Bool(bool),
        Number(i64),
        Str(String),
        Array(Vec<Json>),
        Object(BTreeMap<String, Json>),
    }

    impl Json {
        fn as_str(&self) -> Option<&str> {
            match self {
                Self::Str(s) => Some(s),
                _ => None,
            }
        }
        fn as_i64(&self) -> Option<i64> {
            match self {
                Self::Number(n) => Some(*n),
                _ => None,
            }
        }
        fn as_array(&self) -> Option<&[Json]> {
            match self {
                Self::Array(a) => Some(a),
                _ => None,
            }
        }
        fn as_object(&self) -> Option<&BTreeMap<String, Json>> {
            match self {
                Self::Object(o) => Some(o),
                _ => None,
            }
        }
        fn get(&self, key: &str) -> Option<&Json> {
            self.as_object()?.get(key)
        }
    }

    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Parser<'a> {
        fn skip_ws(&mut self) {
            while matches!(self.bytes.get(self.pos), Some(b' ' | b'\n' | b'\r' | b'\t')) {
                self.pos += 1;
            }
        }

        fn parse_value(&mut self) -> Result<Json, String> {
            self.skip_ws();
            match self.bytes.get(self.pos).copied() {
                Some(b'{') => self.parse_object(),
                Some(b'[') => self.parse_array(),
                Some(b'"') => self.parse_string().map(Json::Str),
                Some(b't') => {
                    self.expect_bytes(b"true")?;
                    Ok(Json::Bool(true))
                }
                Some(b'f') => {
                    self.expect_bytes(b"false")?;
                    Ok(Json::Bool(false))
                }
                Some(b'n') => {
                    self.expect_bytes(b"null")?;
                    Ok(Json::Null)
                }
                Some(b'-' | b'0'..=b'9') => self.parse_number().map(Json::Number),
                other => Err(format!("unexpected byte {other:?} at {}", self.pos)),
            }
        }

        fn expect_bytes(&mut self, expected: &[u8]) -> Result<(), String> {
            if self.bytes[self.pos..].starts_with(expected) {
                self.pos += expected.len();
                Ok(())
            } else {
                Err(format!("expected {:?} at {}", expected, self.pos))
            }
        }

        fn parse_string(&mut self) -> Result<String, String> {
            if self.bytes.get(self.pos) != Some(&b'"') {
                return Err(format!("expected '\"' at {}", self.pos));
            }
            self.pos += 1;
            let mut out = String::new();
            while let Some(&b) = self.bytes.get(self.pos) {
                self.pos += 1;
                match b {
                    b'"' => return Ok(out),
                    b'\\' => {
                        let esc = *self
                            .bytes
                            .get(self.pos)
                            .ok_or_else(|| "unterminated escape".to_owned())?;
                        self.pos += 1;
                        match esc {
                            b'"' => out.push('"'),
                            b'\\' => out.push('\\'),
                            b'/' => out.push('/'),
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            other => return Err(format!("unsupported escape \\{other}")),
                        }
                    }
                    _ => out.push(b as char),
                }
            }
            Err("unterminated string".to_owned())
        }

        fn parse_number(&mut self) -> Result<i64, String> {
            let start = self.pos;
            if self.bytes.get(self.pos) == Some(&b'-') {
                self.pos += 1;
            }
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            let slice = std::str::from_utf8(&self.bytes[start..self.pos])
                .map_err(|e| e.to_string())?;
            slice.parse::<i64>().map_err(|e| e.to_string())
        }

        fn parse_array(&mut self) -> Result<Json, String> {
            self.pos += 1;
            let mut items = Vec::new();
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b']') {
                self.pos += 1;
                return Ok(Json::Array(items));
            }
            loop {
                items.push(self.parse_value()?);
                self.skip_ws();
                match self.bytes.get(self.pos) {
                    Some(b',') => self.pos += 1,
                    Some(b']') => {
                        self.pos += 1;
                        return Ok(Json::Array(items));
                    }
                    other => return Err(format!("expected ',' or ']' at {}, got {other:?}", self.pos)),
                }
            }
        }

        fn parse_object(&mut self) -> Result<Json, String> {
            self.pos += 1;
            let mut map = BTreeMap::new();
            self.skip_ws();
            if self.bytes.get(self.pos) == Some(&b'}') {
                self.pos += 1;
                return Ok(Json::Object(map));
            }
            loop {
                self.skip_ws();
                let key = self.parse_string()?;
                self.skip_ws();
                if self.bytes.get(self.pos) != Some(&b':') {
                    return Err(format!("expected ':' at {}", self.pos));
                }
                self.pos += 1;
                let val = self.parse_value()?;
                map.insert(key, val);
                self.skip_ws();
                match self.bytes.get(self.pos) {
                    Some(b',') => self.pos += 1,
                    Some(b'}') => {
                        self.pos += 1;
                        return Ok(Json::Object(map));
                    }
                    other => return Err(format!("expected ',' or '}}' at {}, got {other:?}", self.pos)),
                }
            }
        }
    }

    fn parse_json(text: &str) -> Result<Json, String> {
        let mut parser = Parser {
            bytes: text.as_bytes(),
            pos: 0,
        };
        let val = parser.parse_value()?;
        parser.skip_ws();
        if parser.pos != parser.bytes.len() {
            return Err(format!("trailing data at {}", parser.pos));
        }
        Ok(val)
    }

    fn collect_json_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
            .map(|r| r.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                collect_json_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "json") {
                out.push(path);
            } else {
                panic!("unexpected non-json file in data: {}", path.display());
            }
        }
    }

    #[test]
    fn all_copper_oxidation_recipes_are_valid_and_form_complete_chains() {
        let data_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/create_oxidized");
        let mut files = Vec::new();
        collect_json_files(&data_root, &mut files);
        assert_eq!(files.len(), OXIDIZING_RECIPE_COUNT);

        let mut transitions = HashMap::<String, String>::new();
        let mut outputs = BTreeSet::new();

        for path in &files {
            let text = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            let json = parse_json(&text)
                .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()));

            assert_eq!(
                json.get("type").and_then(Json::as_str),
                Some("create:filling"),
                "{}",
                path.display()
            );

            let ingredients = json
                .get("ingredients")
                .and_then(Json::as_array)
                .expect("ingredients array");
            assert_eq!(ingredients.len(), 2, "{}", path.display());
            let input_item = ingredients[0].as_str().expect("input item string");
            assert!(
                input_item.starts_with("minecraft:") || input_item.starts_with("create:"),
                "unexpected input item {input_item} in {}",
                path.display()
            );

            let fluid = &ingredients[1];
            assert_eq!(
                fluid.get("type").and_then(Json::as_str),
                Some("fluid_stack"),
                "{}",
                path.display()
            );
            assert_eq!(
                fluid.get("fluid").and_then(Json::as_str),
                Some("minecraft:water"),
                "{}",
                path.display()
            );
            assert_eq!(
                fluid.get("amount").and_then(Json::as_i64),
                Some(250),
                "{}",
                path.display()
            );

            let results = json
                .get("results")
                .and_then(Json::as_array)
                .expect("results array");
            assert_eq!(results.len(), 1, "{}", path.display());
            // Create reads a result as a flat item stack (`{"id": ...}`); the upstream's
            // nested `{"item": {"id": ...}}` loads as a recipe the spout never matches.
            assert!(results[0].get("item").is_none(), "{}", path.display());
            let output_item = results[0]
                .get("id")
                .and_then(Json::as_str)
                .expect("result item id");
            assert!(
                output_item.starts_with("minecraft:") || output_item.starts_with("create:"),
                "unexpected output item {output_item} in {}",
                path.display()
            );
            assert_ne!(input_item, output_item, "{}", path.display());
            assert!(
                !input_item.contains("waxed_") && !output_item.contains("waxed_"),
                "waxed copper must not oxidize: {}",
                path.display()
            );
            assert_eq!(
                path.file_stem().and_then(|s| s.to_str()),
                output_item.split_once(':').map(|(_, id)| id),
                "recipe file should be named after its result"
            );
            assert!(
                transitions
                    .insert(input_item.to_owned(), output_item.to_owned())
                    .is_none(),
                "duplicate input {input_item}"
            );
            assert!(
                outputs.insert(output_item.to_owned()),
                "duplicate output {output_item}"
            );
        }

        // Every clean copper block must oxidize cleanly in 3 steps:
        // clean -> exposed -> weathered -> oxidized.
        let roots: Vec<_> = transitions
            .keys()
            .filter(|k| !outputs.contains(*k))
            .cloned()
            .collect();
        assert_eq!(roots.len(), 21, "expected 21 copper block families");
        for root in roots {
            let exposed = transitions.get(&root).expect("exposed stage");
            assert!(exposed.contains("exposed_"), "{root} -> {exposed}");
            let weathered = transitions.get(exposed).expect("weathered stage");
            assert!(weathered.contains("weathered_"), "{exposed} -> {weathered}");
            let oxidized = transitions.get(weathered).expect("oxidized stage");
            assert!(oxidized.contains("oxidized_"), "{weathered} -> {oxidized}");
            assert!(
                !transitions.contains_key(oxidized),
                "oxidized stage {oxidized} should be terminal"
            );
        }
    }
}
