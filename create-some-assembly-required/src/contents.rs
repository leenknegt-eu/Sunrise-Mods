//! A sandwich's layers: the `someassemblyrequired:sandwich_contents` component and the
//! pure rules over it (J/common/item/sandwich/SandwichContents.java).
//!
//! Layers are handled both as decoded [`ItemStack`]s (where a host is at hand) and as
//! [`Layer`] views over their saved item NBT (where one is not, as in `item_name`).

use crate::ids;
use mod_api::*;

/// The component carrying a sandwich's layers, in order from bottom to top.
pub const CONTENTS: &str = ids::SANDWICH_CONTENTS;

/// The component patch of `stack`.
pub fn patch_of(stack: &ItemStack) -> Compound {
    stack
        .components()
        .map(|c| c.as_nbt().clone())
        .unwrap_or_default()
}

/// The raw list tag of a sandwich's contents, if any.
fn contents_tag(stack: &ItemStack) -> Option<Tag> {
    patch_of(stack).get(&CONTENTS.into()).cloned()
}

/// One layer as its saved item NBT: id, count and optional components.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    nbt: Compound,
}

impl Layer {
    pub fn new(nbt: Compound) -> Self {
        Self { nbt }
    }

    /// The item id (`minecraft:bread`).
    pub fn id(&self) -> String {
        match self.nbt.get(&"id".into()) {
            Some(Tag::String(text)) => text.to_string_lossy(),
            _ => String::new(),
        }
    }

    /// The layer's component patch.
    pub fn components(&self) -> Option<&Compound> {
        match self.nbt.get(&"components".into()) {
            Some(Tag::Compound(patch)) => Some(patch),
            _ => None,
        }
    }

    /// One component of the layer's patch.
    pub fn component(&self, id: &str) -> Option<&Tag> {
        self.components()?.get(&id.into())
    }

    /// `ItemStack.matches`: same item and same components.
    pub fn matches(&self, other: &Layer) -> bool {
        self.id() == other.id() && self.components() == other.components()
    }

    /// The stack this layer saved, decoded.
    pub fn to_stack(&self, host: &dyn Host) -> Option<ItemStack> {
        ItemStack::from_nbt(host, &self.nbt)
    }
}

/// The raw layers of `stack`, without a host.
pub fn layers(stack: &ItemStack) -> Vec<Layer> {
    match contents_tag(stack) {
        Some(Tag::List(list)) => list
            .into_iter()
            .filter_map(|entry| match entry {
                Tag::Compound(nbt) => Some(Layer::new(nbt)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The `someassemblyrequired:sandwich_contents` component, for reading a stack view.
pub struct ContentsComponent;

impl Component for ContentsComponent {
    type Value = Vec<Layer>;

    fn id(&self) -> &str {
        CONTENTS
    }

    fn decode(&self, value: &Tag) -> Option<Self::Value> {
        let Tag::List(list) = value else {
            return None;
        };
        list.iter()
            .map(|entry| match entry {
                Tag::Compound(nbt) => Some(Layer::new(nbt.clone())),
                _ => None,
            })
            .collect()
    }

    fn encode(&self, value: Self::Value) -> Tag {
        layers_tag(&value)
    }
}

/// A layer list's saved tag.
pub fn layers_tag(layers: &[Layer]) -> Tag {
    Tag::List(
        layers
            .iter()
            .map(|l| Tag::Compound(l.nbt.clone()))
            .collect(),
    )
}

/// The layers of `stack`, decoded.
pub fn get(host: &dyn Host, stack: &ItemStack) -> Vec<ItemStack> {
    layers(stack)
        .iter()
        .filter_map(|layer| layer.to_stack(host))
        .collect()
}

/// `stack` with its contents component set to `layers` (an empty list when empty).
pub fn with_layers(stack: &ItemStack, layers: &[Layer]) -> ItemStack {
    let mut patch = patch_of(stack);
    patch.insert(CONTENTS.into(), layers_tag(layers));
    let mut out = stack.clone();
    let _ = out.set_components(patch);
    out
}

/// `stack` with its contents component set to `items`.
pub fn with_contents(host: &dyn Host, stack: &ItemStack, items: &[ItemStack]) -> ItemStack {
    let layers: Vec<Layer> = items
        .iter()
        .filter_map(|item| item.to_nbt(host))
        .map(Layer::new)
        .collect();
    with_layers(stack, &layers)
}

/// A layer list's total height, by item id.
pub fn total_height_of_layers(layers: &[Layer]) -> i32 {
    let table = crate::ingredients::table();
    layers
        .iter()
        .map(|layer| {
            table
                .entry(&layer.id())
                .map(|ingredient| ingredient.height())
                .unwrap_or(1)
        })
        .sum()
}

/// `SandwichContents.concat` over raw layers: appends single copies of `to_add`.
/// Refuses an empty stack, as upstream throws `IllegalArgumentException`.
pub fn concat_layers(layers: &[Layer], to_add: &[Layer]) -> Option<Vec<Layer>> {
    if to_add.iter().any(|layer| layer.id().is_empty()) {
        return None;
    }
    let mut out = layers.to_vec();
    for layer in to_add {
        let mut nbt = layer.nbt.clone();
        nbt.insert("count".into(), Tag::Int(1));
        out.push(Layer::new(nbt));
    }
    Some(out)
}

/// `SandwichContents.dropLast`.
pub fn drop_last<T: Clone>(items: &[T]) -> Vec<T> {
    let mut out = items.to_vec();
    out.pop();
    out
}

/// `SandwichItem.of`: always a sandwich item, flattening any sandwich's own layers.
/// Refuses a stack whose count is not one, as upstream throws.
pub fn of(host: &dyn Host, items: &[ItemStack]) -> Option<ItemStack> {
    let mut flattened: Vec<ItemStack> = Vec::new();
    for item in items {
        if item.count() != 1 {
            return None;
        }
        if item.item().id(host) == Some(ids::SANDWICH_ITEM) {
            flattened.extend(get(host, item));
        } else {
            flattened.push(item.clone());
        }
    }
    let key = host.item_key(&Identifier::parse(ids::SANDWICH_ITEM).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    Some(with_contents(host, &stack, &flattened))
}

/// How many layers are in `tag` (`SandwichContents.countItems`).
pub fn count_in_tag(is_in_tag: &dyn Fn(&str, &str) -> bool, layers: &[Layer], tag: &str) -> usize {
    layers
        .iter()
        .filter(|layer| is_in_tag(&layer.id(), tag))
        .count()
}

/// `SandwichContents.isBurger`: more buns than other bread.
pub fn is_burger_of(is_in_tag: &dyn Fn(&str, &str) -> bool, layers: &[Layer]) -> bool {
    let bun_count = count_in_tag(is_in_tag, layers, ids::BURGER_BUNS);
    let bread_count = count_in_tag(is_in_tag, layers, ids::SANDWICH_BREAD);
    bun_count > bread_count.saturating_sub(bun_count)
}

/// `isBurger` over decoded stacks.
pub fn is_burger(is_in_tag: &dyn Fn(ItemKey, &str) -> bool, items: &[ItemStack]) -> bool {
    let bun_count = items
        .iter()
        .filter(|item| is_in_tag(item.item(), ids::BURGER_BUNS))
        .count();
    let bread_count = items
        .iter()
        .filter(|item| is_in_tag(item.item(), ids::SANDWICH_BREAD))
        .count();
    bun_count > bread_count.saturating_sub(bun_count)
}

/// `hasTopAndBottomBread`.
pub fn has_top_and_bottom_bread_of(
    is_in_tag: &dyn Fn(&str, &str) -> bool,
    layers: &[Layer],
) -> bool {
    let (Some(first), Some(last)) = (layers.first(), layers.last()) else {
        return false;
    };
    is_in_tag(&first.id(), ids::SANDWICH_BREAD) && is_in_tag(&last.id(), ids::SANDWICH_BREAD)
}

/// `SandwichContents.isDoubleDecker`.
pub fn is_double_decker_of(is_in_tag: &dyn Fn(&str, &str) -> bool, layers: &[Layer]) -> bool {
    if layers.len() < 5
        || !has_top_and_bottom_bread_of(is_in_tag, layers)
        || is_in_tag(&layers[1].id(), ids::SANDWICH_BREAD)
        || is_in_tag(&layers[layers.len() - 2].id(), ids::SANDWICH_BREAD)
    {
        return false;
    }
    layers
        .iter()
        .filter(|layer| is_in_tag(&layer.id(), ids::SANDWICH_BREAD))
        .count()
        == 3
}

/// The distinct layers, keeping the first of each (`List.equals` order not needed).
#[cfg(test)]
mod tests {
    use super::*;

    fn layer(id: &str) -> Layer {
        Layer::new(Compound::from_iter([
            ("id".into(), Tag::String(id.into())),
            ("count".into(), Tag::Int(1)),
        ]))
    }

    #[test]
    fn drop_last_removes_the_top_layer() {
        assert!(drop_last::<Layer>(&[]).is_empty());
        assert_eq!(drop_last(&[layer("a"), layer("b")]), [layer("a")]);
    }

    #[test]
    fn layers_read_id_and_count() {
        let l = layer("minecraft:bread");
        assert_eq!(l.id(), "minecraft:bread");
        assert!(l.components().is_none());
    }

    #[test]
    fn concat_refuses_empty_layers() {
        let empty = Layer::new(Compound::new());
        assert!(concat_layers(&[], &[empty]).is_none());
        let joined = concat_layers(&[layer("a")], &[layer("b")]).unwrap();
        assert_eq!(joined.len(), 2);
    }

    #[test]
    fn a_sandwich_has_bread_on_both_ends() {
        let tags =
            |id: &str, tag: &str| tag == ids::SANDWICH_BREAD && matches!(id, "bread" | "toast");
        assert!(has_top_and_bottom_bread_of(
            &tags,
            &[layer("bread"), layer("x"), layer("bread")]
        ));
        assert!(!has_top_and_bottom_bread_of(
            &tags,
            &[layer("x"), layer("bread")]
        ));
        assert!(!has_top_and_bottom_bread_of(&tags, &[]));
    }

    #[test]
    fn a_double_decker_has_three_breads_and_no_bread_inside() {
        let tags = |id: &str, tag: &str| tag == ids::SANDWICH_BREAD && id == "bread";
        let double = [
            layer("bread"),
            layer("a"),
            layer("bread"),
            layer("b"),
            layer("bread"),
        ];
        assert!(is_double_decker_of(&tags, &double));
        // Bread right under the top is not a double decker.
        let not = [
            layer("bread"),
            layer("a"),
            layer("bread"),
            layer("bread"),
            layer("bread"),
        ];
        assert!(!is_double_decker_of(&tags, &not));
        // Too short.
        assert!(!is_double_decker_of(
            &tags,
            &[layer("bread"), layer("a"), layer("bread")]
        ));
    }

    #[test]
    fn a_burger_needs_more_buns_than_bread() {
        let tags = |id: &str, tag: &str| match tag {
            t if t == ids::BURGER_BUNS => id == "bun",
            t if t == ids::SANDWICH_BREAD => id == "bun" || id == "bread",
            _ => false,
        };
        assert!(is_burger_of(&tags, &[layer("bun"), layer("bun")]));
        assert!(!is_burger_of(
            &tags,
            &[layer("bun"), layer("bread"), layer("bread")]
        ));
    }
}
