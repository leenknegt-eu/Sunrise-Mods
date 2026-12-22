//! The Blaze Forger (`BlazeForgerBlockEntity`): merges two items, applies a template or a book to
//! one, or takes an enchantment off one onto a blank template.
//!
//! Slots 0 and 1 are its inputs, 2 and 3 what it made.

use crate::blaze::{Inputs, Work};
use crate::enchanter::levels_tag;
use crate::machine::{item_id, new_stack, one};
use crate::registry;
use crate::rules::{self, Forging, Mode, Piece, Refusal, Refused};
use mod_api::{Compound, ItemStack, ServerHost, Tag};

pub fn piece(host: &dyn ServerHost, stack: &ItemStack) -> Piece {
    let item = item_id(host, stack);
    Piece {
        enchantments: registry::enchantments(stack, &item),
        damage: stack.damage() as i32,
        max_damage: host.max_damage(stack.item()).unwrap_or(0) as i32,
        repair_cost: match registry::component(stack, "minecraft:repair_cost") {
            Some(Tag::Int(cost)) => (*cost).max(0),
            _ => 0,
        },
        item,
    }
}

/// `piece` as a stack: `from` with what forging changed, or a new item.
fn stack_of(host: &dyn ServerHost, from: &ItemStack, piece: &Piece) -> Option<ItemStack> {
    let mut stack = if item_id(host, from) == piece.item {
        one(from)?
    } else {
        new_stack(host, &piece.item)?
    };
    registry::set_enchantments(&mut stack, &piece.item, &piece.enchantments);
    if stack.damage() as i32 != piece.damage {
        stack.set_damage(piece.damage.max(0) as u32);
    }
    let patch = Compound::from([("minecraft:repair_cost".into(), Tag::Int(piece.repair_cost))]);
    if piece.repair_cost > 0 {
        stack.apply_components(&patch).ok()?;
    }
    Some(stack)
}

fn input(inputs: &Inputs, slot: usize) -> Option<&ItemStack> {
    inputs.stacks.get(slot)?.as_ref()
}

fn blocked(inputs: &Inputs) -> bool {
    input(inputs, 2).is_some() || input(inputs, 3).is_some()
}

fn forging(host: &dyn ServerHost, inputs: &Inputs) -> Forging {
    let of = |slot| input(inputs, slot).map(|stack| piece(host, stack));
    rules::forge(
        Mode::of(inputs.value),
        inputs.special,
        inputs.cursed,
        of(0).as_ref(),
        of(1).as_ref(),
        &registry::rules(host),
    )
}

/// The two outputs of `forged`.
fn outputs(host: &dyn ServerHost, inputs: &Inputs, forged: &rules::Forged) -> Option<[Option<ItemStack>; 2]> {
    let primary = stack_of(host, input(inputs, 0)?, &forged.primary)?;
    let secondary = match &forged.secondary {
        Some(piece) => Some(stack_of(host, input(inputs, 1)?, piece)?),
        None => None,
    };
    Some([Some(primary), secondary])
}

pub fn finish(host: &dyn ServerHost, inputs: &Inputs) -> Option<Vec<Option<ItemStack>>> {
    let Forging::Ready(forged) = forging(host, inputs) else {
        return None;
    };
    let [primary, secondary] = outputs(host, inputs, &forged)?;
    Some(vec![None, None, primary, secondary])
}

pub fn work(host: &dyn ServerHost, inputs: &Inputs) -> Work {
    let mut preview = Compound::new();
    let mut put = |key: &str, tag: Tag| {
        preview.insert(key.into(), tag);
    };
    let mut cost = 0;
    if blocked(inputs) {
        put("State", Tag::String("blocked".into()));
        return Work { cost, preview };
    }
    match forging(host, inputs) {
        Forging::Empty => {}
        Forging::Missing(why) => {
            put("State", Tag::String("missing".into()));
            put("Why", Tag::String(why.into()));
        }
        Forging::Invalid(why, refused) => {
            put("State", Tag::String("invalid".into()));
            put("Why", Tag::String(why.into()));
            put("Refused", refused_tag(&refused));
            // "cannot apply to <the first input>".
            if let Some(first) = input(inputs, 0).and_then(|stack| stack.to_nbt(host)) {
                put("First", Tag::Compound(first));
            }
        }
        Forging::Ready(forged) => {
            cost = forged.cost().max(0) as u32;
            put("State", Tag::String("ready".into()));
            put("Cost", Tag::Int(cost as i32));
            let made = outputs(host, inputs, &forged).unwrap_or_default();
            let made = made.iter().flatten().filter_map(|stack| stack.to_nbt(host));
            put("Made", Tag::List(made.map(Tag::Compound).collect()));
            put("OverCap", Tag::Byte(forged.over_cap.into()));
            put("Conflicting", Tag::Byte(forged.conflicting.into()));
            if let Some((before, after)) = forged.repair_cost {
                put("RepairCost", Tag::IntArray(vec![before, after]));
            }
            put("Refused", refused_tag(&forged.lost));
            if let Some(first) = input(inputs, 0).and_then(|stack| stack.to_nbt(host)) {
                put("First", Tag::Compound(first));
            }
        }
    }
    Work { cost, preview }
}

fn refused_tag(refused: &[Refused]) -> Tag {
    let entry = |((id, level), why): &Refused| {
        let mut c = Compound::from([
            ("Id".into(), Tag::String(id.as_str().into())),
            ("Level".into(), Tag::Int(*level)),
        ]);
        let reason = match why {
            Refusal::CannotApply => "cannot_apply_to_item",
            Refusal::WouldNotImprove => "would_not_improve",
            Refusal::Incompatible(with) => {
                c.insert("With".into(), levels_tag(std::slice::from_ref(with)));
                "incompatible_with_output"
            }
        };
        c.insert("Why".into(), Tag::String(reason.into()));
        Tag::Compound(c)
    };
    Tag::List(refused.iter().map(entry).collect())
}

/// The input an arm may take back (`isRecoverableAutomationInput`): one the mode has no use for,
/// or either of two that come to nothing. `time` is the machine's clock.
fn recoverable(host: &dyn ServerHost, inputs: &Inputs, slot: u32, time: i32) -> bool {
    let Some(stack) = input(inputs, slot as usize).filter(|_| time < 0 && !blocked(inputs)) else {
        return false;
    };
    let expected =
        rules::expected_input(Mode::of(inputs.value), inputs.special, slot, &piece(host, stack));
    !expected || matches!(forging(host, inputs), Forging::Invalid(..))
}

/// The slot an arm's `stack` goes in, if there is a free one for it.
pub fn arm_insert(host: &dyn ServerHost, inputs: &Inputs, time: i32, stack: &ItemStack) -> Option<u32> {
    if blocked(inputs) || (0..2).any(|slot| recoverable(host, inputs, slot, time)) {
        return None;
    }
    let free = (0..2).find(|slot| input(inputs, *slot as usize).is_none());
    rules::arm_slot(Mode::of(inputs.value), inputs.special, &piece(host, stack), free)
        .filter(|slot| input(inputs, *slot as usize).is_none())
}

/// The machine's slot an arm's `slot` stands for, when it may take from it: the outputs, then the
/// inputs it may take back.
pub fn arm_extract(host: &dyn ServerHost, inputs: &Inputs, time: i32, slot: u16) -> Option<u32> {
    match u32::from(slot) {
        slot @ 0..2 => Some(slot + 2),
        slot @ 2..4 => recoverable(host, inputs, slot - 2, time).then_some(slot - 2),
        _ => None,
    }
}

/// The input slot a player's item goes in.
pub fn hand_insert(inputs: &Inputs) -> Option<u32> {
    if blocked(inputs) {
        return None;
    }
    (0..2).find(|slot| input(inputs, *slot as usize).is_none())
}
