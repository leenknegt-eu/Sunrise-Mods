//! Pure Rust rules for Create: Interiors (no game types, unit-tested directly).

pub const DYE_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// Seat variant determining entity type & rider offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatKind {
    /// Tall chair (`BigChairBlock`): `*_chair`, `kelp_chair`.
    BigChair,
    /// Low floor chair / seat (`FloorChairBlock` / `kelp_seat`).
    FloorSeat,
}

impl SeatKind {
    pub fn entity_type(self) -> &'static str {
        match self {
            Self::BigChair => "interiors:big_seat",
            Self::FloorSeat => "interiors:seat",
        }
    }

    pub fn spawn_y_offset(self) -> f64 {
        match self {
            Self::BigChair => 0.3125,
            Self::FloorSeat => 0.0,
        }
    }
}

/// Classify a block ID as a sittable Interiors furniture block.
pub fn seat_kind(block_id: &str) -> Option<SeatKind> {
    let path = block_id.strip_prefix("interiors:")?;
    if path.ends_with("_floor_chair") || path == "kelp_seat" {
        Some(SeatKind::FloorSeat)
    } else if path.ends_with("_chair") {
        Some(SeatKind::BigChair)
    } else {
        None
    }
}

/// Whether `block_id` is a bouncy cushion block.
pub fn is_cushion(block_id: &str) -> bool {
    block_id
        .strip_prefix("interiors:")
        .is_some_and(|p| p.ends_with("_cushion"))
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

/// `ChairBlock.toggleLeft`: the armrest on the sitter's left goes or comes back. `armrests` names
/// the armrests a chair keeps (`both`, `left`, `right`, `none`).
pub fn toggle_left(armrests: &str) -> &'static str {
    match armrests {
        "both" => "right",
        "none" => "left",
        "left" => "none",
        _ => "both",
    }
}

/// `ChairBlock.toggleRight`: the armrest on the sitter's right goes or comes back.
pub fn toggle_right(armrests: &str) -> &'static str {
    match armrests {
        "both" => "left",
        "none" => "right",
        "left" => "both",
        _ => "none",
    }
}

/// Whether a wrench click is on the sitter's left of a chair facing `facing` (`ChairBlock.onWrenched`).
/// `off` is the block's centre minus the click point; a click exactly on the middle line counts as
/// the right, as upstream.
pub fn clicked_left(facing: &str, off: [f64; 3]) -> bool {
    match facing {
        "north" => off[0] > 0.0,
        "south" => off[0] < 0.0,
        "west" => off[2] < 0.0,
        "east" => off[2] > 0.0,
        _ => false,
    }
}

/// What a wrench changes on an Interiors block, as `(property, value)`.
///
/// - Chairs and floor chairs (`armrests`, `cropped_back`): a sneaking click toggles `cropped_back`
///   (`ChairBlock.onSneakWrenched`); any other click toggles the armrest on the clicked side
///   (`ChairBlock.onWrenched`).
/// - Blocks with only `facing` (`kelp_seat`, `wall_mounted_table`): a click on the top or bottom
///   turns them a quarter. A sneaking click does nothing (`DirectionalSeatBlock` passes).
pub fn wrench_chair<'a>(
    sneaking: bool,
    hit_face: [i32; 3],
    off: [f64; 3],
    get_prop: impl Fn(&str) -> Option<&'a str>,
) -> Option<(&'static str, String)> {
    if let (Some(armrests), Some(cropped), Some(facing)) = (
        get_prop("armrests"),
        get_prop("cropped_back"),
        get_prop("facing"),
    ) {
        if sneaking {
            let toggled = if cropped == "true" { "false" } else { "true" };
            return Some(("cropped_back", toggled.to_owned()));
        }
        let next = if clicked_left(facing, off) {
            toggle_left(armrests)
        } else {
            toggle_right(armrests)
        };
        return Some(("armrests", next.to_owned()));
    }
    if sneaking || hit_face[1] == 0 {
        return None;
    }
    get_prop("facing").map(|f| ("facing", rotate_horizontal(f).to_owned()))
}

/// Whether an entity of `kind` may sit on a seat (`SeatBlock.canBePickedUp`).
pub fn can_mob_sit(kind: &str) -> bool {
    !matches!(kind, "minecraft:shulker" | "minecraft:player")
}

/// Custom per-mob Y offset matching Create's `SeatEntity.getCustomEntitySeatOffset`.
pub fn custom_seat_offset(kind: &str) -> f64 {
    let k = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match k {
        "parrot" | "cat" => f64::from(1.0f32 / 12.0),
        "skeleton" | "spider" | "cave_spider" | "cod" => f64::from(1.0f32 / 8.0),
        "wolf" | "tropical_fish" | "pufferfish" => f64::from(1.0f32 / 16.0),
        "frog" => f64::from(1.5f32 / 16.0),
        "salmon" => f64::from(1.0f32 / 24.0),
        _ => 0.0,
    }
}

pub fn seat_anchor(pos: [i32; 3], kind: SeatKind, entity_kind: &str) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + kind.spawn_y_offset() + custom_seat_offset(entity_kind),
        f64::from(pos[2]) + 0.5,
    ]
}

pub fn dismount_at(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 1.0,
        f64::from(pos[2]) + 0.5,
    ]
}

/// `SeatBlock.updateEntityAfterFallOn`: whether a mob landing/walking on `pos` should sit.
pub fn should_mob_sit_on_block(
    pos: [i32; 3],
    entity_kind: &str,
    feet: [f64; 3],
    on_ground: bool,
    riding: bool,
    occupied: bool,
) -> bool {
    on_ground
        && !riding
        && !occupied
        && can_mob_sit(entity_kind)
        && feet.map(|v| v.floor() as i32) == pos
}

/// Recolor an `interiors:<color>_{chair,floor_chair}` block with a vanilla dye item
/// (`SeatBlock.useItemOn`: the dye is not used up, and cushions, plain blocks, take none).
pub fn recolor_furniture(block_id: &str, dye_item_id: &str) -> Option<String> {
    let new_color = dye_item_id
        .strip_prefix("minecraft:")?
        .strip_suffix("_dye")?;
    if !DYE_COLORS.contains(&new_color) {
        return None;
    }
    let path = block_id.strip_prefix("interiors:")?;
    let mut best: Option<(&str, &str)> = None;
    for &c in &DYE_COLORS {
        if let Some(rest) = path.strip_prefix(c).and_then(|r| r.strip_prefix('_')) {
            if matches!(rest, "chair" | "floor_chair")
                && best.is_none_or(|(b, _)| c.len() > b.len())
            {
                best = Some((c, rest));
            }
        }
    }
    let (old_color, suffix) = best?;
    if old_color == new_color {
        return None;
    }
    Some(format!("interiors:{new_color}_{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recolors_chairs_but_not_cushions() {
        assert_eq!(
            recolor_furniture("interiors:light_blue_floor_chair", "minecraft:red_dye"),
            Some("interiors:red_floor_chair".to_owned())
        );
        assert_eq!(
            recolor_furniture("interiors:red_chair", "minecraft:red_dye"),
            None
        );
        assert_eq!(
            recolor_furniture("interiors:red_cushion", "minecraft:blue_dye"),
            None
        );
        assert_eq!(
            recolor_furniture("interiors:kelp_chair", "minecraft:blue_dye"),
            None
        );
    }

    #[test]
    fn classifies_seats_and_cushions() {
        assert_eq!(seat_kind("interiors:red_chair"), Some(SeatKind::BigChair));
        assert_eq!(seat_kind("interiors:kelp_chair"), Some(SeatKind::BigChair));
        assert_eq!(
            seat_kind("interiors:blue_floor_chair"),
            Some(SeatKind::FloorSeat)
        );
        assert_eq!(seat_kind("interiors:kelp_seat"), Some(SeatKind::FloorSeat));
        assert_eq!(seat_kind("interiors:red_cushion"), None);
        assert!(is_cushion("interiors:red_cushion"));
        assert!(!is_cushion("interiors:red_chair"));
    }

    #[test]
    fn toggles_the_armrest_on_the_clicked_side() {
        assert_eq!(toggle_left("both"), "right");
        assert_eq!(toggle_left("right"), "both");
        assert_eq!(toggle_left("none"), "left");
        assert_eq!(toggle_left("left"), "none");
        assert_eq!(toggle_right("both"), "left");
        assert_eq!(toggle_right("left"), "both");
        assert_eq!(toggle_right("none"), "right");
        assert_eq!(toggle_right("right"), "none");
        // Facing north, the sitter's left is west: the block's centre is east of a west click.
        assert!(clicked_left("north", [0.4, 0.0, 0.0]));
        assert!(!clicked_left("north", [-0.4, 0.0, 0.0]));
        assert!(clicked_left("south", [-0.4, 0.0, 0.0]));
        assert!(clicked_left("west", [0.0, 0.0, -0.4]));
        assert!(clicked_left("east", [0.0, 0.0, 0.4]));
    }

    #[test]
    fn wrenches_armrests_backrest_and_facing() {
        let chair = |p: &str| match p {
            "armrests" => Some("both"),
            "cropped_back" => Some("false"),
            "facing" => Some("north"),
            _ => None,
        };
        // West click on a chair facing north: the left armrest goes.
        assert_eq!(
            wrench_chair(false, [-1, 0, 0], [0.4, 0.0, 0.0], chair),
            Some(("armrests", "right".to_owned()))
        );
        // East click: the right one.
        assert_eq!(
            wrench_chair(false, [1, 0, 0], [-0.4, 0.0, 0.0], chair),
            Some(("armrests", "left".to_owned()))
        );
        // Sneaking toggles the backrest, anywhere.
        assert_eq!(
            wrench_chair(true, [0, 1, 0], [0.0; 3], chair),
            Some(("cropped_back", "true".to_owned()))
        );
        // Blocks with only a facing turn on a top click and ignore sneaking.
        let seat = |p: &str| (p == "facing").then_some("west");
        assert_eq!(
            wrench_chair(false, [0, 1, 0], [0.0; 3], seat),
            Some(("facing", "north".to_owned()))
        );
        assert_eq!(wrench_chair(false, [1, 0, 0], [0.0; 3], seat), None);
        assert_eq!(wrench_chair(true, [0, 1, 0], [0.0; 3], seat), None);
    }

    #[test]
    fn checks_mob_sitting_eligibility() {
        assert!(should_mob_sit_on_block(
            [1, 64, 2],
            "minecraft:wolf",
            [1.5, 64.3125, 2.5],
            true,
            false,
            false
        ));
        assert!(!should_mob_sit_on_block(
            [1, 64, 2],
            "minecraft:shulker",
            [1.5, 64.3125, 2.5],
            true,
            false,
            false
        ));
        assert!(!should_mob_sit_on_block(
            [1, 64, 2],
            "minecraft:player",
            [1.5, 64.3125, 2.5],
            true,
            false,
            false
        ));
        assert!(!should_mob_sit_on_block(
            [1, 64, 2],
            "minecraft:cat",
            [1.5, 64.3125, 2.5],
            true,
            false,
            true
        ));
    }
}
