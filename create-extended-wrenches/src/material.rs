//! The wrench material component and the helpers `ExtendedWrenchItem` has in Java.
//!
//! Upstream stores a `Map<WrenchPart, Holder<WrenchMaterial>>` in the component
//! `extendedwrenches:wrench_material`. Sunrise's mod SDK registers namespaced NBT component
//! types, so this port keeps the same component id and the same NBT shape
//! (`{"parts": {"head": "extendedwrenches:iron_head", ...}}`); only the material's registry
//! holder is replaced by the material's id string.
//!
//! The material registry itself (`extendedwrenches:wrench_material`) is declared in
//! `lib.rs`; each entry is `{"part": "head", "texture": "extendedwrenches:item/..."}`.

use mod_api::{Component, Compound, ItemKey, ItemStack, StackError, Tag};

/// The component holding the per-part material ids (`ExtendedWrenchesData.WRENCH_MATERIAL_COMPONENT`).
pub const MATERIAL_COMPONENT: &str = "extendedwrenches:wrench_material";

/// `WrenchPart`: the four customizable parts, in upstream's declaration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WrenchPart {
    Head,
    Handle,
    Cog,
    Axis,
}

impl WrenchPart {
    /// Every part, in upstream's order (`WrenchPart.values()`).
    pub const ALL: [WrenchPart; 4] = [Self::Head, Self::Handle, Self::Cog, Self::Axis];

    /// The `StringRepresentable` name (`getSerializedName`), also the key in the component.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Handle => "handle",
            Self::Cog => "cog",
            Self::Axis => "axis",
        }
    }

    /// The part with this name, if any.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.name() == name)
    }

    /// The material a part has when the component says nothing: the look of the shipped
    /// extended wrench model (`ExtendedWrenchItem.hasMaterial`).
    pub const fn default_material(self) -> &'static str {
        match self {
            Self::Head => "extendedwrenches:gold_head",
            Self::Handle => "extendedwrenches:dark_oak_handle",
            Self::Cog => "extendedwrenches:spruce_cog",
            Self::Axis => "extendedwrenches:andesite_axis",
        }
    }
}

/// One datapack material entry (`WrenchMaterial(texture, part)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrenchMaterial {
    /// The texture id, `extendedwrenches:item/extended_wrench/head_materials/iron`.
    pub texture: String,
    /// The part it dresses.
    pub part: WrenchPart,
}

impl WrenchMaterial {
    /// Decode a loaded `extendedwrenches:wrench_material` entry's fields. An unknown part or
    /// a non-string texture is refused, as upstream's codec refuses the entry.
    pub fn from_values(
        texture: Option<&mod_api::DatapackValue>,
        part: Option<&mod_api::DatapackValue>,
    ) -> Option<Self> {
        let part = part?.as_text().and_then(WrenchPart::from_name)?;
        let texture = texture?.as_text()?.to_owned();
        Some(Self { texture, part })
    }
}

/// `WrenchMaterialComponent`: the material id per part, read from and written to
/// `extendedwrenches:wrench_material`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WrenchMaterialComponent {
    parts: std::collections::BTreeMap<WrenchPart, String>,
}

impl WrenchMaterialComponent {
    /// No material chosen; every part shows its default (`WrenchMaterialComponent.empty`).
    pub fn empty() -> Self {
        Self::default()
    }

    /// Whether the component names a material for `part` (`partPresent`).
    pub fn part_present(&self, part: WrenchPart) -> bool {
        self.parts.contains_key(&part)
    }

    /// The material id for `part`, if one is set (`getMaterialHolder`, the id alone).
    pub fn material(&self, part: WrenchPart) -> Option<&str> {
        self.parts.get(&part).map(String::as_str)
    }

    /// A copy with `part` set to `material` (`withChangedMaterial`).
    pub fn with_changed_material(&self, part: WrenchPart, material: &str) -> Self {
        let mut next = self.clone();
        next.parts.insert(part, material.to_owned());
        next
    }

    /// Decode `{"parts": {"<part>": "<material id>"}}`. As upstream's enum codec, a part name
    /// it doesn't have refuses the whole component, as a non-string material does.
    pub fn decode(tag: &Tag) -> Option<Self> {
        let Tag::Compound(root) = tag else {
            return None;
        };
        let Tag::Compound(parts) = root.get(&"parts".into())? else {
            return None;
        };
        let mut decoded = Self::empty();
        for (name, value) in parts.iter() {
            let part = WrenchPart::from_name(&name.to_string_lossy())?;
            let Tag::String(material) = value else {
                return None;
            };
            decoded.parts.insert(part, material.to_string_lossy());
        }
        Some(decoded)
    }

    /// Encode as `{"parts": {...}}`, upstream's persistent codec shape.
    pub fn encode(&self) -> Tag {
        let mut parts = Compound::new();
        for (part, material) in &self.parts {
            parts.insert(part.name().into(), Tag::String(material.as_str().into()));
        }
        let mut root = Compound::new();
        root.insert("parts".into(), Tag::Compound(parts));
        Tag::Compound(root)
    }
}

/// The typed descriptor of the material component.
pub struct MaterialComponent;

impl Component for MaterialComponent {
    type Value = WrenchMaterialComponent;

    fn id(&self) -> &str {
        MATERIAL_COMPONENT
    }

    fn decode(&self, value: &Tag) -> Option<Self::Value> {
        WrenchMaterialComponent::decode(value)
    }

    fn encode(&self, value: Self::Value) -> Tag {
        value.encode()
    }
}

/// The material component on `stack`, or the empty one (`getOrDefault`).
pub fn materials(stack: &ItemStack) -> WrenchMaterialComponent {
    stack
        .get(&MaterialComponent)
        .unwrap_or_else(WrenchMaterialComponent::empty)
}

/// `ExtendedWrenchItem.hasMaterial`: whether `stack` already carries `material` on `part`,
/// counting the shipped default look as present when the component says nothing.
pub fn has_material(stack: &ItemStack, part: WrenchPart, material: Option<&str>) -> bool {
    let Some(material) = material else {
        return false;
    };
    let materials = materials(stack);
    if materials.material(part) == Some(material) {
        return true;
    }
    if !materials.part_present(part) {
        return material == part.default_material();
    }
    false
}

/// `ExtendedWrenchItem.swapMaterial`: set `part`'s material on `stack`.
pub fn swap_material(
    stack: &mut ItemStack,
    part: WrenchPart,
    material: &str,
) -> Result<(), StackError> {
    let materials = materials(stack).with_changed_material(part, material);
    stack.set(&MaterialComponent, materials)
}

/// `ExtendedWrenchItem.convertWrench`: Create's wrench becomes a fresh extended wrench (its
/// components are not kept, as upstream); anything else is copied unchanged.
pub fn convert_wrench(
    stack: &ItemStack,
    create_wrench: ItemKey,
    extended_wrench: ItemKey,
) -> ItemStack {
    if stack.item() == create_wrench {
        return ItemStack::new(extended_wrench, 1).unwrap_or_else(|| stack.clone());
    }
    stack.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::Identifier;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = ["extendedwrenches:extended_wrench", "create:wrench"]
            .iter()
            .map(|id| Identifier::parse(id).unwrap())
            .collect::<Vec<Identifier>>();
        host.registries.resolve_items(ids).unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    #[test]
    fn part_names_match_upstream() {
        for part in WrenchPart::ALL {
            assert_eq!(WrenchPart::from_name(part.name()), Some(part));
        }
        assert_eq!(WrenchPart::from_name("not_a_part"), None);
    }

    #[test]
    fn the_component_round_trips_upstreams_nbt_shape() {
        let component = WrenchMaterialComponent::empty()
            .with_changed_material(WrenchPart::Head, "extendedwrenches:iron_head")
            .with_changed_material(WrenchPart::Cog, "extendedwrenches:oak_cog");
        let tag = component.encode();
        assert_eq!(
            tag.get("parts").and_then(|p| p.get("head")),
            Some(&Tag::String("extendedwrenches:iron_head".into()))
        );
        assert_eq!(WrenchMaterialComponent::decode(&tag), Some(component));
    }

    #[test]
    fn a_malformed_component_is_refused() {
        assert_eq!(WrenchMaterialComponent::decode(&Tag::Int(3)), None);
        assert_eq!(
            WrenchMaterialComponent::decode(&Tag::Compound(Compound::new())),
            None
        );
        let mut parts = Compound::new();
        parts.insert(
            "head".into(),
            Tag::String("extendedwrenches:iron_head".into()),
        );
        parts.insert(
            "not_a_part".into(),
            Tag::String("extendedwrenches:oak_cog".into()),
        );
        let mut root = Compound::new();
        root.insert("parts".into(), Tag::Compound(parts.clone()));
        assert_eq!(WrenchMaterialComponent::decode(&Tag::Compound(root)), None);
        parts.remove(&"not_a_part".into());
        let mut root = Compound::new();
        root.insert("parts".into(), Tag::Compound(parts));
        let decoded = WrenchMaterialComponent::decode(&Tag::Compound(root)).unwrap();
        assert_eq!(
            decoded.material(WrenchPart::Head),
            Some("extendedwrenches:iron_head")
        );
    }

    #[test]
    fn the_default_look_counts_as_a_material_until_the_part_is_changed() {
        let host = host();
        let wrench = stack(&host, "extendedwrenches:extended_wrench", 1);
        assert!(has_material(
            &wrench,
            WrenchPart::Head,
            Some("extendedwrenches:gold_head")
        ));
        assert!(has_material(
            &wrench,
            WrenchPart::Handle,
            Some("extendedwrenches:dark_oak_handle")
        ));
        assert!(has_material(
            &wrench,
            WrenchPart::Cog,
            Some("extendedwrenches:spruce_cog")
        ));
        assert!(has_material(
            &wrench,
            WrenchPart::Axis,
            Some("extendedwrenches:andesite_axis")
        ));
        assert!(!has_material(
            &wrench,
            WrenchPart::Head,
            Some("extendedwrenches:iron_head")
        ));
        assert!(!has_material(&wrench, WrenchPart::Head, None));

        let mut changed = wrench.clone();
        swap_material(&mut changed, WrenchPart::Head, "extendedwrenches:iron_head").unwrap();
        assert!(has_material(
            &changed,
            WrenchPart::Head,
            Some("extendedwrenches:iron_head")
        ));
        // Once the part is present, the default no longer counts.
        assert!(!has_material(
            &changed,
            WrenchPart::Head,
            Some("extendedwrenches:gold_head")
        ));
    }

    #[test]
    fn swapping_keeps_the_other_parts() {
        let host = host();
        let mut wrench = stack(&host, "extendedwrenches:extended_wrench", 1);
        swap_material(&mut wrench, WrenchPart::Head, "extendedwrenches:iron_head").unwrap();
        swap_material(&mut wrench, WrenchPart::Axis, "extendedwrenches:bone_axis").unwrap();
        assert_eq!(
            materials(&wrench).material(WrenchPart::Head),
            Some("extendedwrenches:iron_head")
        );
        assert_eq!(
            materials(&wrench).material(WrenchPart::Axis),
            Some("extendedwrenches:bone_axis")
        );
        assert_eq!(materials(&wrench).material(WrenchPart::Handle), None);
    }

    #[test]
    fn only_creates_wrench_is_converted_and_it_loses_its_components() {
        let host = host();
        let create = host
            .item_key(&Identifier::parse("create:wrench").unwrap())
            .unwrap();
        let extended = host
            .item_key(&Identifier::parse("extendedwrenches:extended_wrench").unwrap())
            .unwrap();
        let mut original = stack(&host, "create:wrench", 1);
        swap_material(
            &mut original,
            WrenchPart::Head,
            "extendedwrenches:iron_head",
        )
        .unwrap();
        let converted = convert_wrench(&original, create, extended);
        assert_eq!(converted.item(), extended);
        assert_eq!(converted.count(), 1);
        assert_eq!(materials(&converted).material(WrenchPart::Head), None);

        let mut own = stack(&host, "extendedwrenches:extended_wrench", 1);
        swap_material(&mut own, WrenchPart::Cog, "extendedwrenches:oak_cog").unwrap();
        let kept = convert_wrench(&own, create, extended);
        assert_eq!(
            materials(&kept).material(WrenchPart::Cog),
            Some("extendedwrenches:oak_cog")
        );
    }

    #[test]
    fn a_material_entry_decodes_its_part_and_texture() {
        let text = |text: &str| mod_api::DatapackValue::Text(text.into());
        assert_eq!(
            WrenchMaterial::from_values(
                Some(&text(
                    "extendedwrenches:item/extended_wrench/axis_materials/bone"
                )),
                Some(&text("axis")),
            ),
            Some(WrenchMaterial {
                texture: "extendedwrenches:item/extended_wrench/axis_materials/bone".into(),
                part: WrenchPart::Axis,
            })
        );
        // Upstream's codec refuses a part its enum doesn't have.
        assert_eq!(
            WrenchMaterial::from_values(Some(&text("x:y")), Some(&text("not_a_part"))),
            None
        );
        // Missing fields are refused too.
        assert_eq!(WrenchMaterial::from_values(Some(&text("x:y")), None), None);
    }
}
