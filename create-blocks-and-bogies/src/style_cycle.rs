//! The wrench on a bogey: the next style of its cycle group, as `AbstractBogeyBlock.useItemOn`
//! picks it. Create's port has only its own style and leaves the wrench to change a bogey's
//! size, so the mod that adds styles does the cycling, on its own bogeys and on Create's, whose
//! `create:standard` style shares its group with other mods' styles.

use mod_api::{
    BlockUpdateFlags, Compound, Host, HostBlockStates, ItemStack, LevelRef, PlayerRef, ServerHost,
    Tag, Text,
};

/// `AllBogeyStyles.STANDARD` and `STANDARD_CYCLE_GROUP`, which have one id. The bogey API lists
/// only other mods' styles, so Create's own place in the group is kept here: before the first.
pub const STANDARD: &str = "create:standard";

const BOGEY_DATA_KEY: &str = "BogeyData";
const BOGEY_STYLE_KEY: &str = "BogeyStyle";
/// Ticks a wrench waits after a change.
const COOLDOWN: i32 = 20;

/// `BogeySizes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    Small,
    Large,
}

impl Size {
    /// `BogeySize.nextBySize`.
    const fn next(self) -> Self {
        match self {
            Self::Small => Self::Large,
            Self::Large => Self::Small,
        }
    }
}

/// The styles other mods registered with Create.
pub trait Styles {
    /// The group of a registered style.
    fn group(&self, style: &str) -> Option<String>;
    /// The style after `current` in `group`, the first when `current` is not in it.
    fn next(&self, group: &str, current: &str) -> Option<String>;
    /// The style's block for a size.
    fn block(&self, style: &str, size: Size) -> Option<String>;
}

/// What a wrench makes of a bogey.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub style: String,
    pub block: String,
    /// The style has no block of the bogey's size, so it takes the other.
    pub resized: bool,
}

/// Create's own bogey for a size.
pub const fn standard_block(size: Size) -> &'static str {
    match size {
        Size::Small => "create:small_bogey",
        Size::Large => "create:large_bogey",
    }
}

/// The size of one of Create's own bogeys.
pub fn standard_size(block: &str) -> Option<Size> {
    [Size::Small, Size::Large]
        .into_iter()
        .find(|size| standard_block(*size) == block)
}

/// The style after `current` and its block for a bogey of `size`; `None` when its group holds no
/// other.
pub fn next(styles: &dyn Styles, current: &str, size: Size) -> Option<Change> {
    let group = match current {
        STANDARD => STANDARD.to_owned(),
        _ => styles.group(current)?,
    };
    let mut style = styles.next(&group, current)?;
    // Create's style stands before the group's first, so the round ends on it.
    if group == STANDARD
        && current != STANDARD
        && Some(&style) == styles.next(&group, STANDARD).as_ref()
    {
        style = STANDARD.to_owned();
    }
    if style == current {
        return None;
    }
    let block = |size| match style.as_str() {
        STANDARD => Some(standard_block(size).to_owned()),
        _ => styles.block(&style, size),
    };
    let (block, resized) = match block(size) {
        Some(block) => (block, false),
        None => (block(size.next())?, true),
    };
    Some(Change {
        style,
        block,
        resized,
    })
}

/// The style a bogey's block entity data names, `default` when it names none that is registered.
pub fn style_in(styles: &dyn Styles, payload: &Compound, default: &str) -> String {
    let named = match payload.get(&BOGEY_DATA_KEY.into()) {
        Some(Tag::Compound(data)) => match data.get(&BOGEY_STYLE_KEY.into()) {
            Some(Tag::String(style)) => Some(style.to_string_lossy()),
            _ => None,
        },
        _ => None,
    };
    named
        .filter(|style| style == STANDARD || styles.group(style).is_some())
        .unwrap_or_else(|| default.to_owned())
}

/// The bogey's data with `style` in place of its own, every other key kept.
pub fn with_style(payload: &Compound, style: &str) -> Compound {
    let mut data = match payload.get(&BOGEY_DATA_KEY.into()) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::from([("UpsideDown".into(), Tag::Byte(0))]),
    };
    data.insert(BOGEY_STYLE_KEY.into(), Tag::String(style.into()));
    Compound::from([(BOGEY_DATA_KEY.into(), Tag::Compound(data))])
}

/// What came of a wrench on a bogey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Used {
    /// The bogey took another style.
    Changed,
    /// Nothing to do with it: the click goes on.
    Passed,
    /// The bogey could not be changed.
    Failed,
}

/// Turn the bogey at `pos` to its next style, on the server. `size` and `default` are its
/// block's; `name` names a style on the action bar.
pub fn cycle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player: PlayerRef,
    wrench: &ItemStack,
    (size, default): (Size, &str),
    name: fn(&str) -> Text,
) -> Used {
    let group = host.item_cooldown_group(wrench);
    if player.has_item_cooldown(&*host, &group) == Some(true) {
        return Used::Passed;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return Used::Failed;
    };
    // Upstream starts it before it looks for a style, so a bogey without another ignores the
    // wrench.
    let _ = player.set_item_cooldown(host, &group, COOLDOWN);
    let payload = entity.data(&*host).unwrap_or_default();
    let styles = Registered;
    let current = style_in(&styles, &payload, default);
    let Some(change) = next(&styles, &current, size) else {
        return Used::Passed;
    };
    if !apply(host, level, pos, &change.style, &change.block) {
        return Used::Failed;
    }
    let key = match change.resized {
        false => "create.bogey.style.updated_style",
        true => "create.bogey.style.updated_style_and_size",
    };
    let message = Text::translate(key, Vec::new())
        .append(Text::literal(": "))
        .append(match change.style.as_str() {
            STANDARD => Text::translate("create.bogey.style.standard", Vec::new()),
            style => name(style),
        });
    let _ = player.action_bar(host, message);
    Used::Changed
}

/// Give the bogey at `pos` the style `style` and its block, keeping the bogey's other data.
pub fn apply(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    style: &str,
    block: &str,
) -> bool {
    let entity = host.block_entity(level, pos);
    let payload = entity.and_then(|entity| entity.data(&*host));
    if !place(host, level, pos, block) {
        return false;
    }
    // The block entity of another block is a new one.
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    entity
        .merge_data(host, with_style(&payload.unwrap_or_default(), style))
        .is_ok()
}

/// Put `block` at `pos` with the axis and water of the bogey there (`propertiesToCopy`), unless
/// it stands there already.
fn place(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str) -> bool {
    let Some(old) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(key) = host.block_key(block) else {
        return false;
    };
    if old.block() == key {
        return true;
    }
    let state = {
        let facts = host.block_states();
        let Some(mut state) = facts.states_of(key).and_then(|states| states.iter().next()) else {
            return false;
        };
        for property in ["axis", "waterlogged"] {
            if let Ok(Some(value)) = old.property(&facts, property)
                && let Ok(copied) = state.with(&facts, property, value)
            {
                state = copied;
            }
        }
        state
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level.set_block(host, pos, state, flags).unwrap_or(false)
}

/// Whether `stack` works as Create's wrench.
pub fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench_stack(host, stack);
    #[cfg(test)]
    return stack.item().id(host) == Some("create:wrench");
}

/// Create's register. A unit test has none.
struct Registered;

#[cfg(not(test))]
impl Styles for Registered {
    fn group(&self, style: &str) -> Option<String> {
        create::api::trains::bogeys::style_of(style).map(|style| style.cycle_group)
    }
    fn next(&self, group: &str, current: &str) -> Option<String> {
        create::api::trains::bogeys::next_style(group, current)
    }
    fn block(&self, style: &str, size: Size) -> Option<String> {
        create::api::trains::bogeys::block_for(style, size.into())
    }
}

#[cfg(test)]
impl Styles for Registered {
    fn group(&self, _: &str) -> Option<String> {
        None
    }
    fn next(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    fn block(&self, _: &str, _: Size) -> Option<String> {
        None
    }
}

#[cfg(not(test))]
impl From<Size> for create::api::trains::bogeys::Size {
    fn from(size: Size) -> Self {
        match size {
            Size::Small => Self::Small,
            Size::Large => Self::Large,
        }
    }
}

#[cfg(test)]
pub mod fixture {
    use super::{Size, Styles};

    /// Styles in order of registration: id, group, and blocks by size.
    pub struct Table(pub Vec<(String, String, Vec<(Size, String)>)>);

    impl Styles for Table {
        fn group(&self, style: &str) -> Option<String> {
            let row = self.0.iter().find(|(id, ..)| id == style)?;
            Some(row.1.clone())
        }
        fn next(&self, group: &str, current: &str) -> Option<String> {
            let ids: Vec<_> = (self.0.iter())
                .filter(|(_, g, _)| g == group)
                .map(|(id, ..)| id)
                .collect();
            let at = ids.iter().position(|id| *id == current);
            let next = at.map_or(0, |i| (i + 1) % ids.len());
            ids.get(next).map(|id| (*id).clone())
        }
        fn block(&self, style: &str, size: Size) -> Option<String> {
            let row = self.0.iter().find(|(id, ..)| id == style)?;
            let (_, block) = row.2.iter().find(|(s, _)| *s == size)?;
            Some(block.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::Table;
    use super::*;

    fn table(rows: &[(&str, &str, &[(Size, &str)])]) -> Table {
        Table(
            rows.iter()
                .map(|(id, group, blocks)| {
                    let blocks = blocks.iter().map(|(s, b)| (*s, (*b).to_owned())).collect();
                    ((*id).to_owned(), (*group).to_owned(), blocks)
                })
                .collect(),
        )
    }

    fn styles() -> Table {
        table(&[
            (
                "a:both",
                STANDARD,
                &[(Size::Small, "a:s"), (Size::Large, "a:l")],
            ),
            ("b:small", STANDARD, &[(Size::Small, "b:s")]),
            ("b:cart", "b:carts", &[(Size::Small, "b:cart")]),
        ])
    }

    fn change(style: &str, block: &str, resized: bool) -> Option<Change> {
        Some(Change {
            style: style.into(),
            block: block.into(),
            resized,
        })
    }

    #[test]
    fn the_standard_group_goes_round_through_creates_own_style() {
        let styles = styles();
        let after = |current| next(&styles, current, Size::Small);
        assert_eq!(after(STANDARD), change("a:both", "a:s", false));
        assert_eq!(after("a:both"), change("b:small", "b:s", false));
        assert_eq!(
            after("b:small"),
            change(STANDARD, "create:small_bogey", false)
        );
    }

    #[test]
    fn a_style_without_the_bogeys_size_changes_the_size_too() {
        let styles = styles();
        assert_eq!(
            next(&styles, "a:both", Size::Large),
            change("b:small", "b:s", true)
        );
        assert_eq!(
            next(&styles, STANDARD, Size::Large),
            change("a:both", "a:l", false)
        );
    }

    #[test]
    fn a_group_of_one_and_an_unknown_style_change_nothing() {
        assert_eq!(next(&styles(), "b:cart", Size::Small), None);
        assert_eq!(next(&styles(), "gone:style", Size::Small), None);
        assert_eq!(next(&table(&[]), STANDARD, Size::Small), None);
    }

    #[test]
    fn a_style_whose_mod_is_gone_reads_as_the_blocks_default() {
        let styles = styles();
        let data = |style: &str| with_style(&Compound::new(), style);
        assert_eq!(style_in(&styles, &data("b:small"), "a:both"), "b:small");
        assert_eq!(style_in(&styles, &data(STANDARD), "a:both"), STANDARD);
        assert_eq!(style_in(&styles, &data("gone:style"), "a:both"), "a:both");
        assert_eq!(style_in(&styles, &Compound::new(), "a:both"), "a:both");
    }

    #[test]
    fn a_new_style_keeps_the_bogeys_other_data() {
        let old = Compound::from([(
            BOGEY_DATA_KEY.into(),
            Tag::Compound(Compound::from([
                (BOGEY_STYLE_KEY.into(), Tag::String("a:both".into())),
                ("IsForwards".into(), Tag::Byte(1)),
            ])),
        )]);
        let Some(Tag::Compound(data)) = with_style(&old, "b:small").remove(&BOGEY_DATA_KEY.into())
        else {
            panic!("no bogey data");
        };
        assert_eq!(
            data.get(&BOGEY_STYLE_KEY.into()),
            Some(&Tag::String("b:small".into()))
        );
        assert_eq!(data.get(&"IsForwards".into()), Some(&Tag::Byte(1)));
    }

    #[test]
    fn creates_bogeys_have_their_sizes() {
        assert_eq!(standard_size("create:small_bogey"), Some(Size::Small));
        assert_eq!(standard_size("create:large_bogey"), Some(Size::Large));
        assert_eq!(standard_size("create:track"), None);
    }
}
