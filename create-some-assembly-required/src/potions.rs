//! The effects of a potion item (`PotionContents.getAllEffects`): its registered potion's own,
//! then its `custom_effects`.
//!
//! The mod API lists the registered potions but not their effects, and content mods cannot
//! register potions, so vanilla's 46 are tabulated here (`Potions`).

use mod_api::*;

/// A registered potion: its path and its effects (effect, amplifier, duration in ticks).
type Potion = (&'static str, &'static [(&'static str, i32, i32)]);

const POTIONS: [Potion; 46] = [
    ("water", &[]),
    ("mundane", &[]),
    ("thick", &[]),
    ("awkward", &[]),
    ("night_vision", &[("night_vision", 0, 3600)]),
    ("long_night_vision", &[("night_vision", 0, 9600)]),
    ("invisibility", &[("invisibility", 0, 3600)]),
    ("long_invisibility", &[("invisibility", 0, 9600)]),
    ("leaping", &[("jump_boost", 0, 3600)]),
    ("long_leaping", &[("jump_boost", 0, 9600)]),
    ("strong_leaping", &[("jump_boost", 1, 1800)]),
    ("fire_resistance", &[("fire_resistance", 0, 3600)]),
    ("long_fire_resistance", &[("fire_resistance", 0, 9600)]),
    ("swiftness", &[("speed", 0, 3600)]),
    ("long_swiftness", &[("speed", 0, 9600)]),
    ("strong_swiftness", &[("speed", 1, 1800)]),
    ("slowness", &[("slowness", 0, 1800)]),
    ("long_slowness", &[("slowness", 0, 4800)]),
    ("strong_slowness", &[("slowness", 3, 400)]),
    (
        "turtle_master",
        &[("slowness", 3, 400), ("resistance", 2, 400)],
    ),
    (
        "long_turtle_master",
        &[("slowness", 3, 800), ("resistance", 2, 800)],
    ),
    (
        "strong_turtle_master",
        &[("slowness", 5, 400), ("resistance", 3, 400)],
    ),
    ("water_breathing", &[("water_breathing", 0, 3600)]),
    ("long_water_breathing", &[("water_breathing", 0, 9600)]),
    ("healing", &[("instant_health", 0, 1)]),
    ("strong_healing", &[("instant_health", 1, 1)]),
    ("harming", &[("instant_damage", 0, 1)]),
    ("strong_harming", &[("instant_damage", 1, 1)]),
    ("poison", &[("poison", 0, 900)]),
    ("long_poison", &[("poison", 0, 1800)]),
    ("strong_poison", &[("poison", 1, 432)]),
    ("regeneration", &[("regeneration", 0, 900)]),
    ("long_regeneration", &[("regeneration", 0, 1800)]),
    ("strong_regeneration", &[("regeneration", 1, 450)]),
    ("strength", &[("strength", 0, 3600)]),
    ("long_strength", &[("strength", 0, 9600)]),
    ("strong_strength", &[("strength", 1, 1800)]),
    ("weakness", &[("weakness", 0, 1800)]),
    ("long_weakness", &[("weakness", 0, 4800)]),
    ("luck", &[("luck", 0, 6000)]),
    ("slow_falling", &[("slow_falling", 0, 1800)]),
    ("long_slow_falling", &[("slow_falling", 0, 4800)]),
    ("wind_charged", &[("wind_charged", 0, 3600)]),
    ("weaving", &[("weaving", 0, 3600)]),
    ("oozing", &[("oozing", 0, 3600)]),
    ("infested", &[("infested", 0, 3600)]),
];

/// The effects of the registered potion `id` as saved effect instances; none for one the game
/// does not register.
fn registered(id: &str) -> impl Iterator<Item = Compound> {
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    POTIONS
        .iter()
        .find(|(name, _)| *name == path)
        .map_or(&[][..], |(_, effects)| effects)
        .iter()
        .map(|(effect, amplifier, duration)| {
            Compound::from_iter([
                (
                    "id".into(),
                    Tag::String(format!("minecraft:{effect}").as_str().into()),
                ),
                ("amplifier".into(), Tag::Int(*amplifier)),
                ("duration".into(), Tag::Int(*duration)),
            ])
        })
}

/// Every effect of a `minecraft:potion_contents` value, in the order the game gives them. The
/// value may be a bare potion id (`PotionContents.CODEC`'s short form).
pub fn effects_of(contents: &Tag) -> Vec<Compound> {
    let contents = match contents {
        Tag::String(id) => return registered(&id.to_string_lossy()).collect(),
        Tag::Compound(contents) => contents,
        _ => return Vec::new(),
    };
    let mut effects = match contents.get(&"potion".into()) {
        Some(Tag::String(id)) => registered(&id.to_string_lossy()).collect(),
        _ => Vec::new(),
    };
    if let Some(Tag::List(custom)) = contents.get(&"custom_effects".into()) {
        effects.extend(custom.iter().filter_map(|effect| match effect {
            Tag::Compound(effect) => Some(effect.clone()),
            _ => None,
        }));
    }
    effects
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(effect: &Compound) -> String {
        match effect.get(&"id".into()) {
            Some(Tag::String(id)) => id.to_string_lossy(),
            _ => panic!("an effect names its id"),
        }
    }

    #[test]
    fn a_potion_gives_its_own_effects_then_the_custom_ones() {
        let contents = Tag::Compound(Compound::from_iter([
            (
                "potion".into(),
                Tag::String("minecraft:turtle_master".into()),
            ),
            (
                "custom_effects".into(),
                Tag::List(vec![Tag::Compound(Compound::from_iter([
                    ("id".into(), Tag::String("minecraft:glowing".into())),
                    ("duration".into(), Tag::Int(7)),
                ]))]),
            ),
        ]));
        let effects = effects_of(&contents);
        assert_eq!(
            effects.iter().map(id).collect::<Vec<_>>(),
            [
                "minecraft:slowness",
                "minecraft:resistance",
                "minecraft:glowing"
            ]
        );
        assert_eq!(effects[0].get(&"amplifier".into()), Some(&Tag::Int(3)));
        assert_eq!(effects[0].get(&"duration".into()), Some(&Tag::Int(400)));
        assert_eq!(effects[2].get(&"duration".into()), Some(&Tag::Int(7)));
    }

    #[test]
    fn water_and_unknown_potions_have_no_effects() {
        for potion in ["minecraft:water", "minecraft:awkward", "other:potion"] {
            assert!(effects_of(&Tag::String(potion.into())).is_empty());
        }
        assert_eq!(effects_of(&Tag::String("minecraft:swiftness".into())).len(), 1);
    }
}
