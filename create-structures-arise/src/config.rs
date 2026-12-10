//! The server config, as upstream's `CreateStructuresAriseServerConfig`: a global switch
//! and spawn multipliers, plus a switch, weight, spacing and separation per structure.
//!
//! Upstream writes it with NeoForge's `ModConfigSpec`; here the file is plain TOML that this
//! module reads with a small parser for the shapes the file uses (`[section]` headings,
//! `key = value` with booleans, numbers, strings and string lists, `#` comments). Keys this
//! port does not act on (biome and dimension lists, brass-age compatibility, terrain
//! sampling) are accepted and ignored, so an upstream config still loads.

use std::collections::BTreeMap;

/// One structure's settings, as upstream's `StructureConfig` (minus the lists).
#[derive(Clone, Debug, PartialEq)]
pub struct StructureConfig {
    pub enabled: bool,
    pub weight: i64,
    pub spacing: i64,
    pub separation: i64,
}

/// The whole file, as upstream's `Values` and `STRUCTURE_VALUES` together.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub global_enabled: bool,
    pub spawn_multiplier: f64,
    pub structure_multiplier: f64,
    pub structures: BTreeMap<String, StructureConfig>,
}

impl Settings {
    /// Every structure on, weight 1, and the spacing and separation its structure set
    /// ships (upstream's defaults).
    pub fn defaults() -> Self {
        let structures = crate::structure_sets::SETS
            .iter()
            .filter_map(|(name, json)| {
                let (spacing, separation) = crate::structure_sets::base_placement(json)?;
                Some((
                    (*name).to_owned(),
                    StructureConfig {
                        enabled: true,
                        weight: 1,
                        spacing,
                        separation,
                    },
                ))
            })
            .collect();
        Self {
            global_enabled: true,
            spawn_multiplier: 1.0,
            structure_multiplier: 1.0,
            structures,
        }
    }

    /// The defaults, then every setting `text` names.
    pub fn from_text(text: &str) -> Self {
        let mut settings = Self::defaults();
        let mut section = String::new();
        for line in text.lines() {
            let line = strip_comment(line).trim();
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
            let (key, value) = (key.trim(), Value::parse(value.trim()));
            settings.apply(&section, key, &value);
        }
        settings
    }

    fn apply(&mut self, section: &str, key: &str, value: &Value) {
        match section {
            "global" => match key {
                "enabled" => self.global_enabled = value.boolean().unwrap_or(self.global_enabled),
                // Upstream's defineInRange defaults: 1.0 in 0.0..=1000.0.
                "spawn_multiplier" => {
                    if let Some(n) = value.number() {
                        self.spawn_multiplier = n.clamp(0.0, 1000.0);
                    }
                }
                _ => {}
            },
            "spawn_rates" => {
                if key == "global_structure_multiplier"
                    && let Some(n) = value.number()
                {
                    self.structure_multiplier = n.clamp(0.0, 1000.0);
                }
            }
            _ => {
                let Some(name) = section.strip_prefix("structures.") else {
                    return;
                };
                let Some(structure) = self.structures.get_mut(name) else {
                    return;
                };
                match key {
                    "enabled" => {
                        if let Some(b) = value.boolean() {
                            structure.enabled = b;
                        }
                    }
                    // Upstream's defineInRange: weight 0..=i32::MAX (a negative is 0, which
                    // blocks), spacing 1..=i32::MAX, separation 0..=i32::MAX.
                    "weight" => {
                        if let Some(n) = value.integer() {
                            structure.weight = n.clamp(0, i32::MAX as i64);
                        }
                    }
                    "spacing" => {
                        if let Some(n) = value.integer() {
                            structure.spacing = n.clamp(1, i32::MAX as i64);
                        }
                    }
                    "separation" => {
                        if let Some(n) = value.integer() {
                            structure.separation = n.clamp(0, i32::MAX as i64);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The file written when none exists: the keys this port acts on, in upstream's sections.
    pub fn default_text() -> String {
        let mut out = String::from(
            "# Create: Structures Arise server config.\n\
             # The keys this port acts on; upstream's biome, dimension, brass-age and\n\
             # terrain-sampling keys are accepted but have no effect here.\n\
             # Changes affect newly generated chunks only.\n\
             \n\
             [global]\n\
             # Global switch for every Create Structures Arise structure.\n\
             enabled = true\n\
             # Spawn density multiplier: 1.0 keeps the shipped spacing, 0 blocks generation.\n\
             spawn_multiplier = 1.0\n\
             \n\
             [spawn_rates]\n\
             # Additional global multiplier for every structure's spawn rate.\n\
             global_structure_multiplier = 1.0\n\
             \n",
        );
        for (name, structure) in &Self::defaults().structures {
            out.push_str(&format!(
                "[structures.{name}]\n\
                 enabled = {}\n\
                 weight = {}\n\
                 spacing = {}\n\
                 separation = {}\n\
                 \n",
                structure.enabled, structure.weight, structure.spacing, structure.separation,
            ));
        }
        out
    }
}

/// A line's text before a `#` that is not inside a quoted string.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// The TOML values the config file uses.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(String),
    List(Vec<String>),
}

impl Value {
    fn parse(raw: &str) -> Self {
        match raw {
            "true" => Self::Boolean(true),
            "false" => Self::Boolean(false),
            _ if raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2 => {
                Self::String(raw[1..raw.len() - 1].to_owned())
            }
            _ if raw.starts_with('[') && raw.ends_with(']') => Self::List(
                raw[1..raw.len() - 1]
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.trim_matches('"').to_owned())
                    .collect(),
            ),
            _ => match raw.parse::<i64>() {
                Ok(n) => Self::Integer(n),
                Err(_) => raw
                    .parse::<f64>()
                    .map(Self::Float)
                    .unwrap_or(Self::String(raw.to_owned())),
            },
        }
    }

    fn boolean(&self) -> Option<bool> {
        match self {
            Self::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    fn integer(&self) -> Option<i64> {
        match self {
            Self::Integer(n) => Some(*n),
            _ => None,
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Self::Integer(n) => Some(*n as f64),
            Self::Float(n) => Some(*n),
            _ => None,
        }
    }

    #[allow(dead_code)]
    fn string(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    #[allow(dead_code)]
    fn list(&self) -> Option<&[String]> {
        match self {
            Self::List(l) => Some(l),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_parses_to_the_defaults() {
        let defaults = Settings::defaults();
        assert_eq!(Settings::from_text(&Settings::default_text()), defaults);
    }

    #[test]
    fn reads_the_global_switches_and_multipliers() {
        let settings = Settings::from_text(
            "[global]\nenabled = false\nspawn_multiplier = 2.5\n\
             [spawn_rates]\nglobal_structure_multiplier = 0.5\n",
        );
        assert!(!settings.global_enabled);
        assert_eq!(settings.spawn_multiplier, 2.5);
        assert_eq!(settings.structure_multiplier, 0.5);
    }

    #[test]
    fn reads_a_structure_section() {
        let settings = Settings::from_text(
            "[structures.windmill]\nenabled = false\nweight = 3\nspacing = 40\nseparation = 5\n",
        );
        let windmill = &settings.structures["windmill"];
        assert_eq!(
            windmill,
            &StructureConfig {
                enabled: false,
                weight: 3,
                spacing: 40,
                separation: 5
            }
        );
        // Other structures keep their defaults.
        assert_eq!(settings.structures["honey_pit"].spacing, 130);
        assert!(settings.structures["honey_pit"].enabled);
    }

    #[test]
    fn out_of_range_values_are_clamped_as_upstream_reads_them() {
        let settings = Settings::from_text(
            "[global]\nspawn_multiplier = 2000.0\n\
             [spawn_rates]\nglobal_structure_multiplier = -5.0\n\
             [structures.windmill]\nweight = -3\nspacing = 0\nseparation = -2\n",
        );
        // defineInRange(1.0, 0.0, 1000.0) for the multipliers.
        assert_eq!(settings.spawn_multiplier, 1000.0);
        assert_eq!(settings.structure_multiplier, 0.0);
        // weight 0..=MAX, spacing 1..=MAX, separation 0..=MAX.
        let windmill = &settings.structures["windmill"];
        assert_eq!(
            (windmill.weight, windmill.spacing, windmill.separation),
            (0, 1, 0)
        );
    }

    #[test]
    fn comments_and_unknown_keys_are_ignored() {
        let settings = Settings::from_text(
            "# a comment\n[global]\n# enabled = false\nenabled = true # trailing\n\
             unknown = 7\n[compatibility.brass_age]\nremove_brass_age_machines = true\n\
             [structures.not_ours]\nenabled = false\n",
        );
        assert_eq!(settings, Settings::defaults());
    }

    #[test]
    fn a_hash_inside_a_string_is_not_a_comment() {
        assert_eq!(
            strip_comment(r##"key = "#tag" # tail"##),
            r##"key = "#tag" "##
        );
        assert_eq!(Value::parse(r##""#tag""##), Value::String("#tag".into()));
    }

    #[test]
    fn malformed_lines_are_skipped() {
        let settings = Settings::from_text(
            "not an assignment\n[global\nenabled = maybe\n[structures.windmill]\nweight = nope\n",
        );
        assert_eq!(settings, Settings::defaults());
    }

    #[test]
    fn values_parse_like_toml() {
        assert_eq!(Value::parse("true"), Value::Boolean(true));
        assert_eq!(Value::parse("-3"), Value::Integer(-3));
        assert_eq!(Value::parse("1.5"), Value::Float(1.5));
        assert_eq!(Value::parse("1"), Value::Integer(1));
        assert_eq!(
            Value::parse(r#"["a:one", "b:two"]"#),
            Value::List(vec!["a:one".into(), "b:two".into()])
        );
    }
}
