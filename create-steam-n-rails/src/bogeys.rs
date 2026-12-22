//! The standard-gauge bogeys (`CRBogeyBlock` and its subclasses, the invisible bogey and the
//! handcar) and their styles (`CRBogeyStyles`), in Create's bogey register. The narrow, wide and
//! monorail ones stay out: Create's bogeys run on one gauge.

use crate::style_cycle::{STANDARD, Size, standard_size};
use mod_api::{
    BlockEntityEvent, BlockEntityPart, BlockEntityUpdateTagEvent, BlockPart, Compound, LevelSide,
    Registrar, Tag, Text,
};

const BOGEY_DATA_KEY: &str = "BogeyData";

/// One bogey block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bogey {
    /// `railways:<path>`.
    pub path: &'static str,
    pub size: Size,
    /// `getWheelRadius`, in blocks.
    pub radius: f64,
    /// `getWheelPointSpacing`, in blocks.
    pub spacing: f64,
    /// The path of `getDefaultStyle`.
    pub style: &'static str,
}

/// `CRBogeyBlock.getWheelRadius`.
const SMALL_WHEEL: f64 = 6.5 / 16.0;
/// `LargeBogeyBlock.getWheelRadius`.
const LARGE_WHEEL: f64 = 12.5 / 16.0;

const fn small(path: &'static str, spacing: f64, style: &'static str) -> Bogey {
    Bogey {
        path,
        size: Size::Small,
        radius: SMALL_WHEEL,
        spacing,
        style,
    }
}

const fn large(path: &'static str, spacing: f64, style: &'static str) -> Bogey {
    Bogey {
        path,
        size: Size::Large,
        radius: LARGE_WHEEL,
        spacing,
        style,
    }
}

/// Every standard-gauge bogey.
pub const BOGEYS: [Bogey; 17] = [
    small("invisible_bogey", 2.0, "invisible"),
    small("singleaxle_bogey", 2.0, "singleaxle"),
    small("doubleaxle_bogey", 2.0, "passenger"),
    // Upstream gives it the passenger style, which names `doubleaxle_bogey`: see `geometry_style`.
    small("large_platform_doubleaxle_bogey", 2.0, "passenger"),
    small("tripleaxle_bogey", 2.0, "heavyweight"),
    // `HandcarBlock` doubles the radius.
    Bogey {
        radius: SMALL_WHEEL * 2.0,
        ..small("handcar", 2.0, "handcar")
    },
    small("medium_bogey", 2.0, "medium_standard"),
    small("medium_triple_wheel", 2.0, "medium_triple_wheel"),
    small("medium_quadruple_wheel", 4.0, "medium_quadruple_wheel"),
    small("medium_quintuple_wheel", 4.0, "medium_quintuple_wheel"),
    small("medium_2_0_2_trailing", 2.0, "medium_2_0_2_trailing"),
    small("medium_4_0_4_trailing", 2.0, "medium_4_0_4_trailing"),
    large("large_create_styled_0_4_0", 2.0, "large_create_style_0_4_0"),
    large("large_create_styled_0_6_0", 2.0, "large_create_style_0_6_0"),
    large("large_create_styled_0_8_0", 4.0, "large_create_style_0_8_0"),
    large(
        "large_create_styled_0_10_0",
        4.0,
        "large_create_style_0_10_0",
    ),
    large(
        "large_create_styled_0_12_0",
        6.0,
        "large_create_style_0_12_0",
    ),
];

/// A style: its path, its cycle group and the path of its one block.
pub type Style = (&'static str, &'static str, &'static str);

/// Every style on a standard-gauge bogey, in upstream's order of registration, which a wrench
/// follows.
#[rustfmt::skip]
pub const STYLES: [Style; 29] = [
    ("invisible", STANDARD, "invisible_bogey"),
    ("singleaxle", "railways:singleaxles", "singleaxle_bogey"),
    ("leafspring", "railways:singleaxles", "singleaxle_bogey"),
    ("coilspring", "railways:singleaxles", "singleaxle_bogey"),
    ("freight", "railways:doubleaxles", "large_platform_doubleaxle_bogey"),
    ("archbar", "railways:doubleaxles", "large_platform_doubleaxle_bogey"),
    ("passenger", "railways:doubleaxles", "doubleaxle_bogey"),
    ("modern", "railways:doubleaxles", "doubleaxle_bogey"),
    ("blomberg", "railways:doubleaxles", "doubleaxle_bogey"),
    ("y25", "railways:doubleaxles", "large_platform_doubleaxle_bogey"),
    ("heavyweight", "railways:tripleaxles", "tripleaxle_bogey"),
    ("radial", "railways:tripleaxles", "tripleaxle_bogey"),
    ("handcar", "railways:handcar_cycle_group", "handcar"),
    ("medium_standard", "railways:doubleaxles", "medium_bogey"),
    ("medium_single_wheel", "railways:singleaxles", "medium_bogey"),
    ("medium_triple_wheel", "railways:tripleaxles", "medium_triple_wheel"),
    ("medium_quadruple_wheel", "railways:quadrupleaxles", "medium_quadruple_wheel"),
    ("medium_quintuple_wheel", "railways:quintupleaxles", "medium_quintuple_wheel"),
    ("medium_2_0_2_trailing", "railways:singleaxles", "medium_2_0_2_trailing"),
    ("medium_4_0_4_trailing", "railways:doubleaxles", "medium_4_0_4_trailing"),
    ("medium_6_0_6_trailing", "railways:tripleaxles", "medium_triple_wheel"),
    ("medium_6_0_6_tender", "railways:tripleaxles", "medium_triple_wheel"),
    ("medium_8_0_8_tender", "railways:quadrupleaxles", "medium_quadruple_wheel"),
    ("medium_10_0_10_tender", "railways:quintupleaxles", "medium_quintuple_wheel"),
    ("large_create_style_0_4_0", "railways:doubleaxles", "large_create_styled_0_4_0"),
    ("large_create_style_0_6_0", "railways:tripleaxles", "large_create_styled_0_6_0"),
    ("large_create_style_0_8_0", "railways:quadrupleaxles", "large_create_styled_0_8_0"),
    ("large_create_style_0_10_0", "railways:quintupleaxles", "large_create_styled_0_10_0"),
    ("large_create_style_0_12_0", "railways:sextupleaxles", "large_create_styled_0_12_0"),
    // `railways:handcar`'s group holds it alone, so a wrench leaves a handcar as it is.
];

fn id(path: &str) -> String {
    format!("railways:{path}")
}

/// The bogey with block id `block`.
pub fn by_id(block: &str) -> Option<&'static Bogey> {
    let path = block.strip_prefix("railways:")?;
    BOGEYS.iter().find(|bogey| bogey.path == path)
}

/// Whether a block of the mod is a bogey, of any gauge.
pub fn is_bogey(block: &str) -> bool {
    by_id(block).is_some()
        || block
            .strip_prefix("railways:")
            .is_some_and(|path| path.ends_with("_bogey"))
}

/// A bogey's, or one of Create's bogeys', size and starting style, by block id.
pub fn wrenched(block: &str) -> Option<(Size, String)> {
    if let Some(size) = standard_size(block) {
        return Some((size, STANDARD.to_owned()));
    }
    by_id(block).map(|bogey| (bogey.size, id(bogey.style)))
}

/// The default style Create's register is given for `bogey`, which has to name the block. The
/// large platform's own (`passenger`) names the other double-axle bogey, so it is given the first
/// style that does name it; its block entity still starts with upstream's.
pub fn geometry_style(bogey: &Bogey) -> String {
    match bogey.path {
        "large_platform_doubleaxle_bogey" => id("freight"),
        _ => id(bogey.style),
    }
}

/// The block and size of a style, by its id.
pub fn style_block(style: &str) -> Option<(String, Size)> {
    let path = style.strip_prefix("railways:")?;
    let (_, _, block) = STYLES.iter().find(|(name, ..)| *name == path)?;
    let bogey = BOGEYS.iter().find(|bogey| bogey.path == *block)?;
    Some((id(block), bogey.size))
}

/// A style's name (`BogeyStyle.displayName`): this mod's from its translations, Create's, another
/// mod's as its id.
pub fn name(style: &str) -> Text {
    if style == STANDARD {
        return Text::translate("create.bogey.style.standard", Vec::new());
    }
    match style.strip_prefix("railways:") {
        Some(path) => Text::translate(format!("railways.bogeys.styles.{path}"), Vec::new()),
        None => Text::literal(style.to_owned()),
    }
}

/// Register the bogeys' two block entity types, and the bogeys and their styles with Create.
pub fn register(r: &mut dyn Registrar) {
    let ids: Vec<String> = BOGEYS.iter().map(|bogey| id(bogey.path)).collect();
    // Upstream's invisible bogey has a type of its own.
    let (invisible, others) = ids.split_at(1);
    for (kind, blocks) in [("invisible_bogey", invisible), ("bogey", others)] {
        let blocks_of: Vec<&str> = blocks.iter().map(String::as_str).collect();
        let kind = r.block_entity_type(kind).blocks(&blocks_of).build();
        if let Err(e) = r.block_entity_part(&kind, BogeyPart) {
            log::error!("the bogeys' block entity was refused: {e:?}");
        }
        #[cfg(not(test))]
        for bogey in BOGEYS
            .iter()
            .filter(|bogey| blocks.contains(&id(bogey.path)))
        {
            register_bogey(r, &kind, bogey);
        }
    }
    #[cfg(not(test))]
    register_styles(r);
}

/// Make `bogey` one of Create's bogeys, priced in a schematic at a railway casing
/// (`AbstractBogeyBlock.getRequiredItems`); goggles name its style.
#[cfg(not(test))]
fn register_bogey(r: &mut dyn Registrar, kind: &mod_api::BlockEntityTypeKey, bogey: &Bogey) {
    use create::api::goggles::{for_goggles, register_goggle_tooltip};
    use create::api::schematics::{ItemRequirement, register_item_requirement};
    use create::api::trains::bogeys::{self, Geometry};

    let block = id(bogey.path);
    let geometry = Geometry::new(bogey.radius, bogey.spacing, geometry_style(bogey));
    if let Err(e) = bogeys::register_bogey(r, &block, kind, geometry) {
        log::error!("{block} is not a bogey: {e}");
    }
    if let Err(e) = register_item_requirement(&block, |_| {
        Some(ItemRequirement::Items(vec![(
            "create:railway_casing".into(),
            1,
        )]))
    }) {
        log::error!("{block} has no schematic price: {e}");
    }
    // Upstream's invisible bogey tells the goggles nothing.
    if bogey.path != "invisible_bogey"
        && let Err(e) = register_goggle_tooltip(&block, |query, lines| {
            let Some(style) = shown_style(query.data) else {
                return false;
            };
            lines.push(for_goggles(style, 0));
            true
        })
    {
        log::error!("{block} has no goggle tooltip: {e:?}");
    }
}

#[cfg(not(test))]
fn register_styles(r: &mut dyn Registrar) {
    use create::api::trains::bogeys;

    for (style, group, _) in STYLES {
        let style = id(style);
        let Some((block, size)) = style_block(&style) else {
            continue;
        };
        let registered = bogeys::Style::new(vec![(size.into(), block)], group);
        if let Err(e) = bogeys::register_style(r, &style, registered) {
            log::error!("the bogey style {style} was refused: {e}");
        }
    }
}

/// The style a bogey's synced data names, as its goggle line (`CRBogeyBlockEntity`).
#[cfg_attr(test, allow(dead_code))]
fn shown_style(data: &Compound) -> Option<Text> {
    let Some(Tag::Compound(bogey)) = data.get(&BOGEY_DATA_KEY.into()) else {
        return None;
    };
    let Some(Tag::String(style)) = bogey.get(&"BogeyStyle".into()) else {
        return None;
    };
    Some(crate::goggles::colored(
        name(&style.to_string_lossy()),
        "gold",
    ))
}

/// The bogeys' block entity: its `BogeyData`, which Create's trains carry.
struct BogeyPart;

#[mod_api::sunrise_part]
impl BlockPart for BogeyPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for BogeyPart {
    /// `AbstractBogeyBlockEntity.createBogeyData`.
    fn block_entity(
        &self,
        _level: LevelSide,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let bogey = by_id(event.block)?;
        Some(crate::style_cycle::with_style(
            &Compound::new(),
            &id(bogey.style),
        ))
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let data = event.entity.nbt().get(&BOGEY_DATA_KEY.into())?.clone();
        Some(Compound::from([(BOGEY_DATA_KEY.into(), data)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style_cycle::{fixture::Table, next, with_style};
    use std::collections::BTreeSet;

    fn table() -> Table {
        Table(
            STYLES
                .iter()
                .map(|(style, group, _)| {
                    let (block, size) = style_block(&id(style)).unwrap();
                    (id(style), (*group).to_owned(), vec![(size, block)])
                })
                .collect(),
        )
    }

    #[test]
    fn every_style_is_registered_once_and_names_a_bogey() {
        let styles: BTreeSet<_> = STYLES.iter().map(|(style, ..)| style).collect();
        assert_eq!(styles.len(), STYLES.len());
        for (style, ..) in STYLES {
            assert!(style_block(&id(style)).is_some(), "{style}");
        }
    }

    #[test]
    fn every_bogey_is_declared_with_an_axis() {
        for bogey in &BOGEYS {
            let file = format!(
                "{}/data/railways/sunrise/block/{}.json",
                env!("CARGO_MANIFEST_DIR"),
                bogey.path
            );
            let json = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(json.contains("\"axis\""), "{file}");
        }
    }

    /// A station takes a bogey only when its default style is registered and names it.
    #[test]
    fn every_bogeys_default_style_names_it() {
        for bogey in &BOGEYS {
            let named = style_block(&geometry_style(bogey));
            assert_eq!(named, Some((id(bogey.path), bogey.size)));
        }
    }

    #[test]
    fn every_bogeys_first_style_has_its_size() {
        for bogey in &BOGEYS {
            let (_, size) = style_block(&id(bogey.style)).unwrap();
            assert_eq!(size, bogey.size, "{}", bogey.path);
        }
    }

    #[test]
    fn a_wrench_keeps_a_bogey_to_its_axles() {
        let styles = table();
        let step = |style: &str, size| {
            let change = next(&styles, &id(style), size).unwrap();
            (change.style, change.block, change.resized)
        };
        assert_eq!(
            step("coilspring", Size::Small),
            (id("medium_single_wheel"), id("medium_bogey"), false)
        );
        assert_eq!(
            step("medium_4_0_4_trailing", Size::Small),
            (
                id("large_create_style_0_4_0"),
                id("large_create_styled_0_4_0"),
                true
            )
        );
        assert_eq!(
            step("large_create_style_0_4_0", Size::Large),
            (id("freight"), id("large_platform_doubleaxle_bogey"), true)
        );
        // Nothing else is in the handcar's group or the 0-12-0's.
        assert_eq!(next(&styles, &id("handcar"), Size::Small), None);
        let alone = id("large_create_style_0_12_0");
        assert_eq!(next(&styles, &alone, Size::Large), None);
    }

    #[test]
    fn creates_bogeys_take_the_invisible_style_and_back() {
        let styles = table();
        let hidden = next(&styles, STANDARD, Size::Large).unwrap();
        assert_eq!(hidden.block, id("invisible_bogey"));
        let back = next(&styles, &hidden.style, Size::Small).unwrap();
        assert_eq!(back.block, "create:small_bogey");
    }

    #[test]
    fn goggles_name_the_synced_style() {
        let data = with_style(&Compound::new(), "railways:y25");
        assert_eq!(
            shown_style(&data),
            Some(crate::goggles::colored(name("railways:y25"), "gold"))
        );
        assert_eq!(shown_style(&Compound::new()), None);
    }

    #[test]
    fn the_other_gauges_are_bogeys_but_not_creates() {
        for block in ["railways:wide_scotch_bogey", "railways:mono_bogey"] {
            assert!(is_bogey(block));
            assert_eq!(wrenched(block), None);
        }
        assert!(!is_bogey("railways:track_oak"));
        assert!(!is_bogey("create:small_bogey"));
    }
}
