//! The `BogeyData` compound a bogie block entity keeps, and the rotation the
//! rotatable bogie blocks do with it.
//!
//! Upstream this is [`AbstractBogeyBlockEntity`](https://github.com/WeidosOddities/Blocks-And-Bogies)
//! `getBogeyData`/`setBogeyData`/`createBogeyData` plus `BogieFunctionality.rotateBogie`:
//! the compound is saved under `BogeyData`, and holds `BogeyStyle` (a style id),
//! `UpsideDown`, `IsForwards` and `AssemblyDirection` (a `Direction` name).

use mod_api::{Compound, Direction, JavaString, Tag};

/// `AbstractBogeyBlockEntity.BOGEY_DATA_KEY`: the compound's key in the block entity payload.
pub const BOGEY_DATA_KEY: &str = "BogeyData";
/// `AbstractBogeyBlockEntity.BOGEY_STYLE_KEY`.
pub const BOGEY_STYLE_KEY: &str = "BogeyStyle";
/// `AbstractBogeyBlockEntity.createBogeyData`'s upside-down flag.
pub const UPSIDE_DOWN_KEY: &str = "UpsideDown";
/// `Constants.BOGIE_DIRECTION_KEY`.
pub const BOGIE_DIRECTION_KEY: &str = "IsForwards";
/// `Constants.BOGIE_ASSEMBLY_DIRECTION_KEY`.
pub const BOGIE_ASSEMBLY_DIRECTION_KEY: &str = "AssemblyDirection";

fn key(name: &str) -> JavaString {
    name.into()
}

/// `AbstractBogeyBlockEntity.createBogeyData`: a new compound for `style`, not upside
/// down. Upstream reads the upside-down flag from the block state; none of this mod's
/// blocks has that property, so it is always false.
pub fn default_bogey_data(style: &str) -> Compound {
    let mut tag = Compound::new();
    tag.insert(key(BOGEY_STYLE_KEY), Tag::String(style.into()));
    tag.insert(key(UPSIDE_DOWN_KEY), Tag::Byte(0));
    tag
}

/// `AbstractBogeyBlockEntity.getBogeyData`'s lazy default: `data`, or a fresh default
/// for `style` when it has no `BogeyStyle` (upstream then drops whatever else it held).
pub fn normalized_bogey_data(data: Compound, style: &str) -> Compound {
    if data.contains_key(&key(BOGEY_STYLE_KEY)) {
        data
    } else {
        default_bogey_data(style)
    }
}

/// The `BogeyData` compound of a block entity payload, normalized for `style`.
pub fn payload_bogey_data(payload: &Compound, style: &str) -> Compound {
    let data = match payload.get(&key(BOGEY_DATA_KEY)) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    normalized_bogey_data(data, style)
}

/// The payload with `data` as its `BogeyData`.
pub fn with_bogey_data(data: Compound) -> Compound {
    let mut payload = Compound::new();
    payload.insert(key(BOGEY_DATA_KEY), Tag::Compound(data));
    payload
}

/// A direction's Java `name()`: its enum constant, upper case.
pub fn direction_name(direction: Direction) -> String {
    format!("{direction:?}").to_ascii_uppercase()
}

/// `NBTHelper.readEnum`: the `Direction` named by the string at `key`, or the first
/// constant (`Direction.DOWN`) for a missing key, another tag type or an unknown name.
/// Java compares enum names exactly, so the match is case-sensitive.
pub fn read_direction(data: &Compound, name: &str) -> Direction {
    let Some(Tag::String(value)) = data.get(&key(name)) else {
        return Direction::ALL[0];
    };
    Direction::ALL
        .into_iter()
        .find(|direction| direction_name(*direction) == *value.to_string_lossy())
        .unwrap_or(Direction::ALL[0])
}

/// `NBTHelper.writeEnum`: the constant's name as a string tag.
pub fn write_direction(data: &mut Compound, name: &str, direction: Direction) {
    let direction = direction_name(direction);
    data.insert(key(name), Tag::String(direction.as_str().into()));
}

/// `BogieFunctionality.isDirectionPositive`: the directions a bogie counts as facing
/// the positive way.
pub fn direction_is_positive(direction: Direction) -> bool {
    matches!(
        direction,
        Direction::North | Direction::West | Direction::Up
    )
}

/// `CompoundTag.getBoolean`: a numeric tag's value cast to a byte is nonzero; any other
/// tag (or none) is false. A Java byte cast narrows through `int` first, so a float or
/// double outside the `int` range saturates before its low byte is taken.
fn get_boolean(data: &Compound, name: &str) -> bool {
    match data.get(&key(name)) {
        Some(Tag::Byte(v)) => *v != 0,
        Some(Tag::Short(v)) => *v as i8 != 0,
        Some(Tag::Int(v)) => *v as i8 != 0,
        Some(Tag::Long(v)) => *v as i8 != 0,
        Some(Tag::Float(v)) => f32::from_bits(*v) as i32 as u8 != 0,
        Some(Tag::Double(v)) => f64::from_bits(*v) as i32 as u8 != 0,
        _ => false,
    }
}

/// The next `IsForwards`: `isDirectionPositive(AssemblyDirection)` for a bogie that has
/// never been turned, else the opposite of what it holds.
pub fn next_forwards(data: &Compound) -> bool {
    let assembly_direction = read_direction(data, BOGIE_ASSEMBLY_DIRECTION_KEY);
    let is_new_bogie = !data.contains_key(&key(BOGIE_DIRECTION_KEY));
    if is_new_bogie {
        direction_is_positive(assembly_direction)
    } else {
        !get_boolean(data, BOGIE_DIRECTION_KEY)
    }
}

/// `BogieFunctionality.rotateBogie`'s change of the data: the assembly direction a new
/// bogie is turned from defaults to `SOUTH`, and `IsForwards` becomes the next value.
/// Returns the new `IsForwards`.
pub fn rotate(data: &mut Compound) -> bool {
    let new_direction = next_forwards(data);
    if !data.contains_key(&key(BOGIE_ASSEMBLY_DIRECTION_KEY)) {
        write_direction(data, BOGIE_ASSEMBLY_DIRECTION_KEY, Direction::South);
    }
    if new_direction {
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(1));
    } else {
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(0));
    }
    new_direction
}

/// Whether a payload holds a `BogeyData` with a `BogeyStyle`: upstream's
/// `getBogeyData` would keep it rather than replace it.
pub fn has_bogey_style(payload: &Compound) -> bool {
    matches!(
        payload.get(&key(BOGEY_DATA_KEY)),
        Some(Tag::Compound(data)) if data.contains_key(&key(BOGEY_STYLE_KEY))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(value: &str) -> Tag {
        Tag::String(value.into())
    }

    #[test]
    fn a_new_bogey_data_names_its_style_and_is_not_upside_down() {
        let data = default_bogey_data("create_bb:single_axle_long");
        assert_eq!(
            data.get(&key(BOGEY_STYLE_KEY)),
            Some(&string("create_bb:single_axle_long"))
        );
        assert_eq!(data.get(&key(UPSIDE_DOWN_KEY)), Some(&Tag::Byte(0)));
        assert_eq!(data.len(), 2);
    }

    #[test]
    fn data_without_a_style_is_replaced_whole() {
        let mut data = Compound::new();
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(1));
        let data = normalized_bogey_data(data, "create_bb:triple_axle_long");
        assert_eq!(
            data.get(&key(BOGEY_STYLE_KEY)),
            Some(&string("create_bb:triple_axle_long"))
        );
        assert_eq!(data.get(&key(BOGIE_DIRECTION_KEY)), None);
    }

    #[test]
    fn data_with_a_style_keeps_its_other_keys() {
        let mut data = default_bogey_data("create_bb:single_axle_long");
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(1));
        let data = normalized_bogey_data(data, "create_bb:other");
        assert_eq!(
            data.get(&key(BOGEY_STYLE_KEY)),
            Some(&string("create_bb:single_axle_long"))
        );
        assert_eq!(data.get(&key(BOGIE_DIRECTION_KEY)), Some(&Tag::Byte(1)));
    }

    #[test]
    fn a_payload_without_bogey_data_starts_from_the_default() {
        let payload = Compound::new();
        let data = payload_bogey_data(&payload, "create_bb:double_axle_long");
        assert_eq!(
            data.get(&key(BOGEY_STYLE_KEY)),
            Some(&string("create_bb:double_axle_long"))
        );
    }

    #[test]
    fn a_payload_round_trips_its_bogey_data() {
        let mut data = default_bogey_data("create_bb:double_axle_long");
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(1));
        let payload = with_bogey_data(data.clone());
        assert_eq!(payload_bogey_data(&payload, "ignored"), data);
        assert!(has_bogey_style(&payload));
    }

    #[test]
    fn a_payload_with_another_tag_under_the_key_starts_from_the_default() {
        let mut payload = Compound::new();
        payload.insert(key(BOGEY_DATA_KEY), Tag::Int(3));
        let data = payload_bogey_data(&payload, "create_bb:single_axle_long");
        assert_eq!(
            data.get(&key(BOGEY_STYLE_KEY)),
            Some(&string("create_bb:single_axle_long"))
        );
        assert!(!has_bogey_style(&payload));
    }

    #[test]
    fn direction_names_are_java_enum_names() {
        assert_eq!(direction_name(Direction::Down), "DOWN");
        assert_eq!(direction_name(Direction::North), "NORTH");
        assert_eq!(direction_name(Direction::South), "SOUTH");
    }

    #[test]
    fn a_missing_or_unknown_assembly_direction_reads_as_the_first_constant() {
        let data = Compound::new();
        assert_eq!(
            read_direction(&data, BOGIE_ASSEMBLY_DIRECTION_KEY),
            Direction::Down
        );
        let mut data = Compound::new();
        data.insert(key(BOGIE_ASSEMBLY_DIRECTION_KEY), string("SIDEWAYS"));
        assert_eq!(
            read_direction(&data, BOGIE_ASSEMBLY_DIRECTION_KEY),
            Direction::Down
        );
    }

    #[test]
    fn assembly_direction_names_match_exactly() {
        let mut data = Compound::new();
        data.insert(key(BOGIE_ASSEMBLY_DIRECTION_KEY), string("SOUTH"));
        assert_eq!(
            read_direction(&data, BOGIE_ASSEMBLY_DIRECTION_KEY),
            Direction::South
        );
        // Java's `Enum.name().equals(value)` is case-sensitive.
        data.insert(key(BOGIE_ASSEMBLY_DIRECTION_KEY), string("south"));
        assert_eq!(
            read_direction(&data, BOGIE_ASSEMBLY_DIRECTION_KEY),
            Direction::Down
        );
        // Another tag type is not a string: `getString` gives "" and the default is taken.
        data.insert(key(BOGIE_ASSEMBLY_DIRECTION_KEY), Tag::Int(2));
        assert_eq!(
            read_direction(&data, BOGIE_ASSEMBLY_DIRECTION_KEY),
            Direction::Down
        );
    }

    #[test]
    fn a_written_direction_reads_back() {
        let mut data = Compound::new();
        write_direction(&mut data, BOGIE_ASSEMBLY_DIRECTION_KEY, Direction::West);
        assert_eq!(
            data.get(&key(BOGIE_ASSEMBLY_DIRECTION_KEY)),
            Some(&string("WEST"))
        );
        assert_eq!(
            read_direction(&data, BOGIE_ASSEMBLY_DIRECTION_KEY),
            Direction::West
        );
    }

    #[test]
    fn north_west_and_up_are_positive() {
        for direction in [Direction::North, Direction::West, Direction::Up] {
            assert!(direction_is_positive(direction), "{direction:?}");
        }
        for direction in [Direction::South, Direction::East, Direction::Down] {
            assert!(!direction_is_positive(direction), "{direction:?}");
        }
    }

    #[test]
    fn a_first_turn_follows_the_assembly_direction() {
        let mut data = Compound::new();
        write_direction(&mut data, BOGIE_ASSEMBLY_DIRECTION_KEY, Direction::North);
        assert!(next_forwards(&data));
        write_direction(&mut data, BOGIE_ASSEMBLY_DIRECTION_KEY, Direction::South);
        assert!(!next_forwards(&data));
    }

    #[test]
    fn a_first_turn_with_no_assembly_direction_is_backwards() {
        // `readEnum` gives DOWN, which is not positive.
        let data = Compound::new();
        assert!(!next_forwards(&data));
    }

    #[test]
    fn later_turns_toggle() {
        let mut data = Compound::new();
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(1));
        assert!(!next_forwards(&data));
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(0));
        assert!(next_forwards(&data));
    }

    #[test]
    fn is_forwards_reads_as_java_get_boolean() {
        let mut data = Compound::new();
        // Any numeric tag is read, cast to a byte.
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Int(5));
        assert!(!next_forwards(&data));
        // (byte) 256 is 0, so it reads false.
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Int(256));
        assert!(next_forwards(&data));
        // A float or double narrows through int first: 2^32 saturates to
        // Integer.MAX_VALUE, whose low byte is 255, so it reads true.
        data.insert(
            key(BOGIE_DIRECTION_KEY),
            Tag::Float(4_294_967_296.0f32.to_bits()),
        );
        assert!(!next_forwards(&data));
        data.insert(
            key(BOGIE_DIRECTION_KEY),
            Tag::Double(4_294_967_296.0f64.to_bits()),
        );
        assert!(!next_forwards(&data));
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::Byte(2));
        assert!(!next_forwards(&data));
        // A non-numeric tag reads 0.
        data.insert(key(BOGIE_DIRECTION_KEY), Tag::String("true".into()));
        assert!(next_forwards(&data));
    }

    #[test]
    fn rotating_a_new_bogie_sets_south_and_the_direction() {
        let mut data = Compound::new();
        assert!(!rotate(&mut data));
        assert_eq!(data.get(&key(BOGIE_DIRECTION_KEY)), Some(&Tag::Byte(0)));
        assert_eq!(
            data.get(&key(BOGIE_ASSEMBLY_DIRECTION_KEY)),
            Some(&string("SOUTH"))
        );
        assert!(rotate(&mut data));
        assert_eq!(data.get(&key(BOGIE_DIRECTION_KEY)), Some(&Tag::Byte(1)));
    }

    #[test]
    fn rotating_keeps_an_existing_assembly_direction() {
        let mut data = Compound::new();
        write_direction(&mut data, BOGIE_ASSEMBLY_DIRECTION_KEY, Direction::North);
        assert!(rotate(&mut data));
        assert_eq!(
            data.get(&key(BOGIE_ASSEMBLY_DIRECTION_KEY)),
            Some(&string("NORTH"))
        );
    }
}
