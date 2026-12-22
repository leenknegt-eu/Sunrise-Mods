//! The world's enchantments as [`crate::rules`] needs them, read once for each load of the data
//! packs.

use crate::rules::{BOOK, ENCHANTED_BOOK, Enchantment, Leveled, Registry, Table, template};
use mod_api::serde_json::{self, Value};
use mod_api::{
    Compound, ComponentId, Identifier, ItemKey, ItemResource, ItemStack, PackType, ServerHost, Tag,
    TagKey, TagMembers,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::rc::Rc;

/// Upstream's tags of what each machine may use, all in the mod's jar.
pub mod pools {
    pub const ENCHANTING: &str = "create_enchantment_industry:blaze_enchanter/enchanting";
    pub const SUPER_ENCHANTING: &str = "create_enchantment_industry:blaze_enchanter/super_enchanting";
    pub const CURSES: &str = "create_enchantment_industry:blaze_enchanter/penalty_curses";
    pub const CURSES_DENIED: &str = "create_enchantment_industry:blaze_enchanter/penalty_curses_deny";
    pub const PRINTER_DENIED: &str = "create_enchantment_industry:printer/deny";
}

enum Choice {
    Tag(TagKey<ItemKey>),
    Item(ItemKey),
}

pub struct Loaded {
    table: Table,
    /// `primary_items`, of the enchantments that have them.
    primary: HashMap<String, Vec<Choice>>,
    pools: HashMap<&'static str, HashSet<String>>,
    /// The durability a point of experience repairs, of the enchantments that repair with it.
    repairs: HashMap<String, f32>,
}

thread_local! {
    static LOADED: RefCell<Option<Rc<Loaded>>> = const { RefCell::new(None) };
}

/// The data packs were loaded again, or the server stopped.
pub fn forget() {
    LOADED.set(None);
}

/// The enchantments' rules in `host`'s world.
pub fn rules(host: &dyn ServerHost) -> Rules<'_> {
    let loaded = LOADED.with_borrow_mut(|l| l.get_or_insert_with(|| Rc::new(load(host))).clone());
    Rules { host, loaded }
}

fn load(host: &dyn ServerHost) -> Loaded {
    let mut primary = HashMap::new();
    let mut list = Vec::new();
    let mut repairs = HashMap::new();
    for info in host.enchantments() {
        let json = definition(host, &info.id).unwrap_or(Value::Null);
        if let Some(factor) = repair_factor(&json) {
            repairs.insert(info.id.clone(), factor);
        }
        if let Some(items) = json.get("primary_items") {
            primary.insert(info.id.clone(), choices(host, items));
        }
        // The game answers for a definition no pack's file gives (`minimum cost`, exactly).
        let first = host.enchantment_min_cost(&info.id, 1).unwrap_or(0);
        let second = host.enchantment_min_cost(&info.id, 2).unwrap_or(first);
        list.push(Enchantment {
            max_level: info.max_level as i32,
            weight: info.weight,
            anvil_cost: info.anvil_cost as i32,
            curse: info.curse,
            min_cost: [first, second - first],
            max_cost: cost_line(&json, "max_cost").unwrap_or([first + 50, second - first]),
            id: info.id,
        });
    }
    let members = |name: &'static str| (name, tag_members(host, name));
    Loaded {
        repairs,
        table: Table::new(list),
        primary,
        pools: [
            pools::ENCHANTING,
            pools::SUPER_ENCHANTING,
            pools::CURSES,
            pools::CURSES_DENIED,
            pools::PRINTER_DENIED,
        ]
        .map(members)
        .into(),
    }
}

/// The product of a definition's `minecraft:repair_with_xp` multipliers (2 for Mending); `None`
/// for one without the effect, or with one that isn't a plain multiplier.
fn repair_factor(json: &Value) -> Option<f32> {
    let effects = json.get("effects")?.get("minecraft:repair_with_xp")?.as_array()?;
    let mut factor = 1.0;
    for entry in effects {
        let effect = entry.get("effect")?;
        if effect.get("type")?.as_str()?.trim_start_matches("minecraft:") != "multiply" {
            return None;
        }
        factor *= effect.get("factor")?.as_f64()? as f32;
    }
    Some(factor)
}

/// `data/<namespace>/enchantment/<path>.json` of the highest pack that has it.
fn definition(host: &dyn ServerHost, id: &str) -> Option<Value> {
    let (namespace, path) = id.split_once(':')?;
    let file = Identifier::parse(&format!("{namespace}:enchantment/{path}.json")).ok()?;
    let mut bytes = Vec::new();
    host.open_resource(PackType::ServerData, &file)
        .ok()??
        .read_to_end(&mut bytes)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// `Enchantment.Cost`: the base and what each level above the first adds.
fn cost_line(json: &Value, key: &str) -> Option<[i32; 2]> {
    let cost = json.get(key)?;
    let read = |name: &str| i32::try_from(cost.get(name)?.as_i64()?).ok();
    Some([read("base")?, read("per_level_above_first").unwrap_or(0)])
}

fn choices(host: &dyn ServerHost, items: &Value) -> Vec<Choice> {
    let one = |value: &Value| {
        let text = value.as_str()?;
        match text.strip_prefix('#') {
            Some(tag) => {
                let key = host.tags().key(&Identifier::parse(tag).ok()?)?;
                Some(Choice::Tag(key.typed()))
            }
            None => host.item_key(&Identifier::parse(text).ok()?).map(Choice::Item),
        }
    };
    match items {
        Value::Array(list) => list.iter().filter_map(one).collect(),
        one_item => one(one_item).into_iter().collect(),
    }
}

fn tag_members(host: &dyn ServerHost, name: &str) -> HashSet<String> {
    let members = Identifier::parse(name)
        .ok()
        .and_then(|id| host.tags().key(&id))
        .map(|key| host.tags().enchantments(key.typed()));
    match members {
        Some(TagMembers::Members(keys)) => keys
            .into_iter()
            .filter_map(|key| key.id(host))
            .map(|id| id.as_str().to_owned())
            .collect(),
        _ => HashSet::new(),
    }
}

pub struct Rules<'a> {
    host: &'a dyn ServerHost,
    loaded: Rc<Loaded>,
}

impl Rules<'_> {
    pub fn in_pool(&self, pool: &str, id: &str) -> bool {
        self.loaded.pools.get(pool).is_some_and(|pool| pool.contains(id))
    }

    /// What an enchanter may put on `item` (`isPrimaryItemFor`, any for a book).
    pub fn enchanting_pool(&self, item: ItemKey, special: bool) -> Vec<Enchantment> {
        let pool = if special { pools::SUPER_ENCHANTING } else { pools::ENCHANTING };
        let id = item.id(self.host).unwrap_or_default().to_owned();
        self.loaded
            .table
            .list
            .iter()
            .filter(|e| self.in_pool(pool, &e.id))
            .filter(|e| id == BOOK || (self.supports(&e.id, &id) && self.is_primary(&e.id, item)))
            .cloned()
            .collect()
    }

    fn is_primary(&self, enchantment: &str, item: ItemKey) -> bool {
        let Some(choices) = self.loaded.primary.get(enchantment) else {
            return true;
        };
        choices.iter().any(|choice| match choice {
            Choice::Item(key) => *key == item,
            Choice::Tag(tag) => self.host.tags().is_in_tag(item, *tag) == Some(true),
        })
    }

    /// The curses a blocked bolt can put on `item`.
    pub fn curses(&self, item: &str) -> Vec<String> {
        self.loaded
            .table
            .list
            .iter()
            .filter(|e| {
                e.curse
                    && self.in_pool(pools::CURSES, &e.id)
                    && !self.in_pool(pools::CURSES_DENIED, &e.id)
                    && (item == BOOK || self.supports(&e.id, item))
            })
            .map(|e| e.id.clone())
            .collect()
    }

    /// The durability one point of experience repairs on an item with `list`; `None` when none of
    /// them repairs with it.
    pub fn repair_factor(&self, list: &[Leveled]) -> Option<f32> {
        let mut factors = list.iter().filter_map(|(id, _)| self.loaded.repairs.get(id)).peekable();
        factors.peek()?;
        Some(factors.product())
    }

    /// What grinding `list` off is worth: the sum of its enchantments' minimum costs.
    pub fn grinding_cost(&self, list: &[Leveled]) -> i32 {
        grinding_cost(&self.loaded.table, list)
    }

    pub fn is_curse(&self, id: &str) -> bool {
        self.get(id).is_some_and(|e| e.curse)
    }
}

fn grinding_cost(table: &Table, list: &[Leveled]) -> i32 {
    list.iter()
        .filter_map(|(id, level)| Some(table.get(id).filter(|e| !e.curse)?.min_cost(*level)))
        .fold(0, |sum, cost| sum.saturating_add(cost.max(0)))
}

/// [`Rules::grinding_cost`] where there is no host to ask, once a machine's tick has read the
/// enchantments; 0 before that.
pub fn known_grinding_cost(list: &[Leveled]) -> i32 {
    LOADED.with_borrow(|l| l.as_ref().map_or(0, |l| grinding_cost(&l.table, list)))
}

impl Registry for Rules<'_> {
    fn get(&self, id: &str) -> Option<&Enchantment> {
        self.loaded.table.get(id)
    }

    fn index(&self, id: &str) -> usize {
        self.loaded.table.index.get(id).copied().unwrap_or(usize::MAX)
    }

    fn compatible(&self, a: &str, b: &str) -> bool {
        self.host.enchantments_compatible(a, b)
    }

    fn supports(&self, id: &str, item: &str) -> bool {
        template(item).is_some()
            || item == ENCHANTED_BOOK
            || Identifier::parse(item)
                .ok()
                .and_then(|item| self.host.item_key(&item))
                .is_some_and(|item| self.host.enchantment_supports(id, item))
    }
}

// Enchantments on a stack ----------------------------------------------------------------------

/// Books and templates store theirs (`EnchantmentHelper.getComponentType`).
pub fn component_of(item: &str) -> &'static str {
    if item == ENCHANTED_BOOK || template(item).is_some() {
        "minecraft:stored_enchantments"
    } else {
        "minecraft:enchantments"
    }
}

/// The `(id, level)` pairs of an enchantments component.
pub fn levels(component: Option<&Tag>) -> Vec<Leveled> {
    let Some(Tag::Compound(component)) = component else {
        return Vec::new();
    };
    let list = match component.get(&"levels".into()) {
        Some(Tag::Compound(levels)) => levels,
        _ => component,
    };
    list.iter()
        .filter_map(|(id, level)| match level {
            Tag::Int(level) if *level > 0 => Some((id.to_string_lossy(), *level)),
            _ => None,
        })
        .collect()
}

pub fn component<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&id.into())
}

pub fn enchantments(stack: &ItemStack, item: &str) -> Vec<Leveled> {
    levels(component(stack, component_of(item)))
}

/// Leaves `stack` with exactly `list`. With none it is back at the item's own (empty) component:
/// taking the component off instead would leave an item that can never be enchanted again.
pub fn set_enchantments(stack: &mut ItemStack, item: &str, list: &[Leveled]) {
    let key = component_of(item);
    let levels: Compound = list
        .iter()
        .filter(|(_, level)| *level > 0)
        .map(|(id, level)| (id.as_str().into(), Tag::Int(*level)))
        .collect();
    if !levels.is_empty() {
        let _ = stack.apply_components(&Compound::from([(key.into(), Tag::Compound(levels))]));
    } else if let Some(plain) = ItemStack::new(stack.item(), 1) {
        stack.copy_component_from(&plain, key);
    }
}

/// A component's value, the item's default when the stack has none of its own.
pub fn value(host: &dyn ServerHost, stack: &ItemStack, id: &str) -> Option<Tag> {
    ItemResource::of(stack).value(host, &ComponentId::new(id)?)
}

/// `ItemStack.getEnchantmentValue`.
pub fn enchantability(host: &dyn ServerHost, stack: &ItemStack) -> i32 {
    match value(host, stack, "minecraft:enchantable") {
        Some(Tag::Compound(c)) => crate::tank::int(&c, "value").unwrap_or(0),
        Some(Tag::Int(value)) => value,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::TEMPLATE;

    #[test]
    fn enchantments_read_back_and_come_off_without_a_trace() {
        let list = vec![("minecraft:sharpness".to_owned(), 5)];
        assert_eq!(component_of(TEMPLATE), "minecraft:stored_enchantments");
        assert_eq!(component_of("minecraft:diamond_sword"), "minecraft:enchantments");
        let tag = Tag::Compound([("minecraft:sharpness".into(), Tag::Int(5))].into_iter().collect());
        assert_eq!(levels(Some(&tag)), list);
    }

    #[test]
    fn a_stripped_item_is_like_a_new_one() {
        let mut host = mod_api::testing::FakeHost::new();
        let id = mod_api::Identifier::parse("minecraft:diamond_sword").unwrap();
        host.registries.resolve_items([id.clone()]).unwrap();
        let key = (&host as &dyn mod_api::Host).item_key(&id).unwrap();
        let plain = ItemStack::new(key, 1).unwrap();
        let mut sword = plain.clone();
        set_enchantments(&mut sword, "minecraft:diamond_sword", &[("minecraft:sharpness".into(), 5)]);
        assert!(!sword.same_components(&plain));
        set_enchantments(&mut sword, "minecraft:diamond_sword", &[]);
        // A removed component is a change of its own, which no anvil or table gets past.
        assert!(sword.same_components(&plain));
    }

    #[test]
    fn mending_repairs_two_for_a_point() {
        let of = |json: &str| repair_factor(&serde_json::from_str(json).unwrap());
        let mending = r#"{"effects":{"minecraft:repair_with_xp":
            [{"effect":{"type":"minecraft:multiply","factor":2.0}}]}}"#;
        assert_eq!(of(mending), Some(2.0));
        assert_eq!(of(r#"{"effects":{}}"#), None);
        assert_eq!(of(&mending.replace("multiply", "add")), None);
    }

    #[test]
    fn a_cost_line_reads_the_games_file() {
        let json: Value =
            serde_json::from_str(r#"{"max_cost":{"base":21,"per_level_above_first":11}}"#).unwrap();
        assert_eq!(cost_line(&json, "max_cost"), Some([21, 11]));
        assert_eq!(cost_line(&json, "min_cost"), None);
    }
}
