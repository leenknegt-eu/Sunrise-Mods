//! Pure Rust rules for Create Utilities (1:1 cross-dimension Void Chest, Void Battery, Void Tank).

use std::collections::HashMap;

pub const CHANNELS: usize = 16;
/// Void Battery wireless channel capacity (FE), matching upstream default (200,000 FE).
pub const VOID_BATTERY_CAPACITY: u64 = 200_000;
/// Void Tank wireless channel capacity (mB, 32 buckets).
pub const VOID_TANK_CAPACITY_MB: u32 = 32_000;

/// Stored fluid in a wireless Void Tank channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FluidSlot {
    /// Bucket item ID representing the fluid (e.g. `minecraft:water_bucket`).
    pub bucket_item: String,
    pub amount_mb: u32,
}

impl FluidSlot {
    /// Fluid registry ID corresponding to `bucket_item` (e.g. `minecraft:water`).
    pub fn fluid_id(&self) -> Option<&str> {
        if self.amount_mb == 0 || self.bucket_item.is_empty() {
            return None;
        }
        Some(self.bucket_item.trim_end_matches("_bucket"))
    }

    pub fn set_from_fluid(&mut self, fluid_id: Option<&str>, amount_mb: u32) {
        let clamped = amount_mb.min(VOID_TANK_CAPACITY_MB);
        match fluid_id {
            Some(fid) if clamped > 0 && fid != "minecraft:empty" => {
                self.bucket_item = if fid.ends_with("_bucket") {
                    fid.to_owned()
                } else {
                    format!("{fid}_bucket")
                };
                self.amount_mb = clamped;
            }
            _ => {
                self.bucket_item.clear();
                self.amount_mb = 0;
            }
        }
    }
    pub fn insert_bucket(&mut self, bucket_item: &str) -> bool {
        if !bucket_item.ends_with("_bucket") || bucket_item == "minecraft:bucket" {
            return false;
        }
        if self.amount_mb == 0 || self.bucket_item.is_empty() {
            self.bucket_item = bucket_item.to_owned();
            self.amount_mb = 1000;
            true
        } else if self.bucket_item == bucket_item && self.amount_mb + 1000 <= VOID_TANK_CAPACITY_MB
        {
            self.amount_mb += 1000;
            true
        } else {
            false
        }
    }

    pub fn extract_bucket(&mut self) -> Option<String> {
        if self.amount_mb < 1000 || self.bucket_item.is_empty() {
            return None;
        }
        self.amount_mb -= 1000;
        let out = self.bucket_item.clone();
        if self.amount_mb == 0 {
            self.bucket_item.clear();
        }
        Some(out)
    }
}

/// Which channel each void block is on, plus wireless FE (Void Battery), Fluid (Void Tank),
/// and Kinetic (Void Motor) pools.
#[derive(Debug)]
pub struct VoidNetwork {
    pub block_channel: HashMap<(String, [i32; 3]), u8>,
    /// Optional private owner UUID for a placed Void block (set via sneak+wrench).
    pub block_owner: HashMap<(String, [i32; 3]), u128>,
    /// Tracked placed Void Battery positions per dimension for tick sync with Sunrise `ENERGY`.
    pub batteries: HashMap<(String, [i32; 3]), u64>,
    /// Tracked placed Void Tank positions per dimension `(last_fluid_id, last_amount_mb)` for `FLUIDS` sync.
    pub tanks: HashMap<(String, [i32; 3]), (Option<String>, u32)>,
    /// Tracked placed Void Motor positions per dimension -> last published output RPM.
    pub motors: HashMap<(String, [i32; 3]), f32>,
    /// Shared wireless energy per channel (0..16).
    pub battery_energy: [u64; CHANNELS],
    /// Shared wireless fluid per channel (0..16).
    pub tank_fluids: [FluidSlot; CHANNELS],
    /// Shared wireless rotational speed per channel (0..16) and which motor drives it.
    pub motor_rpm: [f32; CHANNELS],
    pub motor_driver: [Option<(String, [i32; 3])>; CHANNELS],
}

impl Default for VoidNetwork {
    fn default() -> Self {
        Self {
            block_channel: HashMap::new(),
            block_owner: HashMap::new(),
            batteries: HashMap::new(),
            tanks: HashMap::new(),
            motors: HashMap::new(),
            battery_energy: [0; CHANNELS],
            tank_fluids: std::array::from_fn(|_| FluidSlot::default()),
            motor_rpm: [0.0; CHANNELS],
            motor_driver: std::array::from_fn(|_| None),
        }
    }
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
        *entry = (*entry + 1) % (CHANNELS as u8);
        *entry
    }

    /// Toggle private ownership for `player_uuid` on the Void block at `(dim, pos)`.
    /// Returns `Some(true)` if now private to `player_uuid`, `Some(false)` if now public, `None` if owned by someone else.
    pub fn toggle_owner(&mut self, dim: &str, pos: [i32; 3], player_uuid: u128) -> Option<bool> {
        let key = (dim.to_owned(), pos);
        match self.block_owner.get(&key).copied() {
            Some(owner) if owner == player_uuid => {
                self.block_owner.remove(&key);
                Some(false)
            }
            Some(_) => None,
            None => {
                self.block_owner.insert(key, player_uuid);
                Some(true)
            }
        }
    }

    pub fn can_access(&self, dim: &str, pos: [i32; 3], player_uuid: u128) -> bool {
        self.block_owner
            .get(&(dim.to_owned(), pos))
            .is_none_or(|&owner| owner == player_uuid)
    }

    /// Apply a delta observed on a placed Void Battery's local Sunrise `ENERGY` buffer to its shared channel.
    pub fn sync_battery(&mut self, dim: &str, pos: [i32; 3], local_buffer: u64) -> u64 {
        let ch = usize::from(self.channel_of(dim, pos));
        let key = (dim.to_owned(), pos);
        let prev = self.batteries.get(&key).copied().unwrap_or(self.battery_energy[ch]);
        let delta = (local_buffer as i128) - (prev as i128);
        let next_ch = ((self.battery_energy[ch] as i128) + delta)
            .clamp(0, VOID_BATTERY_CAPACITY as i128) as u64;
        self.battery_energy[ch] = next_ch;
        self.batteries.insert(key, next_ch);
        next_ch
    }

    /// Apply a delta observed on a placed Void Tank's local Sunrise `FLUIDS` tank to its shared channel.
    pub fn sync_tank(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        local_fluid: Option<String>,
        local_mb: u32,
    ) -> (Option<String>, u32) {
        let ch = usize::from(self.channel_of(dim, pos));
        let key = (dim.to_owned(), pos);
        let prev = self.tanks.get(&key).cloned().unwrap_or_else(|| {
            (
                self.tank_fluids[ch].fluid_id().map(str::to_owned),
                self.tank_fluids[ch].amount_mb,
            )
        });
        if (local_fluid.as_deref(), local_mb) != (prev.0.as_deref(), prev.1) {
            let cur_fluid = self.tank_fluids[ch].fluid_id().map(str::to_owned);
            let cur_mb = self.tank_fluids[ch].amount_mb;
            if cur_mb == 0 || cur_fluid == local_fluid || local_mb < prev.1 {
                let delta = (local_mb as i64) - (prev.1 as i64);
                let next_mb = ((cur_mb as i64) + delta).clamp(0, VOID_TANK_CAPACITY_MB as i64) as u32;
                let next_fluid = if next_mb == 0 {
                    None
                } else {
                    local_fluid.or(cur_fluid)
                };
                self.tank_fluids[ch].set_from_fluid(next_fluid.as_deref(), next_mb);
            }
        }
        let synced = (
            self.tank_fluids[ch].fluid_id().map(str::to_owned),
            self.tank_fluids[ch].amount_mb,
        );
        self.tanks.insert(key, synced.clone());
        synced
    }

    /// Update a Void Motor's input/output role on its wireless channel.
    /// Returns `Some(new_output_rpm)` if this motor's generated output RPM changed and needs `refresh`.
    pub fn sync_motor(&mut self, dim: &str, pos: [i32; 3], observed_input_rpm: f32) -> Option<f32> {
        let ch = usize::from(self.channel_of(dim, pos));
        let key = (dim.to_owned(), pos);
        let prev_out = self.motors.get(&key).copied().unwrap_or(0.0);

        let is_driver = self.motor_driver[ch].as_ref() == Some(&key);
        let has_other_driver = self.motor_driver[ch].is_some() && !is_driver;

        if is_driver {
            if observed_input_rpm.abs() < 0.5 {
                self.motor_driver[ch] = None;
                self.motor_rpm[ch] = 0.0;
            } else {
                self.motor_rpm[ch] = observed_input_rpm;
            }
        } else if !has_other_driver && observed_input_rpm.abs() >= 0.5 && prev_out.abs() < 0.5 {
            self.motor_driver[ch] = Some(key.clone());
            self.motor_rpm[ch] = observed_input_rpm;
        }

        let desired_out = if self.motor_driver[ch].as_ref() == Some(&key) {
            0.0
        } else {
            self.motor_rpm[ch]
        };
        if (desired_out - prev_out).abs() > 0.25 {
            self.motors.insert(key, desired_out);
            Some(desired_out)
        } else {
            self.motors.entry(key).or_insert(desired_out);
            None
        }
    }

    pub fn remove_motor(&mut self, dim: &str, pos: [i32; 3]) {
        let key = (dim.to_owned(), pos);
        self.motors.remove(&key);
        for ch in 0..CHANNELS {
            if self.motor_driver[ch].as_ref() == Some(&key) {
                self.motor_driver[ch] = None;
                self.motor_rpm[ch] = 0.0;
            }
        }
    }

    pub fn clear(&mut self) {
        self.block_channel.clear();
        self.block_owner.clear();
        self.batteries.clear();
        self.tanks.clear();
        self.motors.clear();
        self.battery_energy = [0; CHANNELS];
        self.tank_fluids = std::array::from_fn(|_| FluidSlot::default());
        self.motor_rpm = [0.0; CHANNELS];
        self.motor_driver = std::array::from_fn(|_| None);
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

    #[test]
    fn void_battery_and_tank_share_across_dimensions() {
        let mut net = VoidNetwork::default();
        // Overworld battery receives 5000 FE
        net.sync_battery("minecraft:overworld", [0, 64, 0], 5000);
        // Nether battery on same channel sees 5000 FE
        assert_eq!(net.battery_energy[0], 5000);
        // Nether battery extracts 2000 FE (buffer drops from 5000 to 3000)
        net.batteries.insert(("minecraft:the_nether".into(), [1, 64, 1]), 5000);
        let after = net.sync_battery("minecraft:the_nether", [1, 64, 1], 3000);
        assert_eq!(after, 3000);
        assert_eq!(net.battery_energy[0], 3000);

        // Tank fills water bucket & drains across dimensions
        assert!(net.tank_fluids[0].insert_bucket("minecraft:water_bucket"));
        assert!(!net.tank_fluids[0].insert_bucket("minecraft:lava_bucket"));
        assert_eq!(
            net.tank_fluids[0].extract_bucket(),
            Some("minecraft:water_bucket".to_owned())
        );
        assert_eq!(net.tank_fluids[0].amount_mb, 0);
    }

    #[test]
    fn private_channel_ownership_enforces_access() {
        let mut net = VoidNetwork::default();
        let pos = [1, 2, 3];
        assert_eq!(net.toggle_owner("minecraft:overworld", pos, 42), Some(true));
        assert!(net.can_access("minecraft:overworld", pos, 42));
        assert!(!net.can_access("minecraft:overworld", pos, 99));
        assert_eq!(net.toggle_owner("minecraft:overworld", pos, 99), None);
        assert_eq!(net.toggle_owner("minecraft:overworld", pos, 42), Some(false));
        assert!(net.can_access("minecraft:overworld", pos, 99));
    }

    #[test]
    fn void_motor_transmits_rpm_across_dimensions() {
        let mut net = VoidNetwork::default();
        // Overworld motor receives 64 RPM -> becomes channel 0 driver, outputs 0 itself
        assert_eq!(net.sync_motor("minecraft:overworld", [0, 64, 0], 64.0), None);
        assert_eq!(net.motor_rpm[0], 64.0);
        // Nether motor on channel 0 receives 64 RPM output
        assert_eq!(
            net.sync_motor("minecraft:the_nether", [10, 64, 10], 0.0),
            Some(64.0)
        );
        // Driver stops -> Nether motor drops back to 0
        assert_eq!(net.sync_motor("minecraft:overworld", [0, 64, 0], 0.0), None);
        assert_eq!(
            net.sync_motor("minecraft:the_nether", [10, 64, 10], 0.0),
            Some(0.0)
        );
    }
}
