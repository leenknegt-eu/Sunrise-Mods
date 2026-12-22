//! Fluid an earlier version of the port kept in a block that no longer has room for it. It stays
//! saved, and is poured into the tank that is there now as that has room.

use mod_api::{
    Compound, FluidResource, FluidStack, HostTransaction, ResourceHandler, ServerHost, Tag,
};

/// The key the game saves a block's own tanks under.
pub const FLUIDS: &str = "fluids";

/// The fluids listed under `key`, by id, with their amounts. An empty tank before a full one is
/// kept as such; none is listed after the last full one.
pub fn entries(nbt: &Compound, key: &str) -> Vec<(String, i32)> {
    let Some(Tag::List(list)) = nbt.get(&key.into()) else {
        return Vec::new();
    };
    let mut all: Vec<(String, i32)> = list
        .iter()
        .map(|tag| {
            let Tag::Compound(tag) = tag else {
                return (String::new(), 0);
            };
            match (tag.get(&"Fluid".into()), tag.get(&"Amount".into())) {
                (Some(Tag::String(id)), Some(Tag::Int(amount))) if *amount > 0 => {
                    (id.to_string_lossy(), *amount)
                }
                _ => (String::new(), 0),
            }
        })
        .collect();
    while all.last().is_some_and(|(_, amount)| *amount == 0) {
        all.pop();
    }
    all
}

/// As [`entries`] reads them, the empty ones left out unless a list has nothing else.
pub fn to_tag(all: &[(String, i32)]) -> Tag {
    Tag::List(
        all.iter()
            .filter(|(_, amount)| *amount > 0)
            .map(|(id, amount)| {
                Tag::compound([
                    ("Fluid", Tag::String(id.as_str().into())),
                    ("Amount", Tag::Int(*amount)),
                ])
            })
            .collect(),
    )
}

/// Pours of `spare` into `tank` what goes in. Whether any did.
pub fn pour(
    host: &mut dyn ServerHost,
    tank: &dyn ResourceHandler<FluidResource>,
    spare: &mut Vec<(String, i32)>,
) -> bool {
    let mut any = false;
    for (id, amount) in spare.iter_mut() {
        let Some(fluid) = host.fluid_key(id) else {
            continue;
        };
        let fluid = FluidResource::of(&FluidStack::new(fluid, 1));
        let want = u32::try_from(*amount).unwrap_or(0);
        let went = host
            .transaction(|host, tx| tank.insert(host, tx, &fluid, want).map_err(drop))
            .unwrap_or(0);
        *amount -= went.min(want) as i32;
        any |= went > 0;
    }
    spare.retain(|(_, amount)| *amount > 0);
    any
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{FakeHost, FakeTank};
    use mod_api::{Direction, FLUIDS as TANKS};

    #[test]
    fn what_fits_is_poured_and_the_rest_stays() {
        let mut host = FakeHost::new();
        host.registries
            .resolve_fluids(["minecraft:water", "minecraft:lava"])
            .unwrap();
        host.level.block_entity([0, 64, 0]).tanks = vec![FakeTank::new(1_000)];
        let level = host.level.level();
        let tank = level
            .capability(&mut host, &TANKS, [0, 64, 0], Some(Direction::Down))
            .unwrap();
        let mut spare = vec![
            ("minecraft:water".to_owned(), 1_500),
            ("minecraft:lava".to_owned(), 200),
            ("gone:fluid".to_owned(), 5),
        ];
        assert!(pour(&mut host, &*tank, &mut spare));
        assert_eq!(
            spare,
            [
                ("minecraft:water".to_owned(), 500),
                ("minecraft:lava".to_owned(), 200),
                ("gone:fluid".to_owned(), 5),
            ]
        );
        assert!(!pour(&mut host, &*tank, &mut spare));
        let data = Compound::from([("Spare".into(), to_tag(&spare))]);
        assert_eq!(entries(&data, "Spare"), spare);
    }
}
