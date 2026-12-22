//! The Classic Blaze Enchanter (`ClassicBlazeEnchanterBlockEntity`): puts one enchantment of its
//! filled Enchanting Template on each item, a super one raising what the item already has.

use crate::blaze::{Inputs, Work};
use crate::enchanter::levels_tag;
use crate::machine::{Dice, item_id, one};
use crate::registry;
use crate::rules::{self, BOOK, ENCHANTED_BOOK, Leveled};
use mod_api::{Compound, ItemStack, ServerHost, Tag};

/// The enchantments of the machine's template, if it is one for the machine's heat.
fn template(host: &dyn ServerHost, inputs: &Inputs) -> Vec<Leveled> {
    let Some(template) = &inputs.template else {
        return Vec::new();
    };
    let id = item_id(host, template);
    if rules::template(&id) != Some(inputs.special) {
        return Vec::new();
    }
    registry::enchantments(template, &id)
}

/// A filled template of either kind: what a click may set.
pub fn template_of(host: &dyn ServerHost, stack: &ItemStack) -> Option<ItemStack> {
    let id = item_id(host, stack);
    let filled = rules::template(&id).is_some() && !registry::enchantments(stack, &id).is_empty();
    filled.then(|| one(stack)).flatten()
}

pub fn targets(host: &dyn ServerHost, stack: &ItemStack, inputs: &Inputs) -> Vec<Leveled> {
    let id = item_id(host, stack);
    if id == BOOK || id == ENCHANTED_BOOK || rules::template(&id).is_some() {
        return Vec::new();
    }
    let has = registry::enchantments(stack, &id);
    rules::classic_targets(&template(host, inputs), &id, &has, inputs.special, &registry::rules(host))
}

pub fn work(host: &dyn ServerHost, inputs: &Inputs) -> Work {
    let rules = registry::rules(host);
    let held = inputs.stacks.first().and_then(Option::as_ref);
    let (targets, cost) = match held {
        Some(held) => {
            let targets = targets(host, held, inputs);
            let cost = rules::classic_cost(&targets, inputs.special, &rules);
            (targets, cost)
        }
        // An idle machine shows what its template can cost at most.
        None => {
            let all = template(host, inputs);
            let cost = rules::classic_cost(&all, inputs.special, &rules);
            (all, cost)
        }
    };
    let mut preview = Compound::new();
    preview.insert("Cost".into(), Tag::Int(cost));
    preview.insert("Targets".into(), levels_tag(&targets));
    Work {
        cost: held.map_or(0, |_| cost.max(0) as u32),
        preview,
    }
}

pub fn finish(host: &dyn ServerHost, inputs: &Inputs, dice: &mut Dice) -> Option<Vec<Option<ItemStack>>> {
    let mut held = one(inputs.stacks.first()?.as_ref()?)?;
    let id = item_id(host, &held);
    let targets = targets(host, &held, inputs);
    let (enchantment, level) = rules::classic_pick(
        &targets,
        &template(host, inputs),
        inputs.cursed,
        &registry::rules(host),
        &mut |bound| dice.below(bound),
    )?;
    let mut has = registry::enchantments(&held, &id);
    rules::set_level(&mut has, &enchantment, level);
    registry::set_enchantments(&mut held, &id, &has);
    Some(vec![Some(held)])
}
