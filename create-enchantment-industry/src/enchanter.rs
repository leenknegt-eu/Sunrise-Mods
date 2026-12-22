//! The Blaze Enchanter (`BlazeEnchanterBlockEntity`): enchants an item as an enchanting table at
//! the level it is set to, or, with an item as its template, writes an enchantment for that item
//! on an Enchanting Template.

use crate::blaze::{Inputs, Work};
use crate::machine::{Dice, item_id, one, transmuted};
use crate::registry::{self, Rules};
use crate::rules::{self, BOOK, ENCHANTED_BOOK, Leveled};
use mod_api::{Compound, ItemResource, ItemStack, ServerHost, Tag};

/// The level the machine works at: a value set while it was seething is held to 30 when it is not.
pub fn level(inputs: &Inputs) -> i32 {
    inputs.value.clamp(0, rules::max_enchant_level(inputs.special))
}

/// What the machine can put on `target`, and the level the item is enchanted at.
fn offered(host: &dyn ServerHost, rules: &Rules<'_>, target: &ItemStack, inputs: &Inputs) -> (i32, Vec<Leveled>) {
    let adjusted = rules::adjusted_level(level(inputs), registry::enchantability(host, target));
    let pool = rules.enchanting_pool(target.item(), inputs.special);
    (adjusted, rules::available(&pool, adjusted, inputs.special))
}

/// Whether an item may be a template: anything an enchanting table takes.
pub fn is_template(host: &dyn ServerHost, stack: &ItemStack) -> bool {
    rules::template(&item_id(host, stack)).is_none() && ItemResource::of(stack).enchantable(host)
}

/// Whether the machine has a use for `stack` (`canProcess`).
fn accepts(host: &dyn ServerHost, stack: &ItemStack, inputs: &Inputs) -> bool {
    let id = item_id(host, stack);
    match &inputs.template {
        Some(_) => {
            rules::template(&id) == Some(inputs.special)
                && registry::enchantments(stack, &id).is_empty()
        }
        None => is_template(host, stack),
    }
}

/// What `stack` would get: the level its cost and pool are of, and the pool. Empty when the
/// machine has no use for it.
pub fn targets(host: &dyn ServerHost, stack: &ItemStack, inputs: &Inputs) -> (i32, Vec<Leveled>) {
    if !accepts(host, stack, inputs) {
        return (0, Vec::new());
    }
    offered(
        host,
        &registry::rules(host),
        inputs.template.as_ref().unwrap_or(stack),
        inputs,
    )
}

pub fn work(host: &dyn ServerHost, inputs: &Inputs) -> Work {
    let mut preview = Compound::new();
    let Some(held) = inputs.stacks.first().and_then(Option::as_ref) else {
        return Work { cost: 0, preview };
    };
    let id = item_id(host, held);
    let (_, targets) = targets(host, held, inputs);
    let cost = if targets.is_empty() {
        0
    } else {
        rules::enchanting_cost(level(inputs)).max(0) as u32
    };
    let state = if !targets.is_empty() {
        "ready"
    } else if !registry::enchantments(held, &id).is_empty() {
        "completed"
    } else {
        "invalid"
    };
    preview.insert("State".into(), Tag::String(state.into()));
    preview.insert("Cost".into(), Tag::Int(cost as i32));
    preview.insert("Targets".into(), levels_tag(&targets));
    Work { cost, preview }
}

pub fn levels_tag(list: &[Leveled]) -> Tag {
    let entry = |(id, level): &Leveled| {
        Tag::Compound(Compound::from([
            ("Id".into(), Tag::String(id.as_str().into())),
            ("Level".into(), Tag::Int(*level)),
        ]))
    };
    Tag::List(list.iter().map(entry).collect())
}

/// The slots after a run, `None` when nothing came of it.
pub fn finish(host: &dyn ServerHost, inputs: &Inputs, dice: &mut Dice) -> Option<Vec<Option<ItemStack>>> {
    let held = one(inputs.stacks.first()?.as_ref()?)?;
    let id = item_id(host, &held);
    let (adjusted, offered) = targets(host, &held, inputs);
    if offered.is_empty() {
        return None;
    }
    let direct = inputs.template.is_none();
    let target = inputs.template.as_ref().map_or_else(|| id.clone(), |t| item_id(host, t));
    let rules = registry::rules(host);
    let mut random = |bound| dice.below(bound);
    let mut result = rules::select(
        offered,
        if direct { adjusted } else { level(inputs) },
        inputs.special,
        !direct || id == BOOK,
        &rules,
        &mut random,
    );
    if inputs.special && inputs.cursed {
        rules::add_curse(&mut result, &rules.curses(&target), &mut random);
    }
    let (mut out, into) = if id == BOOK {
        (transmuted(host, &held, ENCHANTED_BOOK)?, ENCHANTED_BOOK.to_owned())
    } else {
        (held, id)
    };
    registry::set_enchantments(&mut out, &into, &result);
    Some(vec![Some(out)])
}

/// The template a click with `stack` sets: one of it. `None` refuses it.
pub fn template_of(host: &dyn ServerHost, stack: &ItemStack) -> Option<ItemStack> {
    is_template(host, stack).then(|| one(stack)).flatten()
}
