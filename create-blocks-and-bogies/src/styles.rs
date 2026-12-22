//! The mod's bogey styles (`BogieStyles`), and its blocks and styles in Create's bogey register.

use crate::bogie::{BLOCKS, BogieBlock};
use crate::style_cycle::{STANDARD, Size};
use mod_api::Text;

/// How far apart every bogie's two wheel points stand (`getWheelPointSpacing`), in blocks.
pub const WHEEL_SPACING: f64 = 2.0;

/// One style: its path, and its small and large block's paths. Upstream's `BogeySizes` name the
/// block's place in the style, so the "small" of most is a large bogie and the "large" an
/// extra-large one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub path: &'static str,
    pub small: Option<&'static str>,
    pub large: Option<&'static str>,
}

const fn small(path: &'static str, block: &'static str) -> Style {
    Style {
        path,
        small: Some(block),
        large: None,
    }
}

const fn pair(path: &'static str, small: &'static str, large: &'static str) -> Style {
    Style {
        path,
        small: Some(small),
        large: Some(large),
    }
}

/// Every style in upstream's order of registration, which a wrench follows. All are in Create's
/// `create:standard` group.
#[rustfmt::skip]
pub const STYLES: [Style; 56] = [
    small("single_axle_trailing", "s_020_trailing"),
    small("double_axle_trailing", "s_040_trailing"),
    small("triple_axle_trailing", "s_060_trailing"),
    small("quadruple_axle_trailing", "s_080_trailing"),
    small("single_axle_offset", "s_020_offset"),
    small("single_axle_bogie", "s_020_standard"),
    small("triple_axle_bogie", "s_060_standard"),
    small("quadruple_axle_bogie", "s_080_standard"),
    small("quintuple_axle_bogie", "s_0100_standard"),
    // Without pistons.
    pair("single_axle_pistonless", "l_020", "xl_020"),
    pair("double_axle_pistonless", "l_040", "xl_040"),
    pair("triple_axle_extended_pistonless", "l_060_rot", "xl_060_rot"),
    pair("triple_axle_pistonless", "l_060", "xl_060"),
    pair("quadruple_axle_pistonless", "l_080", "xl_080"),
    pair("quintuple_axle_pistonless", "l_0100", "xl_0100"),
    small("sextuple_axle_pistonless", "l_0120"),
    // Without rods.
    pair("double_axle_rodless", "l_040", "xl_040"),
    pair("triple_axle_extended_rodless", "l_060_rot", "xl_060_rot"),
    pair("triple_axle_rodless", "l_060", "xl_060"),
    pair("quadruple_axle_rodless", "l_080", "xl_080"),
    pair("quintuple_axle_rodless", "l_0100", "xl_0100"),
    small("sextuple_axle_rodless", "l_0120"),
    pair("single_axle_scotch_yoke", "l_020", "xl_020"),
    pair("double_axle_scotch_yoke", "l_040", "xl_040"),
    pair("triple_axle_scotch_yoke", "l_060", "xl_060"),
    pair("quadruple_axle_scotch_yoke", "l_080", "xl_080"),
    pair("quintuple_axle_scotch_yoke", "l_0100", "xl_0100"),
    small("sextuple_axle_scotch_yoke", "l_0120"),
    // With pistons.
    pair("single_axle_long", "l_020_rot", "xl_020_rot"),
    pair("double_axle_long", "l_040_rot", "xl_040_rot"),
    pair("double_axle_extra_long", "l_040_rot", "xl_040_rot"),
    pair("triple_axle_extended_long", "l_060_rot", "xl_060_rot"),
    pair("triple_axle_long", "l_060_rot", "xl_060_rot"),
    pair("quadruple_axle_long", "l_080_rot", "xl_080_rot"),
    pair("quintuple_axle_long", "l_0100_rot", "xl_0100_rot"),
    small("sextuple_axle_long", "l_0120_rot"),
    pair("double_axle_short", "l_040_rot", "xl_040_rot"),
    pair("triple_axle_extended_short", "l_060_rot", "xl_060_rot"),
    pair("triple_axle_short", "l_060_rot", "xl_060_rot"),
    pair("quadruple_axle_short", "l_080_rot", "xl_080_rot"),
    pair("quintuple_axle_short", "l_0100_rot", "xl_0100_rot"),
    small("sextuple_axle_short", "l_0120_rot"),
    // With Walschaerts valve gear.
    pair("single_axle_walschaerts_long", "l_020_rot", "xl_020_rot"),
    pair("double_axle_walschaerts_long", "l_040_rot", "xl_040_rot"),
    pair("double_axle_walschaerts_extra_long", "l_040_rot", "xl_040_rot"),
    pair("triple_axle_walschaerts_extended_long", "l_060_rot", "xl_060_rot"),
    pair("triple_axle_walschaerts_long", "l_060_rot", "xl_060_rot"),
    pair("quadruple_axle_walschaerts_long", "l_080_rot", "xl_080_rot"),
    pair("quintuple_axle_walschaerts_long", "l_0100_rot", "xl_0100_rot"),
    small("sextuple_axle_walschaerts_long", "l_0120_rot"),
    pair("double_axle_walschaerts_short", "l_040_rot", "xl_040_rot"),
    pair("triple_axle_walschaerts_extended_short", "l_060_rot", "xl_060_rot"),
    pair("triple_axle_walschaerts_short", "l_060_rot", "xl_060_rot"),
    pair("quadruple_axle_walschaerts_short", "l_080_rot", "xl_080_rot"),
    pair("quintuple_axle_walschaerts_short", "l_0100_rot", "xl_0100_rot"),
    small("sextuple_axle_walschaerts_short", "l_0120_rot"),
];

impl Style {
    /// Its sizes and their blocks' ids.
    pub fn blocks(&self) -> Vec<(Size, String)> {
        [(Size::Small, self.small), (Size::Large, self.large)]
            .into_iter()
            .filter_map(|(size, path)| Some((size, format!("create_bb:{}", path?))))
            .collect()
    }

    /// Its id.
    pub fn id(&self) -> String {
        format!("create_bb:{}", self.path)
    }
}

/// The default style Create's register is given for `block`. It has to name the block, and
/// upstream starts the two sextuple bogies with a quintuple style, which doesn't: those take the
/// sextuple style of the same family. Their block entities still start with upstream's.
pub fn geometry_style(block: &BogieBlock) -> String {
    let path = match block.id {
        "create_bb:l_0120" => "sextuple_axle_pistonless",
        "create_bb:l_0120_rot" => "sextuple_axle_long",
        _ => block.default_style,
    };
    format!("create_bb:{path}")
}

/// A style's name on the action bar: this mod's from its translations, another mod's as its id.
pub fn name(style: &str) -> Text {
    match style.strip_prefix("create_bb:") {
        Some(path) => Text::translate(format!("create_bb.bogies.style.{path}"), Vec::new()),
        None => Text::literal(style.to_owned()),
    }
}

/// Make every bogie one of Create's bogeys, with the mod's styles, and give it the price
/// `AbstractBogeyBlock.getRequiredItems` asks of a schematic: a railway casing.
#[cfg(not(test))]
pub fn register(r: &mut dyn mod_api::Registrar, kind: &mod_api::BlockEntityTypeKey) {
    use create::api::schematics::{ItemRequirement, register_item_requirement};
    use create::api::trains::bogeys::{self, Geometry};

    for block in &BLOCKS {
        let geometry = Geometry::new(
            block.kind.wheel_radius(),
            WHEEL_SPACING,
            geometry_style(block),
        );
        if let Err(e) = bogeys::register_bogey(r, block.id, kind, geometry) {
            log::error!("create_bb: {} is not a bogey: {e}", block.id);
        }
        if let Err(e) = register_item_requirement(block.id, |_| {
            Some(ItemRequirement::Items(vec![(
                "create:railway_casing".into(),
                1,
            )]))
        }) {
            log::error!("create_bb: {} has no schematic price: {e}", block.id);
        }
    }
    for style in &STYLES {
        let blocks = style.blocks();
        let blocks = blocks.into_iter().map(|(size, id)| (size.into(), id));
        let registered = bogeys::Style::new(blocks.collect(), STANDARD);
        if let Err(e) = bogeys::register_style(r, &style.id(), registered) {
            log::error!("create_bb: the style {} was refused: {e}", style.id());
        }
    }
}

#[cfg(test)]
pub fn register(_: &mut dyn mod_api::Registrar, _: &mod_api::BlockEntityTypeKey) {
    let _ = (BLOCKS.len(), STANDARD);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bogie::{BogeySize, by_id};
    use crate::style_cycle::{fixture::Table, next};
    use std::collections::BTreeSet;

    fn size(block: &BogieBlock) -> Size {
        match block.size {
            BogeySize::Small => Size::Small,
            BogeySize::Large => Size::Large,
        }
    }

    fn table() -> Table {
        Table(
            STYLES
                .iter()
                .map(|style| (style.id(), STANDARD.to_owned(), style.blocks()))
                .collect(),
        )
    }

    #[test]
    fn every_style_is_registered_once() {
        let ids: BTreeSet<_> = STYLES.iter().map(Style::id).collect();
        assert_eq!(ids.len(), STYLES.len());
    }

    /// A style naming a block under another size than its own disables the block at a station.
    #[test]
    fn every_style_names_blocks_of_the_mod_under_their_own_size() {
        for style in &STYLES {
            for (named, id) in style.blocks() {
                let block = by_id(&id).unwrap_or_else(|| panic!("{}: {id}", style.path));
                assert_eq!(named, size(block), "{}: {id}", style.path);
            }
        }
    }

    /// A station takes a bogey only when its default style is registered and names it.
    #[test]
    fn every_bogies_default_style_names_it() {
        for block in &BLOCKS {
            let default = geometry_style(block);
            let style = STYLES.iter().find(|style| style.id() == default);
            let style = style.unwrap_or_else(|| panic!("{}: {default}", block.id));
            assert!(
                style.blocks().contains(&(size(block), block.id.to_owned())),
                "{}",
                block.id
            );
        }
    }

    /// The style a new block entity holds must have a block of the bogie's size.
    #[test]
    fn every_bogies_first_style_has_its_size() {
        for block in &BLOCKS {
            let style = STYLES
                .iter()
                .find(|style| style.path == block.default_style);
            let blocks = style.unwrap().blocks();
            assert!(
                blocks.iter().any(|(s, _)| *s == size(block)),
                "{}",
                block.id
            );
        }
    }

    #[test]
    fn a_wrench_goes_through_every_style_and_back_to_creates() {
        let styles = table();
        let mut current = STANDARD.to_owned();
        let mut at = Size::Small;
        for style in &STYLES {
            let change = next(&styles, &current, at).unwrap();
            assert_eq!(change.style, style.id());
            assert!(!change.resized);
            current = change.style;
        }
        let change = next(&styles, &current, at).unwrap();
        assert_eq!(change.block, "create:small_bogey");
        // A large one shrinks at the styles that have no large block.
        at = Size::Large;
        let change = next(&styles, "create_bb:quintuple_axle_pistonless", at).unwrap();
        assert_eq!(change.block, "create_bb:l_0120");
        assert!(change.resized);
    }
}
