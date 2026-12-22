//! The Printer (`PrinterBlockEntity`): prints the item on the belt or depot two below it from its
//! template, with the fluid in its tank.
//!
//! What a print costs is upstream's default data maps: black dye for addresses, package patterns,
//! copies and written books, any dye for banner patterns, liquid experience for enchanted books,
//! and either for names. The template is set by clicking the printer's front, where upstream has
//! its filter slot.

use crate::machine::{Machine, item_id, one, transmuted};
use crate::registry::{self, component, pools};
use crate::rules::{BOOK, ENCHANTED_BOOK, Leveled, Registry as _, next_level_xp};
use crate::{addons, clicks, goggles, legacy, tank};
use mod_api::serde_json::Value;
use mod_api::{
    AnalogOutputEvent, BlockEntityTickEvent, BlockPart, Compound, FluidKey, HasAnalogOutputEvent, HostBlockStates,
    HostSide, Identifier, InteractionResult, ItemKey, ItemStack, LevelHost, LevelRandomHost,
    ReloadContext, ServerHost, Tag, UseItemOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashSet;

pub const PRINTER: &str = "create_enchantment_industry:printer";
pub const RECIPE_TYPE: &str = "create_enchantment_industry:printing";
pub const CAPACITY: u32 = 4000;

/// Where the template is kept (`PrinterBehaviour.TEMPLATE`).
pub const TEMPLATE: &str = "PrintingTemplate";
/// `PrinterBlockEntity`'s `ProcessingTicks`.
const PROCESSING_TICKS: &str = "ProcessingTicks";

/// What comparators last read: they are told when it changes.
const SIGNAL: &str = "Signal";

/// Ticks one print takes (`PrinterBlockEntity.PROCESSING_TIME`).
const PRINT_TICKS: i32 = 50;
/// The tick a print finishes on (`onItemHeld`: `processingTicks == 5`).
const PRINT_AT: i32 = 5;

// What fluids print -------------------------------------------------------------------------------

/// The dye fluids (`CEIDyeFluids`), and the colour a name printed with each gets.
const DYES: [(&str, &str); 16] = [
    ("black", "#000000"),
    ("blue", "#0000FF"),
    ("brown", "#8B4513"),
    ("cyan", "#00FFFF"),
    ("gray", "#808080"),
    ("green", "#00FF00"),
    ("light_blue", "#9AC0CD"),
    ("light_gray", "#D3D3D3"),
    ("lime", "#BFFF00"),
    ("magenta", "#FF00FF"),
    ("orange", "#FF681F"),
    ("pink", "#FF69B4"),
    ("purple", "#A020F0"),
    ("red", "#FF0000"),
    ("white", "#FFFFFF"),
    ("yellow", "#FFFF00"),
];

/// What the fluid in the tank is to a printer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// The tank is empty.
    None,
    Experience,
    /// The index of a colour in [`DYES`].
    Dye(usize),
    Other,
}

impl Ink {
    /// By the fluid's id, or by the `c:dyes/<colour>` tag it is in.
    pub fn of(fluid: Option<&str>, tagged: impl Fn(&str) -> bool) -> Self {
        let Some(fluid) = fluid else {
            return Self::None;
        };
        if tank::is_experience(fluid) {
            return Self::Experience;
        }
        let named = fluid
            .strip_prefix("create_dragons_plus:")
            .and_then(|name| name.strip_suffix("_dye"));
        DYES.iter()
            .position(|(colour, _)| named == Some(colour) || tagged(colour))
            .map_or(Self::Other, Self::Dye)
    }

    /// The colour of a name printed with it.
    pub fn hex(self) -> Option<&'static str> {
        match self {
            Self::Dye(dye) => DYES.get(dye).map(|dye| dye.1),
            _ => None,
        }
    }

    pub fn colour(self) -> Option<&'static str> {
        match self {
            Self::Dye(dye) => DYES.get(dye).map(|dye| dye.0),
            _ => None,
        }
    }

    /// The fluid in a printer's tank, read on either side.
    pub fn in_tank(host: &dyn mod_api::Host, data: &Compound) -> Self {
        let (fluid, _) = tank::read(data, 0);
        let key = fluid.as_deref().and_then(|id| host.fluid_key(id));
        Self::of(fluid.as_deref(), |colour| is_dye(host, key, colour))
    }
}

fn is_dye(host: &dyn mod_api::Host, fluid: Option<FluidKey>, colour: &str) -> bool {
    let tag = Identifier::parse(&format!("c:dyes/{colour}"))
        .ok()
        .and_then(|id| host.tags().key(&id));
    match (fluid, tag) {
        (Some(fluid), Some(tag)) => host.tags().fluid_in_tag(fluid, tag.typed()) == Some(true),
        _ => false,
    }
}

// Templates ---------------------------------------------------------------------------------------

/// What a template prints (the `PrintingBehaviour`s).
#[derive(Clone, Debug, PartialEq)]
pub enum Printing {
    /// A package's address, on any package.
    Address(String),
    /// A package's looks: other packages become this item.
    Pattern(String),
    /// A copy of the template, from this item.
    Copy { from: &'static str },
    /// A Name Tag's name, on anything.
    Name(Tag),
    /// An Enchanted Book, for this much experience.
    EnchantedBook { cost: u32 },
    WrittenBook { pages: u32 },
    /// A banner's one pattern, on another banner.
    Banner(Tag),
    /// Whatever a `printing` recipe makes with the template.
    Recipe,
}

impl Printing {
    /// What one print takes of the fluid in the tank; 0 when it can't print with it.
    pub fn cost(&self, ink: Ink) -> u32 {
        let black = |amount| if ink.colour() == Some("black") { amount } else { 0 };
        match self {
            Self::Address(_) | Self::Copy { .. } => black(10),
            Self::Pattern(_) => black(100),
            Self::WrittenBook { pages } => black(pages.saturating_mul(10)),
            Self::Name(_) => match ink {
                Ink::Dye(_) => 250,
                Ink::Experience => 10,
                _ => 0,
            },
            Self::EnchantedBook { cost } if ink == Ink::Experience => *cost,
            Self::Banner(_) if matches!(ink, Ink::Dye(_)) => 100,
            Self::EnchantedBook { .. } | Self::Banner(_) | Self::Recipe => 0,
        }
    }

    /// `isValid`: a book dearer than a full tank never prints, so its items pass.
    pub fn is_valid(&self, ink: Ink) -> bool {
        match self {
            Self::EnchantedBook { cost: 0 } => false,
            Self::EnchantedBook { .. } | Self::WrittenBook { .. } => {
                ink == Ink::None || (1..=CAPACITY).contains(&self.cost(ink))
            }
            _ => true,
        }
    }

    /// The level event of a finished print: a turned page, or an anvil. A book has a sound.
    fn event(&self) -> Option<i32> {
        match self {
            Self::Name(_) => Some(1030),
            Self::EnchantedBook { .. } | Self::Recipe => None,
            _ => Some(1043),
        }
    }
}

/// `PackageItem`.
pub fn is_package(item: &str) -> bool {
    item.starts_with("create:") && (item.ends_with("_package") || item.contains("_package_"))
}

/// The items Create's own "copy onto a blank one" recipe takes (`SupportsItemCopying`), and what
/// has to be on them for that.
fn copied_component(item: &str) -> Option<(&'static str, &'static str)> {
    match item {
        "create:clipboard" => Some(("create:clipboard", "create:clipboard_content")),
        "create:filter" => Some(("create:filter", "create:filter_items")),
        "create:attribute_filter" => Some((
            "create:attribute_filter",
            "create:attribute_filter_matched_attributes",
        )),
        "create:package_filter" => Some(("create:package_filter", "create:package_address")),
        _ => None,
    }
}

const NO_CONTENTS: &str = "create_enchantment_industry.gui.printer";

/// What an item prints as a template: the message why it can't, or an empty one when it is just
/// no template.
pub fn printing_of(host: &dyn ServerHost, stack: &ItemStack) -> Result<Printing, String> {
    let recipe = RECIPES.with_borrow(|list| list.iter().any(|r| r.template.contains(&stack.item())));
    printing(host, stack, recipe, |list| book_cost(&registry::rules(host), list))
}

/// What printing `list` costs: for each enchantment the experience of its levels' minimum costs.
fn book_cost(rules: &registry::Rules<'_>, list: &[Leveled]) -> Result<u32, String> {
    if list.iter().any(|(id, _)| rules.in_pool(pools::PRINTER_DENIED, id)) {
        return Err(format!("{NO_CONTENTS}.enchanted_book.denied"));
    }
    let cost = list
        .iter()
        .filter_map(|(id, level)| {
            let e = rules.get(id)?;
            Some((1..=*level).map(|l| next_level_xp(e.min_cost(l))).sum::<i32>())
        })
        .fold(0, i32::saturating_add);
    Ok(cost.max(0) as u32)
}

/// [`printing_of`] on either side: `recipe` is whether a recipe takes the item as its template,
/// and `book` what a book of enchantments costs.
fn printing(
    host: &dyn mod_api::Host,
    stack: &ItemStack,
    recipe: bool,
    book: impl FnOnce(&[Leveled]) -> Result<u32, String>,
) -> Result<Printing, String> {
    let id = item_id(host, stack);
    let refused = |why: &str| Err(format!("{NO_CONTENTS}.{why}"));
    if is_package(&id) {
        return Ok(match component(stack, "create:package_address") {
            Some(Tag::String(address)) if !address.to_string_lossy().is_empty() => {
                Printing::Address(address.to_string_lossy())
            }
            _ => Printing::Pattern(id),
        });
    }
    if let Some((from, content)) = copied_component(&id) {
        return match component(stack, content) {
            Some(_) => Ok(Printing::Copy { from }),
            None => refused("copy.invalid"),
        };
    }
    if id == "create:schematic" {
        return Ok(Printing::Copy {
            from: "create:empty_schematic",
        });
    }
    if id == "minecraft:name_tag"
        && let Some(name) = component(stack, "minecraft:custom_name")
    {
        return Ok(Printing::Name(name.clone()));
    }
    if id == ENCHANTED_BOOK {
        let list = registry::enchantments(stack, &id);
        if list.is_empty() {
            return refused("enchanted_book.invalid");
        }
        return Ok(Printing::EnchantedBook { cost: book(&list)? });
    }
    if id == "minecraft:written_book" {
        return match pages(stack) {
            0 => refused("written_book.invalid"),
            pages => Ok(Printing::WrittenBook { pages }),
        };
    }
    if is_banner(host, stack.item()) {
        return match layers(stack) {
            [] => refused("banner_pattern.no_pattern"),
            [layer] => match pattern(layer) {
                Some(pattern) => Ok(Printing::Banner(pattern.clone())),
                None => refused("banner_pattern.no_pattern"),
            },
            _ => refused("banner_pattern.multiple_pattern"),
        };
    }
    if recipe {
        return Ok(Printing::Recipe);
    }
    Err(String::new())
}

fn pages(book: &ItemStack) -> u32 {
    match component(book, "minecraft:written_book_content") {
        Some(Tag::Compound(content)) => match content.get(&"pages".into()) {
            Some(Tag::List(pages)) => pages.len() as u32,
            _ => 0,
        },
        _ => 0,
    }
}

fn is_banner(host: &dyn mod_api::Host, item: ItemKey) -> bool {
    Identifier::parse("minecraft:banners")
        .ok()
        .and_then(|id| host.tags().key(&id))
        .is_some_and(|tag| host.tags().is_in_tag(item, tag.typed()) == Some(true))
}

/// A banner's patterns, the last on top.
fn layers(banner: &ItemStack) -> &[Tag] {
    match component(banner, "minecraft:banner_patterns") {
        Some(Tag::List(layers)) => layers,
        _ => &[],
    }
}

fn pattern(layer: &Tag) -> Option<&Tag> {
    match layer {
        Tag::Compound(layer) => layer.get(&"pattern".into()),
        _ => None,
    }
}

/// A name in the colour of the dye it is printed with (`withStyle`).
pub fn coloured_name(name: &Tag, ink: Ink) -> Tag {
    let Ink::Dye(dye) = ink else {
        return name.clone();
    };
    let mut styled = match name {
        Tag::Compound(name) => name.clone(),
        Tag::List(parts) => Compound::from([
            ("text".into(), Tag::String("".into())),
            ("extra".into(), Tag::List(parts.clone())),
        ]),
        text => Compound::from([("text".into(), text.clone())]),
    };
    styled.insert("color".into(), Tag::String(DYES[dye].1.into()));
    Tag::Compound(styled)
}

/// `getRequiredItemCount`: how many of `stack` one print takes; 0 for an item it doesn't print on.
fn required(host: &dyn ServerHost, printing: &Printing, template: &ItemStack, stack: &ItemStack, ink: Ink) -> u32 {
    let id = item_id(host, stack);
    let takes = match printing {
        Printing::Address(_) => is_package(&id),
        Printing::Pattern(of) => is_package(&id) && id != *of,
        Printing::Copy { from } => id == *from,
        Printing::Name(name) => {
            component(stack, "minecraft:custom_name") != Some(&coloured_name(name, ink))
        }
        Printing::EnchantedBook { .. } | Printing::WrittenBook { .. } => id == BOOK,
        Printing::Banner(of) => {
            is_banner(host, stack.item()) && layers(stack).last().and_then(pattern) != Some(of)
        }
        Printing::Recipe => recipe_for(host, template.item(), stack.item(), None).is_some(),
    };
    takes.into()
}

/// `getResult`, for `taken`, the part of the stack a print takes.
fn printed(host: &dyn ServerHost, printing: &Printing, template: &ItemStack, taken: &ItemStack, data: &Compound, ink: Ink) -> Option<ItemStack> {
    let mut out = match printing {
        Printing::Pattern(of) => return transmuted(host, taken, of),
        Printing::Copy { .. } => return one(template),
        Printing::Recipe => {
            let (fluid, _) = tank::read(data, 0);
            return recipe_for(host, template.item(), taken.item(), fluid.as_deref())
                .map(|recipe| recipe.result);
        }
        Printing::EnchantedBook { .. } => transmuted(host, taken, ENCHANTED_BOOK)?,
        Printing::WrittenBook { .. } => transmuted(host, taken, "minecraft:written_book")?,
        Printing::Address(_) | Printing::Name(_) | Printing::Banner(_) => one(taken)?,
    };
    let set = |out: &mut ItemStack, id: &str, value: Tag| {
        out.apply_components(&Compound::from([(id.into(), value)])).ok()
    };
    match printing {
        Printing::Address(address) => {
            set(&mut out, "create:package_address", Tag::String(address.as_str().into()))?;
        }
        Printing::Name(name) => set(&mut out, "minecraft:custom_name", coloured_name(name, ink))?,
        Printing::EnchantedBook { .. } => {
            out.copy_component_from(template, "minecraft:stored_enchantments");
        }
        Printing::WrittenBook { .. } => {
            let Some(Tag::Compound(content)) = component(template, "minecraft:written_book_content")
            else {
                return None;
            };
            // `printingGenerationChange` is -3: every copy is an original.
            let mut content = content.clone();
            content.remove(&"generation".into());
            set(&mut out, "minecraft:written_book_content", Tag::Compound(content))?;
        }
        Printing::Banner(pattern) => {
            let mut layers = layers(taken).to_vec();
            layers.push(Tag::Compound(Compound::from([
                ("pattern".into(), pattern.clone()),
                ("color".into(), Tag::String(ink.colour()?.into())),
            ])));
            set(&mut out, "minecraft:banner_patterns", Tag::List(layers))?;
        }
        _ => {}
    }
    Some(out)
}

// `printing` recipes --------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FluidChoice {
    Fluid(String),
    Tag(String),
}

#[derive(Clone)]
struct Recipe {
    base: HashSet<ItemKey>,
    template: HashSet<ItemKey>,
    fluid: FluidChoice,
    amount: u32,
    result: ItemStack,
    sound: String,
}

thread_local! {
    static RECIPES: RefCell<Vec<Recipe>> = const { RefCell::new(Vec::new()) };
}

impl FluidChoice {
    pub fn takes(&self, host: &dyn mod_api::Host, fluid: &str) -> bool {
        match self {
            Self::Fluid(id) => fluid == id,
            Self::Tag(tag) => {
                let tag = Identifier::parse(tag).ok().and_then(|id| host.tags().key(&id));
                tag.zip(host.fluid_key(fluid)).is_some_and(|(tag, fluid)| {
                    host.tags().fluid_in_tag(fluid, tag.typed()) == Some(true)
                })
            }
        }
    }
}

/// A fluid ingredient and its amount; `None` for an item one.
pub fn fluid_ingredient(json: &Value) -> Option<(FluidChoice, u32)> {
    let amount = json.get("amount").and_then(Value::as_u64).unwrap_or(1000);
    let name = |key: &str| json.get(key).and_then(Value::as_str);
    let choice = match (name("fluid_tag"), name("fluid")) {
        (Some(tag), _) => FluidChoice::Tag(tag.trim_start_matches('#').to_owned()),
        (_, Some(fluid)) => match fluid.strip_prefix('#') {
            Some(tag) => FluidChoice::Tag(tag.to_owned()),
            None => FluidChoice::Fluid(fluid.to_owned()),
        },
        _ => return None,
    };
    Some((choice, u32::try_from(amount).ok()?))
}

/// A recipe's sound: an id, or an object with one.
fn recipe_sound(json: &Value) -> String {
    let sound = json.get("sound");
    let id = sound.and_then(|s| s.as_str().or_else(|| s.get("sound")?.as_str()));
    id.unwrap_or("minecraft:block.enchantment_table.use").to_owned()
}

pub fn load(cx: &dyn ReloadContext) {
    let mut loaded = Vec::new();
    for recipe in cx.recipes_of_type(RECIPE_TYPE).iter() {
        let json = &recipe.json;
        let Some(ingredients) = json.get("ingredients").and_then(Value::as_array) else {
            continue;
        };
        let items = |json: &Value| -> HashSet<ItemKey> {
            let resolved = cx.recipe_ingredient(&json.to_string()).ok().flatten();
            resolved
                .iter()
                .flat_map(|ingredient| &ingredient.items)
                .filter_map(|id| cx.item_key(&Identifier::parse(id).ok()?))
                .collect()
        };
        let fluid = ingredients.iter().find_map(fluid_ingredient);
        let sets: Vec<_> = ingredients
            .iter()
            .filter(|json| fluid_ingredient(json).is_none())
            .map(items)
            .collect();
        let result = json
            .get("results")
            .and_then(|results| results.get(0))
            .and_then(|result| cx.recipe_result(&result.to_string()).ok().flatten());
        let (Some((fluid, amount)), Ok([base, template]), Some(result)) =
            (fluid, <[_; 2]>::try_from(sets), result)
        else {
            continue;
        };
        loaded.push(Recipe {
            base,
            template,
            fluid,
            amount,
            result,
            sound: recipe_sound(json),
        });
    }
    RECIPES.set(loaded);
}

/// The recipe for `base` under `template`, and with `fluid` when there is one.
fn recipe_for(host: &dyn ServerHost, template: ItemKey, base: ItemKey, fluid: Option<&str>) -> Option<Recipe> {
    let fits = |choice: &FluidChoice| fluid.is_none_or(|fluid| choice.takes(host, fluid));
    RECIPES.with_borrow(|list| {
        list.iter()
            .find(|r| r.template.contains(&template) && r.base.contains(&base) && fits(&r.fluid))
            .cloned()
    })
}

/// What a print with `template` takes of `fluid`; 0 when no recipe takes it.
fn recipe_cost(host: &dyn ServerHost, template: ItemKey, fluid: &str) -> u32 {
    RECIPES.with_borrow(|list| {
        list.iter()
            .find(|r| r.template.contains(&template) && r.fluid.takes(host, fluid))
            .map_or(0, |r| r.amount)
    })
}

/// What the goggles show of the template saved as `nbt`, from what the client was sent.
#[cfg(not(test))]
pub fn shown(host: &dyn mod_api::ClientHost, data: &Compound, nbt: &Compound) -> Option<goggles::Template> {
    let stack = ItemStack::from_nbt(host, nbt)?;
    let cost = |key| tank::int(data, key).and_then(|cost| u32::try_from(cost).ok());
    let recipe = cost(goggles::RECIPE_COST);
    let printing = printing(host, &stack, recipe.is_some(), |_| {
        Ok(cost(goggles::BOOK_COST).unwrap_or(0))
    })
    .ok()?;
    let author = match component(&stack, "minecraft:written_book_content") {
        Some(Tag::Compound(content)) => tank::text(content, "author"),
        _ => None,
    };
    Some(goggles::Template {
        printing,
        name: host.hover_name(&stack).ok()?,
        author,
        enchantments: registry::enchantments(&stack, &item_id(host, &stack)),
        recipe_cost: recipe.unwrap_or(0),
    })
}

// The belt --------------------------------------------------------------------------------------------

/// One answer of the printer's belt callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintStep {
    /// `PASS`: the item moves on.
    Pass,
    /// `HOLD`: the item stays where it is.
    Hold,
    /// Start the print: store the timer and play the spout sound.
    Start,
    /// Finish the print: convert the item.
    Print,
}

/// `onItemEnters`: an arriving item. `fluid_empty` is the tank's `FluidStack.isEmpty`.
pub fn printer_received(valid: bool, required: u32, fluid_empty: bool, cost: u32) -> PrintStep {
    if !valid || required == 0 {
        return PrintStep::Pass;
    }
    if fluid_empty {
        return PrintStep::Hold;
    }
    if cost == 0 {
        return PrintStep::Pass;
    }
    PrintStep::Hold
}

/// `onItemHeld`: a held item, with the timer after this tick's decrement and that timer.
pub fn printer_held(valid: bool, required: u32, fluid: u32, cost: u32, ticks: i32) -> (PrintStep, i32) {
    let ticks = if ticks >= 0 { ticks.min(PRINT_TICKS) - 1 } else { -1 };
    if ticks != -1 && ticks != PRINT_AT {
        return (PrintStep::Hold, ticks);
    }
    if !valid || required == 0 || cost == 0 {
        return (PrintStep::Pass, ticks);
    }
    if fluid < cost {
        return (PrintStep::Hold, ticks);
    }
    if ticks == -1 {
        return (PrintStep::Start, PRINT_TICKS);
    }
    (PrintStep::Print, ticks)
}

/// What a printer makes of the item below it.
struct Job {
    step: PrintStep,
    ticks: i32,
    /// What the item becomes, and what is left of it.
    made: Option<(ItemStack, Option<ItemStack>)>,
}

/// One ask of the belt or depot below; it changes the printer, not the item.
fn run(machine: &mut Machine<'_>, item: &ItemStack, locked: bool) -> Option<Job> {
    let data = machine.data()?;
    let host = &*machine.host;
    let template = template(host, &data)?;
    let printing = printing_of(host, &template).ok()?;
    let ink = Ink::in_tank(host, &data);
    let (fluid, amount) = tank::read(&data, 0);
    let needs = required(host, &printing, &template, item, ink);
    let recipe = (printing == Printing::Recipe && fluid.is_some())
        .then(|| recipe_for(host, template.item(), item.item(), fluid.as_deref()))
        .flatten();
    let cost = recipe.as_ref().map_or_else(|| printing.cost(ink), |recipe| recipe.amount);
    let valid = printing.is_valid(ink);
    if !locked {
        return Some(Job {
            step: printer_received(valid, needs, fluid.is_none(), cost),
            ticks: -1,
            made: None,
        });
    }
    let ticks = tank::int(&data, PROCESSING_TICKS).unwrap_or(-1);
    let (step, next) = printer_held(valid, needs, amount, cost, ticks);
    let mut made = None;
    if step == PrintStep::Print {
        let split = item.clone().split(needs);
        let taken = split.taken?;
        let result = printed(host, &printing, &template, &taken, &data, ink)?;
        made = Some((result, split.remainder));
        let left = tank::list(&[(fluid.as_deref(), amount - cost)]);
        machine.merge([("fluids", left)]);
        finished(machine, &printing, recipe.map(|recipe| recipe.sound));
    }
    if next != ticks {
        let timer = Compound::from([(PROCESSING_TICKS.into(), Tag::Int(next))]);
        if let Some(entity) = machine.entity() {
            let _ = entity.merge_data_quiet(machine.host, timer);
        }
    }
    if step == PrintStep::Start {
        machine.sound("create:spout", [0.75, 0.0], [0.9, 0.2]);
    }
    Some(Job { step, ticks: next, made })
}

/// `onFinished`, below the printer.
fn finished(machine: &mut Machine<'_>, printing: &Printing, sound: Option<String>) {
    let [x, y, z] = machine.pos;
    let below = [x, y - 1, z];
    if let Some(event) = printing.event() {
        let _ = machine.level.level_event(machine.host, event, below, 0);
        return;
    }
    let mut at = Machine {
        host: &mut *machine.host,
        level: machine.level,
        pos: below,
    };
    let sound = sound.as_deref().unwrap_or("minecraft:block.enchantment_table.use");
    at.sound(sound, [1.0, 0.0], [0.9, 0.1]);
}

/// The printer's answer for the item on the belt segment or depot below it.
#[cfg(not(test))]
pub fn process(
    q: &mut create::api::processing::ProcessingQuery<'_>,
) -> create::api::processing::Process {
    use create::api::processing::Process;
    let item = q.item().clone();
    let (locked, level, pos) = (q.locked(), q.level(), q.block_pos());
    let host = q.host_mut();
    match run(&mut Machine { host, level, pos }, &item, locked) {
        None => Process::Pass,
        Some(job) => match (job.step, job.made) {
            (PrintStep::Pass, _) => Process::Pass,
            (PrintStep::Print, Some((made, left))) => Process::convert(left, vec![made]),
            _ => Process::Hold,
        },
    }
}

/// The template kept in the printer's block entity, if any.
fn template(host: &dyn ServerHost, data: &Compound) -> Option<ItemStack> {
    ItemStack::from_nbt(host, tank::compound(data, TEMPLATE)?)
}

pub fn tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((level, pos, mut data)) = event
        .subject
        .with_view(|v| (v.level(), v.position(), v.nbt().clone()))
    else {
        return;
    };
    let put = |event: &mut BlockEntityTickEvent<'_>, data: &mut Compound, key: &str, tag: Tag| {
        data.insert(key.into(), tag.clone());
        event.subject.with_view(|mut v| v.set_nbt(key.into(), Some(tag)));
    };
    if let Some(now) = tank::experience(&data, 0)
        && let Some(amount) = legacy::take(level.dimension_id(), pos, now, false)
        && amount != now
    {
        put(event, &mut data, "fluids", tank::experience_list(&[amount]));
    }
    // What the goggles say of the template needs the server's enchantments and recipes.
    let host = &*event.subject.host();
    let template = template(host, &data);
    let printing = template.as_ref().and_then(|template| printing_of(host, template).ok());
    let book = match printing {
        Some(Printing::EnchantedBook { cost }) => Some(cost),
        _ => None,
    };
    let recipe = template.filter(|_| printing == Some(Printing::Recipe)).map(|template| {
        let (fluid, _) = tank::read(&data, 0);
        fluid.map_or(0, |fluid| recipe_cost(host, template.item(), &fluid))
    });
    for (key, cost) in [(goggles::BOOK_COST, book), (goggles::RECIPE_COST, recipe)] {
        // -1 is none: a client keeps the last value of a key it isn't sent.
        let cost = cost.map_or(-1, |cost| i32::try_from(cost).unwrap_or(i32::MAX));
        if tank::int(&data, key) != Some(cost) {
            put(event, &mut data, key, Tag::Int(cost));
        }
    }
    let shows = signal(tank::read(&data, 0).1);
    if tank::int(&data, SIGNAL) != Some(shows) {
        put(event, &mut data, SIGNAL, Tag::Int(shows));
        let host = event.subject.host();
        if let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.set_changed(host);
        }
    }
    goggles::sync(event.subject.host(), level, pos, &data);
}

/// Sets the template to one of `stack`, or tells the player why not.
fn click(machine: &mut Machine<'_>, stack: &ItemStack, player: mod_api::PlayerRef) -> InteractionResult {
    match printing_of(&*machine.host, stack) {
        Err(why) => {
            if !why.is_empty() {
                clicks::refuse(machine, player, &why);
            }
            InteractionResult::Fail
        }
        Ok(_) => {
            let template = one(stack).and_then(|one| one.to_nbt(&*machine.host));
            if let Some(template) = template {
                set_template(machine, Tag::Compound(template));
                machine.sound("minecraft:entity.item_frame.add_item", [0.25, 0.0], [0.1, 0.0]);
            }
            InteractionResult::Success
        }
    }
}

/// A merge would leave the old template's components: it goes first.
fn set_template(machine: &mut Machine<'_>, tag: Tag) {
    machine.merge([(TEMPLATE, Tag::Byte(0))]);
    if matches!(tag, Tag::Compound(_)) {
        machine.merge([(TEMPLATE, tag)]);
    }
}

pub struct PrinterBlock;

/// Whether a click is on the printer's front, where its template goes.
fn on_front(facing: Option<&str>, face: [i32; 3]) -> bool {
    let front = match facing {
        Some("south") => [0, 0, 1],
        Some("west") => [-1, 0, 0],
        Some("east") => [1, 0, 0],
        _ => [0, 0, -1],
    };
    face == front
}

#[mod_api::sunrise_part]
impl BlockPart for PrinterBlock {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click_at = event.click;
        let stack = click_at.stack?;
        let front = |host: &dyn mod_api::Host| {
            let facts = host.block_states();
            let facing = event.state.property(&facts, "facing").ok().flatten();
            on_front(facing, click_at.hit.face) && !addons::is_wrench(host, stack)
        };
        match host {
            HostSide::Server(host) if front(&*host) => {
                let level = host.level(click_at.dimension.key().id())?;
                let player = host.player(click_at.player)?;
                let pos = click_at.pos;
                Some(click(&mut Machine { host, level, pos }, stack, player))
            }
            HostSide::Client(host) if front(&*host) => Some(InteractionResult::Success),
            _ => None,
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let front = {
            let facts = host.block_states();
            let facing = event.state.property(&facts, "facing").ok().flatten();
            on_front(facing, click.hit.face)
        };
        if !front || click.stack.is_some() {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let mut machine = Machine {
            host,
            level,
            pos: click.pos,
        };
        tank::compound(&machine.data()?, TEMPLATE)?;
        set_template(&mut machine, Tag::Byte(0));
        machine.sound("minecraft:entity.item_frame.remove_item", [0.25, 0.0], [0.1, 0.0]);
        Some(InteractionResult::Success)
    }

    fn has_analog_output(&self, _host: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, host: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let data = host
            .block_entity(pos)
            .and_then(|entity| host.block_entity_data(entity));
        event.output = data.map_or(0, |data| signal(tank::read(&data, 0).1));
    }
}

/// `ComparatorUtil.levelOfSmartFluidTank`.
fn signal(amount: u32) -> i32 {
    let fill = f64::from(amount.min(CAPACITY)) / f64::from(CAPACITY);
    (fill * 14.0).floor() as i32 + i32::from(fill > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn ink(fluid: &str) -> Ink {
        Ink::of(Some(fluid), |_| false)
    }

    #[test]
    fn a_fluid_is_known_by_its_name_or_its_dye_tag() {
        assert_eq!(Ink::of(None, |_| true), Ink::None);
        assert_eq!(ink(tank::EXPERIENCE), Ink::Experience);
        assert_eq!(ink("create_dragons_plus:light_blue_dye").colour(), Some("light_blue"));
        assert_eq!(ink("minecraft:water"), Ink::Other);
        assert_eq!(Ink::of(Some("a:ink"), |c| c == "black").colour(), Some("black"));
    }

    #[test]
    fn each_print_costs_its_own_fluid() {
        let black = ink("create_dragons_plus:black_dye");
        let red = ink("create_dragons_plus:red_dye");
        let costs = |printing: Printing| [black, red, Ink::Experience, Ink::Other].map(|i| printing.cost(i));
        let name = Tag::String("Bob".into());
        assert_eq!(costs(Printing::Address("Home".into())), [10, 0, 0, 0]);
        assert_eq!(costs(Printing::Pattern("a:b".into())), [100, 0, 0, 0]);
        assert_eq!(costs(Printing::Copy { from: "create:filter" }), [10, 0, 0, 0]);
        assert_eq!(costs(Printing::Name(name.clone())), [250, 250, 10, 0]);
        assert_eq!(costs(Printing::EnchantedBook { cost: 321 }), [0, 0, 321, 0]);
        assert_eq!(costs(Printing::WrittenBook { pages: 3 }), [30, 0, 0, 0]);
        assert_eq!(costs(Printing::Banner(name)), [100, 100, 0, 0]);
    }

    #[test]
    fn a_book_dearer_than_the_tank_lets_books_pass() {
        let dear = Printing::EnchantedBook { cost: 4001 };
        assert!(dear.is_valid(Ink::None) && !dear.is_valid(Ink::Experience));
        assert!(Printing::EnchantedBook { cost: 4000 }.is_valid(Ink::Experience));
        assert!(!Printing::EnchantedBook { cost: 0 }.is_valid(Ink::None));
        let black = ink("create_dragons_plus:black_dye");
        assert!(!Printing::WrittenBook { pages: 401 }.is_valid(black));
        assert!(!Printing::WrittenBook { pages: 1 }.is_valid(Ink::Experience));
    }

    #[test]
    fn a_dyed_name_takes_the_colour_and_keeps_the_rest() {
        let red = ink("create_dragons_plus:red_dye");
        let plain = Tag::String("Bob".into());
        assert_eq!(coloured_name(&plain, Ink::Experience), plain);
        let of = |tag: &Tag, key: &str| match tag {
            Tag::Compound(c) => tank::text(c, key),
            _ => None,
        };
        let named = coloured_name(&plain, red);
        assert_eq!(of(&named, "text").as_deref(), Some("Bob"));
        assert_eq!(of(&named, "color").as_deref(), Some("#FF0000"));
        let blue = ink("create_dragons_plus:blue_dye");
        assert_eq!(of(&coloured_name(&named, blue), "color").as_deref(), Some("#0000FF"));
    }

    #[test]
    fn packages_are_told_from_what_is_named_like_them() {
        assert!(is_package("create:cardboard_package_12x10"));
        assert!(is_package("create:rare_creeper_package"));
        assert!(!is_package("create:package_filter") && !is_package("create:package_frogport"));
        assert!(!is_package("create:packager"));
    }

    #[test]
    fn a_recipes_fluid_is_an_id_or_a_tag() {
        let of = |json| fluid_ingredient(&json);
        assert_eq!(
            of(json!({"type": "fluid_stack", "fluid": "a:ink", "amount": 25})),
            Some((FluidChoice::Fluid("a:ink".into()), 25))
        );
        assert_eq!(
            of(json!({"type": "fluid_tag", "fluid_tag": "c:ink", "amount": 25})),
            Some((FluidChoice::Tag("c:ink".into()), 25))
        );
        assert_eq!(of(json!("minecraft:book")), None);
        assert_eq!(recipe_sound(&json!({"sound": "a:b"})), "a:b");
        assert_eq!(recipe_sound(&json!({"sound": {"sound": "a:c", "volume": 1}})), "a:c");
    }

    #[test]
    fn a_print_starts_after_arrival_and_finishes_at_tick_five() {
        assert_eq!(printer_received(true, 1, false, 100), PrintStep::Hold);
        assert_eq!(printer_received(true, 1, true, 100), PrintStep::Hold, "it waits for fluid");
        assert_eq!(printer_received(true, 1, false, 0), PrintStep::Pass);
        assert_eq!(printer_received(true, 0, false, 100), PrintStep::Pass);
        assert_eq!(printer_received(false, 1, false, 100), PrintStep::Pass);

        assert_eq!(printer_held(true, 1, 100, 100, -1), (PrintStep::Start, PRINT_TICKS));
        let mut ticks = PRINT_TICKS;
        for _ in 0..44 {
            let (step, next) = printer_held(true, 1, 100, 100, ticks);
            assert_eq!(step, PrintStep::Hold);
            ticks = next;
        }
        assert_eq!(ticks, PRINT_AT + 1);
        assert_eq!(printer_held(true, 1, 100, 100, ticks), (PrintStep::Print, PRINT_AT));
    }

    #[test]
    fn a_finished_print_counts_down_to_restart() {
        // Zero must not stick, or the printer holds every later item forever.
        assert_eq!(printer_held(true, 0, 100, 100, 0), (PrintStep::Pass, -1));
        assert_eq!(printer_held(true, 1, 100, 100, -1), (PrintStep::Start, PRINT_TICKS));
    }

    #[test]
    fn a_print_waits_for_its_fluid_and_passes_what_it_cannot_print() {
        assert_eq!(printer_held(true, 1, 99, 100, -1), (PrintStep::Hold, -1));
        assert_eq!(printer_held(false, 1, 100, 100, -1), (PrintStep::Pass, -1));
        assert_eq!(printer_held(true, 0, 100, 100, -1), (PrintStep::Pass, -1));
        assert_eq!(printer_held(true, 1, 100, 0, -1), (PrintStep::Pass, -1));
        // A running timer holds before any other check, as onItemHeld does.
        assert_eq!(printer_held(false, 0, 0, 0, 20), (PrintStep::Hold, 19));
    }

    #[test]
    fn a_comparator_reads_the_tank() {
        assert_eq!([0, 1, 2000, 4000, 8000].map(signal), [0, 1, 8, 15, 15]);
    }

    #[test]
    fn the_template_goes_on_the_front() {
        assert!(on_front(Some("east"), [1, 0, 0]) && !on_front(Some("east"), [-1, 0, 0]));
    }
}
