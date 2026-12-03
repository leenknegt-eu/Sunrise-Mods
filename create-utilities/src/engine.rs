//! Pure Rust rules for Create Utilities (no game types, unit-tested directly).

use std::collections::HashMap;

/// Which channel each void block is on.
#[derive(Debug, Default)]
pub struct VoidNetwork {
    pub block_channel: HashMap<(String, [i32; 3]), u8>,
}

impl VoidNetwork {
    pub fn channel_of(&self, dim: &str, pos: [i32; 3]) -> u8 {
        self.block_channel
            .get(&(dim.to_owned(), pos))
            .copied()
            .unwrap_or(0)
    }

    pub fn cycle_channel(&mut self, dim: &str, pos: [i32; 3]) -> u8 {
        let entry = self.block_channel.entry((dim.to_owned(), pos)).or_insert(0);
        *entry = (*entry + 1) % 16;
        *entry
    }

    pub fn clear(&mut self) {
        self.block_channel.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_cycles_through_sixteen_channels() {
        let mut net = VoidNetwork::default();
        let pos = [0, 64, 0];
        assert_eq!(net.channel_of("minecraft:overworld", pos), 0);
        for _ in 0..15 {
            net.cycle_channel("minecraft:overworld", pos);
        }
        assert_eq!(net.channel_of("minecraft:overworld", pos), 15);
        assert_eq!(net.cycle_channel("minecraft:overworld", pos), 0);
        assert_eq!(net.channel_of("minecraft:the_nether", pos), 0);
    }
}
