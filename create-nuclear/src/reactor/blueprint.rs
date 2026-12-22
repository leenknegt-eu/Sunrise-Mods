//! The reactor blueprint's pattern data, ported from
//! `ReactorBluePrintData`, `PatternData` and `PatternReader`.
//!
//! The blueprint stores the 57-slot rod grid as the `createnuclear:reactor_blue_print_data`
//! item component, exactly as upstream does: `countCooledRod`, `countFuelRod` and a
//! `pattern` list of `{slot, Stack}`. A stack is `{}` when empty, else `{id, count}`.

use mod_api::{Compound, Tag};

/// The component id of the blueprint's pattern (`CNDataComponents.REACTOR_BLUE_PRINT_DATA`).
pub const BLUEPRINT_DATA: &str = "createnuclear:reactor_blue_print_data";
/// The component id of the heat stored on a blueprint (`CNDataComponents.HEAT`).
pub const HEAT: &str = "createnuclear:heat";

/// A reference to an item stack: id and count. Upstream stores a full
/// `ItemStack`; rods carry no components, so an id and a count are the same
/// thing for every stack a blueprint holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackRef {
    pub item: String,
    pub count: u32,
}

impl StackRef {
    pub fn new(item: impl Into<String>, count: u32) -> Self {
        Self {
            item: item.into(),
            count,
        }
    }

    /// `ItemStack.CODEC`: `{id, count}`.
    fn decode(tag: &Tag) -> Option<Self> {
        let Tag::Compound(c) = tag else { return None };
        let Tag::String(id) = c.get(&"id".into())? else {
            return None;
        };
        let count = match c.get(&"count".into()) {
            Some(Tag::Int(n)) => (*n).max(0) as u32,
            None => 1,
            _ => return None,
        };
        Some(Self {
            item: id.to_string_lossy(),
            count,
        })
    }

    fn encode(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("id".into(), Tag::String(self.item.as_str().into()));
        c.insert("count".into(), Tag::Int(self.count as i32));
        Tag::Compound(c)
    }
}

/// One pattern slot (`PatternData`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternData {
    pub slot: i32,
    pub stack: Option<StackRef>,
}

impl PatternData {
    fn decode(tag: &Tag) -> Option<Self> {
        let Tag::Compound(c) = tag else { return None };
        let slot = match c.get(&"slot".into()) {
            Some(Tag::Int(n)) => *n,
            _ => return None,
        };
        let stack = match c.get(&"Stack".into()) {
            // The optional stack codec writes `{}` for empty.
            Some(Tag::Compound(stack)) if stack.is_empty() => None,
            Some(other) => StackRef::decode(other),
            None => None,
        };
        Some(Self { slot, stack })
    }

    fn encode(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("slot".into(), Tag::Int(self.slot));
        match &self.stack {
            Some(stack) => {
                c.insert("Stack".into(), stack.encode());
            }
            None => {
                c.insert("Stack".into(), Tag::Compound(Compound::new()));
            }
        }
        Tag::Compound(c)
    }
}

/// The blueprint's configured pattern (`ReactorBluePrintData`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlueprintData {
    pub count_cooled_rod: i32,
    pub count_fuel_rod: i32,
    pub pattern: Vec<PatternData>,
}

impl BlueprintData {
    pub fn empty() -> Self {
        Self {
            count_cooled_rod: 0,
            count_fuel_rod: 0,
            pattern: Vec::new(),
        }
    }

    /// `ReactorBluePrintData.hasRods`: whether any rod is placed. A pattern
    /// saved with no rods is not empty, only its counts tell.
    pub fn has_rods(&self) -> bool {
        self.count_fuel_rod > 0 || self.count_cooled_rod > 0
    }

    /// Whether this is the shared `EMPTY` (no pattern array at all), which the
    /// controller treats as "no blueprint configured".
    pub fn is_empty(&self) -> bool {
        self.pattern.is_empty()
    }

    /// `ReactorBluePrintData.patternAll(level)`: rods stay, every other slot
    /// becomes a glass pane. Recomputed on demand.
    pub fn pattern_all(&self) -> Vec<PatternData> {
        self.pattern
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let is_rod = entry.stack.as_ref().is_some_and(|stack| {
                    let rod = crate::reactor::logic::rod_for_item(&stack.item);
                    crate::reactor::logic::is_fuel(rod) || crate::reactor::logic::is_cooled(rod)
                });
                PatternData {
                    slot: i as i32,
                    stack: if is_rod {
                        entry.stack.clone()
                    } else {
                        Some(StackRef::new("minecraft:glass_pane", 1))
                    },
                }
            })
            .collect()
    }

    /// `PatternReader.readItemCounts`: one count per non-glass slot, whatever
    /// the stack's own count.
    pub fn read_item_counts(&self) -> std::collections::BTreeMap<String, i32> {
        let mut counts = std::collections::BTreeMap::new();
        for slot in self.pattern_all() {
            let Some(stack) = slot.stack else { continue };
            if stack.item == "minecraft:glass_pane" {
                continue;
            }
            *counts.entry(stack.item).or_insert(0) += 1;
        }
        counts
    }

    /// `ReactorBluePrintItem.getItemStorage`: the pattern as 57 slots, empty
    /// when the saved pattern isn't exactly 57 long.
    pub fn stack_storage(&self) -> Vec<Option<StackRef>> {
        let mut slots = vec![None; crate::reactor::logic::PATTERN_SLOTS];
        if self.pattern.len() != crate::reactor::logic::PATTERN_SLOTS {
            return slots;
        }
        for (i, entry) in self.pattern.iter().enumerate() {
            slots[i] = entry.stack.clone();
        }
        slots
    }

    /// The slots as the heat calculator reads them: the rod item per slot.
    pub fn rod_slots(&self) -> Vec<Option<crate::reactor::logic::PatternRod>> {
        self.stack_storage()
            .into_iter()
            .map(|slot| slot.map(|stack| crate::reactor::logic::PatternRod { item: stack.item }))
            .collect()
    }

    /// Decode from the component's NBT (`ReactorBluePrintData.CODEC`).
    pub fn decode(tag: &Tag) -> Option<Self> {
        let Tag::Compound(c) = tag else { return None };
        let int = |key: &str| match c.get(&key.into()) {
            Some(Tag::Int(n)) => Some(*n),
            _ => None,
        };
        let count_cooled_rod = int("countCooledRod")?;
        let count_fuel_rod = int("countFuelRod")?;
        let pattern = match c.get(&"pattern".into()) {
            Some(Tag::List(list)) => list
                .iter()
                .map(PatternData::decode)
                .collect::<Option<Vec<_>>>()?,
            _ => return None,
        };
        Some(Self {
            count_cooled_rod,
            count_fuel_rod,
            pattern,
        })
    }

    /// Encode to the component's NBT.
    pub fn encode(&self) -> Tag {
        let mut c = Compound::new();
        c.insert("countCooledRod".into(), Tag::Int(self.count_cooled_rod));
        c.insert("countFuelRod".into(), Tag::Int(self.count_fuel_rod));
        c.insert(
            "pattern".into(),
            Tag::List(self.pattern.iter().map(PatternData::encode).collect()),
        );
        Tag::Compound(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern() -> Vec<PatternData> {
        let mut slots: Vec<PatternData> = (0..57)
            .map(|slot| PatternData { slot, stack: None })
            .collect();
        slots[0] = PatternData {
            slot: 0,
            stack: Some(StackRef::new("createnuclear:uranium_rod", 3)),
        };
        slots[1] = PatternData {
            slot: 1,
            stack: Some(StackRef::new("createnuclear:graphite_rod", 1)),
        };
        slots[2] = PatternData {
            slot: 2,
            stack: Some(StackRef::new("minecraft:dirt", 5)),
        };
        slots
    }

    #[test]
    fn the_component_round_trips() {
        let data = BlueprintData {
            count_cooled_rod: 1,
            count_fuel_rod: 1,
            pattern: pattern(),
        };
        let tag = data.encode();
        assert_eq!(BlueprintData::decode(&tag), Some(data));
        // An empty pattern writes an empty list and reads back as EMPTY-length.
        let empty = BlueprintData::empty();
        assert_eq!(BlueprintData::decode(&empty.encode()), Some(empty));
        // Garbage is refused, not panicked on.
        assert_eq!(BlueprintData::decode(&Tag::Int(3)), None);
        assert_eq!(BlueprintData::decode(&Tag::Compound(Compound::new())), None);
    }

    #[test]
    fn pattern_all_keeps_rods_and_replaces_the_rest_with_glass() {
        let data = BlueprintData {
            count_cooled_rod: 1,
            count_fuel_rod: 1,
            pattern: pattern(),
        };
        let all = data.pattern_all();
        assert_eq!(all.len(), 57);
        assert_eq!(
            all[0].stack,
            Some(StackRef::new("createnuclear:uranium_rod", 3))
        );
        assert_eq!(
            all[1].stack,
            Some(StackRef::new("createnuclear:graphite_rod", 1))
        );
        assert_eq!(all[2].stack, Some(StackRef::new("minecraft:glass_pane", 1)));
        assert_eq!(all[3].stack, Some(StackRef::new("minecraft:glass_pane", 1)));
        // The slot is the index, not the saved slot field.
        assert_eq!(all[10].slot, 10);
    }

    #[test]
    fn item_counts_count_slots_not_stack_sizes() {
        let data = BlueprintData {
            count_cooled_rod: 1,
            count_fuel_rod: 1,
            pattern: pattern(),
        };
        let counts = data.read_item_counts();
        assert_eq!(counts.get("createnuclear:uranium_rod"), Some(&1));
        assert_eq!(counts.get("createnuclear:graphite_rod"), Some(&1));
        assert_eq!(counts.get("minecraft:dirt"), None);
        assert_eq!(counts.get("minecraft:glass_pane"), None);
    }

    #[test]
    fn has_rods_follows_the_counts() {
        assert!(!BlueprintData::empty().has_rods());
        assert!(
            BlueprintData {
                count_fuel_rod: 1,
                pattern: pattern(),
                ..BlueprintData::empty()
            }
            .has_rods()
        );
        assert!(
            BlueprintData {
                count_cooled_rod: 2,
                pattern: pattern(),
                ..BlueprintData::empty()
            }
            .has_rods()
        );
    }

    #[test]
    fn the_stack_storage_needs_exactly_57_slots() {
        let data = BlueprintData {
            pattern: pattern(),
            ..BlueprintData::empty()
        };
        let storage = data.stack_storage();
        assert_eq!(storage.len(), 57);
        assert_eq!(
            storage[0],
            Some(StackRef::new("createnuclear:uranium_rod", 3))
        );
        let short = BlueprintData {
            pattern: pattern()[..10].to_vec(),
            ..BlueprintData::empty()
        };
        assert!(short.stack_storage().iter().all(Option::is_none));
    }

    #[test]
    fn rod_slots_carry_the_item_ids_for_the_heat_calculator() {
        let data = BlueprintData {
            pattern: pattern(),
            ..BlueprintData::empty()
        };
        let slots = data.rod_slots();
        assert_eq!(
            slots[0],
            Some(crate::reactor::logic::PatternRod {
                item: "createnuclear:uranium_rod".into()
            })
        );
        assert_eq!(slots[3], None);
    }
}
