//! The `createliquidfuel:liquid_fuel` data map: which fluids a blaze burner's liquid stomach
//! accepts, and how long they burn.
//!
//! The values are not shipped here. The upstream jar declares the map under the same id in
//! `data/createliquidfuel/data_maps/fluid/liquid_fuel.json`, and the player owns that jar
//! (`[[jar]]` in `sunrise-mod.toml`), so the server merges it from the data packs into the map
//! this mod registers. Nothing of the upstream file is committed to this repository.

use mod_api::{Compound, DataMap, FluidKey, Tag};

/// The map id, the same one the upstream jar writes its values under.
pub const MAP_ID: &str = "createliquidfuel:liquid_fuel";

/// One fluid fuel, as the upstream's `LiquidFuel` record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiquidFuel {
    /// Ticks the burner burns for one unit of this fluid.
    pub burn_time: u32,
    /// Whether it makes the burner seething rather than fading.
    pub super_heat: bool,
    /// Millibuckets the burner drinks per tick.
    pub amount_consumed_per_tick: u32,
}

impl LiquidFuel {
    /// The defaults the upstream's codec applies when a field is absent: a superheated fuel
    /// burns 32 ticks and 10 mB a tick, any other 20 ticks and 1 mB.
    pub const fn from_fields(super_heat: bool, burn_time: Option<u32>, amount: Option<u32>) -> Self {
        Self {
            burn_time: match burn_time {
                Some(burn_time) => burn_time,
                None if super_heat => 32,
                None => 20,
            },
            super_heat,
            amount_consumed_per_tick: match amount {
                Some(amount) => amount,
                None if super_heat => 10,
                None => 1,
            },
        }
    }

    /// Decodes an entry's NBT: `{burnTime, superHeat, amountConsumedPerTick}`, every field
    /// optional, or the same under `neoforge:value` beside a file's `neoforge:conditions`.
    pub fn from_tag(tag: &Tag) -> Option<Self> {
        let Tag::Compound(fields) = tag else {
            return None;
        };
        let fields = match fields.get(&"neoforge:value".into()) {
            Some(Tag::Compound(value)) => value,
            _ => fields,
        };
        let super_heat = matches!(fields.get(&"superHeat".into()), Some(Tag::Byte(b)) if *b != 0);
        Some(Self::from_fields(
            super_heat,
            whole(fields, "burnTime"),
            whole(fields, "amountConsumedPerTick"),
        ))
    }
}

/// A whole number in NBT, which a JSON file's integers become: an `Int`, a `Long` past its
/// range, or a `Byte`. Negative values are refused.
fn whole(fields: &Compound, key: &str) -> Option<u32> {
    match fields.get(&key.into())? {
        Tag::Int(n) => u32::try_from(*n).ok(),
        Tag::Long(n) => u32::try_from(*n).ok(),
        Tag::Byte(n) => u32::try_from(*n).ok(),
        _ => None,
    }
}

/// The typed map, registered in `data_map_types` and read through [`FluidKey::data`].
pub struct LiquidFuelMap;

impl DataMap for LiquidFuelMap {
    type Entry = FluidKey;
    type Value = LiquidFuel;

    fn id(&self) -> &str {
        MAP_ID
    }

    fn decode(&self, value: &Tag) -> Option<Self::Value> {
        LiquidFuel::from_tag(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compound(pairs: impl IntoIterator<Item = (&'static str, Tag)>) -> Tag {
        Tag::Compound(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    #[test]
    fn a_full_entry_decodes() {
        let fuel = LiquidFuel::from_tag(&compound([
            ("burnTime", Tag::Int(24)),
            ("superHeat", Tag::Byte(1)),
            ("amountConsumedPerTick", Tag::Int(2)),
        ]))
        .unwrap();
        assert_eq!(
            fuel,
            LiquidFuel {
                burn_time: 24,
                super_heat: true,
                amount_consumed_per_tick: 2
            }
        );
    }

    #[test]
    fn absent_fields_take_the_upstream_codec_defaults() {
        // A JSON boolean becomes a Byte, and a whole number an Int (or a Long past i32).
        let plain = LiquidFuel::from_tag(&compound([("burnTime", Tag::Long(20))])).unwrap();
        assert_eq!(plain, LiquidFuel::from_fields(false, Some(20), None));
        assert_eq!((plain.burn_time, plain.amount_consumed_per_tick), (20, 1));
        let hot = LiquidFuel::from_tag(&compound([("superHeat", Tag::Byte(1))])).unwrap();
        assert_eq!((hot.burn_time, hot.amount_consumed_per_tick), (32, 10));
        let empty = LiquidFuel::from_tag(&compound([])).unwrap();
        assert_eq!((empty.burn_time, empty.amount_consumed_per_tick), (20, 1));
    }

    #[test]
    fn a_conditioned_value_is_read_under_neoforge_value() {
        let fuel = LiquidFuel::from_tag(&compound([
            (
                "neoforge:conditions",
                Tag::List(vec![compound([("type", Tag::String("neoforge:mod_loaded".into()))])]),
            ),
            (
                "neoforge:value",
                Tag::Compound(Compound::from([
                    ("burnTime".into(), Tag::Int(10)),
                    ("superHeat".into(), Tag::Byte(1)),
                ])),
            ),
        ]))
        .unwrap();
        assert_eq!((fuel.burn_time, fuel.super_heat), (10, true));
    }

    #[test]
    fn a_non_object_or_negative_value_is_refused_or_ignored() {
        assert_eq!(LiquidFuel::from_tag(&Tag::Int(5)), None);
        let fuel = LiquidFuel::from_tag(&compound([("burnTime", Tag::Int(-3))])).unwrap();
        assert_eq!(fuel.burn_time, 20, "a negative time falls back to the default");
    }
}
