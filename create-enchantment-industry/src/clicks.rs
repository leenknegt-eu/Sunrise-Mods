//! Clicks on the three blaze machines (`BlazeExperienceBlock.useItemOn`, `useWithoutItem`).

use crate::blaze::{self, CLASSIC, ENCHANTER, FORGER, Fuelling, Inputs, TEMPLATE, TIME};
use crate::machine::{self, Machine, item_id, one};
use crate::{addons, classic, enchanter, forger, rules, tank};
use mod_api::{
    BlockClick, BlockPart, Compound, HostSide, InteractionResult, ItemResource, ItemStack, PlayerRef, ServerHost,
    SoundSource, Tag, Text, UseItemOnEvent, UseWithoutItemEvent,
};

/// The slot of `block` one of `stack` goes in by hand.
fn slot_for(host: &dyn ServerHost, block: &str, stack: &ItemStack, inputs: &Inputs) -> Option<u32> {
    let free = inputs.stacks.first().is_some_and(Option::is_none);
    match block {
        ENCHANTER => (free && !enchanter::targets(host, stack, inputs).1.is_empty()).then_some(0),
        CLASSIC => (free && !classic::targets(host, stack, inputs).is_empty()).then_some(0),
        FORGER => forger::hand_insert(inputs),
        _ => None,
    }
}

fn idle() -> Compound {
    Compound::from([(TIME.into(), Tag::Int(-1))])
}

fn use_item(
    machine: &mut Machine<'_>,
    block: &str,
    click: &BlockClick<'_>,
    player: PlayerRef,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    let id = item_id(&*machine.host, stack);
    let data = machine.data()?;
    let real = player.is_fake(&*machine.host) != Some(true);
    let fuel = blaze::fuelling(&data, &id, real);
    match fuel {
        Fuelling::No => {}
        Fuelling::Refused => return Some(InteractionResult::Fail),
        Fuelling::Creative | Fuelling::Fill { .. } => {
            if !machine::take_held(machine.host, player, click.hand, 1) {
                return Some(InteractionResult::Fail);
            }
            blaze::feed(machine, &data, fuel);
            let free = player.has_infinite_materials(&*machine.host) == Some(true);
            if let Fuelling::Fill { leaves: Some(leaves), .. } = fuel
                && !free
                && let Some(leaves) = machine::new_stack(&*machine.host, leaves)
            {
                machine::give(machine.host, machine.level, machine.pos, player, leaves);
            }
            return Some(InteractionResult::Success);
        }
    }
    // The template slot takes a copy, from a click anywhere on a side.
    if block == CLASSIC
        && is_side(click)
        && let Some(template) = classic::template_of(&*machine.host, stack)
    {
        set_template(machine, Some(template));
        return Some(InteractionResult::Success);
    }
    // A forger takes one in each slot from one click.
    let mut taken = false;
    let mut left = stack.count();
    while left > 0 {
        let data = machine.data()?;
        let inputs = blaze::inputs(&*machine.host, machine.level, machine.pos, block, &data);
        let Some(slot) = slot_for(&*machine.host, block, stack, &inputs) else {
            break;
        };
        if !machine::take_held(machine.host, player, click.hand, 1) {
            break;
        }
        if !machine.set_slot(slot, one(stack), idle()) {
            if player.has_infinite_materials(&*machine.host) != Some(true)
                && let Some(back) = one(stack)
            {
                machine::give(machine.host, machine.level, machine.pos, player, back);
            }
            break;
        }
        taken = true;
        left -= 1;
    }
    taken.then_some(InteractionResult::Success)
}

fn is_side(click: &BlockClick<'_>) -> bool {
    click.hit.face[1] == 0
}

/// Sets or clears the template, as the box on the machine's side does.
pub fn set_template(machine: &mut Machine<'_>, template: Option<ItemStack>) {
    let sound = if template.is_some() {
        "minecraft:entity.item_frame.add_item"
    } else {
        "minecraft:entity.item_frame.remove_item"
    };
    let template = template.and_then(|stack| stack.to_nbt(&*machine.host));
    // An empty compound would be merged into the old one: the key has to hold something else.
    let tag = template.map_or(Tag::Byte(0), Tag::Compound);
    if tank::compound(&machine.data().unwrap_or_default(), TEMPLATE).is_some() {
        // A merge would leave the old template's components.
        machine.merge([(TEMPLATE, Tag::Byte(0))]);
    }
    machine.merge([(TEMPLATE, tag), (TIME, Tag::Int(-1))]);
    machine.sound(sound, [0.25, 0.0], [0.1, 0.0]);
}

/// A short click on the enchanter's value box: the held item becomes its template.
#[cfg_attr(test, allow(dead_code))]
pub fn enchanter_box(machine: &mut Machine<'_>, player: PlayerRef) {
    let Some(stack) = machine::held(&*machine.host, player, mod_api::Hand::Main) else {
        set_template(machine, None);
        return;
    };
    // An arm is being set up with the machine as its target.
    if item_id(&*machine.host, &stack) == "create:mechanical_arm" {
        return;
    }
    match enchanter::template_of(&*machine.host, &stack) {
        Some(template) => set_template(machine, Some(template)),
        None => refuse(
            machine,
            player,
            "create_enchantment_industry.gui.blaze_enchanter.template.invalid",
        ),
    }
}

/// Tells a player what they did was refused, as Create does.
pub fn refuse(machine: &mut Machine<'_>, player: PlayerRef, why: &str) {
    let _ = player.action_bar(machine.host, Text::translate(why, Vec::new()));
    player.play_sound(machine.host, "create:deny", SoundSource::Players, 1.0, 1.0);
}

fn use_empty(
    machine: &mut Machine<'_>,
    block: &str,
    click: &BlockClick<'_>,
    player: PlayerRef,
) -> Option<InteractionResult> {
    // The forger gives what it made first.
    let slot = (0..blaze::slots(block) as u32).rev().find(|slot| machine.slot(*slot).is_some());
    if let Some(slot) = slot {
        let stack = machine.slot(slot)?;
        if machine.set_slot(slot, None, idle()) {
            machine::give(machine.host, machine.level, machine.pos, player, stack);
        }
        return Some(InteractionResult::Success);
    }
    let template = blaze::template(&*machine.host, &machine.data()?).is_some();
    if block == CLASSIC && template && click.stack.is_none() && is_side(click) {
        set_template(machine, None);
        return Some(InteractionResult::Success);
    }
    None
}

/// What the client expects of a click with an item, so that it doesn't use the item as well.
fn expected(block: &str, item: &str) -> bool {
    rules::fuel(item).is_some()
        || item == "create:creative_blaze_cake"
        || block == FORGER
        || rules::template(item).is_some()
}

pub struct BlazeClicks(pub &'static str);

#[mod_api::sunrise_part]
impl BlockPart for BlazeClicks {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        match host {
            HostSide::Server(host) => {
                if addons::is_wrench(&*host, click.stack?) {
                    return None;
                }
                let level = host.level(click.dimension.key().id())?;
                let player = host.player(click.player)?;
                let pos = click.pos;
                use_item(&mut Machine { host, level, pos }, self.0, click, player)
            }
            HostSide::Client(host) => {
                let stack = click.stack?;
                let item = stack.item().id(&*host)?;
                let takes = expected(self.0, item)
                    || (self.0 == ENCHANTER && ItemResource::of(stack).enchantable(&*host));
                (!addons::is_wrench(&*host, stack) && takes)
                    .then_some(InteractionResult::Success)
            }
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return None;
        };
        if click.stack.is_some_and(|stack| addons::is_wrench(&*host, stack)) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let pos = click.pos;
        use_empty(&mut Machine { host, level, pos }, self.0, click, player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_leaves_an_item_to_the_machine_that_takes_it() {
        assert!(expected(ENCHANTER, "minecraft:experience_bottle"), "it must not be thrown");
        assert!(expected(FORGER, "minecraft:diamond_sword"));
        assert!(!expected(ENCHANTER, "minecraft:dirt"));
    }
}
