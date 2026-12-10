//! Ingredient tooltips.
//!
//! Upstream's `ItemTooltips.addTooltip` puts the compat mod's name (blue) and,
//! under a gold italic "Ingredients" header, one gray line per ingredient key.
//! `TooltipSpec` carries those keys for the items in [`crate::tooltips_data`],
//! and a display block shows the tooltip of the food it displays.

use crate::content_data;
use crate::tooltips_data;
use mod_api::{ClientHost, ItemTooltipEvent, Text};

/// ChatFormatting's colours, as the tooltip line colour.
const BLUE: u32 = 0x5555FF;
const GOLD: u32 = 0xFFAA00;
const GRAY: u32 = 0xAAAAAA;

/// Appends the compat and ingredient lines of the stack's item.
pub fn append(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let Some(id) = event.stack.item().id(host) else {
        return;
    };
    // A display block is named after, and carries the tooltip of, the food it shows.
    let id = content_data::display_item_for_block(id).unwrap_or(id);
    let Some(def) = tooltips_data::tips_for(id) else {
        return;
    };
    if let Some(compat) = def.compat {
        let line = Text::translate(format!("tooltip.compat.{compat}"), Vec::new());
        let _ = event.lines.push(line, BLUE);
    }
    if def.keys.is_empty() {
        return;
    }
    let header = Text::translate("tooltip.createfood.ingredients", Vec::new());
    let _ = event.lines.push(header, GOLD);
    for key in def.keys {
        let line = Text::translate(format!("tooltip.createfood.{key}"), Vec::new());
        let _ = event.lines.push(line, GRAY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tips_are_found_by_exact_id() {
        let def = tooltips_data::tips_for("createfood:apple_cream_cake_slice").unwrap();
        assert!(def.keys.contains(&"apple_cream_frosting_ingredient"));
        assert!(tooltips_data::tips_for("createfood:not_an_item").is_none());
    }

    #[test]
    fn every_tip_names_a_declared_item_or_block() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/data/createfood/sunrise");
        for def in tooltips_data::TIPS {
            let path = def.item.strip_prefix("createfood:").unwrap();
            assert!(
                std::path::Path::new(&format!("{root}/item/{path}.json")).exists()
                    || std::path::Path::new(&format!("{root}/block/{path}.json")).exists(),
                "{} is not declared",
                def.item
            );
        }
    }
}
