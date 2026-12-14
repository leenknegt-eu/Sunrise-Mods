//! The mod's two config files (J/common/config/*): a server file and a client file, with
//! NeoForge's key names, defaults and ranges.

use mod_api::serde_json::{Map, Value};
use std::sync::{LazyLock, RwLock};

pub const SERVER_FILE: &str = "someassemblyrequired-server.json";
pub const CLIENT_FILE: &str = "someassemblyrequired-client.json";

/// The server keys' values, as `ServerConfig` holds them.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    pub maximum_sandwich_height: i32,
    pub generate_chest_loot: bool,
    pub sandwich_effect: String,
    pub burger_effect: String,
    pub sandwich_effect_durations: Vec<i32>,
    pub burger_effect_durations: Vec<i32>,
    pub list_items_in_tooltip: bool,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            maximum_sandwich_height: 32,
            generate_chest_loot: true,
            sandwich_effect: "farmersdelight:comfort".into(),
            burger_effect: "farmersdelight:nourishment".into(),
            sandwich_effect_durations: [0, 0, 60, 120, 180, 240, 300].to_vec(),
            burger_effect_durations: [0, 0, 60, 120, 180, 240, 300].to_vec(),
            list_items_in_tooltip: false,
        }
    }
}

/// The default server file text: one flat object, keys in declaration order.
pub fn default_server_text() -> String {
    let values = Values::default();
    let mut object = Map::new();
    object.insert(
        "maximum_sandwich_height".into(),
        Value::from(values.maximum_sandwich_height),
    );
    object.insert(
        "generate_chest_loot".into(),
        Value::from(values.generate_chest_loot),
    );
    object.insert(
        "sandwich_effect".into(),
        Value::from(values.sandwich_effect),
    );
    object.insert("burger_effect".into(), Value::from(values.burger_effect));
    object.insert(
        "sandwich_effect_durations".into(),
        Value::from(values.sandwich_effect_durations),
    );
    object.insert(
        "burger_effect_durations".into(),
        Value::from(values.burger_effect_durations),
    );
    pretty(&Value::Object(object))
}

pub fn default_client_text() -> String {
    let mut object = Map::new();
    object.insert("list_ingredients_in_tooltip".into(), Value::from(false));
    pretty(&Value::Object(object))
}

fn pretty(value: &Value) -> String {
    let mut text = mod_api::serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

/// One integer from a JSON value, as `getAsInt` reads it: numbers, and numeric strings.
fn as_int(value: &Value) -> Option<i32> {
    if let Some(int) = value.as_i64() {
        return i32::try_from(int).ok();
    }
    value.as_str().and_then(|text| text.trim().parse().ok())
}

fn as_int_list(value: &Value) -> Option<Vec<i32>> {
    let list = value.as_array()?;
    list.iter().map(as_int).collect()
}

impl Values {
    /// Reads `server` and `client` over the current values; a missing or unreadable key keeps
    /// its value, as a NeoForge config value does.
    pub fn load(&mut self, server: &str, client: &str) {
        if let Ok(Value::Object(root)) = mod_api::serde_json::from_str(server) {
            if let Some(value) = root.get("maximum_sandwich_height").and_then(as_int)
                && (2..=256).contains(&value)
            {
                self.maximum_sandwich_height = value;
            }
            if let Some(value) = root.get("generate_chest_loot").and_then(Value::as_bool) {
                self.generate_chest_loot = value;
            }
            if let Some(value) = root.get("sandwich_effect").and_then(Value::as_str) {
                self.sandwich_effect = value.to_owned();
            }
            if let Some(value) = root.get("burger_effect").and_then(Value::as_str) {
                self.burger_effect = value.to_owned();
            }
            if let Some(value) = root.get("sandwich_effect_durations").and_then(as_int_list) {
                self.sandwich_effect_durations = value;
            }
            if let Some(value) = root.get("burger_effect_durations").and_then(as_int_list) {
                self.burger_effect_durations = value;
            }
        }
        if let Ok(Value::Object(root)) = mod_api::serde_json::from_str(client)
            && let Some(value) = root
                .get("list_ingredients_in_tooltip")
                .and_then(Value::as_bool)
        {
            self.list_items_in_tooltip = value;
        }
    }
}

static VALUES: LazyLock<RwLock<Values>> = LazyLock::new(|| RwLock::new(Values::default()));

/// A copy of the current values.
pub fn values() -> Values {
    VALUES
        .read()
        .map(|v| v.clone())
        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
}

/// Replace the values (the config files' load).
pub fn set_values(values: Values) {
    let mut current = VALUES
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *current = values;
}

/// Register both files with the engine.
pub fn register(registrar: &mut dyn mod_api::Registrar) {
    use mod_api::{ConfigEvent, ConfigKind, ConfigSnapshot, ConfigSpec};
    use std::sync::Arc;
    let reload = |event: ConfigEvent<'_>, snapshot: &ConfigSnapshot| -> Result<(), String> {
        let server = match event {
            ConfigEvent::Loading(_) | ConfigEvent::Reloading(_) => snapshot.text.clone(),
            _ => return Ok(()),
        };
        let mut values = values();
        values.load(&server, "");
        set_values(values);
        Ok(())
    };
    let client = |event: ConfigEvent<'_>, snapshot: &ConfigSnapshot| -> Result<(), String> {
        let text = match event {
            ConfigEvent::Loading(_) | ConfigEvent::Reloading(_) => snapshot.text.clone(),
            _ => return Ok(()),
        };
        let mut values = values();
        values.load("", &text);
        set_values(values);
        Ok(())
    };
    let _ = registrar.register_config(
        ConfigSpec::new(ConfigKind::Server, default_server_text()).file(SERVER_FILE),
        Some(Arc::new(reload)),
    );
    let _ = registrar.register_config(
        ConfigSpec::new(ConfigKind::Client, default_client_text()).file(CLIENT_FILE),
        Some(Arc::new(client)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_upstreams() {
        let values = Values::default();
        assert_eq!(values.maximum_sandwich_height, 32);
        assert!(values.generate_chest_loot);
        assert_eq!(values.sandwich_effect, "farmersdelight:comfort");
        assert_eq!(values.burger_effect, "farmersdelight:nourishment");
        assert_eq!(
            values.sandwich_effect_durations,
            [0, 0, 60, 120, 180, 240, 300]
        );
        assert!(!values.list_items_in_tooltip);
    }

    #[test]
    fn the_default_texts_read_back_as_the_defaults() {
        let mut values = Values {
            maximum_sandwich_height: 5,
            ..Values::default()
        };
        values.load(&default_server_text(), &default_client_text());
        assert_eq!(values, Values::default());
    }

    #[test]
    fn out_of_range_and_malformed_keys_keep_their_values() {
        let mut values = Values::default();
        values.load(
            r#"{"maximum_sandwich_height": 1, "generate_chest_loot": "yes", "sandwich_effect_durations": [5, "x", 3]}"#,
            r#"{"list_ingredients_in_tooltip": true}"#,
        );
        assert_eq!(values.maximum_sandwich_height, 32);
        assert!(values.generate_chest_loot);
        // A list with an unreadable element keeps the whole old list (the codec refuses it).
        assert_eq!(
            values.sandwich_effect_durations,
            [0, 0, 60, 120, 180, 240, 300]
        );
        assert!(values.list_items_in_tooltip);
    }

    #[test]
    fn readable_keys_load() {
        let mut values = Values::default();
        values.load(
            r#"{"maximum_sandwich_height": 64, "sandwich_effect": "minecraft:speed", "burger_effect_durations": [10]}"#,
            "",
        );
        assert_eq!(values.maximum_sandwich_height, 64);
        assert_eq!(values.sandwich_effect, "minecraft:speed");
        assert_eq!(values.burger_effect_durations, [10]);
    }
}
