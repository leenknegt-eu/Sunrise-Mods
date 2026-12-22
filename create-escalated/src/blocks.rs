//! The mod's blocks: their ids, walkway sets and state properties, read from and written to
//! game block states.
//!
//! Upstream keeps one Java class per shape of block (`NarrowWalkwayBlock`,
//! `WideEscalatorSideBlock`, ...), all extending `AbstractWalkwayBlock`. Sunrise declares
//! blocks as content, so each kind is an id here and the behaviour is chosen from a
//! [`Kind`] parsed out of its id.

use mod_api::{BlockMetadata, BlockState, Direction, Host, Tag};

/// The data component holding the first terminal of a connector click
/// (`EscalatedDataComponents.WALKWAY_FIRST_TERMINAL`).
pub const FIRST_TERMINAL_COMPONENT: &str = "escalated:walkway_first_terminal";

pub const METAL_WALKWAY_TERMINAL: &str = "escalated:metal_walkway_terminal";
pub const METAL_NARROW_WALKWAY: &str = "escalated:metal_narrow_walkway";
pub const METAL_WIDE_WALKWAY_SIDE: &str = "escalated:metal_wide_walkway_side";
pub const METAL_WIDE_WALKWAY_CENTER: &str = "escalated:metal_wide_walkway_center";
pub const METAL_NARROW_ESCALATOR: &str = "escalated:metal_narrow_escalator";
pub const METAL_WIDE_ESCALATOR_SIDE: &str = "escalated:metal_wide_escalator_side";
pub const METAL_WIDE_ESCALATOR_CENTER: &str = "escalated:metal_wide_escalator_center";
pub const METAL_WALKWAY_HANDRAIL: &str = "escalated:metal_walkway_handrail";
pub const METAL_ESCALATOR_HANDRAIL: &str = "escalated:metal_escalator_handrail";

pub const WOODEN_WALKWAY_TERMINAL: &str = "escalated:wooden_walkway_terminal";
pub const WOODEN_NARROW_WALKWAY: &str = "escalated:wooden_narrow_walkway";
pub const WOODEN_WIDE_WALKWAY_SIDE: &str = "escalated:wooden_wide_walkway_side";
pub const WOODEN_WIDE_WALKWAY_CENTER: &str = "escalated:wooden_wide_walkway_center";
pub const WOODEN_NARROW_ESCALATOR: &str = "escalated:wooden_narrow_escalator";
pub const WOODEN_WIDE_ESCALATOR_SIDE: &str = "escalated:wooden_wide_escalator_side";
pub const WOODEN_WIDE_ESCALATOR_CENTER: &str = "escalated:wooden_wide_escalator_center";
pub const WOODEN_WALKWAY_HANDRAIL: &str = "escalated:wooden_walkway_handrail";
pub const WOODEN_ESCALATOR_HANDRAIL: &str = "escalated:wooden_escalator_handrail";

pub const GLASS_WALKWAY_HANDRAIL: &str = "escalated:glass_walkway_handrail";
pub const GLASS_ESCALATOR_HANDRAIL: &str = "escalated:glass_escalator_handrail";

/// The walkway blocks of one material and family: upstream's `WalkwaySet.Impl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkwaySet {
    pub narrow: &'static str,
    pub wide_side: &'static str,
    pub wide_center: &'static str,
    pub terminal: &'static str,
    pub handrail: &'static str,
}

pub const METAL_WALKWAY_SET: WalkwaySet = WalkwaySet {
    narrow: METAL_NARROW_WALKWAY,
    wide_side: METAL_WIDE_WALKWAY_SIDE,
    wide_center: METAL_WIDE_WALKWAY_CENTER,
    terminal: METAL_WALKWAY_TERMINAL,
    handrail: METAL_WALKWAY_HANDRAIL,
};
pub const METAL_ESCALATOR_SET: WalkwaySet = WalkwaySet {
    narrow: METAL_NARROW_ESCALATOR,
    wide_side: METAL_WIDE_ESCALATOR_SIDE,
    wide_center: METAL_WIDE_ESCALATOR_CENTER,
    terminal: METAL_WALKWAY_TERMINAL,
    handrail: METAL_ESCALATOR_HANDRAIL,
};
pub const WOODEN_WALKWAY_SET: WalkwaySet = WalkwaySet {
    narrow: WOODEN_NARROW_WALKWAY,
    wide_side: WOODEN_WIDE_WALKWAY_SIDE,
    wide_center: WOODEN_WIDE_WALKWAY_CENTER,
    terminal: WOODEN_WALKWAY_TERMINAL,
    handrail: WOODEN_WALKWAY_HANDRAIL,
};
pub const WOODEN_ESCALATOR_SET: WalkwaySet = WalkwaySet {
    narrow: WOODEN_NARROW_ESCALATOR,
    wide_side: WOODEN_WIDE_ESCALATOR_SIDE,
    wide_center: WOODEN_WIDE_ESCALATOR_CENTER,
    terminal: WOODEN_WALKWAY_TERMINAL,
    handrail: WOODEN_ESCALATOR_HANDRAIL,
};

impl WalkwaySet {
    /// The set a floor block belongs to, as upstream's block instance holds it.
    pub fn of(id: &str) -> Option<WalkwaySet> {
        Some(match id {
            METAL_NARROW_WALKWAY | METAL_WIDE_WALKWAY_SIDE | METAL_WIDE_WALKWAY_CENTER
            | METAL_WALKWAY_TERMINAL => METAL_WALKWAY_SET,
            METAL_NARROW_ESCALATOR | METAL_WIDE_ESCALATOR_SIDE | METAL_WIDE_ESCALATOR_CENTER => {
                METAL_ESCALATOR_SET
            }
            WOODEN_NARROW_WALKWAY | WOODEN_WIDE_WALKWAY_SIDE | WOODEN_WIDE_WALKWAY_CENTER
            | WOODEN_WALKWAY_TERMINAL => WOODEN_WALKWAY_SET,
            WOODEN_NARROW_ESCALATOR | WOODEN_WIDE_ESCALATOR_SIDE | WOODEN_WIDE_ESCALATOR_CENTER => {
                WOODEN_ESCALATOR_SET
            }
            _ => return None,
        })
    }
}

/// Upstream's `WalkwaySlope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slope {
    Horizontal,
    Bottom,
    Middle,
    Top,
    Terminal,
}

impl Slope {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "horizontal" => Self::Horizontal,
            "bottom" => Self::Bottom,
            "middle" => Self::Middle,
            "top" => Self::Top,
            "terminal" => Self::Terminal,
            _ => return None,
        })
    }

    pub fn is_escalator(self) -> bool {
        matches!(self, Self::Top | Self::Middle | Self::Bottom)
    }
}

/// Upstream's `WalkwayCaps`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caps {
    None,
    Left,
    Right,
    Both,
    NoShaft,
}

impl Caps {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "none" => Self::None,
            "left" => Self::Left,
            "right" => Self::Right,
            "both" => Self::Both,
            "no_shaft" => Self::NoShaft,
            _ => return None,
        })
    }

    pub fn has_left(self) -> bool {
        matches!(self, Self::Left | Self::Both | Self::NoShaft)
    }

    pub fn has_right(self) -> bool {
        matches!(self, Self::Right | Self::Both | Self::NoShaft)
    }

    pub fn toggle_left(self) -> Self {
        match self {
            Self::None => Self::Left,
            Self::Left => Self::None,
            Self::Right => Self::Both,
            Self::Both => Self::Right,
            Self::NoShaft => Self::NoShaft,
        }
    }

    pub fn toggle_right(self) -> Self {
        match self {
            Self::None => Self::Right,
            Self::Left => Self::Both,
            Self::Right => Self::None,
            Self::Both => Self::Left,
            Self::NoShaft => Self::NoShaft,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Left => "left",
            Self::Right => "right",
            Self::Both => "both",
            Self::NoShaft => "no_shaft",
        }
    }
}

/// Which Java class a walkway floor block stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Terminal,
    Narrow,
    WideSide,
    WideCenter,
    NarrowEscalator,
    WideEscalatorSide,
    WideEscalatorCenter,
}

impl Kind {
    pub fn parse(id: &str) -> Option<Self> {
        let path = id.strip_prefix("escalated:")?;
        let wood = path
            .strip_prefix("metal_")
            .or_else(|| path.strip_prefix("wooden_"))?;
        Some(match wood {
            "walkway_terminal" => Self::Terminal,
            "narrow_walkway" => Self::Narrow,
            "wide_walkway_side" => Self::WideSide,
            "wide_walkway_center" => Self::WideCenter,
            "narrow_escalator" => Self::NarrowEscalator,
            "wide_escalator_side" => Self::WideEscalatorSide,
            "wide_escalator_center" => Self::WideEscalatorCenter,
            _ => return None,
        })
    }

    pub fn is_escalator(self) -> bool {
        matches!(
            self,
            Self::NarrowEscalator | Self::WideEscalatorSide | Self::WideEscalatorCenter
        )
    }
}

/// Everything the chain and movement logic needs from one walkway floor block state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkInfo {
    pub kind: Kind,
    pub facing: Direction,
    pub slope: Slope,
    pub caps: Caps,
    pub left: bool,
    pub shaft: bool,
}

impl WalkInfo {
    /// Reads a walkway state. `None` for a state that is not a walkway floor block.
    pub fn read(state: BlockState, facts: &dyn BlockMetadata, host: &dyn Host) -> Option<Self> {
        let id = state.block().id(host)?;
        Self::read_with(state, facts, id)
    }

    /// [`read`](Self::read) with the block id already known (a `LevelHost` has no `Host`).
    pub fn read_with(state: BlockState, facts: &dyn BlockMetadata, id: &str) -> Option<Self> {
        let kind = Kind::parse(id)?;
        let prop = |name: &str| state.property(facts, name).ok().flatten();
        let facing = match prop("facing") {
            Some("north") => Direction::North,
            Some("east") => Direction::East,
            Some("south") => Direction::South,
            Some("west") => Direction::West,
            _ => return None,
        };
        let slope = prop("slope").and_then(Slope::parse).unwrap_or(Slope::Horizontal);
        let caps = match kind {
            Kind::Terminal | Kind::Narrow | Kind::WideSide => {
                prop("caps").and_then(Caps::parse).unwrap_or(Caps::NoShaft)
            }
            _ => Caps::NoShaft,
        };
        Some(Self {
            kind,
            facing,
            slope,
            caps,
            left: prop("left") == Some("true"),
            shaft: prop("shaft") == Some("true"),
        })
    }

    /// The axis the walkway turns on: `AbstractWalkwayBlock.getRotationAxis`.
    pub fn rotation_axis(self) -> Direction {
        clockwise(self.facing)
    }

    /// `NarrowWalkwayBlock.hasShaftTowards` and friends. The blocks that do not override it
    /// keep `IRotate`'s default of no shaft end.
    pub fn has_shaft_towards(self, face: Direction) -> bool {
        let left = counter_clockwise(self.facing);
        let right = left.opposite();
        match self.kind {
            Kind::Terminal => {
                (face == left && !self.caps.has_left())
                    || (face == right && !self.caps.has_right())
                    || face == Direction::Down
            }
            Kind::Narrow => {
                (face == left && !self.caps.has_left())
                    || (face == right && !self.caps.has_right())
            }
            Kind::WideSide => {
                // `left ? facing.getCounterClockWise() : facing.getClockWise()`.
                let shaft_face = if self.left { left } else { right };
                self.caps == Caps::None && face == shaft_face
            }
            _ => false,
        }
    }

    pub fn has_walkway_shaft(self) -> bool {
        match self.kind {
            Kind::Terminal => true,
            Kind::Narrow | Kind::WideSide => self.caps != Caps::NoShaft,
            Kind::WideCenter => self.shaft,
            _ => false,
        }
    }

    /// `AbstractWalkwayBlock.movesEntities`, false for terminals.
    pub fn moves_entities(self) -> bool {
        self.kind != Kind::Terminal
    }

    /// `WalkwayBlock.nextSegmentPosition`, over the state alone.
    pub fn next_segment_position(self, pos: [i32; 3], forward: bool, terminal: bool) -> Option<[i32; 3]> {
        let offset = if forward { 1 } else { -1 };
        if self.slope == Slope::Terminal && terminal {
            return None;
        }
        let pos = offset_pos(pos, self.facing, offset);
        Some(match self.slope {
            Slope::Middle => [pos[0], pos[1] + offset, pos[2]],
            Slope::Top if !forward => [pos[0], pos[1] - 1, pos[2]],
            Slope::Bottom if forward => [pos[0], pos[1] + 1, pos[2]],
            _ => pos,
        })
    }
}

/// A coordinate axis, as `Direction.Axis`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    /// `Direction.Axis.choose(x, y, z)`.
    pub fn choose<T>(self, x: T, y: T, z: T) -> T {
        match self {
            Self::X => x,
            Self::Y => y,
            Self::Z => z,
        }
    }

    pub fn is_horizontal(self) -> bool {
        self != Self::Y
    }

}

/// `Direction.getAxis`.
pub fn axis_of(d: Direction) -> Axis {
    match d {
        Direction::East | Direction::West => Axis::X,
        Direction::Up | Direction::Down => Axis::Y,
        Direction::North | Direction::South => Axis::Z,
    }
}

/// `Direction.getClockWise` (about Y): north, east, south, west, and a vertical
/// direction is its own.
pub fn clockwise(d: Direction) -> Direction {
    match d {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        Direction::West => Direction::North,
        other => other,
    }
}

/// `Direction.getCounterClockWise` (about Y).
pub fn counter_clockwise(d: Direction) -> Direction {
    match d {
        Direction::North => Direction::West,
        Direction::West => Direction::South,
        Direction::South => Direction::East,
        Direction::East => Direction::North,
        other => other,
    }
}

/// `Direction.get(AxisDirection, Axis)`.
pub fn from_axis_and_positive(axis: Axis, positive: bool) -> Direction {
    match (axis, positive) {
        (Axis::X, true) => Direction::East,
        (Axis::X, false) => Direction::West,
        (Axis::Y, true) => Direction::Up,
        (Axis::Y, false) => Direction::Down,
        (Axis::Z, true) => Direction::South,
        (Axis::Z, false) => Direction::North,
    }
}

/// A position moved `n` blocks along `dir`.
pub fn offset_pos(pos: [i32; 3], dir: Direction, n: i32) -> [i32; 3] {
    let [dx, dy, dz] = direction_offset(dir);
    [pos[0] + dx * n, pos[1] + dy * n, pos[2] + dz * n]
}

/// The direction of a face normal, if it is one of the six.
pub fn direction_from_normal(normal: [i32; 3]) -> Option<Direction> {
    Some(match normal {
        [0, -1, 0] => Direction::Down,
        [0, 1, 0] => Direction::Up,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        [1, 0, 0] => Direction::East,
        _ => return None,
    })
}

/// The unit offset of a direction.
pub fn direction_offset(dir: Direction) -> [i32; 3] {
    match dir {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

/// The string value of a property of a state.
pub fn property<'a>(state: BlockState, facts: &'a dyn BlockMetadata, name: &str) -> Option<&'a str> {
    state.property(facts, name).ok().flatten()
}

/// A state with `name` set to `value`, if the block has that property.
pub fn with_property(
    state: BlockState,
    facts: &dyn BlockMetadata,
    name: &str,
    value: &str,
) -> Option<BlockState> {
    state.with(facts, name, value).ok()
}

/// The sixteen dye items and their colours, as `DyeColor.getColor(ItemStack)` reads them.
pub const DYES: [(&str, &str); 16] = [
    ("minecraft:white_dye", "white"),
    ("minecraft:orange_dye", "orange"),
    ("minecraft:magenta_dye", "magenta"),
    ("minecraft:light_blue_dye", "light_blue"),
    ("minecraft:yellow_dye", "yellow"),
    ("minecraft:lime_dye", "lime"),
    ("minecraft:pink_dye", "pink"),
    ("minecraft:gray_dye", "gray"),
    ("minecraft:light_gray_dye", "light_gray"),
    ("minecraft:cyan_dye", "cyan"),
    ("minecraft:purple_dye", "purple"),
    ("minecraft:blue_dye", "blue"),
    ("minecraft:brown_dye", "brown"),
    ("minecraft:green_dye", "green"),
    ("minecraft:red_dye", "red"),
    ("minecraft:black_dye", "black"),
];

/// `WalkwayHelper.isDye`: the stack is in `c:dyes`.
pub fn is_dye(stack: &mod_api::ItemStack, host: &dyn Host) -> bool {
    let Ok(id) = mod_api::Identifier::parse("c:dyes") else {
        return false;
    };
    let Some(tag) = host.tags().key(&id) else {
        return false;
    };
    stack.item().is_in_tag(host.tags(), tag.typed()) == Some(true)
}

/// `DyeColor.getColor(ItemStack)`: the colour of a vanilla dye item.
pub fn dye_color(stack: &mod_api::ItemStack, host: &dyn Host) -> Option<&'static str> {
    let id = stack.item().id(host)?;
    DYES.iter().find(|(item, _)| *item == id).map(|(_, color)| *color)
}

/// `WalkwayHelper.isHandrail`: Create's belt connector.
pub fn is_handrail(stack: &mod_api::ItemStack, host: &dyn Host) -> bool {
    stack.item().id(host) == Some("create:belt_connector")
}

/// Whether the stack is Create's shaft.
pub fn is_shaft(stack: &mod_api::ItemStack, host: &dyn Host) -> bool {
    stack.item().id(host) == Some("create:shaft")
}

/// Whether the stack is Create's wrench or a wrench registered through `create::api::wrench`.
pub fn is_wrench(stack: &mod_api::ItemStack, host: &dyn Host) -> bool {
    crate::create_api::is_wrench_stack(host, stack)
}

/// Reads a string tag.
pub fn string_tag(tag: Option<&Tag>) -> Option<String> {
    match tag {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Reads an int tag.
pub fn int_tag(tag: Option<&Tag>) -> Option<i32> {
    match tag {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    }
}

/// Reads a float tag (Java writes floats as `Tag::Float` bits through the API).
pub fn float_tag(tag: Option<&Tag>) -> Option<f32> {
    match tag {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_toggle_as_upstream() {
        assert_eq!(Caps::None.toggle_left(), Caps::Left);
        assert_eq!(Caps::Left.toggle_left(), Caps::None);
        assert_eq!(Caps::Right.toggle_left(), Caps::Both);
        assert_eq!(Caps::Both.toggle_left(), Caps::Right);
        assert_eq!(Caps::NoShaft.toggle_left(), Caps::NoShaft);
        assert_eq!(Caps::None.toggle_right(), Caps::Right);
        assert_eq!(Caps::Left.toggle_right(), Caps::Both);
        assert_eq!(Caps::Right.toggle_right(), Caps::None);
        assert_eq!(Caps::Both.toggle_right(), Caps::Left);
        assert_eq!(Caps::NoShaft.toggle_right(), Caps::NoShaft);
    }

    #[test]
    fn caps_sides() {
        assert!(Caps::NoShaft.has_left() && Caps::NoShaft.has_right());
        assert!(Caps::Both.has_left() && Caps::Both.has_right());
        assert!(Caps::Left.has_left() && !Caps::Left.has_right());
        assert!(!Caps::None.has_left() && !Caps::None.has_right());
    }

    #[test]
    fn kinds_parse_from_ids() {
        assert_eq!(Kind::parse(METAL_WALKWAY_TERMINAL), Some(Kind::Terminal));
        assert_eq!(Kind::parse(WOODEN_WIDE_ESCALATOR_CENTER), Some(Kind::WideEscalatorCenter));
        assert_eq!(Kind::parse("escalated:metal_walkway_handrail"), None);
        assert_eq!(Kind::parse("create:shaft"), None);
    }

    #[test]
    fn next_segment_walks_a_slope() {
        let mid = WalkInfo {
            kind: Kind::NarrowEscalator,
            facing: Direction::East,
            slope: Slope::Middle,
            caps: Caps::NoShaft,
            left: false,
            shaft: false,
        };
        assert_eq!(mid.next_segment_position([0, 64, 0], true, false), Some([1, 65, 0]));
        assert_eq!(mid.next_segment_position([0, 64, 0], false, false), Some([-1, 63, 0]));
        let top = WalkInfo { slope: Slope::Top, ..mid };
        assert_eq!(top.next_segment_position([0, 64, 0], false, false), Some([-1, 63, 0]));
        assert_eq!(top.next_segment_position([0, 64, 0], true, false), Some([1, 64, 0]));
        let bottom = WalkInfo { slope: Slope::Bottom, ..mid };
        assert_eq!(bottom.next_segment_position([0, 64, 0], true, false), Some([1, 65, 0]));
        assert_eq!(bottom.next_segment_position([0, 64, 0], false, false), Some([-1, 64, 0]));
        let terminal = WalkInfo { slope: Slope::Terminal, ..mid };
        assert_eq!(terminal.next_segment_position([0, 64, 0], true, true), None);
        assert_eq!(terminal.next_segment_position([0, 64, 0], true, false), Some([1, 64, 0]));
    }

    #[test]
    fn shaft_faces_follow_the_block_rules() {
        let narrow = WalkInfo {
            kind: Kind::Narrow,
            facing: Direction::North,
            slope: Slope::Horizontal,
            caps: Caps::NoShaft,
            left: false,
            shaft: false,
        };
        // Left of north is west.
        assert!(!narrow.has_shaft_towards(Direction::West));
        let open = WalkInfo { caps: Caps::None, ..narrow };
        assert!(open.has_shaft_towards(Direction::West));
        assert!(open.has_shaft_towards(Direction::East));
        let one = WalkInfo { caps: Caps::Left, ..narrow };
        assert!(!one.has_shaft_towards(Direction::West));
        assert!(one.has_shaft_towards(Direction::East));
        let terminal = WalkInfo { kind: Kind::Terminal, caps: Caps::Both, ..narrow };
        assert!(terminal.has_shaft_towards(Direction::Down));
        assert!(!terminal.has_shaft_towards(Direction::West));
        let side = WalkInfo { kind: Kind::WideSide, left: false, caps: Caps::None, ..narrow };
        // left == false: the shaft face is the clockwise one (east for a north facing).
        assert!(side.has_shaft_towards(Direction::East));
        assert!(!side.has_shaft_towards(Direction::West));
        let side_left = WalkInfo { left: true, ..side };
        // left == true: the counter-clockwise one (west).
        assert!(side_left.has_shaft_towards(Direction::West));
        assert!(!side_left.has_shaft_towards(Direction::East));
    }
}
