//! Reading and draining the engine's saved fluid tanks: a block entity's
//! `fluids` list of `{Fluid, Amount}` compounds, as `ModFluidTanks` keeps it.

use mod_api::{Compound, Tag};

/// The fluid in tank `index`: its id (when non-empty) and its amount.
pub fn tank_fluid(data: &Compound, index: usize) -> (Option<String>, i32) {
    let Some(Tag::List(list)) = data.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(entry)) = list.get(index) else {
        return (None, 0);
    };
    let amount = match entry.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => *a,
        _ => 0,
    };
    let fluid = if amount > 0 {
        match entry.get(&"Fluid".into()) {
            Some(Tag::String(id)) => {
                let id = id.to_string_lossy();
                (id != "minecraft:empty").then_some(id)
            }
            _ => None,
        }
    } else {
        None
    };
    (fluid, amount)
}

/// Tank `index` drained by `amount` (never below zero), as the new `fluids`
/// tag; `None` when there is no such tank.
pub fn drain(data: &Compound, index: usize, amount: i32) -> Option<Tag> {
    let Some(Tag::List(mut list)) = data.get(&"fluids".into()).cloned() else {
        return None;
    };
    let entry = list.get_mut(index)?;
    let Tag::Compound(tank) = entry else {
        return None;
    };
    let current = match tank.get(&"Amount".into()) {
        Some(Tag::Int(a)) => *a,
        _ => 0,
    };
    tank.insert("Amount".into(), Tag::Int((current - amount.max(0)).max(0)));
    Some(Tag::List(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tanks(entries: &[(&str, i32)]) -> Compound {
        let list = entries
            .iter()
            .map(|(id, amount)| {
                let mut c = Compound::new();
                c.insert("Fluid".into(), Tag::String((*id).into()));
                c.insert("Amount".into(), Tag::Int(*amount));
                Tag::Compound(c)
            })
            .collect();
        Compound::from([("fluids".into(), Tag::List(list))])
    }

    #[test]
    fn a_tank_reads_its_fluid_and_amount() {
        let data = tanks(&[("minecraft:water", 1000), ("createnuclear:nitrogen", 5)]);
        assert_eq!(tank_fluid(&data, 0), (Some("minecraft:water".into()), 1000));
        assert_eq!(
            tank_fluid(&data, 1),
            (Some("createnuclear:nitrogen".into()), 5)
        );
        assert_eq!(tank_fluid(&data, 2), (None, 0));
        assert_eq!(tank_fluid(&Compound::new(), 0), (None, 0));
    }

    #[test]
    fn an_empty_tank_reports_no_fluid() {
        let data = tanks(&[("minecraft:water", 0)]);
        assert_eq!(tank_fluid(&data, 0), (None, 0));
        let mut c = Compound::new();
        c.insert("Fluid".into(), Tag::String("minecraft:empty".into()));
        c.insert("Amount".into(), Tag::Int(3));
        let data = Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(c)]))]);
        assert_eq!(tank_fluid(&data, 0), (None, 3));
    }

    #[test]
    fn draining_removes_only_what_is_there() {
        let data = tanks(&[("minecraft:water", 1000)]);
        let Tag::List(list) = drain(&data, 0, 250).unwrap() else {
            panic!("not a list")
        };
        let Tag::Compound(tank) = &list[0] else {
            panic!()
        };
        assert_eq!(tank.get(&"Amount".into()), Some(&Tag::Int(750)));
        // Over-draining clamps at zero.
        let Tag::List(list) = drain(&data, 0, 5000).unwrap() else {
            panic!()
        };
        let Tag::Compound(tank) = &list[0] else {
            panic!()
        };
        assert_eq!(tank.get(&"Amount".into()), Some(&Tag::Int(0)));
        // No such tank.
        assert_eq!(drain(&data, 3, 1), None);
        assert_eq!(drain(&Compound::new(), 0, 1), None);
    }
}
