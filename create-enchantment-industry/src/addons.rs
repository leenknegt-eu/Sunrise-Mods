//! What the port's machines are to Create's own: points of its arms, blocks with a settings box,
//! a filling for its spouts and what a schematicannon pays.

use mod_api::ItemStack;

/// Whether a click is with a wrench, any addon's too.
#[cfg(not(test))]
pub fn is_wrench(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
pub fn is_wrench(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

/// `RepairItemFilling`: how much damage `available` mB mend at `factor` durability a point, and
/// how much of it that takes.
pub fn mending(available: u32, damage: u32, factor: f32) -> Option<(u32, u32)> {
    if available == 0 || damage == 0 || !factor.is_finite() {
        return None;
    }
    let repairing = (available as f32 * factor) as u32;
    if repairing == 0 {
        return None;
    }
    let repaired = repairing.min(damage);
    let drain = u64::from(repaired) * u64::from(available) / u64::from(repairing);
    Some((repaired, (drain as u32).max(1)))
}

/// The forger's modes, as its box names them.
pub fn mode_name(value: i32) -> String {
    let name = crate::rules::Mode::of(value).name();
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// How the hatch's box names its amounts.
pub fn amount_name(value: i32) -> String {
    match value {
        ..=0 => "All".to_owned(),
        value => (value * crate::hatch::POINTS).to_string(),
    }
}

#[cfg(not(test))]
pub use glue::register;

#[cfg(not(test))]
mod glue {
    use super::*;
    use crate::blaze::{self, CLASSIC, ENCHANTER, FORGER, Fuelling, TIME};
    use crate::grindstone::{DRAIN, GRINDSTONE};
    use crate::hatch::HATCH;
    use crate::machine::{self, Machine, item_id, one};
    use crate::printer::{self, PRINTER};
    use crate::{classic, clicks, enchanter, forger, registry, rules, tank};
    use create::api::arms::{self, Input, InteractionPoint, Point, Transfer};
    use create::api::processing::register_belt_processing;
    use create::api::schematics::{ItemRequirement, register_item_requirement};
    use create::api::settings::{
        ScrollValueSpec, ValueBoxPlacement, register_scroll_value, set_value,
    };
    use create::api::spouting::{ItemFill, ItemFillResult, register_item_filling};
    use mod_api::{BlockEntityTypeKey, Compound, Direction, Registrar, Tag};

    fn idle() -> Compound {
        Compound::from([(TIME.into(), Tag::Int(-1))])
    }

    /// `insert` of the three machines' arm points: fuel first, all of it or none, then an item
    /// for the machine.
    fn insert(
        block: &'static str,
        transfer: Transfer<'_>,
        point: Point,
        stack: ItemStack,
    ) -> Option<ItemStack> {
        let Point { level, pos } = point;
        let host = transfer.host();
        let Some(data) = host.block_entity(level, pos).and_then(|entity| entity.data(host)) else {
            return Some(stack);
        };
        let left = stack.clone().shrink(1);
        let fuel = blaze::fuelling(&data, &item_id(host, &stack), false);
        match fuel {
            Fuelling::Refused => return Some(stack),
            Fuelling::Creative | Fuelling::Fill { .. } => {
                let leaves = match fuel {
                    Fuelling::Fill { leaves: Some(leaves), .. } => machine::new_stack(host, leaves),
                    _ => None,
                };
                if let Transfer::Commit(host) = transfer {
                    blaze::feed(&mut Machine { host: &mut *host, level, pos }, &data, fuel);
                    if left.is_some()
                        && let Some(leaves) = leaves
                    {
                        let _ = level.pop_resource(host, pos, leaves);
                        return left;
                    }
                }
                return left.or(leaves);
            }
            Fuelling::No => {}
        }
        let inputs = blaze::inputs(host, level, pos, block, &data);
        let free = inputs.stacks.first().is_some_and(Option::is_none);
        let slot = match block {
            ENCHANTER => (free && !enchanter::targets(host, &stack, &inputs).1.is_empty()).then_some(0),
            CLASSIC => (free && !classic::targets(host, &stack, &inputs).is_empty()).then_some(0),
            _ => forger::arm_insert(host, &inputs, blaze::time(&data), &stack),
        };
        let Some(slot) = slot else {
            return Some(stack);
        };
        if let Transfer::Commit(host) = transfer
            && !(Machine { host, level, pos }).set_slot(slot, one(&stack), idle())
        {
            return Some(stack);
        }
        left
    }

    fn extract(
        block: &'static str,
        transfer: Transfer<'_>,
        point: Point,
        slot: u16,
        amount: u8,
    ) -> Option<ItemStack> {
        let Point { level, pos } = point;
        let host = transfer.host();
        let data = host.block_entity(level, pos)?.data(host)?;
        let time = blaze::time(&data);
        let inputs = blaze::inputs(host, level, pos, block, &data);
        let slot = match block {
            FORGER => forger::arm_extract(host, &inputs, time, slot)?,
            _ => (slot == 0 && time <= 0).then_some(0)?,
        };
        let split = inputs.stacks.get(slot as usize)?.clone()?.split(amount.into());
        if let Transfer::Commit(host) = transfer
            && !(Machine { host, level, pos }).set_slot(slot, split.remainder, idle())
        {
            return None;
        }
        split.taken
    }

    fn register_arms() {
        let points = [
            (
                ENCHANTER,
                InteractionPoint::new(|_, _| true, |t, p, s| insert(ENCHANTER, t, p, s))
                    .with_input(Input::new(|_, _| 1, |t, p, i, n| extract(ENCHANTER, t, p, i, n))),
            ),
            (
                CLASSIC,
                InteractionPoint::new(|_, _| true, |t, p, s| insert(CLASSIC, t, p, s))
                    .with_input(Input::new(|_, _| 1, |t, p, i, n| extract(CLASSIC, t, p, i, n))),
            ),
            (
                FORGER,
                InteractionPoint::new(|_, _| true, |t, p, s| insert(FORGER, t, p, s))
                    .with_input(Input::new(|_, _| 4, |t, p, i, n| extract(FORGER, t, p, i, n))),
            ),
        ];
        for (block, point) in points {
            arms::register_point(block, point).expect("valid arm point");
        }
    }

    /// `RepairItemFilling`: a spout mends an item with an enchantment that repairs it from
    /// experience.
    fn mend(fill: &ItemFill<'_>, _simulate: bool) -> Option<ItemFillResult> {
        if !tank::is_experience(fill.fluid) {
            return None;
        }
        let list = registry::enchantments(fill.stack, &item_id(fill.host, fill.stack));
        let factor = registry::rules(fill.host).repair_factor(&list)?;
        let (repaired, drain) = mending(fill.available, fill.stack.damage(), factor)?;
        let mut out = one(fill.stack)?;
        out.set_damage(fill.stack.damage() - repaired);
        Some(ItemFillResult::new(drain, out))
    }

    fn sides() -> ValueBoxPlacement {
        ValueBoxPlacement::centred()
            .with_south_offset([0.5, 0.5, 13.5 / 16.0])
            .with_side_active(|side, _| !matches!(side, Direction::Up | Direction::Down))
    }

    fn restart(host: &mut dyn mod_api::ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) {
        Machine { host, level, pos }.merge([(TIME, Tag::Int(-1))]);
    }

    fn register_settings(r: &mut dyn Registrar, machines: &BlockEntityTypeKey) {
        let level = ScrollValueSpec::new("Enchanting Level", 0, rules::max_enchant_level(true), 0, 1)
            .with_milestone(10)
            .with_placement(sides())
            .with_on_change(|change| {
                let (level, pos, value) = (change.level(), change.pos(), change.new_value());
                let special = blaze::is_seething(change.host(), level, pos);
                let most = rules::max_enchant_level(special);
                let host = change.host_mut();
                if value > most {
                    let _ = set_value(host, level, pos, most);
                }
                restart(host, level, pos);
            })
            .with_on_short_interact(|click| {
                let (level, pos, player) = (click.level(), click.pos(), click.player());
                let host = click.host_mut();
                clicks::enchanter_box(&mut Machine { host, level, pos }, player);
            });
        let mode = ScrollValueSpec::new("Forging Mode", 0, 2, 0, 1)
            .with_milestone(1)
            .with_placement(sides())
            .with_formatter(mode_name)
            .with_on_change(|change| {
                let (level, pos) = (change.level(), change.pos());
                restart(change.host_mut(), level, pos);
            });
        let exchange = ScrollValueSpec::new("Experience Exchange", 0, 100, 0, 1)
            .with_milestone(10)
            .with_formatter(amount_name)
            .with_clipboard_key("ExperienceHatch")
            .with_placement(
                ValueBoxPlacement::centred()
                    .with_south_offset([0.5, 5.15 / 16.0, 9.5 / 16.0])
                    .with_side_active(|side, query| {
                        let facing = query
                            .property("facing")
                            .and_then(crate::create_kinetics::parse_direction);
                        facing.map(crate::create_kinetics::opposite) == Some(side)
                    }),
            );
        for (block, spec) in [(ENCHANTER, level), (FORGER, mode), (HATCH, exchange)] {
            if let Err(e) = register_scroll_value(r, block, machines, spec) {
                log::error!("{block}'s setting was refused: {e}");
            }
        }
    }

    pub fn register(r: &mut dyn Registrar, machines: &BlockEntityTypeKey) {
        register_arms();
        register_settings(r, machines);
        if let Err(e) = register_belt_processing(PRINTER, printer::process) {
            log::error!("the printer's belt processing was refused: {e}");
        }
        if let Err(e) = register_item_filling("create_enchantment_industry:mending", mend) {
            log::error!("mending under a spout was refused: {e}");
        }
        let drain = register_item_requirement(DRAIN, |_| {
            Some(ItemRequirement::Items(vec![
                (GRINDSTONE.to_owned(), 1),
                ("create:item_drain".to_owned(), 1),
            ]))
        });
        if let Err(e) = drain {
            log::error!("the grindstone drain's price was refused: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spout_mends_as_mending_does() {
        // 2 durability a point: 100 damage takes 50 mB of the 1000 there.
        assert_eq!(mending(1000, 100, 2.0), Some((100, 50)));
        assert_eq!(mending(10, 100, 2.0), Some((20, 10)));
        assert_eq!(mending(1000, 1, 2.0), Some((1, 1)), "never for free");
        assert_eq!(mending(0, 100, 2.0), None);
        assert_eq!(mending(10, 100, 0.0), None);
        assert_eq!(mending(10, 0, 2.0), None);
    }

    #[test]
    fn boxes_name_their_values() {
        assert_eq!([0, 1, 2].map(mode_name), ["Merge", "Apply", "Extract"]);
        assert_eq!([0, 1, 100].map(amount_name), ["All", "10", "1000"]);
    }
}
