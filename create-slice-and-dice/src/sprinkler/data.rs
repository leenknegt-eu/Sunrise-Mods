//! The Sprinkler definitions, as upstream keeps them in the `sliceanddice:sprinkler`
//! datapack registry: a fluid to match and the action it runs.

use mod_api::{DatapackEntry, DatapackValue};

/// The registry upstream declares the definitions in.
pub const REGISTRY: &str = "sliceanddice:sprinkler";

/// What fluid an entry matches: a fluid id or a fluid tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FluidSelector {
    /// `{"fluid": "minecraft:water"}`.
    Fluid(String),
    /// `{"tag": "sliceanddice:moisturizing"}`.
    Tag(String),
}

/// The action an entry runs, by its `type` id.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// `sliceanddice:damage`: hurt living entities in the area.
    Damage {
        /// The damage type id.
        damage_type: String,
        /// The damage amount.
        amount: f32,
    },
    /// `sliceanddice:fertilizer`: bone meal the blocks in the area.
    Fertilizer,
    /// `sliceanddice:potion`: apply the potion fluid's effects.
    Potion,
    /// `sliceanddice:weather`: a local weather condition (needs the Atmosphere mod).
    Weather {
        /// The weather condition id.
        condition: String,
    },
    /// `sliceanddice:experience`: give experience from the fluid.
    Experience {
        /// The experience multiplier.
        factor: f32,
    },
}

/// One decoded definition.
#[derive(Clone, Debug, PartialEq)]
pub struct SprinklerEntry {
    /// The entry's registry id.
    pub id: String,
    /// The fluid it matches.
    pub fluid: FluidSelector,
    /// `rangeBonus`, added to the configured horizontal range.
    pub range_bonus: i32,
    /// What it does.
    pub action: Action,
}

/// Why an entry was refused. Upstream's codecs fail on the same files, and the registry
/// skips them with an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryError {
    /// Neither `fluid.fluid` nor `fluid.tag` was given.
    NoFluid,
    /// Both were given; a fluid ingredient is one or the other.
    BothFluids,
    /// The `action` field is missing.
    NoAction,
    /// The action has no `type`.
    NoActionType,
    /// A damage action without its `damage_type` or a positive `amount`.
    IncompleteDamage,
    /// An experience action without a positive `factor`.
    IncompleteExperience,
    /// A weather action without its `condition`.
    IncompleteWeather,
    /// The action's type is not one this port knows.
    UnknownAction(String),
}

impl std::fmt::Display for EntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoFluid => f.write_str("the fluid names neither \"fluid\" nor \"tag\""),
            Self::BothFluids => f.write_str("the fluid names both \"fluid\" and \"tag\""),
            Self::NoAction => f.write_str("no action"),
            Self::NoActionType => f.write_str("the action has no type"),
            Self::IncompleteDamage => {
                f.write_str("a damage action needs damage_type and a positive amount")
            }
            Self::IncompleteExperience => {
                f.write_str("an experience action needs a positive factor")
            }
            Self::IncompleteWeather => f.write_str("a weather action needs condition"),
            Self::UnknownAction(kind) => write!(f, "unknown action type {kind}"),
        }
    }
}

/// Decodes entry `id`.
pub fn parse(id: &str, entry: &DatapackEntry) -> Result<SprinklerEntry, EntryError> {
    let fluid_value = entry.get("fluid").ok_or(EntryError::NoFluid)?;
    let fluid_id = fluid_value.get("fluid").and_then(DatapackValue::as_text);
    let tag_id = fluid_value.get("tag").and_then(DatapackValue::as_text);
    let fluid = match (fluid_id, tag_id) {
        (Some(fluid), None) => FluidSelector::Fluid(fluid.to_owned()),
        (None, Some(tag)) => FluidSelector::Tag(tag.to_owned()),
        (Some(_), Some(_)) => return Err(EntryError::BothFluids),
        (None, None) => return Err(EntryError::NoFluid),
    };
    // The schema's default is 0, as upstream's optionalFieldOf gives; a file's value
    // below 0 is clamped like any other out-of-range number.
    let range_bonus = entry
        .get("rangeBonus")
        .and_then(DatapackValue::as_int)
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0)
        .max(0);
    let action_value = entry.get("action").ok_or(EntryError::NoAction)?;
    let kind = action_value
        .get("type")
        .and_then(DatapackValue::as_text)
        .ok_or(EntryError::NoActionType)?;
    let action = match kind {
        "sliceanddice:damage" => {
            let damage_type = action_value
                .get("damage_type")
                .and_then(DatapackValue::as_text)
                .map(str::to_owned);
            let amount = action_value
                .get("amount")
                .and_then(DatapackValue::as_float)
                .map(|v| v as f32)
                .filter(|v| *v > 0.0);
            match (damage_type, amount) {
                (Some(damage_type), Some(amount)) => Action::Damage {
                    damage_type,
                    amount,
                },
                _ => return Err(EntryError::IncompleteDamage),
            }
        }
        "sliceanddice:fertilizer" => Action::Fertilizer,
        "sliceanddice:potion" => Action::Potion,
        "sliceanddice:weather" => Action::Weather {
            condition: action_value
                .get("condition")
                .and_then(DatapackValue::as_text)
                .ok_or(EntryError::IncompleteWeather)?
                .to_owned(),
        },
        "sliceanddice:experience" => Action::Experience {
            factor: action_value
                .get("factor")
                .and_then(DatapackValue::as_float)
                .filter(|v| *v > 0.0)
                .ok_or(EntryError::IncompleteExperience)? as f32,
        },
        other => return Err(EntryError::UnknownAction(other.to_owned())),
    };
    Ok(SprinklerEntry {
        id: id.to_owned(),
        fluid,
        range_bonus,
        action,
    })
}

/// Whether `fluid` matches `selector`, given how a tag membership is answered
/// (`FluidIngredient.test`).
pub fn matches(selector: &FluidSelector, fluid: &str, in_tag: impl Fn(&str) -> bool) -> bool {
    match selector {
        FluidSelector::Fluid(id) => same_fluid(id, fluid),
        FluidSelector::Tag(tag) => in_tag(tag),
    }
}

/// Whether two fluid ids name the same fluid type: the same id, or a source and its
/// flowing form (`water` and `flowing_water`). NeoForge's `FluidIngredient` matches by
/// fluid type, which the two share.
pub fn same_fluid(a: &str, b: &str) -> bool {
    fn base(id: &str) -> (&str, &str) {
        match id.split_once(':') {
            Some((namespace, path)) => (namespace, path.strip_prefix("flowing_").unwrap_or(path)),
            None => ("", id),
        }
    }
    a == b || base(a) == base(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::DatapackValue;

    fn entry(values: Vec<(&str, DatapackValue)>) -> DatapackEntry {
        DatapackEntry {
            values: values
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
        }
    }

    fn fluid(id: &str, tag: Option<&str>) -> DatapackValue {
        let field = match tag {
            Some(tag) => ("tag".to_owned(), DatapackValue::Text(tag.to_owned())),
            None => ("fluid".to_owned(), DatapackValue::Text(id.to_owned())),
        };
        DatapackValue::Record(vec![field])
    }

    fn action(kind: &str, rest: Vec<(&str, DatapackValue)>) -> DatapackValue {
        let mut fields = vec![("type".to_owned(), DatapackValue::Text(kind.to_owned()))];
        fields.extend(rest.into_iter().map(|(k, v)| (k.to_owned(), v)));
        DatapackValue::Record(fields)
    }

    #[test]
    fn a_damage_entry_reads_its_fields() {
        let json = entry(vec![
            ("fluid", fluid("minecraft:water", None)),
            ("rangeBonus", DatapackValue::Int(2)),
            (
                "action",
                action(
                    "sliceanddice:damage",
                    vec![
                        (
                            "damage_type",
                            DatapackValue::Text("minecraft:in_fire".into()),
                        ),
                        ("amount", DatapackValue::Float(0.5)),
                    ],
                ),
            ),
        ]);
        let parsed = parse("sliceanddice:test", &json).unwrap();
        assert_eq!(parsed.fluid, FluidSelector::Fluid("minecraft:water".into()));
        assert_eq!(parsed.range_bonus, 2);
        assert_eq!(
            parsed.action,
            Action::Damage {
                damage_type: "minecraft:in_fire".into(),
                amount: 0.5
            }
        );
    }

    #[test]
    fn a_tag_entry_and_a_simple_action_read() {
        let json = entry(vec![
            ("fluid", fluid("x", Some("sliceanddice:fertilizer"))),
            ("action", action("sliceanddice:fertilizer", vec![])),
        ]);
        let parsed = parse("sliceanddice:test", &json).unwrap();
        assert_eq!(
            parsed.fluid,
            FluidSelector::Tag("sliceanddice:fertilizer".into())
        );
        assert_eq!(parsed.range_bonus, 0);
        assert_eq!(parsed.action, Action::Fertilizer);
    }

    #[test]
    fn the_registry_codecs_defaults_are_kept() {
        // No rangeBonus: 0, as the codec's optionalFieldOf default.
        let json = entry(vec![
            ("fluid", fluid("create:potion", None)),
            ("action", action("sliceanddice:potion", vec![])),
        ]);
        assert_eq!(parse("sliceanddice:potion", &json).unwrap().range_bonus, 0);
        let weather = entry(vec![
            ("fluid", fluid("minecraft:water", None)),
            (
                "action",
                action(
                    "sliceanddice:weather",
                    vec![("condition", DatapackValue::Text("minecraft:rain".into()))],
                ),
            ),
        ]);
        assert_eq!(
            parse("sliceanddice:rain", &weather).unwrap().action,
            Action::Weather {
                condition: "minecraft:rain".into()
            }
        );
        let xp = entry(vec![
            (
                "fluid",
                fluid("create_enchantment_industry:experience", None),
            ),
            (
                "action",
                action(
                    "sliceanddice:experience",
                    vec![("factor", DatapackValue::Float(1.0))],
                ),
            ),
        ]);
        assert_eq!(
            parse("sliceanddice:experience", &xp).unwrap().action,
            Action::Experience { factor: 1.0 }
        );
    }

    #[test]
    fn bad_entries_are_refused_as_the_codecs_refuse_them() {
        let no_fluid = entry(vec![
            ("fluid", DatapackValue::Record(Vec::new())),
            ("action", action("sliceanddice:fertilizer", vec![])),
        ]);
        assert_eq!(parse("x:y", &no_fluid), Err(EntryError::NoFluid));
        let both = entry(vec![
            (
                "fluid",
                DatapackValue::Record(vec![
                    (
                        "fluid".to_owned(),
                        DatapackValue::Text("minecraft:water".into()),
                    ),
                    ("tag".to_owned(), DatapackValue::Text("c:water".into())),
                ]),
            ),
            ("action", action("sliceanddice:fertilizer", vec![])),
        ]);
        assert_eq!(parse("x:y", &both), Err(EntryError::BothFluids));
        let no_action = entry(vec![("fluid", fluid("minecraft:water", None))]);
        assert_eq!(parse("x:y", &no_action), Err(EntryError::NoAction));
        let no_type = entry(vec![
            ("fluid", fluid("minecraft:water", None)),
            ("action", DatapackValue::Record(Vec::new())),
        ]);
        assert_eq!(parse("x:y", &no_type), Err(EntryError::NoActionType));
        let amountless = entry(vec![
            ("fluid", fluid("minecraft:water", None)),
            (
                "action",
                action(
                    "sliceanddice:damage",
                    vec![(
                        "damage_type",
                        DatapackValue::Text("minecraft:in_fire".into()),
                    )],
                ),
            ),
        ]);
        assert_eq!(parse("x:y", &amountless), Err(EntryError::IncompleteDamage));
        let unknown = entry(vec![
            ("fluid", fluid("minecraft:water", None)),
            ("action", action("othermod:action", vec![])),
        ]);
        assert_eq!(
            parse("x:y", &unknown),
            Err(EntryError::UnknownAction("othermod:action".into()))
        );
    }

    #[test]
    fn source_and_flowing_forms_share_a_type() {
        assert!(same_fluid("minecraft:water", "minecraft:water"));
        assert!(same_fluid("minecraft:water", "minecraft:flowing_water"));
        assert!(same_fluid(
            "sliceanddice:flowing_fertilizer",
            "sliceanddice:fertilizer"
        ));
        assert!(!same_fluid("minecraft:water", "minecraft:lava"));
        assert!(!same_fluid("a:flowing_x", "b:x"));
    }

    #[test]
    fn selectors_match_by_id_or_tag() {
        let in_tag = |tag: &str| tag == "sliceanddice:moisturizing";
        assert!(matches(
            &FluidSelector::Fluid("minecraft:water".into()),
            "minecraft:water",
            in_tag
        ));
        assert!(matches(
            &FluidSelector::Fluid("minecraft:water".into()),
            "minecraft:flowing_water",
            in_tag
        ));
        assert!(!matches(
            &FluidSelector::Fluid("minecraft:water".into()),
            "minecraft:lava",
            in_tag
        ));
        assert!(matches(
            &FluidSelector::Tag("sliceanddice:moisturizing".into()),
            "minecraft:water",
            in_tag
        ));
        // A tag selector asks the tag for the fluid: a fluid the tag does not hold doesn't match.
        assert!(!matches(
            &FluidSelector::Tag("sliceanddice:moisturizing".into()),
            "minecraft:lava",
            |_| false
        ));
    }
}
