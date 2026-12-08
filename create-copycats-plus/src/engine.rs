//! Pure Rust rules for Create: Copycats+ (no game types, unit-tested directly).

use mod_api::{Compound, Tag};
use std::collections::{BTreeMap, HashMap};

/// Default part key for single-material copycat blocks and legacy single-material saves.
pub const DEFAULT_PART: &str = "default";
/// Legacy single-material NBT key.
pub const MATERIAL_TAG: &str = "Material";
/// Multi-part per-slot material map NBT key (`Compound` of `part_key -> state_str`).
pub const MATERIALS_TAG: &str = "Materials";
/// Bitmask NBT key for active octants of `copycats:copycat_byte`.
pub const BYTES_TAG: &str = "Bytes";

/// Face part keys for `copycats:copycat_board` (and `copycat_box` / `copycat_catwalk`).
pub const BOARD_FACES: [&str; 6] = ["up", "down", "north", "south", "west", "east"];
/// Half part keys for `copycats:copycat_slab`.
pub const SLAB_PARTS: [&str; 2] = ["bottom", "top"];
/// Sub-voxel octant part keys for `copycats:copycat_byte`, indexed by `(bx << 2) | (by << 1) | bz`.
pub const BYTE_PART_KEYS: [&str; 8] = [
    "0_0_0", "0_0_1", "0_1_0", "0_1_1", "1_0_0", "1_0_1", "1_1_0", "1_1_1",
];
const DEFAULT_PART_LIST: [&str; 1] = [DEFAULT_PART];

/// All 43 placeable Copycats+ blocks that accept a material disguise.
pub const COPYCAT_BLOCKS: [&str; 43] = [
    "copycats:copycat_beam",
    "copycats:copycat_block",
    "copycats:copycat_board",
    "copycats:copycat_byte",
    "copycats:copycat_byte_panel",
    "copycats:copycat_cogwheel",
    "copycats:copycat_corner_slice",
    "copycats:copycat_door",
    "copycats:copycat_fence",
    "copycats:copycat_fence_gate",
    "copycats:copycat_flat_pane",
    "copycats:copycat_fluid_pipe",
    "copycats:copycat_folding_door",
    "copycats:copycat_ghost_block",
    "copycats:copycat_half_layer",
    "copycats:copycat_half_panel",
    "copycats:copycat_heavy_weighted_pressure_plate",
    "copycats:copycat_iron_door",
    "copycats:copycat_iron_trapdoor",
    "copycats:copycat_ladder",
    "copycats:copycat_large_cogwheel",
    "copycats:copycat_layer",
    "copycats:copycat_light_weighted_pressure_plate",
    "copycats:copycat_pane",
    "copycats:copycat_shaft",
    "copycats:copycat_slab",
    "copycats:copycat_slice",
    "copycats:copycat_sliding_door",
    "copycats:copycat_slope",
    "copycats:copycat_slope_layer",
    "copycats:copycat_stacked_half_layer",
    "copycats:copycat_stairs",
    "copycats:copycat_stone_button",
    "copycats:copycat_stone_pressure_plate",
    "copycats:copycat_trapdoor",
    "copycats:copycat_vertical_half_layer",
    "copycats:copycat_vertical_slice",
    "copycats:copycat_vertical_slope",
    "copycats:copycat_vertical_stairs",
    "copycats:copycat_vertical_step",
    "copycats:copycat_wall",
    "copycats:copycat_wooden_button",
    "copycats:copycat_wooden_pressure_plate",
];

/// Stored material state for a single sub-part of a copycat block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopycatEntry {
    /// Block ID of the consumed item (e.g. `minecraft:oak_log`).
    pub material_id: String,
    /// Full block state string rendered on the client (e.g. `minecraft:oak_log[axis=x]`).
    pub material_state: String,
    pub light_level: u8,
    pub ct_enabled: bool,
}

/// Stored state for a copycat world position across one or more independent sub-parts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CopycatBlockEntry {
    /// Independent per-part materials keyed by part name.
    pub parts: BTreeMap<String, CopycatEntry>,
    /// Bitmask of active sub-voxels for `copycat_byte` (`0` when unset/unused).
    pub byte_mask: u8,
}

impl CopycatBlockEntry {
    /// Whether this entry holds neither materials nor extra byte sub-voxels.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.byte_mask == 0
    }

    /// Maximum light level across all populated parts.
    pub fn max_light(&self) -> u8 {
        self.parts.values().map(|e| e.light_level).max().unwrap_or(0)
    }
}

/// Per-dimension copycat material store.
#[derive(Debug, Default)]
pub struct CopycatStore {
    entries: HashMap<(String, [i32; 3]), CopycatBlockEntry>,
}

impl CopycatStore {
    /// Iterate over all stored copycat block positions and their per-part state.
    pub fn iter(&self) -> impl Iterator<Item = (&(String, [i32; 3]), &CopycatBlockEntry)> {
        self.entries.iter()
    }

    /// Apply a material block to an empty sub-part slot. Returns `false` if already filled or invalid.
    pub fn apply_part(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        part: &str,
        material_id: &str,
    ) -> bool {
        self.apply_part_with_state(dim, pos, part, material_id, material_id)
    }

    /// Apply a material block with a specific rendered block state string to a sub-part slot.
    pub fn apply_part_with_state(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        part: &str,
        material_id: &str,
        material_state: &str,
    ) -> bool {
        if !is_valid_material(material_id) {
            return false;
        }
        let block = self.entries.entry((dim.to_owned(), pos)).or_default();
        if block.parts.contains_key(part) {
            return false;
        }
        block.parts.insert(
            part.to_owned(),
            CopycatEntry {
                material_id: material_id.to_owned(),
                material_state: material_state.to_owned(),
                light_level: material_light_level(material_id),
                ct_enabled: true,
            },
        );
        true
    }

    /// Update the rendered state of an existing sub-part (e.g. after `cycleMaterial`).
    pub fn set_part_state(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        part: &str,
        material_state: String,
    ) -> bool {
        let Some(block) = self.entries.get_mut(&(dim.to_owned(), pos)) else {
            return false;
        };
        let Some(entry) = block.parts.get_mut(part) else {
            return false;
        };
        entry.material_state = material_state;
        true
    }

    /// Extract the stored material from a single sub-part slot (wrench).
    pub fn remove_part(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        part: &str,
    ) -> Option<CopycatEntry> {
        let key = (dim.to_owned(), pos);
        let removed = self.entries.get_mut(&key)?.parts.remove(part)?;
        if self.entries.get(&key).is_some_and(CopycatBlockEntry::is_empty) {
            self.entries.remove(&key);
        }
        Some(removed)
    }

    /// Remove and return the entire block entry (used when breaking the block).
    pub fn remove_all(&mut self, dim: &str, pos: [i32; 3]) -> Option<CopycatBlockEntry> {
        self.entries.remove(&(dim.to_owned(), pos))
    }

    /// Toggle connected-textures rendering flag on a specific sub-part slot.
    pub fn toggle_ct_part(&mut self, dim: &str, pos: [i32; 3], part: &str) -> Option<bool> {
        let entry = self
            .entries
            .get_mut(&(dim.to_owned(), pos))?
            .parts
            .get_mut(part)?;
        entry.ct_enabled = !entry.ct_enabled;
        Some(entry.ct_enabled)
    }

    /// Query stored material entry for a specific sub-part.
    pub fn get_part(&self, dim: &str, pos: [i32; 3], part: &str) -> Option<&CopycatEntry> {
        self.entries.get(&(dim.to_owned(), pos))?.parts.get(part)
    }

    /// Query the full block entry at `(dim, pos)`.
    pub fn get_block(&self, dim: &str, pos: [i32; 3]) -> Option<&CopycatBlockEntry> {
        self.entries.get(&(dim.to_owned(), pos))
    }

    /// Get the active sub-voxel bitmask for `copycat_byte`, if stored.
    pub fn byte_mask(&self, dim: &str, pos: [i32; 3]) -> Option<u8> {
        self.entries
            .get(&(dim.to_owned(), pos))
            .map(|e| e.byte_mask)
            .filter(|&m| m != 0)
    }

    /// Set the active sub-voxel bitmask for `copycat_byte`.
    pub fn set_byte_mask(&mut self, dim: &str, pos: [i32; 3], mask: u8) {
        let block = self.entries.entry((dim.to_owned(), pos)).or_default();
        block.byte_mask = mask;
    }

    /// Migrate a legacy `DEFAULT_PART` entry to `target_part` if `target_part` is empty.
    pub fn migrate_legacy_default(&mut self, dim: &str, pos: [i32; 3], target_part: &str) -> bool {
        if target_part == DEFAULT_PART {
            return false;
        }
        let Some(block) = self.entries.get_mut(&(dim.to_owned(), pos)) else {
            return false;
        };
        if block.parts.contains_key(target_part) || !block.parts.contains_key(DEFAULT_PART) {
            return false;
        }
        if let Some(legacy) = block.parts.remove(DEFAULT_PART) {
            block.parts.insert(target_part.to_owned(), legacy);
            return true;
        }
        false
    }

    /// Apply a material block to `DEFAULT_PART`. Returns `false` if already filled or invalid.
    pub fn apply(&mut self, dim: &str, pos: [i32; 3], material_id: &str) -> bool {
        self.apply_part(dim, pos, DEFAULT_PART, material_id)
    }

    /// Apply a material block with state to `DEFAULT_PART`.
    pub fn apply_with_state(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        material_id: &str,
        material_state: &str,
    ) -> bool {
        self.apply_part_with_state(dim, pos, DEFAULT_PART, material_id, material_state)
    }

    /// Extract the stored material from `DEFAULT_PART`.
    pub fn remove(&mut self, dim: &str, pos: [i32; 3]) -> Option<CopycatEntry> {
        self.remove_part(dim, pos, DEFAULT_PART)
    }

    /// Toggle connected-textures rendering flag on `DEFAULT_PART`.
    pub fn toggle_ct(&mut self, dim: &str, pos: [i32; 3]) -> Option<bool> {
        self.toggle_ct_part(dim, pos, DEFAULT_PART)
    }

    /// Query aggregate emitted light level (maximum across all populated parts, 0 when empty).
    pub fn light_at(&self, dim: &str, pos: [i32; 3]) -> u8 {
        self.entries
            .get(&(dim.to_owned(), pos))
            .map_or(0, CopycatBlockEntry::max_light)
    }

    /// Clear all stored entries (called on server stop).
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Convert a block face normal into its lowercase property/part name.
pub fn face_name(normal: [i32; 3]) -> Option<&'static str> {
    match normal {
        [0, 1, 0] => Some("up"),
        [0, -1, 0] => Some("down"),
        [0, 0, -1] => Some("north"),
        [0, 0, 1] => Some("south"),
        [-1, 0, 0] => Some("west"),
        [1, 0, 0] => Some("east"),
        _ => None,
    }
}

/// Convert a block face normal into the opposite face name.
pub fn opposite_face_name(normal: [i32; 3]) -> Option<&'static str> {
    face_name([-normal[0], -normal[1], -normal[2]])
}

/// Bounding box `[min_x, min_y, min_z, max_x, max_y, max_z]` for a `copycat_slab` part.
pub fn slab_part_box(part: &str) -> Option<[f64; 6]> {
    match part {
        "bottom" => Some([0.0, 0.0, 0.0, 1.0, 0.5, 1.0]),
        "top" => Some([0.0, 0.5, 0.0, 1.0, 1.0, 1.0]),
        _ => None,
    }
}

/// Active part keys for a `copycat_slab` given its `type` property (`"bottom"`, `"top"`, `"double"`).
pub fn slab_active_parts(slab_type: &str) -> &'static [&'static str] {
    match slab_type {
        "top" => &SLAB_PARTS[1..2],
        "double" => &SLAB_PARTS,
        _ => &SLAB_PARTS[0..1],
    }
}

/// Resolve which slab part (`"bottom"` or `"top"`) a click targets.
pub fn resolve_slab_part(slab_type: &str, local_hit: [f64; 3], face: [i32; 3]) -> &'static str {
    match slab_type {
        "bottom" => "bottom",
        "top" => "top",
        "double" => {
            let py = local_hit[1] - 1e-4 * f64::from(face[1]);
            if py >= 0.5 { "top" } else { "bottom" }
        }
        _ => "bottom",
    }
}

/// Bounding box `[min_x, min_y, min_z, max_x, max_y, max_z]` for a `copycat_board` face.
pub fn board_face_box(face: &str) -> Option<[f64; 6]> {
    match face {
        "up" => Some([0.0, 0.9375, 0.0, 1.0, 1.0, 1.0]),
        "down" => Some([0.0, 0.0, 0.0, 1.0, 0.0625, 1.0]),
        "north" => Some([0.0, 0.0, 0.0, 1.0, 1.0, 0.0625]),
        "south" => Some([0.0, 0.0, 0.9375, 1.0, 1.0, 1.0]),
        "west" => Some([0.0, 0.0, 0.0, 0.0625, 1.0, 1.0]),
        "east" => Some([0.9375, 0.0, 0.0, 1.0, 1.0, 1.0]),
        _ => None,
    }
}

/// Resolve which enabled `copycat_board` face a click targets.
pub fn resolve_board_part(
    enabled_faces: &[&str],
    local_hit: [f64; 3],
    face: [i32; 3],
) -> Option<&'static str> {
    if enabled_faces.is_empty() {
        return None;
    }
    let p = step_inward(local_hit, face, 1e-4);
    let containing: Vec<&'static str> = BOARD_FACES
        .iter()
        .copied()
        .filter(|name| enabled_faces.contains(name))
        .filter(|name| board_face_box(name).is_some_and(|b| box_contains(b, p, 1e-5)))
        .collect();

    if !containing.is_empty() {
        if let Some(hit_face) = face_name(face)
            && containing.contains(&hit_face)
        {
            return Some(hit_face);
        }
        if let Some(opp_face) = opposite_face_name(face)
            && containing.contains(&opp_face)
        {
            return Some(opp_face);
        }
        return Some(containing[0]);
    }

    // Fallback to the closest enabled face box if floating-point rounding put `p` outside.
    BOARD_FACES
        .iter()
        .copied()
        .filter(|name| enabled_faces.contains(name))
        .min_by(|a, b| {
            let da = box_dist_sq(board_face_box(a).unwrap(), p);
            let db = box_dist_sq(board_face_box(b).unwrap(), p);
            da.total_cmp(&db)
        })
}

/// Octant index `0..8` from binary sub-voxel coordinates `bx, by, bz in {0, 1}`.
pub const fn byte_octant_index(bx: u8, by: u8, bz: u8) -> u8 {
    ((bx & 1) << 2) | ((by & 1) << 1) | (bz & 1)
}

/// Binary sub-voxel coordinates `[bx, by, bz]` from octant index `0..8`.
pub const fn byte_octant_coords(idx: u8) -> [u8; 3] {
    [(idx >> 2) & 1, (idx >> 1) & 1, idx & 1]
}

/// Canonical part key for octant index `0..8`.
pub fn byte_octant_key(idx: u8) -> &'static str {
    BYTE_PART_KEYS.get(usize::from(idx)).copied().unwrap_or("0_0_0")
}

/// Bounding box `[min_x, min_y, min_z, max_x, max_y, max_z]` for octant index `0..8`.
pub fn byte_octant_box(idx: u8) -> [f64; 6] {
    let [bx, by, bz] = byte_octant_coords(idx);
    let x0 = f64::from(bx) * 0.5;
    let y0 = f64::from(by) * 0.5;
    let z0 = f64::from(bz) * 0.5;
    [x0, y0, z0, x0 + 0.5, y0 + 0.5, z0 + 0.5]
}

/// Build the list of active bounding boxes for `copycat_byte` given its `bytes_mask`.
pub fn byte_shapes_for_mask(mask: u8) -> Vec<[f64; 6]> {
    let effective = if mask == 0 { 1 } else { mask };
    (0..8u8)
        .filter(|&idx| (effective & (1 << idx)) != 0)
        .map(byte_octant_box)
        .collect()
}

/// Resolve which active octant of `copycat_byte` a click targets.
pub fn resolve_byte_part(mask: u8, local_hit: [f64; 3], face: [i32; 3]) -> &'static str {
    let effective = if mask == 0 { 1 } else { mask };
    let p = step_inward(local_hit, face, 1e-4);
    for idx in 0..8u8 {
        if (effective & (1 << idx)) != 0 && box_contains(byte_octant_box(idx), p, 1e-5) {
            return byte_octant_key(idx);
        }
    }
    let best = (0..8u8)
        .filter(|&idx| (effective & (1 << idx)) != 0)
        .min_by(|&a, &b| {
            let da = box_dist_sq(byte_octant_box(a), p);
            let db = box_dist_sq(byte_octant_box(b), p);
            da.total_cmp(&db)
        })
        .unwrap_or(0);
    byte_octant_key(best)
}

/// Resolve a new empty octant `[bx, by, bz]` inside the same block when placing `copycat_byte`
/// against an existing `copycat_byte`. Returns `None` if the click points outside the block or the
/// target octant is already occupied.
pub fn resolve_byte_add_octant(
    mask: u8,
    local_hit: [f64; 3],
    face: [i32; 3],
) -> Option<[u8; 3]> {
    let effective = if mask == 0 { 1 } else { mask };
    let p = [
        local_hit[0] + 1e-3 * f64::from(face[0]),
        local_hit[1] + 1e-3 * f64::from(face[1]),
        local_hit[2] + 1e-3 * f64::from(face[2]),
    ];
    // Must land strictly within [0, 1]^3 along the clicked face axis, and within [0, 1] on others.
    for axis in 0..3 {
        if face[axis] != 0 {
            if p[axis] <= 0.0 || p[axis] >= 1.0 {
                return None;
            }
        } else if p[axis] < -1e-5 || p[axis] > 1.0 + 1e-5 {
            return None;
        }
    }
    let clamped = [
        p[0].clamp(0.0, 0.999_999),
        p[1].clamp(0.0, 0.999_999),
        p[2].clamp(0.0, 0.999_999),
    ];
    let bx = u8::from(clamped[0] >= 0.5);
    let by = u8::from(clamped[1] >= 0.5);
    let bz = u8::from(clamped[2] >= 0.5);
    let idx = byte_octant_index(bx, by, bz);
    if (effective & (1 << idx)) == 0 {
        Some([bx, by, bz])
    } else {
        None
    }
}

/// Canonical list of syncable part keys for a copycat block ID.
pub fn sync_part_keys(block_id: &str) -> &'static [&'static str] {
    match block_id {
        "copycats:copycat_slab" => &SLAB_PARTS,
        "copycats:copycat_board" => &BOARD_FACES,
        "copycats:copycat_byte" => &BYTE_PART_KEYS,
        _ => &DEFAULT_PART_LIST,
    }
}

/// Read populated per-part materials, optional legacy `"Material"`, and `copycat_byte` mask from BE NBT.
pub fn read_nbt_materials(nbt: &Compound) -> (BTreeMap<String, String>, Option<String>, u8) {
    let mut parts = BTreeMap::new();
    if let Some(Tag::Compound(map)) = nbt.get(&MATERIALS_TAG.into()) {
        for (k, v) in map.iter() {
            if let Tag::String(s) = v {
                let text = s.to_string_lossy();
                if !text.is_empty() {
                    parts.insert(k.to_string_lossy(), text);
                }
            }
        }
    }
    let legacy = match nbt.get(&MATERIAL_TAG.into()) {
        Some(Tag::String(s)) => {
            let text = s.to_string_lossy();
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    };
    let bytes_mask = match nbt.get(&BYTES_TAG.into()) {
        Some(Tag::Int(v)) => (*v).clamp(0, 255) as u8,
        Some(Tag::Byte(v)) => *v as u8,
        _ => 0,
    };
    (parts, legacy, bytes_mask)
}

/// Build the full BE NBT payload for `entry`, writing `""` for unpopulated slots so client merges clear them.
pub fn build_sync_nbt(
    entry: Option<&CopycatBlockEntry>,
    part_keys: &[&str],
    include_bytes: bool,
) -> Compound {
    let mut materials = Compound::new();
    for &key in part_keys {
        let state = entry
            .and_then(|e| e.parts.get(key))
            .map_or("", |p| p.material_state.as_str());
        materials.insert(key.into(), Tag::String(state.into()));
    }
    if let Some(e) = entry {
        for (k, p) in &e.parts {
            if !part_keys.contains(&k.as_str()) {
                materials.insert(k.as_str().into(), Tag::String(p.material_state.as_str().into()));
            }
        }
    }
    let mut out = Compound::from([
        (MATERIALS_TAG.into(), Tag::Compound(materials)),
        (MATERIAL_TAG.into(), Tag::String("".into())),
    ]);
    if include_bytes {
        let mask = entry.map(|e| e.byte_mask).filter(|&m| m != 0).unwrap_or(1);
        out.insert(BYTES_TAG.into(), Tag::Int(i32::from(mask)));
    }
    out
}

/// Extract copycat sync tags (`Materials`, `Material`, `Bytes`) for `block_entity_update_tag`.
pub fn extract_update_tag(nbt: &Compound) -> Option<Compound> {
    let mut tag = Compound::new();
    for key in [MATERIALS_TAG, MATERIAL_TAG, BYTES_TAG] {
        if let Some(val) = nbt.get(&key.into()) {
            tag.insert(key.into(), val.clone());
        }
    }
    (!tag.is_empty()).then_some(tag)
}

/// Compute aggregate emitted light level (0..=15) across all populated material strings.
pub fn aggregate_light<'a>(materials: impl IntoIterator<Item = &'a str>) -> u8 {
    materials
        .into_iter()
        .map(|s| material_light_level(material_id_from_state(s)))
        .max()
        .unwrap_or(0)
}

/// Compute aggregate friction across all populated material strings (`None` if none override default friction).
pub fn aggregate_friction<'a>(materials: impl IntoIterator<Item = &'a str>) -> Option<f32> {
    materials
        .into_iter()
        .filter_map(|s| material_friction(material_id_from_state(s)))
        .reduce(f32::max)
}

fn step_inward(local_hit: [f64; 3], face: [i32; 3], eps: f64) -> [f64; 3] {
    [
        local_hit[0] - eps * f64::from(face[0]),
        local_hit[1] - eps * f64::from(face[1]),
        local_hit[2] - eps * f64::from(face[2]),
    ]
}

fn box_contains(b: [f64; 6], p: [f64; 3], eps: f64) -> bool {
    p[0] >= b[0] - eps
        && p[0] <= b[3] + eps
        && p[1] >= b[1] - eps
        && p[1] <= b[4] + eps
        && p[2] >= b[2] - eps
        && p[2] <= b[5] + eps
}

fn box_dist_sq(b: [f64; 6], p: [f64; 3]) -> f64 {
    let dx = (b[0] - p[0]).max(0.0).max(p[0] - b[3]);
    let dy = (b[1] - p[1]).max(0.0).max(p[1] - b[4]);
    let dz = (b[2] - p[2]).max(0.0).max(p[2] - b[5]);
    dx * dx + dy * dy + dz * dz
}

/// Next value when cycling a material block's orientation property (`CopycatBlock.cycleMaterial`).
pub fn next_cycle_value(prop: &str, current: &str) -> Option<&'static str> {
    match prop {
        "facing" => Some(match current {
            "north" => "east",
            "east" => "south",
            "south" => "west",
            "west" => "up",
            "up" => "down",
            _ => "north",
        }),
        "axis" => Some(match current {
            "x" => "y",
            "y" => "z",
            _ => "x",
        }),
        "half" => Some(if current == "top" { "bottom" } else { "top" }),
        "open" | "lit" => Some(if current == "true" { "false" } else { "true" }),
        _ => None,
    }
}

/// Extract the base block ID from a material blockstate string (`minecraft:oak_log[axis=x]` -> `minecraft:oak_log`).
pub fn material_id_from_state(state_str: &str) -> &str {
    state_str.split('[').next().unwrap_or(state_str)
}

/// Friction of special vanilla materials (`CopycatBlock.getFriction`).
pub fn material_friction(block_id: &str) -> Option<f32> {
    match block_id {
        "minecraft:ice" | "minecraft:packed_ice" | "minecraft:frosted_ice" => Some(0.98),
        "minecraft:blue_ice" => Some(0.989),
        "minecraft:slime_block" => Some(0.8),
        _ => None,
    }
}

/// Check whether a block ID is allowed as a Copycats+ material (mirrors `create:copycat_deny` rules).
pub fn is_valid_material(block_id: &str) -> bool {
    if block_id.is_empty()
        || block_id.starts_with("copycats:")
        || matches!(
            block_id,
            "minecraft:air"
                | "minecraft:cave_air"
                | "minecraft:void_air"
                | "minecraft:barrier"
                | "minecraft:bedrock"
                | "minecraft:command_block"
                | "minecraft:chain_command_block"
                | "minecraft:repeating_command_block"
                | "minecraft:structure_block"
                | "minecraft:jigsaw"
                | "minecraft:spawner"
                | "minecraft:tnt"
                | "create:copycat_panel"
                | "create:copycat_step"
                | "create:copycat_base"
        )
    {
        return false;
    }
    true
}

/// Return the emitted light level (0..=15) of well-known emissive block materials.
pub fn material_light_level(block_id: &str) -> u8 {
    match block_id {
        "minecraft:glowstone"
        | "minecraft:sea_lantern"
        | "minecraft:shroomlight"
        | "minecraft:ochre_froglight"
        | "minecraft:verdant_froglight"
        | "minecraft:pearlescent_froglight"
        | "minecraft:jack_o_lantern"
        | "minecraft:beacon"
        | "minecraft:redstone_lamp"
        | "minecraft:copper_bulb"
        | "create:rose_quartz_lamp" => 15,
        "minecraft:crying_obsidian" => 10,
        "minecraft:magma_block" => 3,
        "minecraft:amethyst_block" | "minecraft:sculk_catalyst" => 6,
        _ => 0,
    }
}

/// Whether `block_id` is a placeable Copycats+ block.
pub fn is_copycat_block(block_id: &str) -> bool {
    COPYCAT_BLOCKS.contains(&block_id)
}

/// Whether `block_id` is one of the kinetic Copycats+ blocks (`copycat_shaft`, `copycat_cogwheel`,
/// `copycat_large_cogwheel`).
pub fn is_kinetic_copycat(block_id: &str) -> bool {
    matches!(
        block_id,
        "copycats:copycat_shaft"
            | "copycats:copycat_cogwheel"
            | "copycats:copycat_large_cogwheel"
    )
}

/// Rotate an axis 90 degrees about the clicked block face's axis (`IWrenchable.getRotatedBlockState`
/// for `RotatedPillarKineticBlock`), or `None` if clicked along the shaft's own axis.
pub fn rotate_axis_around_face(axis: &str, face_normal: [i32; 3]) -> Option<&'static str> {
    let clicked_axis = match face_normal {
        [1, 0, 0] | [-1, 0, 0] => "x",
        [0, 1, 0] | [0, -1, 0] => "y",
        [0, 0, 1] | [0, 0, -1] => "z",
        _ => return None,
    };
    if axis == clicked_axis {
        return None;
    }
    Some(match (axis, clicked_axis) {
        ("y", "x") | ("x", "y") => "z",
        ("z", "x") | ("x", "z") => "y",
        _ => "x",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_extracts_and_computes_dynamic_light() {
        let mut store = CopycatStore::default();
        let pos = [4, 70, -2];
        assert_eq!(store.light_at("minecraft:overworld", pos), 0);

        assert!(!store.apply("minecraft:overworld", pos, "copycats:copycat_slab"));
        assert!(!store.apply("minecraft:overworld", pos, "minecraft:barrier"));

        assert!(store.apply("minecraft:overworld", pos, "minecraft:sea_lantern"));
        assert_eq!(store.light_at("minecraft:overworld", pos), 15);
        assert!(!store.apply("minecraft:overworld", pos, "minecraft:oak_planks"));

        assert_eq!(store.toggle_ct("minecraft:overworld", pos), Some(false));
        assert_eq!(store.toggle_ct("minecraft:overworld", pos), Some(true));

        let removed = store.remove("minecraft:overworld", pos).unwrap();
        assert_eq!(removed.material_id, "minecraft:sea_lantern");
        assert_eq!(store.light_at("minecraft:overworld", pos), 0);
    }

    #[test]
    fn cycles_material_properties_and_friction() {
        assert_eq!(next_cycle_value("axis", "x"), Some("y"));
        assert_eq!(next_cycle_value("axis", "z"), Some("x"));
        assert_eq!(next_cycle_value("facing", "north"), Some("east"));
        assert_eq!(material_friction("minecraft:blue_ice"), Some(0.989));
        assert_eq!(material_friction("minecraft:stone"), None);
    }

    #[test]
    fn recognizes_all_copycat_blocks() {
        assert!(is_copycat_block("copycats:copycat_slab"));
        assert!(is_copycat_block("copycats:copycat_vertical_stairs"));
        assert!(!is_copycat_block("copycats:copycat_base"));
        assert!(!is_copycat_block("minecraft:stone"));
        assert_eq!(
            material_id_from_state("minecraft:blue_ice[foo=bar]"),
            "minecraft:blue_ice"
        );
        assert_eq!(
            material_friction(material_id_from_state("minecraft:blue_ice[foo=bar]")),
            Some(0.989)
        );
    }

    #[test]
    fn resolves_slab_part_from_type_and_hit() {
        assert_eq!(resolve_slab_part("bottom", [0.5, 0.2, 0.5], [0, 1, 0]), "bottom");
        assert_eq!(resolve_slab_part("top", [0.5, 0.8, 0.5], [0, -1, 0]), "top");
        assert_eq!(resolve_slab_part("double", [0.5, 1.0, 0.5], [0, 1, 0]), "top");
        assert_eq!(resolve_slab_part("double", [0.5, 0.0, 0.5], [0, -1, 0]), "bottom");
        assert_eq!(resolve_slab_part("double", [0.0, 0.75, 0.5], [-1, 0, 0]), "top");
        assert_eq!(resolve_slab_part("double", [0.0, 0.25, 0.5], [-1, 0, 0]), "bottom");
        assert_eq!(slab_active_parts("double"), &["bottom", "top"]);
    }

    #[test]
    fn resolves_board_part_across_all_six_faces() {
        let all = &["up", "down", "north", "south", "west", "east"];
        assert_eq!(resolve_board_part(all, [0.5, 1.0, 0.5], [0, 1, 0]), Some("up"));
        assert_eq!(resolve_board_part(all, [0.5, 0.0, 0.5], [0, -1, 0]), Some("down"));
        assert_eq!(resolve_board_part(all, [0.5, 0.5, 0.0], [0, 0, -1]), Some("north"));
        assert_eq!(resolve_board_part(all, [0.5, 0.5, 1.0], [0, 0, 1]), Some("south"));
        assert_eq!(resolve_board_part(all, [0.0, 0.5, 0.5], [-1, 0, 0]), Some("west"));
        assert_eq!(resolve_board_part(all, [1.0, 0.5, 0.5], [1, 0, 0]), Some("east"));

        // Corner overlap: clicking the outer top face near the north edge targets "up", not "north".
        assert_eq!(resolve_board_part(all, [0.5, 1.0, 0.02], [0, 1, 0]), Some("up"));
        // Inner surface click of "north" (facing +Z out of the north plate's inside).
        let catwalk = &["down", "north", "south", "west", "east"];
        assert_eq!(resolve_board_part(catwalk, [0.5, 0.5, 0.0625], [0, 0, 1]), Some("north"));
        // Clicking the top 1px rim of "north" when "up" is disabled still targets "north".
        assert_eq!(resolve_board_part(catwalk, [0.5, 1.0, 0.03], [0, 1, 0]), Some("north"));
    }

    #[test]
    fn resolves_byte_octants_for_targeting_and_addition() {
        // Default single octant 0_0_0 ([0..0.5]^3)
        let mask1 = 1u8 << byte_octant_index(0, 0, 0);
        assert_eq!(resolve_byte_part(mask1, [0.25, 0.5, 0.25], [0, 1, 0]), "0_0_0");
        // Adding on the +Y face of 0_0_0 stays inside the block -> 0_1_0.
        assert_eq!(resolve_byte_add_octant(mask1, [0.25, 0.5, 0.25], [0, 1, 0]), Some([0, 1, 0]));
        // Adding on the +X face of 0_0_0 stays inside the block -> 1_0_0.
        assert_eq!(resolve_byte_add_octant(mask1, [0.5, 0.25, 0.25], [1, 0, 0]), Some([1, 0, 0]));
        // Clicking the -X outer boundary points outside the block -> None.
        assert_eq!(resolve_byte_add_octant(mask1, [0.0, 0.25, 0.25], [-1, 0, 0]), None);

        // Two octants: 0_0_0 and 1_1_1
        let mask2 = mask1 | (1u8 << byte_octant_index(1, 1, 1));
        assert_eq!(resolve_byte_part(mask2, [0.75, 1.0, 0.75], [0, 1, 0]), "1_1_1");
        assert_eq!(resolve_byte_part(mask2, [0.25, 0.0, 0.25], [0, -1, 0]), "0_0_0");
        assert_eq!(byte_shapes_for_mask(mask2).len(), 2);
    }

    #[test]
    fn per_part_set_remove_and_drop_all_stay_independent() {
        let mut store = CopycatStore::default();
        let dim = "minecraft:overworld";
        let pos = [10, 64, 20];

        assert!(store.apply_part(dim, pos, "bottom", "minecraft:stone"));
        assert!(store.apply_part(dim, pos, "top", "minecraft:glowstone"));
        assert!(!store.apply_part(dim, pos, "top", "minecraft:oak_planks"));
        assert_eq!(store.light_at(dim, pos), 15);

        // Cycling orientation on "top" only updates "top".
        assert!(store.set_part_state(dim, pos, "bottom", "minecraft:oak_log[axis=x]".into()));
        assert_eq!(
            store.get_part(dim, pos, "bottom").unwrap().material_state,
            "minecraft:oak_log[axis=x]"
        );
        assert_eq!(
            store.get_part(dim, pos, "top").unwrap().material_state,
            "minecraft:glowstone"
        );

        // Wrenching "top" removes only "top" and updates aggregate light.
        let popped = store.remove_part(dim, pos, "top").unwrap();
        assert_eq!(popped.material_id, "minecraft:glowstone");
        assert!(store.get_part(dim, pos, "top").is_none());
        assert_eq!(store.get_part(dim, pos, "bottom").unwrap().material_id, "minecraft:stone");
        assert_eq!(store.light_at(dim, pos), 0);

        // Repopulate top and verify remove_all yields all parts for break drops.
        assert!(store.apply_part(dim, pos, "top", "minecraft:amethyst_block"));
        assert_eq!(store.light_at(dim, pos), 6);
        let all = store.remove_all(dim, pos).unwrap();
        let mut dropped: Vec<_> = all.parts.values().map(|e| e.material_id.as_str()).collect();
        dropped.sort();
        assert_eq!(dropped, vec!["minecraft:amethyst_block", "minecraft:stone"]);
        assert!(store.get_block(dim, pos).is_none());
    }

    #[test]
    fn migrates_legacy_default_without_duplicating() {
        let mut store = CopycatStore::default();
        let dim = "minecraft:overworld";
        let pos = [1, 2, 3];
        assert!(store.apply(dim, pos, "minecraft:stone"));
        assert!(store.migrate_legacy_default(dim, pos, "bottom"));
        assert!(store.get_part(dim, pos, DEFAULT_PART).is_none());
        assert_eq!(
            store.get_part(dim, pos, "bottom").unwrap().material_id,
            "minecraft:stone"
        );
        assert_eq!(store.get_block(dim, pos).unwrap().parts.len(), 1);
    }

    #[test]
    fn nbt_round_trip_and_legacy_backwards_compat() {
        let mut store = CopycatStore::default();
        let dim = "minecraft:overworld";
        let pos = [0, 64, 0];
        store.apply_part_with_state(dim, pos, "bottom", "minecraft:oak_log", "minecraft:oak_log[axis=z]");
        store.apply_part(dim, pos, "top", "minecraft:sea_lantern");

        let sync = build_sync_nbt(store.get_block(dim, pos), &SLAB_PARTS, false);
        let update = extract_update_tag(&sync).unwrap();
        let (parts, legacy, mask) = read_nbt_materials(&update);
        assert_eq!(legacy, None);
        assert_eq!(mask, 0);
        assert_eq!(parts.get("bottom").map(String::as_str), Some("minecraft:oak_log[axis=z]"));
        assert_eq!(parts.get("top").map(String::as_str), Some("minecraft:sea_lantern"));

        // Removing "top" sets "top" to "" in sync NBT so client merge clears it cleanly.
        store.remove_part(dim, pos, "top");
        let sync2 = build_sync_nbt(store.get_block(dim, pos), &SLAB_PARTS, false);
        let (parts2, _, _) = read_nbt_materials(&sync2);
        assert_eq!(parts2.len(), 1);
        assert_eq!(parts2.get("bottom").map(String::as_str), Some("minecraft:oak_log[axis=z]"));
        assert!(!parts2.contains_key("top"));

        // Legacy single-material NBT without "Materials" still parses cleanly.
        let legacy_nbt = Compound::from([(MATERIAL_TAG.into(), Tag::String("minecraft:glowstone".into()))]);
        let (legacy_parts, legacy_mat, _) = read_nbt_materials(&legacy_nbt);
        assert!(legacy_parts.is_empty());
        assert_eq!(legacy_mat.as_deref(), Some("minecraft:glowstone"));

        // Byte mask NBT round-trip.
        store.set_byte_mask(dim, pos, 0b1010_0001);
        let byte_sync = build_sync_nbt(store.get_block(dim, pos), &BYTE_PART_KEYS, true);
        let (_, _, parsed_mask) = read_nbt_materials(&byte_sync);
        assert_eq!(parsed_mask, 0b1010_0001);
    }

    #[test]
    fn aggregates_light_and_friction_across_populated_parts() {
        let parts = [
            "minecraft:stone",
            "minecraft:magma_block",
            "minecraft:crying_obsidian",
            "minecraft:oak_log[axis=y]",
        ];
        assert_eq!(aggregate_light(parts), 10);
        assert_eq!(aggregate_friction(parts), None);

        let icy = [
            "minecraft:stone",
            "minecraft:slime_block",
            "minecraft:ice[foo=bar]",
            "minecraft:blue_ice",
        ];
        assert_eq!(aggregate_friction(icy), Some(0.989));
        assert_eq!(aggregate_light(["minecraft:stone"]), 0);
    }

    #[test]
    fn kinetic_copycats_rotate_around_clicked_face_and_are_registered() {
        let placed = include_str!("placed_blocks.txt");
        for id in [
            "copycats:copycat_shaft",
            "copycats:copycat_cogwheel",
            "copycats:copycat_large_cogwheel",
        ] {
            assert!(is_kinetic_copycat(id));
            assert!(is_copycat_block(id));
            assert!(placed.lines().any(|line| line == id), "missing {id}");
        }
        assert!(!is_kinetic_copycat("copycats:copycat_block"));
        assert_eq!(rotate_axis_around_face("y", [0, 1, 0]), None);
        assert_eq!(rotate_axis_around_face("y", [1, 0, 0]), Some("z"));
        assert_eq!(rotate_axis_around_face("z", [1, 0, 0]), Some("y"));
        assert_eq!(rotate_axis_around_face("x", [0, 1, 0]), Some("z"));
    }
}
