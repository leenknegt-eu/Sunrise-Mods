//! Pure Rust rules for Create: Copycats+ (no game types, unit-tested directly).

use std::collections::HashMap;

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

/// Stored copycat slot state at a world position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopycatEntry {
    pub material_id: String,
    pub light_level: u8,
    pub ct_enabled: bool,
}

/// Per-dimension copycat material store.
#[derive(Debug, Default)]
pub struct CopycatStore {
    entries: HashMap<(String, [i32; 3]), CopycatEntry>,
}

impl CopycatStore {
    pub fn iter(&self) -> impl Iterator<Item = (&(String, [i32; 3]), &CopycatEntry)> {
        self.entries.iter()
    }

    /// Apply a material block to an empty copycat slot. Returns `false` if already filled or invalid.
    pub fn apply(&mut self, dim: &str, pos: [i32; 3], material_id: &str) -> bool {
        if !is_valid_material(material_id) {
            return false;
        }
        let key = (dim.to_owned(), pos);
        if self.entries.contains_key(&key) {
            return false;
        }
        self.entries.insert(
            key,
            CopycatEntry {
                material_id: material_id.to_owned(),
                light_level: material_light_level(material_id),
                ct_enabled: true,
            },
        );
        true
    }

    /// Extract the stored material from a copycat slot (wrench or break).
    pub fn remove(&mut self, dim: &str, pos: [i32; 3]) -> Option<CopycatEntry> {
        self.entries.remove(&(dim.to_owned(), pos))
    }

    /// Toggle connected-textures rendering flag on a copycat slot.
    pub fn toggle_ct(&mut self, dim: &str, pos: [i32; 3]) -> Option<bool> {
        let entry = self.entries.get_mut(&(dim.to_owned(), pos))?;
        entry.ct_enabled = !entry.ct_enabled;
        Some(entry.ct_enabled)
    }

    /// Query emitted light level for a copycat slot (0 when empty).
    pub fn light_at(&self, dim: &str, pos: [i32; 3]) -> u8 {
        self.entries
            .get(&(dim.to_owned(), pos))
            .map_or(0, |e| e.light_level)
    }

    /// Query stored material entry.
    pub fn get(&self, dim: &str, pos: [i32; 3]) -> Option<&CopycatEntry> {
        self.entries.get(&(dim.to_owned(), pos))
    }

    pub fn clear(&mut self) {
        self.entries.clear();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_extracts_and_computes_dynamic_light() {
        let mut store = CopycatStore::default();
        let pos = [4, 70, -2];
        assert_eq!(store.light_at("minecraft:overworld", pos), 0);

        // Denied materials rejected
        assert!(!store.apply("minecraft:overworld", pos, "copycats:copycat_slab"));
        assert!(!store.apply("minecraft:overworld", pos, "minecraft:barrier"));

        // Emissive material accepted and sets light
        assert!(store.apply("minecraft:overworld", pos, "minecraft:sea_lantern"));
        assert_eq!(store.light_at("minecraft:overworld", pos), 15);
        // Second apply while occupied rejected
        assert!(!store.apply("minecraft:overworld", pos, "minecraft:oak_planks"));

        // Toggle CT
        assert_eq!(store.toggle_ct("minecraft:overworld", pos), Some(false));
        assert_eq!(store.toggle_ct("minecraft:overworld", pos), Some(true));

        // Remove restores material and clears light
        let removed = store.remove("minecraft:overworld", pos).unwrap();
        assert_eq!(removed.material_id, "minecraft:sea_lantern");
        assert_eq!(store.light_at("minecraft:overworld", pos), 0);
    }

    #[test]
    fn recognizes_all_copycat_blocks() {
        assert!(is_copycat_block("copycats:copycat_slab"));
        assert!(is_copycat_block("copycats:copycat_vertical_stairs"));
        assert!(!is_copycat_block("copycats:copycat_base"));
        assert!(!is_copycat_block("minecraft:stone"));
    }
}
