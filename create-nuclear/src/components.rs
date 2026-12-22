//! The mod's custom item components, ported from `CNDataComponents`.
//!
//! Registered through `Hooks::component_types`; each marker implements the
//! SDK's [`mod_api::Component`] so item stacks read and write them typed.

use mod_api::{Component, ComponentType, ComponentTypesEvent, Tag};

use crate::reactor::blueprint::BlueprintData;

/// `CNDataComponents.HEAT`: the heat stored on a reactor blueprint.
pub const HEAT: &str = "createnuclear:heat";
/// `CNDataComponents.REACTOR_BLUE_PRINT_DATA`: the blueprint's rod pattern.
pub const BLUEPRINT_DATA: &str = "createnuclear:reactor_blue_print_data";
/// `CNDataComponents.CLOTH_COLOR`: the dye on a piece of anti-radiation armour.
pub const CLOTH_COLOR: &str = "createnuclear:cloth_color";
/// `CNDataComponents.CLOTH_ITEM`: the cloth stack an armour piece was dyed with.
pub const CLOTH_ITEM: &str = "createnuclear:cloth_item";
/// `CNDataComponents.CHARGE_BIOME_IRRADIATION_EXTRACTOR`: the extractor's charge.
pub const CHARGE: &str = "createnuclear:charge_biome_irradiation_extractor";

/// Declare the component types.
pub fn register(event: &mut ComponentTypesEvent<'_>) {
    for id in [HEAT, BLUEPRINT_DATA, CLOTH_COLOR, CLOTH_ITEM, CHARGE] {
        event.register(ComponentType::new(id));
    }
}

/// The blueprint's pattern component.
#[derive(Clone, Copy, Debug, Default)]
pub struct BlueprintComponent;

impl Component for BlueprintComponent {
    type Value = BlueprintData;
    fn id(&self) -> &str {
        BLUEPRINT_DATA
    }
    fn decode(&self, value: &Tag) -> Option<BlueprintData> {
        BlueprintData::decode(value)
    }
    fn encode(&self, value: BlueprintData) -> Tag {
        value.encode()
    }
}

/// The blueprint's stored heat, a float as upstream's `Codec.FLOAT`.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeatComponent;

impl Component for HeatComponent {
    type Value = f32;
    fn id(&self) -> &str {
        HEAT
    }
    fn decode(&self, value: &Tag) -> Option<f32> {
        match value {
            Tag::Float(bits) => Some(f32::from_bits(*bits)),
            Tag::Double(bits) => Some(f64::from_bits(*bits) as f32),
            Tag::Int(n) => Some(*n as f32),
            _ => None,
        }
    }
    fn encode(&self, value: f32) -> Tag {
        Tag::Float(value.to_bits())
    }
}

/// A cloth colour (`ClothItem.Cloths`), in upstream's declaration order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClothColor {
    White,
    Yellow,
    Red,
    Blue,
    Green,
    Black,
    Orange,
    Purple,
    Brown,
    Pink,
    Cyan,
    LightGray,
    Gray,
    LightBlue,
    Lime,
    Magenta,
    #[default]
    Default,
}

impl ClothColor {
    /// Every colour, upstream's order.
    pub const ALL: [ClothColor; 17] = [
        Self::White,
        Self::Yellow,
        Self::Red,
        Self::Blue,
        Self::Green,
        Self::Black,
        Self::Orange,
        Self::Purple,
        Self::Brown,
        Self::Pink,
        Self::Cyan,
        Self::LightGray,
        Self::Gray,
        Self::LightBlue,
        Self::Lime,
        Self::Magenta,
        Self::Default,
    ];

    /// The serialized name: the dye colour's, `default` for none.
    pub fn name(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Yellow => "yellow",
            Self::Red => "red",
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Black => "black",
            Self::Orange => "orange",
            Self::Purple => "purple",
            Self::Brown => "brown",
            Self::Pink => "pink",
            Self::Cyan => "cyan",
            Self::LightGray => "light_gray",
            Self::Gray => "gray",
            Self::LightBlue => "light_blue",
            Self::Lime => "lime",
            Self::Magenta => "magenta",
            Self::Default => "default",
        }
    }

    /// Parse a serialized name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.name() == name)
    }

    /// The cloth item of this colour, if it has one.
    pub fn cloth_item(self) -> Option<&'static str> {
        if self == Self::Default {
            return None;
        }
        Some(match self {
            Self::White => "createnuclear:white_cloth",
            Self::Yellow => "createnuclear:yellow_cloth",
            Self::Red => "createnuclear:red_cloth",
            Self::Blue => "createnuclear:blue_cloth",
            Self::Green => "createnuclear:green_cloth",
            Self::Black => "createnuclear:black_cloth",
            Self::Orange => "createnuclear:orange_cloth",
            Self::Purple => "createnuclear:purple_cloth",
            Self::Brown => "createnuclear:brown_cloth",
            Self::Pink => "createnuclear:pink_cloth",
            Self::Cyan => "createnuclear:cyan_cloth",
            Self::LightGray => "createnuclear:light_gray_cloth",
            Self::Gray => "createnuclear:gray_cloth",
            Self::LightBlue => "createnuclear:light_blue_cloth",
            Self::Lime => "createnuclear:lime_cloth",
            Self::Magenta => "createnuclear:magenta_cloth",
            Self::Default => unreachable!(),
        })
    }
}

/// The armour's cloth colour component, saved by name.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClothColorComponent;

impl Component for ClothColorComponent {
    type Value = ClothColor;
    fn id(&self) -> &str {
        CLOTH_COLOR
    }
    fn decode(&self, value: &Tag) -> Option<ClothColor> {
        match value {
            Tag::String(name) => ClothColor::from_name(&name.to_string_lossy()),
            _ => None,
        }
    }
    fn encode(&self, value: ClothColor) -> Tag {
        Tag::String(value.name().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactor::blueprint::PatternData;

    #[test]
    fn the_blueprint_component_round_trips() {
        let data = BlueprintData {
            count_cooled_rod: 1,
            count_fuel_rod: 2,
            pattern: vec![PatternData {
                slot: 0,
                stack: None,
            }],
        };
        let tag = BlueprintComponent.encode(data.clone());
        assert_eq!(BlueprintComponent.decode(&tag), Some(data));
    }

    #[test]
    fn heat_round_trips_as_a_float() {
        for heat in [0.0f32, 7.5, 1024.0, -3.25] {
            let tag = HeatComponent.encode(heat);
            assert_eq!(HeatComponent.decode(&tag), Some(heat));
        }
        assert_eq!(HeatComponent.decode(&Tag::String("x".into())), None);
        // An int saved by an old world still reads.
        assert_eq!(HeatComponent.decode(&Tag::Int(12)), Some(12.0));
    }

    #[test]
    fn cloth_colours_keep_upstreams_order_and_names() {
        assert_eq!(ClothColor::ALL.len(), 17);
        assert_eq!(ClothColor::ALL[0], ClothColor::White);
        assert_eq!(ClothColor::ALL[16], ClothColor::Default);
        for color in ClothColor::ALL {
            assert_eq!(ClothColor::from_name(color.name()), Some(color));
        }
        assert_eq!(ClothColor::from_name("nope"), None);
        assert_eq!(
            ClothColor::White.cloth_item(),
            Some("createnuclear:white_cloth")
        );
        assert_eq!(ClothColor::Default.cloth_item(), None);
        let tag = ClothColorComponent.encode(ClothColor::Magenta);
        assert_eq!(ClothColorComponent.decode(&tag), Some(ClothColor::Magenta));
    }
}
