//! The printer over a belt or depot (`PrinterBlockEntity`'s `BeltProcessingBehaviour`).
//!
//! Upstream's printer prints the item on the belt segment or depot two below it from the
//! template in its filter slot. This port has no filter slot: right-clicking the printer with a
//! template (an enchanted book, a written book or a name tag) stores it in the block entity's
//! `PrintingTemplate`, and the belt or depot below prints copies of it for 100 mB of liquid
//! experience each.

#[cfg(not(test))]
use crate::XP;
use crate::XP_FLUID_ID;
use crate::engine::PrinterTemplate;
#[cfg(not(test))]
use crate::engine::{
    PRINTER_COST_MB, PrintStep, printer_held, printer_received, printer_required_items,
};
use mod_api::{Compound, ItemStack, LevelRef, ServerHost, Tag};

/// Where the template is kept (`PrinterBehaviour.TEMPLATE`).
pub const TEMPLATE: &str = "PrintingTemplate";

/// Where the running print's timer is kept (`PrinterBlockEntity`'s `ProcessingTicks`).
#[cfg(not(test))]
const PROCESSING_TICKS: &str = "ProcessingTicks";

/// Registers the printer as a machine over a belt or depot (`BeltProcessingBehaviour`).
#[cfg(not(test))]
pub fn register() {
    if let Err(e) = create::api::processing::register_belt_processing(
        "create_enchantment_industry:printer",
        process,
    ) {
        log::error!("the printer's belt processing was refused: {e}");
    }
}

/// Remembers `stack` as the printer's template, as the filter slot does (`setFilter`).
pub fn set_template(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: &ItemStack,
) -> bool {
    // PrintingBehaviour.create refuses a template with nothing to print, keeping the old one.
    let item_id = stack.item().id(&*host).map(str::to_owned).unwrap_or_default();
    let Some(kind) = PrinterTemplate::of(&item_id) else {
        return false;
    };
    if !template_has_content(kind, stack) {
        return false;
    }
    let mut template = stack.clone();
    let _ = template.set_count(1);
    let Some(nbt) = template.to_nbt(&*host) else {
        return false;
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let mut data = Compound::new();
    data.insert(TEMPLATE.into(), Tag::Compound(nbt));
    entity
        .merge_data_quiet(host, data)
        .is_ok_and(|changed| changed)
}

/// The printer tank's fluid id and amount, from the block entity's `fluids`.
fn tank_fluid(data: &Compound) -> (Option<String>, u32) {
    let Some(Tag::List(list)) = data.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(first)) = list.first() else {
        return (None, 0);
    };
    let amount = match first.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => *a as u32,
        _ => 0,
    };
    // A FluidStack is empty when its amount is: its fluid id alone is not a filled tank.
    let id = match first.get(&"Fluid".into()) {
        Some(Tag::String(s)) if amount > 0 => {
            let id = s.to_string_lossy();
            (id != "minecraft:empty").then_some(id)
        }
        _ => None,
    };
    (id, amount)
}

/// Whether a fluid id is this mod's liquid experience, as the tank sync reads it.
fn is_experience(id: &str) -> bool {
    id == XP_FLUID_ID || id.contains("experience")
}

/// The template kept in the printer's block entity data, if any.
#[cfg(not(test))]
fn template_in(data: &Compound, host: &dyn ServerHost) -> Option<ItemStack> {
    let Tag::Compound(template) = data.get(&TEMPLATE.into())? else {
        return None;
    };
    ItemStack::from_nbt(host, template)
}

/// A component of a stack, as the game holds it.
fn component<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&id.into())
}

/// Whether the template has what its behaviour prints.
fn template_has_content(kind: PrinterTemplate, template: &ItemStack) -> bool {
    match kind {
        PrinterTemplate::EnchantedBook => component(template, "minecraft:stored_enchantments")
            .is_some_and(|t| matches!(t, Tag::Compound(c) if !c.is_empty())),
        // WrittenBookPrintingBehaviour refuses a book without pages.
        PrinterTemplate::WrittenBook => {
            component(template, "minecraft:written_book_content").is_some_and(|t| {
                matches!(t, Tag::Compound(c)
                    if matches!(c.get(&"pages".into()), Some(Tag::List(pages)) if !pages.is_empty()))
            })
        }
        PrinterTemplate::NameTag => component(template, "minecraft:custom_name").is_some(),
    }
}

/// Whether the stack already carries the template's name (`getRequiredItemCount` == 0 for a
/// name tag, which prints its own name as `CUSTOM_NAME` by default).
#[cfg(not(test))]
fn named_like(stack: &ItemStack, template: &ItemStack) -> bool {
    let name = component(template, "minecraft:custom_name");
    name.is_some() && component(stack, "minecraft:custom_name") == name
}

/// The item one print makes from `stack`, the part it takes (`PrintingBehaviour.getResult`).
#[cfg(not(test))]
fn printed(
    kind: PrinterTemplate,
    stack: &ItemStack,
    template: &ItemStack,
    host: &dyn ServerHost,
) -> Option<ItemStack> {
    let key = |id: &str| {
        mod_api::Identifier::parse(id)
            .ok()
            .and_then(|id| host.item_key(&id))
    };
    match kind {
        PrinterTemplate::EnchantedBook => {
            let mut out = ItemStack::new(key("minecraft:enchanted_book")?, 1)?;
            out.copy_component_from(template, "minecraft:stored_enchantments");
            Some(out)
        }
        PrinterTemplate::WrittenBook => {
            let mut out = ItemStack::new(key("minecraft:written_book")?, 1)?;
            out.copy_component_from(template, "minecraft:written_book_content");
            Some(out)
        }
        PrinterTemplate::NameTag => {
            let mut out = stack.clone();
            out.set_count(1).ok()?;
            out.copy_component_from(template, "minecraft:custom_name");
            Some(out)
        }
    }
}

#[cfg(not(test))]
fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

/// `PrintingBehaviour.onFinished`: the sound of a finished print, at the space below the
/// printer (`pos.below()`).
#[cfg(not(test))]
fn play_finished(
    level: LevelRef,
    host: &mut dyn ServerHost,
    printer_pos: [i32; 3],
    kind: PrinterTemplate,
) {
    use mod_api::SoundSource;
    let sound = match kind {
        PrinterTemplate::EnchantedBook => "minecraft:block.enchantment_table.use",
        PrinterTemplate::WrittenBook => "minecraft:item.book.page_turn",
        PrinterTemplate::NameTag => "minecraft:block.anvil.use",
    };
    let below = [printer_pos[0], printer_pos[1] - 1, printer_pos[2]];
    level.play_sound(host, sound, center(below), SoundSource::Blocks, 0.75, 1.0, None);
}

/// The printer's answer for the item on the belt segment or depot below it
/// (`onItemEnters` and `onItemHeld`).
#[cfg(not(test))]
fn process(
    q: &mut create::api::processing::ProcessingQuery<'_>,
) -> create::api::processing::Process {
    use create::api::processing::Process;

    // The borrows of the query: everything is copied out before the server is borrowed.
    let item = q.item().clone();
    let locked = q.locked();
    let level = q.level();
    let printer_pos = q.block_pos();
    let dim = level.dimension().id(q.host()).map(str::to_owned);

    let host = q.host_mut();
    let Some(entity) = host.block_entity(level, printer_pos) else {
        return Process::Pass;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let Some(template) = template_in(&data, &*host) else {
        return Process::Pass;
    };
    let template_id = template
        .item()
        .id(&*host)
        .map(str::to_owned)
        .unwrap_or_default();
    let Some(kind) = PrinterTemplate::of(&template_id) else {
        return Process::Pass;
    };
    if !template_has_content(kind, &template) {
        return Process::Pass;
    }
    let item_id = item.item().id(&*host).map(str::to_owned).unwrap_or_default();
    let required = printer_required_items(kind, &item_id, named_like(&item, &template));
    let (fluid_id, _) = tank_fluid(&data);
    let experience = fluid_id.as_deref().is_some_and(is_experience);
    // Another fluid in the tank prints nothing, as getRequiredFluidAmount answers 0 for it.
    let cost = if fluid_id.is_some() && !experience {
        0
    } else {
        PRINTER_COST_MB
    };
    let fluid = match &dim {
        Some(dim) => XP.with_borrow(|s| s.amount(dim, printer_pos)),
        None => 0,
    };
    let fluid_empty = fluid_id.is_none() && fluid == 0;
    let ticks = match data.get(&PROCESSING_TICKS.into()) {
        Some(Tag::Int(t)) => *t,
        _ => -1,
    };

    if !locked {
        return match printer_received(true, required, fluid_empty, cost) {
            PrintStep::Hold => Process::Hold,
            _ => Process::Pass,
        };
    }

    let (step, next) = printer_held(true, required, fluid, cost, ticks);
    if next != ticks {
        let mut tag = Compound::new();
        tag.insert(PROCESSING_TICKS.into(), Tag::Int(next));
        let _ = entity.merge_data_quiet(host, tag);
    }
    match step {
        PrintStep::Pass => Process::Pass,
        PrintStep::Hold => Process::Hold,
        PrintStep::Start => {
            use mod_api::SoundSource;
            level.play_sound(
                host,
                "create:spout",
                center(printer_pos),
                SoundSource::Blocks,
                0.75,
                1.0,
                None,
            );
            Process::Hold
        }
        PrintStep::Print => {
            let split = item.split(required);
            let Some(taken) = split.taken else {
                return Process::Hold;
            };
            let Some(result) = printed(kind, &taken, &template, &*host) else {
                return Process::Hold;
            };
            if let Some(dim) = &dim {
                XP.with_borrow_mut(|s| {
                    s.withdraw(dim, printer_pos, cost);
                });
            }
            play_finished(level, host, printer_pos, kind);
            Process::convert(split.remainder, vec![result])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_printer_tank() {
        let mut data = Compound::new();
        assert_eq!(tank_fluid(&data), (None, 0));
        data.insert(
            "fluids".into(),
            Tag::List(vec![Tag::Compound(Compound::from([
                (
                    "Fluid".into(),
                    Tag::String("create_enchantment_industry:experience".into()),
                ),
                ("Amount".into(), Tag::Int(1234)),
            ]))]),
        );
        assert_eq!(
            tank_fluid(&data),
            (Some("create_enchantment_industry:experience".into()), 1234)
        );
        assert!(is_experience("create_enchantment_industry:experience"));
        assert!(!is_experience("minecraft:water"));
    }
}
