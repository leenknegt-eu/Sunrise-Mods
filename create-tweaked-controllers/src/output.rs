//! The controller's redstone state, as upstream's `ControllerRedstoneOutput`.
//!
//! Fifteen boolean buttons and six signed byte axes, packed into the short and
//! int the controller protocol sends. The packing is Java's, bit for bit: a
//! button is one bit, and an axis is five bits for the first four (a sign bit
//! and a 0..15 magnitude) and four bits for the last two.

/// The number of buttons a controller has (`buttons.length`).
pub const BUTTONS: usize = 15;
/// The number of axes a controller has (`axis.length`).
pub const AXES: usize = 6;

/// [`BUTTONS`] button states, [`AXES`] packed axis values and their full
/// precision floats, as upstream keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControllerRedstoneOutput {
    /// Each button's pressed state.
    pub buttons: [bool; BUTTONS],
    /// Each axis as the packed byte: bits 0..3 are the magnitude, bit 4 the sign.
    pub axis: [i8; AXES],
    /// Each axis' full precision value, sent by clients that opted into it.
    pub full_axis: [f32; AXES],
}

impl ControllerRedstoneOutput {
    /// A controller with every button released and every axis at zero.
    pub fn new() -> Self {
        let mut output = Self::default();
        output.decode_buttons(0);
        output.decode_axis(0);
        output
    }

    /// `Clear`: every button released and every axis zeroed.
    pub fn clear(&mut self) {
        self.buttons = [false; BUTTONS];
        self.axis = [0; AXES];
        self.full_axis = [0.0; AXES];
    }

    /// `EncodeButtons`: button `i` in bit `i`.
    pub fn encode_buttons(&self) -> i16 {
        let mut result: i16 = 0;
        for (i, pressed) in self.buttons.iter().enumerate() {
            if *pressed {
                result |= 1 << i;
            }
        }
        result
    }

    /// `DecodeButtons`: button `i` from bit `i`.
    pub fn decode_buttons(&mut self, value: i16) {
        for (i, button) in self.buttons.iter_mut().enumerate() {
            *button = value & (1 << i) != 0;
        }
    }

    /// `EncodeAxis`: axes 0..3 in five bits each (`axis[i] << i * 5`), axis 4 at
    /// bit 20 and axis 5 at bit 24, four bits each. Java sign-extends each byte
    /// before shifting, so a negative byte sets the bits above its field too;
    /// this does the same through `i32::from(i8)`.
    pub fn encode_axis(&self) -> i32 {
        let mut result: i32 = 0;
        for (i, value) in self.axis.iter().enumerate() {
            let value = i32::from(*value);
            if i < 4 {
                result |= value << (i * 5);
            } else {
                result |= value << if i == 4 { 20 } else { 24 };
            }
        }
        result
    }

    /// `DecodeAxis`: five bits per axis for 0..3, four for 4 and 5, with Java's
    /// unsigned shift.
    pub fn decode_axis(&mut self, value: i32) {
        for (i, axis) in self.axis.iter_mut().enumerate() {
            if i < 4 {
                *axis = ((value & (31 << (i * 5))) >> (i * 5)) as i8;
            } else {
                let shift = if i == 4 { 20 } else { 24 };
                *axis = ((value & (15 << shift)) >> shift) as i8;
            }
        }
    }

    /// `TweakedLecternControllerBlockEntity.GetAxis`: the full precision value
    /// when the lectern asked for it, else the packed byte as `-magnitude / 15`
    /// for a negative axis and `value / 15` otherwise.
    pub fn get_axis(&self, index: usize, use_full_precision: bool) -> f32 {
        if use_full_precision {
            self.full_axis[index]
        } else {
            let input = self.axis[index];
            if input & 0x10 != 0 {
                f32::from(-(input & 0x0f)) / 15.0
            } else {
                f32::from(input) / 15.0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_round_trip_through_the_short() {
        let mut output = ControllerRedstoneOutput::new();
        assert_eq!(output.encode_buttons(), 0);
        output.buttons[0] = true;
        output.buttons[14] = true;
        let packed = output.encode_buttons();
        assert_eq!(packed, 0x4001_u16 as i16);
        let mut other = ControllerRedstoneOutput::new();
        other.decode_buttons(packed);
        assert_eq!(other.buttons, output.buttons);
    }

    #[test]
    fn every_button_is_its_own_bit() {
        let mut output = ControllerRedstoneOutput::new();
        for bit in 0..BUTTONS {
            output.decode_buttons(1 << bit);
            assert!(output.buttons[bit]);
            assert_eq!(output.buttons.iter().filter(|b| **b).count(), 1);
        }
    }

    #[test]
    fn axis_round_trips_through_the_int() {
        let mut output = ControllerRedstoneOutput::new();
        output.axis = [1, 2, 3, 4, 5, 6];
        let packed = output.encode_axis();
        let mut other = ControllerRedstoneOutput::new();
        other.decode_axis(packed);
        assert_eq!(other.axis, output.axis);
    }

    #[test]
    fn the_first_four_axes_keep_five_bits_and_the_last_two_four() {
        let mut output = ControllerRedstoneOutput::new();
        output.axis = [31, 0, 0, 0, 15, 15];
        assert_eq!(output.encode_axis(), 31 | 15 << 20 | 15 << 24);
        output.axis = [0; AXES];
        output.decode_axis(-1);
        assert_eq!(output.axis, [31, 31, 31, 31, 15, 15]);
    }

    #[test]
    fn java_sign_extends_a_negative_axis_before_shifting() {
        let mut output = ControllerRedstoneOutput::new();
        output.axis[0] = -1;
        // Java: (int) -1 << 0 == 0xFFFFFFFF.
        assert_eq!(output.encode_axis(), -1);
        output.axis = [0; AXES];
        output.axis[1] = -1;
        assert_eq!(output.encode_axis(), -1 << 5);
    }

    #[test]
    fn get_axis_reads_the_sign_bit() {
        let mut output = ControllerRedstoneOutput::new();
        output.decode_axis(0);
        assert_eq!(output.get_axis(0, false), 0.0);
        output.axis[0] = 0x0f;
        assert_eq!(output.get_axis(0, false), 1.0);
        output.axis[0] = 0x10 | 0x0f;
        assert_eq!(output.get_axis(0, false), -1.0);
        output.axis[0] = 0x10;
        assert_eq!(output.get_axis(0, false), 0.0);
    }

    #[test]
    fn get_axis_prefers_the_full_precision_value_when_asked() {
        let mut output = ControllerRedstoneOutput::new();
        output.axis[2] = 0x10 | 0x05;
        output.full_axis[2] = -0.25;
        assert_eq!(output.get_axis(2, false), -5.0 / 15.0);
        assert_eq!(output.get_axis(2, true), -0.25);
    }

    #[test]
    fn clear_resets_everything() {
        let mut output = ControllerRedstoneOutput::new();
        output.buttons[3] = true;
        output.axis[1] = 7;
        output.full_axis[1] = 0.5;
        output.clear();
        assert_eq!(output, ControllerRedstoneOutput::new());
    }
}
