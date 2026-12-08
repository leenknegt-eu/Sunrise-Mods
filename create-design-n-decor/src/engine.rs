//! Pure Rust rules for Create: Design n' Decor (no game types, unit-tested directly).

pub const BOLT_ROTATIONS: [&str; 8] = ["0", "45", "90", "135", "180", "225", "270", "315"];
pub const BEAM_TYPES: [&str; 3] = ["top", "bottom", "both"];
pub const FRONTLIGHT_ADDITIVES: [&str; 3] = ["empty", "grate", "top"];
pub const FACING_6: [&str; 6] = ["north", "east", "south", "west", "up", "down"];
pub const LEVER_FACES: [&str; 3] = ["floor", "wall", "ceiling"];
pub const CATWALK_LAYERS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

/// Maximum blocks spanned by a single belt connection (`BeltConnectorItem`).
pub const MAX_BELT_LENGTH: i32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis3 {
    X,
    Y,
    Z,
}

impl Axis3 {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "x" => Some(Axis3::X),
            "y" => Some(Axis3::Y),
            "z" => Some(Axis3::Z),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            Axis3::X => "x",
            Axis3::Y => "y",
            Axis3::Z => "z",
        }
    }

    pub fn choose(self, v: [i32; 3]) -> i32 {
        match self {
            Axis3::X => v[0],
            Axis3::Y => v[1],
            Axis3::Z => v[2],
        }
    }
}

pub fn cycle_next<'a>(values: &[&'a str], cur: &str) -> &'a str {
    let i = values.iter().position(|&v| v == cur).unwrap_or(0);
    values[(i + 1) % values.len()]
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn opposite_dir(d: &str) -> &'static str {
    match d {
        "north" => "south",
        "south" => "north",
        "west" => "east",
        "east" => "west",
        "up" => "down",
        _ => "up",
    }
}

pub fn horizontal_from_yaw(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize]
}

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

pub fn cycle_axis_xz(axis: &str) -> &'static str {
    if axis == "x" { "z" } else { "x" }
}

pub fn toggle_bool_str(cur: &str) -> &'static str {
    if cur == "true" { "false" } else { "true" }
}

/// The vanilla dye colours (`DyedContainerBlock.useItemOn` takes any `DyeItem`).
const DYES: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
    "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// What a click does to a storage container (`DyedContainerBlock.useItemOn`): a dye colours it,
/// sandpaper, a water bucket or a wet sponge strips the colour. Nothing is used up. `None` when
/// the item does nothing or the container already is that.
pub fn recolor_container(block_id: &str, held: &str) -> Option<String> {
    if !block_id.starts_with("dndecor:") || !block_id.ends_with("container") {
        return None;
    }
    let target = if let Some(color) = held
        .strip_prefix("minecraft:")
        .and_then(|h| h.strip_suffix("_dye"))
        .filter(|c| DYES.contains(c))
    {
        format!("dndecor:{color}_container")
    } else if matches!(
        held,
        "create:sand_paper" | "minecraft:water_bucket" | "minecraft:wet_sponge"
    ) {
        "dndecor:container".to_owned()
    } else {
        return None;
    };
    (target != block_id).then_some(target)
}

/// Compute wrench property update on any Design n' Decor block.
pub fn wrench_dndecor<'a>(
    block_id: &str,
    sneaking: bool,
    get_prop: impl Fn(&str) -> Option<&'a str>,
) -> Option<(&'static str, &'static str)> {
    let path = block_id.strip_prefix("dndecor:")?;
    if path.ends_with("_bolt") {
        if sneaking {
            let cur = get_prop("facing").unwrap_or("north");
            return Some(("facing", cycle_next(&FACING_6, cur)));
        }
        let cur = get_prop("rotation").unwrap_or("0");
        return Some(("rotation", cycle_next(&BOLT_ROTATIONS, cur)));
    }
    // Boilers and their structure blocks are wrenched by `boiler.rs`: they grow and shrink, with
    // structure blocks around them, and never turn.
    if path.ends_with("_boiler") || path == "boiler_structure" {
        return None;
    }
    if path.ends_with("_lamp") {
        let lit = get_prop("lit").unwrap_or("true");
        return Some(("lit", toggle_bool_str(lit)));
    }
    if path.ends_with("_frontlight") {
        if sneaking {
            let cur = get_prop("additive").unwrap_or("empty");
            return Some(("additive", cycle_next(&FRONTLIGHT_ADDITIVES, cur)));
        }
        let cur = get_prop("facing").unwrap_or("north");
        return Some(("facing", cycle_next(&FACING_6, cur)));
    }
    if path.ends_with("_catwalk") {
        let layer = get_prop("layer").unwrap_or("1");
        return Some(("layer", cycle_next(&CATWALK_LAYERS, layer)));
    }
    if path == "container" || path.ends_with("_container") {
        if sneaking {
            let l = get_prop("large").unwrap_or("false");
            return Some(("large", toggle_bool_str(l)));
        }
        let axis = get_prop("axis").unwrap_or("x");
        return Some(("axis", cycle_axis_xz(axis)));
    }
    if path == "beam" {
        if sneaking {
            let cur = get_prop("beam").unwrap_or("top");
            return Some(("beam", cycle_next(&BEAM_TYPES, cur)));
        }
        let axis = get_prop("axis").unwrap_or("x");
        return Some(("axis", cycle_axis_xz(axis)));
    }
    if path == "metal_support" {
        if sneaking {
            let cur = get_prop("top").unwrap_or("false");
            return Some(("top", toggle_bool_str(cur)));
        }
        let axis = get_prop("axis").unwrap_or("x");
        return Some(("axis", cycle_axis_xz(axis)));
    }
    if path == "diagonal_girder" {
        if sneaking {
            let cur = get_prop("facing_up").unwrap_or("false");
            return Some(("facing_up", toggle_bool_str(cur)));
        }
        let cur = get_prop("facing").unwrap_or("north");
        return Some(("facing", cycle_next(&FACING_6, cur)));
    }
    if path == "stepped_lever" || path == "breaker_switch" {
        if sneaking {
            let cur = get_prop("face").unwrap_or("wall");
            return Some(("face", cycle_next(&LEVER_FACES, cur)));
        }
        let cur = get_prop("facing").unwrap_or("north");
        return Some(("facing", rotate_horizontal(cur)));
    }
    if path == "text_plate" {
        if sneaking {
            let cur = get_prop("extended").unwrap_or("false");
            return Some(("extended", toggle_bool_str(cur)));
        }
        let cur = get_prop("facing").unwrap_or("north");
        return Some(("facing", rotate_horizontal(cur)));
    }
    if path == "belt" {
        if sneaking {
            let cur = get_prop("facing").unwrap_or("north");
            return Some(("facing", rotate_horizontal(cur)));
        }
        let cur = get_prop("casing").unwrap_or("false");
        return Some(("casing", toggle_bool_str(cur)));
    }
    if let Some(facing) = get_prop("facing") {
        if matches!(facing, "north" | "south" | "east" | "west") {
            return Some(("facing", rotate_horizontal(facing)));
        }
        return Some(("facing", cycle_next(&FACING_6, facing)));
    }
    if let Some(axis) = get_prop("axis") {
        if matches!(axis, "x" | "y" | "z") {
            return Some(("axis", cycle_axis(axis)));
        }
    }
    None
}

/// Face-attached placement (`FaceAttachedHorizontalDirectionalBlock`): maps clicked face + player yaw
/// to `(face, facing)` properties.
pub fn face_attached_placement(clicked_face: &str, player_yaw: f32) -> (&'static str, &'static str) {
    match clicked_face {
        "up" => ("floor", horizontal_from_yaw(player_yaw)),
        "down" => ("ceiling", horizontal_from_yaw(player_yaw)),
        "north" => ("wall", "north"),
        "south" => ("wall", "south"),
        "west" => ("wall", "west"),
        _ => ("wall", "east"),
    }
}

/// Connected outward normal of a `face` + `facing` switch (`Floor` -> up, `Ceiling` -> down, `Wall` -> facing).
pub fn switch_connected_dir(face: &str, facing: &str) -> &'static str {
    match face {
        "floor" => "up",
        "ceiling" => "down",
        _ => match facing {
            "north" => "north",
            "south" => "south",
            "west" => "west",
            _ => "east",
        },
    }
}

/// Direction offset vector `[dx, dy, dz]` from name.
pub fn dir_offset(dir: &str) -> [i32; 3] {
    match dir {
        "down" => [0, -1, 0],
        "up" => [0, 1, 0],
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

/// Signal emitted by `stepped_lever` or `breaker_switch` toward `query_side` (reader -> block).
/// Weak signal radiates on all sides; direct signal radiates only toward `connected_dir`.
pub fn switch_signal(
    power: i32,
    face: &str,
    facing: &str,
    query_side: &str,
    direct: bool,
) -> i32 {
    let power = power.clamp(0, 15);
    if direct && switch_connected_dir(face, facing) != query_side {
        return 0;
    }
    power
}

/// Next step of a 0..=15 stepped lever (`back = sneaking`).
pub fn stepped_lever_next(power: i32, sneaking: bool) -> i32 {
    if sneaking {
        (power - 1).clamp(0, 15)
    } else {
        (power + 1).clamp(0, 15)
    }
}

/// Click sound pitch matching Create's `AnalogLeverBlock`.
pub fn stepped_lever_pitch(power: i32) -> f32 {
    0.25 + ((power.clamp(0, 15) as f32 + 5.0) / 15.0) * 0.5
}

/// Rising-edge toggle transition for `*_lamp` and `*_frontlight`:
/// Returns `Some((new_lit, new_powered))` when state needs updating.
pub fn lamp_power_transition(lit: bool, powered: bool, has_signal: bool) -> Option<(bool, bool)> {
    if has_signal == powered {
        return None;
    }
    let next_lit = if has_signal { !lit } else { lit };
    Some((next_lit, has_signal))
}

/// Kinetic rotation axis for a `dndecor:belt` from its `facing` and `slope`.
pub fn belt_rotation_axis(facing: &str, slope: &str) -> Axis3 {
    if slope == "sideways" {
        return Axis3::Y;
    }
    match facing {
        "north" | "south" => Axis3::X,
        _ => Axis3::Z,
    }
}

/// Whether a `dndecor:belt` segment has a pulley shaft (`start`, `end`, `pulley`; not `middle`).
pub fn belt_has_pulley(part: &str) -> bool {
    part != "middle"
}

/// Segment computed for belt placement between two shafts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeltSegmentSpec {
    pub pos: [i32; 3],
    pub facing: &'static str,
    pub slope: &'static str,
    pub part: &'static str,
}

/// Validate and lay out a belt between two aligned shaft positions (`BeltConnectorItem` rules).
/// Returns `None` if the two shafts cannot connect cleanly.
pub fn plan_belt_layout(
    first: [i32; 3],
    second: [i32; 3],
    shaft_axis: impl Fn([i32; 3]) -> Option<Axis3>,
    replaceable: impl Fn([i32; 3]) -> bool,
) -> Option<Vec<BeltSegmentSpec>> {
    if first == second {
        return None;
    }
    let dist_sq: i64 = (0..3)
        .map(|i| i64::from(second[i] - first[i]).pow(2))
        .sum();
    if dist_sq >= i64::from(MAX_BELT_LENGTH) * i64::from(MAX_BELT_LENGTH) {
        return None;
    }
    let axis = shaft_axis(first)?;
    if shaft_axis(second) != Some(axis) {
        return None;
    }
    let diff = [0, 1, 2].map(|i| second[i] - first[i]);
    if axis.choose(diff) != 0 {
        return None;
    }
    let [dx, dy, dz] = diff;
    let sames = usize::from(dx.abs() == dy.abs())
        + usize::from(dy.abs() == dz.abs())
        + usize::from(dz.abs() == dx.abs());
    if sames != 1 {
        return None;
    }
    if axis == Axis3::Y && dx != 0 && dz != 0 {
        return None;
    }

    let step = diff.map(i32::signum);
    let mut cur = [first[0] + step[0], first[1] + step[1], first[2] + step[2]];
    let mut guard = MAX_BELT_LENGTH * 2;
    while cur != second && guard > 0 {
        guard -= 1;
        if shaft_axis(cur) != Some(axis) && !replaceable(cur) {
            return None;
        }
        cur = [cur[0] + step[0], cur[1] + step[1], cur[2] + step[2]];
    }

    let slope = if dy != 0 {
        if dx != 0 || dz != 0 {
            if dy > 0 { "upward" } else { "downward" }
        } else {
            "vertical"
        }
    } else if axis == Axis3::Y {
        "sideways"
    } else {
        "horizontal"
    };

    let facing = if dx == 0 && dz == 0 {
        if dy > 0 { "east" } else { "west" }
    } else if dx > 0 {
        "east"
    } else if dx < 0 {
        "west"
    } else if dz > 0 {
        "south"
    } else {
        "north"
    };

    let mut positions = Vec::new();
    let mut p = first;
    let mut limit = MAX_BELT_LENGTH * 2;
    while limit > 0 {
        limit -= 1;
        positions.push(p);
        if p == second {
            break;
        }
        p = [p[0] + step[0], p[1] + step[1], p[2] + step[2]];
    }
    if *positions.last()? != second {
        return None;
    }

    let n = positions.len();
    let specs = positions
        .into_iter()
        .enumerate()
        .map(|(i, pos)| {
            let part = if i == 0 {
                "start"
            } else if i + 1 == n {
                "end"
            } else if shaft_axis(pos) == Some(axis) {
                "pulley"
            } else {
                "middle"
            };
            BeltSegmentSpec {
                pos,
                facing,
                slope,
                part,
            }
        })
        .collect();
    Some(specs)
}

/// Milling speed decrement per tick (`create_engine::processing::processing_speed`).
pub fn millstone_processing_speed(rpm: f32) -> i32 {
    ((rpm / 16.0).abs() as i32).clamp(1, 512)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MillingOutputSpec {
    pub item: String,
    pub count: u8,
    pub chance: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MillingRecipeSpec {
    pub inputs: Vec<String>,
    pub time: i32,
    pub results: Vec<MillingOutputSpec>,
}

/// Step a millstone's countdown timer for one tick.
/// Returns `true` when the recipe completes on this tick.
pub fn step_millstone_timer(
    timer: &mut i32,
    last_recipe: &mut Option<usize>,
    rpm: f32,
    matched_recipe: Option<usize>,
    recipe_time: i32,
    outputs_full: bool,
) -> bool {
    if rpm == 0.0 || outputs_full {
        return false;
    }
    if *timer > 0 {
        *timer -= millstone_processing_speed(rpm);
        if *timer <= 0 {
            *timer = 0;
            return matched_recipe.is_some();
        }
        return false;
    }
    match matched_recipe {
        None => {
            *last_recipe = None;
            false
        }
        Some(idx) => {
            *last_recipe = Some(idx);
            *timer = recipe_time.max(1);
            false
        }
    }
}

/// Roll chance-based milling outputs deterministically from a 64-bit seed.
pub fn roll_milling_outputs(results: &[MillingOutputSpec], mut seed: u64) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    for r in results {
        let count = if r.chance < 1.0 {
            let mut hits = 0u8;
            for _ in 0..r.count {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let unit = ((seed >> 40) as u32) as f32 / (1u32 << 24) as f32;
                if unit <= r.chance {
                    hits = hits.saturating_add(1);
                }
            }
            hits
        } else {
            r.count
        };
        if count > 0 {
            out.push((r.item.clone(), count));
        }
    }
    out
}

/// `BoilerBlock.BoilerSize`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoilerSize {
    Small,
    Normal,
    Medium,
    Large,
}

impl BoilerSize {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "small" => Some(Self::Small),
            "normal" => Some(Self::Normal),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Normal => "normal",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    /// `BoilerSize.grow`: one step up, the largest stays.
    pub fn grow(self) -> Self {
        match self {
            Self::Small => Self::Normal,
            Self::Normal => Self::Medium,
            Self::Medium | Self::Large => Self::Large,
        }
    }

    /// `BoilerSize.shrink`: one step down, the smallest stays.
    pub fn shrink(self) -> Self {
        match self {
            Self::Small | Self::Normal => Self::Small,
            Self::Medium => Self::Normal,
            Self::Large => Self::Medium,
        }
    }
}

/// The six directions, in `Direction.values()` order.
pub const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

/// The axis a direction lies on.
pub fn dir_axis(dir: &str) -> Axis3 {
    match dir {
        "west" | "east" => Axis3::X,
        "down" | "up" => Axis3::Y,
        _ => Axis3::Z,
    }
}

/// The four directions around a boiler of this axis (everything off `axis`).
pub fn boiler_sides(axis: Axis3) -> impl Iterator<Item = &'static str> {
    DIRECTIONS.into_iter().filter(move |d| dir_axis(d) != axis)
}

/// What stands in a cell next to a boiler, as far as the boiler's rules care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    /// A `dndecor:boiler_structure`, `facing` its master.
    Structure { facing: &'static str, size: BoilerSize },
    /// Not air, but `BlockState.canBeReplaced()`: grass, snow, water. `liquid`: `BlockState.liquid()`.
    Replaceable { liquid: bool },
    /// Any boiler.
    Boiler { size: BoilerSize, axis: Axis3 },
    /// Anything else.
    Solid,
}

/// What `BoilerBlock.checkBlocks` does to one side cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Clear a structure block that has no business there (a boiler of the smallest size has none).
    Remove,
    /// Put a structure block there, `facing` the boiler.
    Place { facing: &'static str, size: BoilerSize },
}

/// `BoilerBlock.checkBlocks`: a boiler of the smallest size stands alone; the others hold a
/// structure block on each of the four sides, replacing the air there (and water or lava too,
/// for the largest). A structure block of another size or facing is rewritten. Returns the
/// changes by the direction of the cell, in `Direction.values()` order.
pub fn check_blocks(
    size: BoilerSize,
    axis: Axis3,
    cell: impl Fn(&'static str) -> Cell,
) -> Vec<(&'static str, Change)> {
    let mut changes = Vec::new();
    for dir in boiler_sides(axis) {
        let existing = cell(dir);
        if size == BoilerSize::Small {
            if matches!(existing, Cell::Structure { .. }) {
                changes.push((dir, Change::Remove));
            }
            continue;
        }
        let facing = opposite_dir(dir);
        let want = Cell::Structure { facing, size };
        if existing == want {
            continue;
        }
        let place = match existing {
            Cell::Structure { .. } | Cell::Air => true,
            Cell::Replaceable { liquid } => liquid && size == BoilerSize::Large,
            Cell::Boiler { .. } | Cell::Solid => false,
        };
        if place {
            changes.push((dir, Change::Place { facing, size }));
        }
    }
    changes
}

/// `BoilerBlock.hasRequiredLargeSpace`: every side cell is a structure block or can be built over.
pub fn has_required_large_space(axis: Axis3, cell: impl Fn(&'static str) -> Cell) -> bool {
    boiler_sides(axis).all(|dir| {
        matches!(
            cell(dir),
            Cell::Structure { .. } | Cell::Air | Cell::Replaceable { .. }
        )
    })
}

/// `BoilerBlock.canSurvive`: no boiler beside it, and no structure block beside it that belongs
/// to another boiler.
pub fn boiler_survives(axis: Axis3, cell: impl Fn(&'static str) -> Cell) -> bool {
    boiler_sides(axis).all(|dir| match cell(dir) {
        Cell::Boiler { .. } => false,
        Cell::Structure { facing, .. } => opposite_dir(facing) == dir,
        _ => true,
    })
}

/// `BoilerStructureBlock.canSurvive`: the cell it faces is a boiler of its size.
pub fn structure_survives(size: BoilerSize, master: Cell) -> bool {
    size != BoilerSize::Small && matches!(master, Cell::Boiler { size: s, .. } if s == size)
}

/// `BoilerStructureBlock.stillValid` for a direct master: a boiler of its size that does not turn
/// along the direction the structure block faces.
pub fn structure_valid(facing: &str, size: BoilerSize, master: Cell) -> bool {
    matches!(master, Cell::Boiler { size: s, axis } if s == size && axis != dir_axis(facing))
}

/// What the wrench does to a boiler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoilerWrench {
    /// Take the new size.
    Resize(BoilerSize),
    /// Refused.
    Fail,
    /// A smallest boiler wrenched while sneaking comes up as an item, as any wrenchable block does.
    PickUp,
}

/// `BoilerBlock.onWrenched` (grow) and `onSneakWrenched` (shrink). Growing to the largest size
/// needs the room for it; any new size has to pass `canSurvive`.
pub fn wrench_boiler(
    size: BoilerSize,
    axis: Axis3,
    sneaking: bool,
    cell: impl Fn(&'static str) -> Cell,
) -> BoilerWrench {
    if sneaking && size == BoilerSize::Small {
        return BoilerWrench::PickUp;
    }
    let next = if sneaking { size.shrink() } else { size.grow() };
    if next == size {
        return BoilerWrench::Fail;
    }
    if next == BoilerSize::Large && !has_required_large_space(axis, &cell) {
        return BoilerWrench::Fail;
    }
    if !boiler_survives(axis, &cell) {
        return BoilerWrench::Fail;
    }
    BoilerWrench::Resize(next)
}

/// Shape boxes of a boiler along `axis`, in pixels of the block (`BoilerSize.getBoilerShaper`):
/// the shell, which reaches out of the block, and two flanges crossing it. The block data holds
/// them as `shapes`; a test keeps the two the same.
#[cfg(test)]
pub fn boiler_boxes(size: BoilerSize, axis: Axis3) -> [[f64; 6]; 3] {
    // Along z, centered on the block: (shell edge, flange reach, flange half width).
    let (shell, reach, half) = match size {
        BoilerSize::Small => (-0.5, -4.0, 5.0),
        BoilerSize::Normal => (-3.5, -8.0, 6.5),
        BoilerSize::Medium => (-6.0, -12.0, 8.5),
        BoilerSize::Large => (-9.0, -16.0, 10.0),
    };
    let z = |b: [f64; 6]| match axis {
        Axis3::Z => b,
        Axis3::X => [b[2], b[1], b[0], b[5], b[4], b[3]],
        Axis3::Y => [b[0], b[2], b[1], b[3], b[5], b[4]],
    };
    let (lo, hi) = (8.0 - half, 8.0 + half);
    [
        z([shell, shell, 0.0, 16.0 - shell, 16.0 - shell, 16.0]),
        z([reach, lo, 0.0, 16.0 - reach, hi, 16.0]),
        z([lo, reach, 0.0, hi, 16.0 - reach, 16.0]),
    ]
}

/// The box a structure block holds toward its boiler, in blocks: `None` for the smallest size
/// (it is never there), a slab 8 or 12 pixels deep, the whole cell for the largest. Held in the
/// block data as `shapes`; a test keeps the two the same.
#[cfg(test)]
pub fn structure_box(facing: &str, size: BoilerSize) -> Option<[f64; 6]> {
    let depth = match size {
        BoilerSize::Small => return None,
        BoilerSize::Normal => 0.5,
        BoilerSize::Medium => 0.75,
        BoilerSize::Large => 1.0,
    };
    let mut b = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    match facing {
        "down" => b[4] = depth,
        "up" => b[1] = 1.0 - depth,
        "north" => b[5] = depth,
        "south" => b[2] = 1.0 - depth,
        "west" => b[3] = depth,
        _ => b[0] = 1.0 - depth,
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_take_dye_and_lose_it_to_sandpaper_or_water() {
        assert_eq!(
            recolor_container("dndecor:container", "minecraft:red_dye").as_deref(),
            Some("dndecor:red_container")
        );
        assert_eq!(
            recolor_container("dndecor:solid_red_container", "minecraft:red_dye").as_deref(),
            Some("dndecor:red_container")
        );
        assert_eq!(recolor_container("dndecor:red_container", "minecraft:red_dye"), None);
        assert_eq!(
            recolor_container("dndecor:red_container", "create:sand_paper").as_deref(),
            Some("dndecor:container")
        );
        assert_eq!(recolor_container("dndecor:container", "minecraft:water_bucket"), None);
        assert_eq!(recolor_container("dndecor:container", "minecraft:stick"), None);
        assert_eq!(recolor_container("dndecor:red_boiler", "minecraft:blue_dye"), None);
    }

    #[test]
    fn wrenches_bolts_boilers_lamps_and_catwalks() {
        assert_eq!(
            wrench_dndecor("dndecor:andesite_cross_bolt", false, |p| (p == "rotation")
                .then_some("45")),
            Some(("rotation", "90"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:andesite_cross_bolt", true, |p| (p == "facing")
                .then_some("north")),
            Some(("facing", "east"))
        );
        // Boilers are wrenched by `boiler.rs`, not by property cycling.
        assert_eq!(
            wrench_dndecor("dndecor:brass_boiler", true, |p| (p == "size")
                .then_some("normal")),
            None
        );
        assert_eq!(
            wrench_dndecor("dndecor:copper_frontlight", false, |p| (p == "facing")
                .then_some("north")),
            Some(("facing", "east"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:copper_frontlight", true, |p| (p == "additive")
                .then_some("empty")),
            Some(("additive", "grate"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:andesite_lamp", false, |p| (p == "lit")
                .then_some("true")),
            Some(("lit", "false"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:brass_catwalk", false, |p| (p == "layer")
                .then_some("7")),
            Some(("layer", "8"))
        );
    }

    #[test]
    fn wrenches_uncolored_container_beam_support_and_switches() {
        // Regression test: uncolored dndecor:container & beam & metal_support previously failed to
        // toggle x <-> z or got passed invalid axis "y"!
        assert_eq!(
            wrench_dndecor("dndecor:container", false, |p| (p == "axis").then_some("x")),
            Some(("axis", "z"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:container", true, |p| (p == "large").then_some("false")),
            Some(("large", "true"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:beam", false, |p| (p == "axis").then_some("x")),
            Some(("axis", "z"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:beam", true, |p| (p == "beam").then_some("top")),
            Some(("beam", "bottom"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:metal_support", false, |p| (p == "axis").then_some("z")),
            Some(("axis", "x"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:stepped_lever", false, |p| (p == "facing").then_some("north")),
            Some(("facing", "east"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:stepped_lever", true, |p| (p == "face").then_some("wall")),
            Some(("face", "ceiling"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:text_plate", true, |p| (p == "extended").then_some("false")),
            Some(("extended", "true"))
        );
        assert_eq!(
            wrench_dndecor("dndecor:boiler_structure", false, |p| (p == "size").then_some("small")),
            None
        );
    }

    #[test]
    fn stepped_lever_and_lamp_signals_match_rules() {
        assert_eq!(stepped_lever_next(0, false), 1);
        assert_eq!(stepped_lever_next(15, false), 15);
        assert_eq!(stepped_lever_next(15, true), 14);
        assert_eq!(stepped_lever_next(0, true), 0);

        // Weak signal on any face; direct only toward connected wall/floor/ceiling.
        assert_eq!(switch_signal(9, "wall", "north", "east", false), 9);
        assert_eq!(switch_signal(9, "wall", "north", "east", true), 0);
        assert_eq!(switch_signal(9, "wall", "north", "north", true), 9);
        assert_eq!(switch_signal(15, "floor", "south", "up", true), 15);

        // Lamp rising-edge toggle preserves lit across unpower.
        assert_eq!(lamp_power_transition(true, false, true), Some((false, true)));
        assert_eq!(lamp_power_transition(false, true, false), Some((false, false)));
        assert_eq!(lamp_power_transition(false, false, false), None);
    }

    #[test]
    fn plans_belt_layout_and_kinetics() {
        assert_eq!(belt_rotation_axis("north", "horizontal"), Axis3::X);
        assert_eq!(belt_rotation_axis("east", "sideways"), Axis3::Y);
        assert!(!belt_has_pulley("middle"));
        assert!(belt_has_pulley("start"));

        let layout = plan_belt_layout(
            [0, 64, 0],
            [0, 64, 3],
            |p| if matches!(p, [0, 64, 0] | [0, 64, 3]) { Some(Axis3::X) } else { None },
            |p| matches!(p, [0, 64, 1] | [0, 64, 2]),
        )
        .expect("should connect aligned X-axis shafts along Z");
        assert_eq!(layout.len(), 4);
        assert_eq!(layout[0].part, "start");
        assert_eq!(layout[1].part, "middle");
        assert_eq!(layout[2].part, "middle");
        assert_eq!(layout[3].part, "end");
        assert_eq!(layout[0].facing, "south");
        assert_eq!(layout[0].slope, "horizontal");
    }

    #[test]
    fn ticks_millstone_countdown_with_rpm() {
        let mut timer = 0;
        let mut last = None;
        assert!(!step_millstone_timer(&mut timer, &mut last, 64.0, Some(0), 100, false));
        assert_eq!(timer, 100);
        // At 64 RPM, speed = 4/tick -> 25 ticks complete.
        for _ in 0..24 {
            assert!(!step_millstone_timer(&mut timer, &mut last, 64.0, Some(0), 100, false));
        }
        assert!(step_millstone_timer(&mut timer, &mut last, 64.0, Some(0), 100, false));
        assert_eq!(timer, 0);
    }

    fn all(cell: Cell) -> impl Fn(&'static str) -> Cell {
        move |_| cell
    }

    #[test]
    fn boiler_sizes_step_and_stop_at_the_ends() {
        use BoilerSize::*;
        assert_eq!(
            [Small, Normal, Medium, Large].map(BoilerSize::grow),
            [Normal, Medium, Large, Large]
        );
        assert_eq!(
            [Small, Normal, Medium, Large].map(BoilerSize::shrink),
            [Small, Small, Normal, Medium]
        );
        for s in [Small, Normal, Medium, Large] {
            assert_eq!(BoilerSize::parse(s.name()), Some(s));
        }
    }

    #[test]
    fn a_boiler_has_four_sides_off_its_axis() {
        assert_eq!(
            boiler_sides(Axis3::Y).collect::<Vec<_>>(),
            ["north", "south", "west", "east"]
        );
        assert_eq!(
            boiler_sides(Axis3::Z).collect::<Vec<_>>(),
            ["down", "up", "west", "east"]
        );
        assert_eq!(
            boiler_sides(Axis3::X).collect::<Vec<_>>(),
            ["down", "up", "north", "south"]
        );
    }

    #[test]
    fn a_bigger_boiler_fills_its_air_with_structure_blocks_that_face_it() {
        let changes = check_blocks(BoilerSize::Normal, Axis3::Y, all(Cell::Air));
        assert_eq!(changes.len(), 4);
        assert!(changes.contains(&(
            "east",
            Change::Place { facing: "west", size: BoilerSize::Normal }
        )));
        assert!(changes.contains(&(
            "north",
            Change::Place { facing: "south", size: BoilerSize::Normal }
        )));
    }

    #[test]
    fn structure_blocks_are_kept_rewritten_or_cleared() {
        let correct = |d| Cell::Structure {
            facing: opposite_dir(d),
            size: BoilerSize::Medium,
        };
        assert!(check_blocks(BoilerSize::Medium, Axis3::Z, |d| correct(d)).is_empty());
        // A structure block of the old size is rewritten.
        let old = |d| Cell::Structure {
            facing: opposite_dir(d),
            size: BoilerSize::Normal,
        };
        let changes = check_blocks(BoilerSize::Medium, Axis3::Z, old);
        assert_eq!(changes.len(), 4);
        assert!(changes.iter().all(|(_, c)| matches!(c, Change::Place { size: BoilerSize::Medium, .. })));
        // The smallest size clears them and leaves other blocks alone.
        let changes = check_blocks(BoilerSize::Small, Axis3::Z, old);
        assert_eq!(changes.len(), 4);
        assert!(changes.iter().all(|(_, c)| *c == Change::Remove));
        assert!(check_blocks(BoilerSize::Small, Axis3::Z, all(Cell::Air)).is_empty());
        assert!(check_blocks(BoilerSize::Small, Axis3::Z, all(Cell::Solid)).is_empty());
    }

    #[test]
    fn only_the_largest_boiler_builds_over_liquid() {
        let water = all(Cell::Replaceable { liquid: true });
        let grass = all(Cell::Replaceable { liquid: false });
        assert_eq!(check_blocks(BoilerSize::Large, Axis3::Y, &water).len(), 4);
        assert!(check_blocks(BoilerSize::Medium, Axis3::Y, &water).is_empty());
        // Grass is built over by nothing, though the largest size counts it as room.
        assert!(check_blocks(BoilerSize::Large, Axis3::Y, &grass).is_empty());
        assert!(has_required_large_space(Axis3::Y, &grass));
        assert!(check_blocks(BoilerSize::Large, Axis3::Y, all(Cell::Solid)).is_empty());
        assert!(!has_required_large_space(Axis3::Y, all(Cell::Solid)));
    }

    #[test]
    fn the_largest_size_needs_room_on_every_side() {
        let mixed = |d| match d {
            "east" => Cell::Solid,
            "west" => Cell::Structure { facing: "east", size: BoilerSize::Medium },
            _ => Cell::Air,
        };
        assert!(!has_required_large_space(Axis3::Y, mixed));
        assert!(has_required_large_space(
            Axis3::Y,
            |d| if d == "east" { Cell::Air } else { mixed(d) }
        ));
        // Only the sides count: solid ground below and above is fine.
        let ends = |d| match d {
            "up" | "down" => Cell::Solid,
            _ => Cell::Air,
        };
        assert!(has_required_large_space(Axis3::Y, ends));
        assert!(!has_required_large_space(Axis3::X, ends));
    }

    #[test]
    fn boilers_do_not_stand_side_by_side_or_beside_a_foreign_structure() {
        let boiler = Cell::Boiler { size: BoilerSize::Small, axis: Axis3::Y };
        assert!(boiler_survives(Axis3::Y, all(Cell::Air)));
        assert!(!boiler_survives(Axis3::Y, |d| if d == "east" { boiler } else { Cell::Air }));
        // End to end, along the axis, is fine.
        assert!(boiler_survives(Axis3::Y, |d| if d == "up" { boiler } else { Cell::Air }));
        let own = |d| Cell::Structure { facing: opposite_dir(d), size: BoilerSize::Normal };
        assert!(boiler_survives(Axis3::Y, own));
        let foreign = |d| match d {
            "east" => Cell::Structure { facing: "north", size: BoilerSize::Normal },
            _ => Cell::Air,
        };
        assert!(!boiler_survives(Axis3::Y, foreign));
    }

    #[test]
    fn a_structure_block_lives_by_a_boiler_of_its_size() {
        let boiler = |size, axis| Cell::Boiler { size, axis };
        assert!(structure_survives(BoilerSize::Normal, boiler(BoilerSize::Normal, Axis3::Y)));
        assert!(!structure_survives(BoilerSize::Normal, boiler(BoilerSize::Large, Axis3::Y)));
        assert!(!structure_survives(BoilerSize::Small, boiler(BoilerSize::Small, Axis3::Y)));
        assert!(!structure_survives(BoilerSize::Normal, Cell::Air));
        // Valid: the boiler must not turn along the direction the block faces.
        assert!(structure_valid("west", BoilerSize::Normal, boiler(BoilerSize::Normal, Axis3::Y)));
        assert!(!structure_valid("west", BoilerSize::Normal, boiler(BoilerSize::Normal, Axis3::X)));
        assert!(!structure_valid("west", BoilerSize::Medium, boiler(BoilerSize::Normal, Axis3::Y)));
        assert!(!structure_valid("west", BoilerSize::Normal, Cell::Solid));
    }

    #[test]
    fn the_wrench_grows_and_shrinks_a_boiler() {
        use BoilerSize::*;
        let air = all(Cell::Air);
        assert_eq!(wrench_boiler(Small, Axis3::Y, false, &air), BoilerWrench::Resize(Normal));
        assert_eq!(wrench_boiler(Normal, Axis3::Y, false, &air), BoilerWrench::Resize(Medium));
        assert_eq!(wrench_boiler(Medium, Axis3::Y, false, &air), BoilerWrench::Resize(Large));
        assert_eq!(wrench_boiler(Large, Axis3::Y, false, &air), BoilerWrench::Fail);
        assert_eq!(wrench_boiler(Large, Axis3::Y, true, &air), BoilerWrench::Resize(Medium));
        assert_eq!(wrench_boiler(Normal, Axis3::Y, true, &air), BoilerWrench::Resize(Small));
        assert_eq!(wrench_boiler(Small, Axis3::Y, true, &air), BoilerWrench::PickUp);
    }

    #[test]
    fn the_wrench_refuses_a_boiler_without_room() {
        use BoilerSize::*;
        let solid = all(Cell::Solid);
        // No room to grow to the largest, but growing short of it only needs the survive rule.
        assert_eq!(wrench_boiler(Medium, Axis3::Y, false, &solid), BoilerWrench::Fail);
        assert_eq!(wrench_boiler(Normal, Axis3::Y, false, &solid), BoilerWrench::Resize(Medium));
        let neighbour = |d| {
            if d == "east" {
                Cell::Boiler { size: Small, axis: Axis3::Y }
            } else {
                Cell::Air
            }
        };
        assert_eq!(wrench_boiler(Small, Axis3::Y, false, neighbour), BoilerWrench::Fail);
        assert_eq!(wrench_boiler(Normal, Axis3::Y, true, neighbour), BoilerWrench::Fail);
    }

    #[test]
    fn boiler_shapes_match_upstream() {
        // A normal boiler along z: a 23 pixel shell and two flanges 32 and 13 pixels across.
        assert_eq!(
            boiler_boxes(BoilerSize::Normal, Axis3::Z),
            [
                [-3.5, -3.5, 0.0, 19.5, 19.5, 16.0],
                [-8.0, 1.5, 0.0, 24.0, 14.5, 16.0],
                [1.5, -8.0, 0.0, 14.5, 24.0, 16.0],
            ]
        );
        // The largest reaches a full block past each side.
        assert_eq!(
            boiler_boxes(BoilerSize::Large, Axis3::Z)[1],
            [-16.0, -2.0, 0.0, 32.0, 18.0, 16.0]
        );
        // Turned onto another axis the length runs along it.
        assert_eq!(
            boiler_boxes(BoilerSize::Small, Axis3::X)[0],
            [0.0, -0.5, -0.5, 16.0, 16.5, 16.5]
        );
        assert_eq!(
            boiler_boxes(BoilerSize::Small, Axis3::Y)[0],
            [-0.5, 0.0, -0.5, 16.5, 16.0, 16.5]
        );
    }

    #[test]
    fn a_structure_block_holds_a_slab_toward_its_boiler() {
        assert_eq!(structure_box("west", BoilerSize::Small), None);
        assert_eq!(
            structure_box("west", BoilerSize::Normal),
            Some([0.0, 0.0, 0.0, 0.5, 1.0, 1.0])
        );
        assert_eq!(
            structure_box("east", BoilerSize::Medium),
            Some([0.25, 0.0, 0.0, 1.0, 1.0, 1.0])
        );
        assert_eq!(
            structure_box("down", BoilerSize::Normal),
            Some([0.0, 0.0, 0.0, 1.0, 0.5, 1.0])
        );
        assert_eq!(
            structure_box("up", BoilerSize::Medium),
            Some([0.0, 0.25, 0.0, 1.0, 1.0, 1.0])
        );
        assert_eq!(
            structure_box("north", BoilerSize::Large),
            Some([0.0, 0.0, 0.0, 1.0, 1.0, 1.0])
        );
        assert_eq!(
            structure_box("south", BoilerSize::Normal),
            Some([0.0, 0.0, 0.5, 1.0, 1.0, 1.0])
        );
    }
}
