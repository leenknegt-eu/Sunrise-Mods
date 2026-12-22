//! Reading and writing the liquid experience in a block entity's tanks (`fluids`).

use mod_api::{Compound, Tag};

/// Liquid experience: 1 mB is 1 experience point.
pub const EXPERIENCE: &str = "create_enchantment_industry:experience";

/// What one tank holds: no fluid when it is empty.
pub type Tank = (Option<String>, u32);

pub fn read(data: &Compound, index: usize) -> Tank {
    let Some(Tag::List(list)) = data.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(entry)) = list.get(index) else {
        return (None, 0);
    };
    let amount = match entry.get(&"Amount".into()) {
        Some(Tag::Int(amount)) if *amount > 0 => *amount as u32,
        _ => return (None, 0),
    };
    match entry.get(&"Fluid".into()) {
        Some(Tag::String(id)) => match id.to_string_lossy() {
            id if id == "minecraft:empty" => (None, 0),
            id => (Some(id), amount),
        },
        _ => (None, 0),
    }
}

pub fn list(tanks: &[(Option<&str>, u32)]) -> Tag {
    let entry = |(fluid, amount): &(Option<&str>, u32)| {
        let fluid = fluid.filter(|_| *amount > 0);
        Tag::Compound(Compound::from([
            ("Fluid".into(), Tag::String(fluid.unwrap_or("minecraft:empty").into())),
            (
                "Amount".into(),
                Tag::Int(fluid.map_or(0, |_| i32::try_from(*amount).unwrap_or(i32::MAX))),
            ),
        ]))
    };
    Tag::List(tanks.iter().map(entry).collect())
}

/// Tanks of liquid experience, `amounts` mB each.
pub fn experience_list(amounts: &[u32]) -> Tag {
    list(&amounts.iter().map(|a| (Some(EXPERIENCE), *a)).collect::<Vec<_>>())
}

/// The liquid experience in a tank; `None` when it holds another fluid.
pub fn experience(data: &Compound, index: usize) -> Option<u32> {
    match read(data, index) {
        (None, _) => Some(0),
        (Some(fluid), amount) => is_experience(&fluid).then_some(amount),
    }
}

pub fn is_experience(fluid: &str) -> bool {
    fluid == EXPERIENCE || fluid == "create_enchantment_industry:flowing_experience"
}

/// All the liquid experience of a block entity's first `count` tanks.
pub fn total_experience(data: &Compound, count: usize) -> u32 {
    (0..count)
        .filter_map(|i| experience(data, i))
        .fold(0, u32::saturating_add)
}

pub fn int(data: &Compound, key: &str) -> Option<i32> {
    match data.get(&key.into()) {
        Some(Tag::Int(value)) => Some(*value),
        _ => None,
    }
}

pub fn flag(data: &Compound, key: &str) -> bool {
    matches!(data.get(&key.into()), Some(Tag::Byte(value)) if *value != 0)
}

pub fn text(data: &Compound, key: &str) -> Option<String> {
    match data.get(&key.into()) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    }
}

pub fn compound<'a>(data: &'a Compound, key: &str) -> Option<&'a Compound> {
    match data.get(&key.into()) {
        Some(Tag::Compound(value)) => Some(value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(tanks: &[(Option<&str>, u32)]) -> Compound {
        Compound::from([("fluids".into(), list(tanks))])
    }

    #[test]
    fn a_non_xp_fluid_is_not_an_empty_tank() {
        let water = data(&[(Some("minecraft:water"), 250)]);
        assert_eq!(experience(&water, 0), None);
        assert_eq!(read(&water, 0), (Some("minecraft:water".into()), 250));
        assert_eq!(experience(&Compound::new(), 0), Some(0));
    }

    #[test]
    fn tanks_read_back_and_an_empty_one_has_no_fluid() {
        let both = data(&[(Some(EXPERIENCE), 1234), (Some(EXPERIENCE), 0)]);
        assert_eq!(read(&both, 0), (Some(EXPERIENCE.into()), 1234));
        assert_eq!(read(&both, 1), (None, 0));
        assert_eq!(read(&both, 2), (None, 0));
        assert_eq!(total_experience(&both, 2), 1234);
        assert!(is_experience(EXPERIENCE) && !is_experience("minecraft:water"));
    }
}
