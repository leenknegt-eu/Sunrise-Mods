//! What a dye does to what it touches (`ColoringFanProcessingType`): items take the colour by the
//! mod's `coloring` recipes or by the crafting recipes with the dye, living things by their wool,
//! shell or collar and by what they wear. Air through a dye fluid, and the fluid itself, colour.

use crate::fan_recipes;
use mod_api::{
    BlockKey, BlockPart, Compound, DataMap, EntityInsideEvent, EntityRef, EquipmentSlot, FluidKey,
    Host, Identifier, ItemStack, LevelRandomHost, LevelRef, LivingRef,
    RecipeInput, ServerHost, SoundSource, Tag,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// `DyeColor`: its name and texture colour, in the order of its ids.
pub const COLOURS: [(&str, u32); 16] = [
    ("white", 0xF9_FFFE),
    ("orange", 0xF9_801D),
    ("magenta", 0xC7_4EBD),
    ("light_blue", 0x3A_B3DA),
    ("yellow", 0xFE_D83D),
    ("lime", 0x80_C71F),
    ("pink", 0xF3_8BAA),
    ("gray", 0x47_4F52),
    ("light_gray", 0x9D_9D97),
    ("cyan", 0x16_9C9C),
    ("purple", 0x89_32B8),
    ("blue", 0x3C_44AA),
    ("brown", 0x83_5432),
    ("green", 0x5E_7C16),
    ("red", 0xB0_2E26),
    ("black", 0x1D_1D21),
];

/// Items no crafting recipe colours in bulk.
const NOT_APPLICABLE: &str = "create_dragons_plus:not_applicable_for_coloring";
/// `AllConfigs.server().kinetics.fanProcessingTime`, Create's default.
const FAN_TIME: i32 = 150;
/// `CONTACT_COLORING_COOLDOWN`.
const COOLDOWN: i32 = 10;
/// How many crafting results are kept; past it they are looked up anew.
const KEPT: usize = 4_096;

/// One of [`COLOURS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Colour(pub u8);

impl Colour {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..COLOURS.len() as u8).map(Self)
    }

    pub fn name(self) -> &'static str {
        COLOURS[usize::from(self.0)].0
    }

    pub fn rgb(self) -> [f32; 3] {
        let rgb = COLOURS[usize::from(self.0)].1;
        [16, 8, 0].map(|shift| ((rgb >> shift) & 0xFF) as f32 / 255.0)
    }

    /// The dye variant's id, as recipes and data maps name it.
    pub fn id(self) -> String {
        format!("minecraft:{}", self.name())
    }

    /// The mod's fluid and liquid block of this colour.
    pub fn fluid(self) -> String {
        format!("create_dragons_plus:{}_dye", self.name())
    }
}

/// `fan_processing_catalysts/coloring`: the colour a fluid or block gives the air. The player's
/// jar and data packs hold the values.
macro_rules! catalysts {
    ($name:ident, $entry:ty) => {
        pub struct $name;
        impl DataMap for $name {
            type Entry = $entry;
            type Value = String;
            fn id(&self) -> &str {
                "create_dragons_plus:fan_processing_catalysts/coloring"
            }
            fn decode(&self, value: &Tag) -> Option<String> {
                match value {
                    Tag::String(id) => Some(id.to_string_lossy()),
                    _ => None,
                }
            }
        }
    };
}
catalysts!(FluidCatalysts, FluidKey);
catalysts!(BlockCatalysts, BlockKey);

/// Whether air through this fluid or block takes `colour`.
pub fn is_catalyst(host: &dyn Host, colour: Colour, fluid: Option<FluidKey>, block: BlockKey) -> bool {
    let id = colour.id();
    fluid.and_then(|fluid| fluid.data(host, &FluidCatalysts).ok().flatten()).as_ref() == Some(&id)
        || block.data(host, &BlockCatalysts).ok().flatten() == Some(id)
}

// Items -------------------------------------------------------------------------------------------

/// The crafting results found, by colour and item, each for a stack's components.
type Crafted = HashMap<(Colour, mod_api::ItemKey), Vec<(ItemStack, Option<ItemStack>)>>;

thread_local! {
    /// The results found since a data load, and which load that was.
    static CRAFTED: RefCell<(u64, usize, Crafted)> = RefCell::new((0, 0, HashMap::new()));
}

/// What one of `stack` becomes with the dye on a crafting grid: alone with it, or eight around it
/// (`processByCrafting`).
fn crafted(host: &dyn Host, level: LevelRef, colour: Colour, stack: &ItemStack) -> Option<ItemStack> {
    let load = fan_recipes::generation();
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    let at = (colour, one.item());
    let known = CRAFTED.with_borrow_mut(|(of, count, found)| {
        if *of != load || *count >= KEPT {
            (*of, *count) = (load, 0);
            found.clear();
        }
        found.get(&at)?.iter().find(|(from, _)| *from == one).map(|(_, to)| to.clone())
    });
    if let Some(known) = known {
        return known;
    }
    let made = craft(host, level, colour, &one);
    CRAFTED.with_borrow_mut(|(_, count, found)| {
        *count += 1;
        found.entry(at).or_default().push((one, made.clone()));
    });
    made
}

fn craft(host: &dyn Host, level: LevelRef, colour: Colour, one: &ItemStack) -> Option<ItemStack> {
    let tag = Identifier::parse(NOT_APPLICABLE).ok().and_then(|id| host.tags().key(&id));
    if tag.and_then(|tag| host.tags().is_in_tag(one.item(), tag.typed())) == Some(true) {
        return None;
    }
    let dye = Identifier::parse(&format!("minecraft:{}_dye", colour.name())).ok()?;
    let dye = ItemStack::new(host.item_key(&dye)?, 1)?;
    let kind = Identifier::parse("minecraft:crafting").ok()?;
    let on_grid = |size: (u32, u32), slots: Vec<Option<ItemStack>>, count: u32| {
        let input = RecipeInput::Crafting { width: size.0, height: size.1, slots };
        let made = level.recipe_for(host, &kind, &input).ok()??.output;
        (made.count() == count && made.item() != dye.item()).then_some(made)
    };
    if let Some(made) = on_grid((2, 1), vec![Some(one.clone()), Some(dye.clone())], 1) {
        return Some(made);
    }
    let mut ring = vec![Some(one.clone()); 9];
    ring[4] = Some(dye.clone());
    let mut made = on_grid((3, 3), ring, 8)?;
    made.set_count(1).ok()?;
    Some(made)
}

pub fn can_colour(host: &dyn Host, level: LevelRef, colour: Colour, stack: &ItemStack) -> bool {
    fan_recipes::can_colour(&colour.id(), host, stack) || crafted(host, level, colour, stack).is_some()
}

/// `ColoringFanProcessingType.process`: the whole stack coloured.
pub fn process(host: &dyn Host, level: LevelRef, colour: Colour, stack: &ItemStack) -> Option<Vec<ItemStack>> {
    fan_recipes::colour(&colour.id(), host, stack).or_else(|| {
        let made = crafted(host, level, colour, stack)?;
        fan_recipes::multiplied(host, made, stack.count())
    })
}

// Living things -----------------------------------------------------------------------------------

/// How far a living thing is coloured by the air, and what last touched it.
#[derive(Clone, Copy, Debug, Default)]
struct Dyeing {
    /// The colour of the air, the time left in it and the tick it was last in it.
    air: Option<(Colour, i32, i32)>,
    /// The fluid that last coloured it, and when.
    contact: Option<(Colour, i32)>,
}

thread_local! {
    /// Upstream keeps this in the entity's own data, for which the mod API has no place.
    static DYEING: RefCell<HashMap<EntityRef, (i32, Dyeing)>> = RefCell::new(HashMap::new());
    /// The entities met by dye and dragon breath fluids since the last tick.
    static TOUCHED: RefCell<Vec<(String, u32, Option<Colour>)>> = const { RefCell::new(Vec::new()) };
}

impl Dyeing {
    /// `processColoring`: a tick in the air of `colour`. True once the time in it is over.
    fn blown(&mut self, colour: Colour, now: i32) -> bool {
        let left = match self.air {
            Some((of, left, last)) if of == colour && now > last => Some(left + (now - last - 1)),
            _ => None,
        };
        match left {
            Some(0) => {
                self.air = None;
                true
            }
            Some(left) => {
                self.air = Some((colour, (left - 1).min(FAN_TIME), now));
                false
            }
            None => {
                self.air = Some((colour, FAN_TIME, now));
                false
            }
        }
    }

    /// `canApplyContactColoring`: the same colour works again after ten ticks.
    fn touched(&mut self, colour: Colour, now: i32) -> bool {
        if matches!(self.contact, Some((of, at)) if of == colour && now - at < COOLDOWN) {
            return false;
        }
        self.contact = Some((colour, now));
        true
    }
}

/// Changes what is kept of `entity`, dropping what no longer matters: time out of the air only
/// lengthens it, up to a new start's.
fn dyeing<R>(entity: EntityRef, now: i32, change: impl FnOnce(&mut Dyeing) -> R) -> R {
    DYEING.with_borrow_mut(|all| {
        if all.len() > 256 {
            all.retain(|_, (last, _)| (0..=FAN_TIME).contains(&(now - *last)));
        }
        let kept = all.entry(entity).or_default();
        kept.0 = now;
        change(&mut kept.1)
    })
}

/// The key of a living thing's colour in its saved data (`Sheep`, `Shulker`, `Cat`, `Wolf`).
fn colour_key(kind: &str) -> Option<&'static str> {
    match kind {
        "minecraft:sheep" | "minecraft:shulker" => Some("Color"),
        "minecraft:cat" | "minecraft:wolf" => Some("CollarColor"),
        _ => None,
    }
}

fn is_afraid_of_water(kind: &str) -> bool {
    matches!(kind, "minecraft:enderman" | "minecraft:snow_golem" | "minecraft:blaze")
}

/// `applyColoringImmediately`.
fn colour_living(host: &mut dyn ServerHost, level: LevelRef, living: LivingRef, colour: Colour) {
    let entity = EntityRef::from(living);
    let kind = entity.kind(&*host).and_then(|kind| kind.id(&*host).as_deref().map(str::to_owned));
    if let Some(key) = kind.as_deref().and_then(colour_key) {
        let own = Tag::Byte(colour.0 as i8);
        if let Some(nbt) = entity.nbt(host)
            && nbt.get(&key.into()) != Some(&own)
        {
            // A sheep whose data names no colour is white.
            let _ = entity.merge_nbt(host, Compound::from([(key.into(), own)]));
        }
    }
    for slot in EquipmentSlot::ALL {
        let Some(Some(worn)) = living.with_equipment(&*host, slot, |stack| stack.project()) else {
            continue;
        };
        let made = fan_recipes::first(&colour.id(), &*host, &worn)
            .or_else(|| crafted(&*host, level, colour, &worn));
        if let Some(mut made) = made
            && made.set_count(worn.count()).is_ok()
        {
            let _ = living.set_equipment(host, slot, Some(made));
        }
    }
}

/// `affectEntity`: a tick in coloured air.
pub fn blow_on(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, colour: Colour) {
    if let Some(living) = host.living(entity)
        && let Some(now) = entity.tick_count(&*host)
        && dyeing(entity, now, |kept| kept.blown(colour, now))
    {
        colour_living(host, level, living, colour);
    }
    let kind = entity.kind(&*host).and_then(|kind| kind.id(&*host).as_deref().map(str::to_owned));
    if kind.as_deref().is_some_and(is_afraid_of_water) {
        let _ = entity.hurt(host, "minecraft:drown", 2.0, None, None);
    }
    if entity.is_on_fire(&*host) == Some(true) {
        entity.clear_fire(host);
        if let Some(at) = entity.position(&*host) {
            let pitch = level.with_random(host, |random| {
                1.6 + (random.next_float() - random.next_float()) * 0.4
            });
            let sound = "minecraft:entity.generic.extinguish_fire";
            level.play_sound(host, sound, at, SoundSource::Neutral, 0.7, pitch.unwrap_or(1.6), None);
        }
    }
}

// Fluids in the world -----------------------------------------------------------------------------

/// The liquid block of a dye (`DyeLiquidBlock`), or of dragon breath (`DragonBreathLiquidBlock`).
pub struct Liquid(pub Option<Colour>);

#[mod_api::sunrise_part]
impl BlockPart for Liquid {
    fn entity_inside(&self, level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        let source = {
            let facts = level.block_states();
            event.state.property(&facts, "level").ok().flatten() == Some("0")
        };
        // Only a dye's source colours; dragon breath harms wherever it flows.
        if source || self.0.is_none() {
            let touched = (event.dimension.to_owned(), event.entity as u32, self.0);
            TOUCHED.with_borrow_mut(|all| {
                if !all.contains(&touched) {
                    all.push(touched);
                }
            });
        }
    }
}

/// Colours and harms what met a fluid in `level` since the last tick.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, harm: impl Fn(&mut dyn ServerHost, EntityRef)) {
    let dimension = level.dimension_id();
    let touched: Vec<_> = TOUCHED
        .with_borrow_mut(|all| all.extract_if(.., |(at, ..)| at == dimension).collect());
    for (_, id, colour) in touched {
        let Some(entity) = host.entity(id) else {
            continue;
        };
        let Some(colour) = colour else {
            harm(host, entity);
            continue;
        };
        if let Some(living) = host.living(entity) {
            if let Some(now) = entity.tick_count(&*host)
                && dyeing(entity, now, |kept| kept.touched(colour, now))
            {
                colour_living(host, level, living, colour);
            }
        } else {
            colour_item(host, level, entity, colour);
        }
    }
}

/// `applyContactColoring` of an item lying in dye.
fn colour_item(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef, colour: Colour) {
    let Some(item) = host.item_entity(entity) else {
        return;
    };
    let Some(Some(stack)) = item.with_stack(&*host, |stack| stack.project()) else {
        return;
    };
    let Some(made) = process(&*host, level, colour, &stack) else {
        return;
    };
    let mut made = made.into_iter();
    let Some(first) = made.next() else {
        let _ = entity.discard(host);
        return;
    };
    let _ = item.set_stack(host, Some(first));
    let (Some([x, y, z]), Some(motion)) = (entity.position(&*host), entity.delta_movement(&*host)) else {
        return;
    };
    for more in made {
        let _ = level.spawn_item_with_motion(host, x, y, z, more, motion, 10);
    }
}

/// Forgets every entity (the server stopped).
pub fn forget() {
    DYEING.with_borrow_mut(HashMap::clear);
    TOUCHED.with_borrow_mut(Vec::clear);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::Value;

    #[test]
    fn the_colours_are_those_of_the_mods_own_fluids() {
        for colour in Colour::all() {
            let path = format!(
                "{}/data/create_dragons_plus/sunrise/fluid/{}_dye.json",
                env!("CARGO_MANIFEST_DIR"),
                colour.name()
            );
            let json: Value = mod_api::serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            let tint = json["tint"].as_u64().unwrap() as u32 & 0xFF_FFFF;
            assert_eq!(tint, COLOURS[usize::from(colour.0)].1, "{}", colour.name());
        }
    }

    #[test]
    fn a_data_map_value_is_a_variants_id() {
        let red = Colour(14);
        assert_eq!((red.id(), red.fluid()), ("minecraft:red".into(), "create_dragons_plus:red_dye".into()));
        assert_eq!(FluidCatalysts.decode(&Tag::String("minecraft:red".into())), Some(red.id()));
        assert_eq!(BlockCatalysts.decode(&Tag::Int(1)), None);
    }

    #[test]
    fn a_living_thing_takes_its_colour_after_the_fans_time() {
        let (red, blue) = (Colour(14), Colour(11));
        let mut kept = Dyeing::default();
        let done = (0..400).find(|now| kept.blown(red, *now));
        assert_eq!(done, Some(FAN_TIME + 1));
        // Another colour starts over, and so does the first after it.
        assert!(!kept.blown(red, 500));
        assert!(!kept.blown(blue, 501));
        assert_eq!(kept.air, Some((blue, FAN_TIME, 501)));
        // Ticks spent outside are added back, never past a new start.
        assert!(!kept.blown(blue, 502));
        assert!(!kept.blown(blue, 5_000));
        assert_eq!(kept.air, Some((blue, FAN_TIME, 5_000)));
    }

    #[test]
    fn dye_colours_again_after_ten_ticks() {
        let (red, blue) = (Colour(14), Colour(11));
        let mut kept = Dyeing::default();
        assert!(kept.touched(red, 0));
        assert!(!kept.touched(red, 9));
        assert!(kept.touched(blue, 9));
        assert!(kept.touched(blue, 19));
    }

    #[test]
    fn only_wool_shells_and_collars_have_a_colour() {
        assert_eq!(colour_key("minecraft:sheep"), Some("Color"));
        assert_eq!(colour_key("minecraft:wolf"), Some("CollarColor"));
        assert_eq!(colour_key("minecraft:cow"), None);
        assert!(is_afraid_of_water("minecraft:blaze") && !is_afraid_of_water("minecraft:cow"));
    }
}
