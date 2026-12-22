//! What the goggles show of the port's machines (`addToGoggleTooltip`), and the block entity data
//! their clients are sent for it.
//!
//! The lines are built from the synced data alone. They are plain code, tested here; registering
//! them with Create is built only outside tests.

use crate::blaze::{self, CLASSIC, CURSED, ENCHANTER, FORGER, PREVIEW, TIME, VALUE};
use crate::printer::{Ink, Printing};
use crate::rules::Mode;
use crate::{create_kinetics, printer, tank};
use mod_api::text::TextStyle;
use mod_api::{Compound, LevelRef, ServerHost, Tag, Text};
use std::cell::RefCell;
use std::collections::HashMap;

/// `SmartFluidTankBehaviour.SYNC_RATE`.
const SYNC_RATE: i64 = 8;

/// The experience a printer's enchanted book costs: clients can't work it out.
pub const BOOK_COST: &str = "BookCost";

/// The port's own keys clients are sent, beside Create's.
const SYNCED: [&str; 8] = [
    "fluids",
    PREVIEW,
    CURSED,
    blaze::TEMPLATE,
    printer::TEMPLATE,
    BOOK_COST,
    WORKING,
    RUNNING,
];
/// Whether a blaze machine is at work, for its clients: its clock itself changes each tick.
const WORKING: &str = "Working";
/// The recipe cost a printer shows.
const RUNNING: &str = "RecipeCost";

type Place = (String, [i32; 3]);

thread_local! {
    /// What each machine last sent, and when.
    static SENT: RefCell<HashMap<Place, (i64, Compound)>> = RefCell::new(HashMap::new());
}

fn own_keys(nbt: &Compound) -> Compound {
    let mut own = Compound::new();
    for key in SYNCED {
        if let Some(value) = nbt.get(&key.into()) {
            own.insert(key.into(), value.clone());
        }
    }
    if let Some(time) = tank::int(nbt, TIME) {
        own.insert(WORKING.into(), Tag::Byte((time >= 0).into()));
    }
    own
}

/// `getUpdateTag`: Create's keys and the port's own.
pub fn update_tag(nbt: &Compound) -> Compound {
    create_kinetics::with_synced_keys(nbt, own_keys(nbt))
}

/// Whether a machine holding `own` is to be sent at `now`, having last sent `sent`.
fn due(sent: Option<&(i64, Compound)>, own: &Compound, now: i64) -> bool {
    match sent {
        None => true,
        Some((at, last)) => last != own && !(0..SYNC_RATE).contains(&(now - at)),
    }
}

/// Sends a machine's data to its clients when what they show of it changed. A tank's own writes
/// tell nobody, so a machine asks this each tick.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound) {
    let Some(now) = level.game_time(&*host) else {
        return;
    };
    let own = own_keys(nbt);
    let place = (level.dimension_id().to_owned(), pos);
    let send = SENT.with_borrow_mut(|sent| {
        let send = due(sent.get(&place), &own, now);
        if send {
            sent.insert(place, (now, own));
        }
        send
    });
    if send && let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.sync(host);
    }
}

/// Forgets what was sent (the server stopped).
pub fn forget() {
    SENT.with_borrow_mut(HashMap::clear);
}

pub fn forget_at(dim: &str, pos: [i32; 3]) {
    SENT.with_borrow_mut(|sent| sent.remove(&(dim.to_owned(), pos)));
}

// Text --------------------------------------------------------------------------------------------

type Lines = Vec<(Text, u8)>;

fn key(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

/// A line of this mod's goggle texts.
fn own(name: &str, args: Vec<Text>) -> Text {
    Text::translate(format!("create_enchantment_industry.gui.goggles.{name}"), args)
}

fn gui(name: &str) -> Text {
    key(&format!("create_enchantment_industry.gui.{name}"))
}

fn colored(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

/// Grouped thousands (`LangNumberFormat`).
fn grouped(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn millibuckets(value: u32) -> Text {
    Text::literal(grouped(value)).append(key("create.generic.unit.millibuckets"))
}

/// "amount / capacity" in Create's colours.
fn filled(amount: u32, capacity: u32, color: &str) -> Text {
    Text::literal("")
        .append(colored(millibuckets(amount), color))
        .append(colored(Text::literal(" / "), "gray"))
        .append(colored(millibuckets(capacity), "dark_gray"))
}

fn fluid_name(fluid: &str) -> Text {
    let name = match fluid {
        "minecraft:water" => "block.minecraft.water".to_owned(),
        "minecraft:lava" => "block.minecraft.lava".to_owned(),
        _ => format!("fluid.{}", fluid.replacen(':', ".", 1).replace('/', ".")),
    };
    Text::translate_with_fallback(name, fluid, Vec::new())
}

/// `containedFluidTooltip` for a machine with one tank.
pub fn fluid_lines(data: &Compound, capacity: u32) -> Lines {
    let header = (key("create.gui.goggles.fluid_container"), 0);
    match tank::read(data, 0) {
        (Some(fluid), amount) => vec![
            header,
            (colored(fluid_name(&fluid), "gray"), 1),
            (filled(amount, capacity, "gold"), 1),
        ],
        (None, _) => vec![
            header,
            (
                colored(key("create.gui.goggles.fluid_container.capacity"), "gray")
                    .append(colored(millibuckets(capacity), "gold")),
                1,
            ),
        ],
    }
}

/// How the client names what the data tells of.
pub trait Names {
    /// An enchantment's name, whether it is a curse, and its highest level.
    fn enchantment(&self, id: &str) -> Option<(Text, bool, u32)>;
    /// The name of an item's saved stack.
    fn item(&self, stack: &Compound) -> Text;
    /// The enchantments on a saved stack.
    fn enchantments(&self, stack: &Compound) -> Vec<(String, i32)>;
}

/// `Enchantment.getFullname`.
fn full_name(names: &dyn Names, id: &str, level: i32) -> Text {
    let Some((name, curse, max)) = names.enchantment(id) else {
        return colored(Text::literal(format!("{id} {level}")), "gray");
    };
    let mut full = Text::literal("").append(name);
    if level != 1 || max != 1 {
        full = full
            .append(Text::literal(" "))
            .append(key(&format!("enchantment.level.{level}")));
    }
    colored(full, if curse { "red" } else { "gray" })
}

fn entries<'a>(data: &'a Compound, name: &str) -> Vec<&'a Compound> {
    match data.get(&name.into()) {
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|entry| match entry {
                Tag::Compound(entry) => Some(entry),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The `{Id, Level}` pairs of a list.
fn leveled(data: &Compound, name: &str) -> Vec<(String, i32)> {
    entries(data, name).into_iter().filter_map(one_leveled).collect()
}

fn one_leveled(entry: &Compound) -> Option<(String, i32)> {
    Some((tank::text(entry, "Id")?, tank::int(entry, "Level")?))
}

// The blaze machines -----------------------------------------------------------------------------

/// Normal machines are gold in the tooltips, super ones blue.
fn mode_color(special: bool, cursed: bool) -> &'static str {
    match (special, cursed) {
        (true, true) => "red",
        (true, false) => "blue",
        _ => "gold",
    }
}

fn blaze_mode(section: &str, of: &str, special: bool, cursed: bool) -> (Text, u8) {
    let name = if special { "super" } else { "normal" };
    let mode = colored(
        gui(&format!("{of}.blaze_mode.{name}")),
        mode_color(special, cursed),
    );
    (own(&format!("{section}.blaze_mode"), vec![mode]), 0)
}

fn experience_lines(data: &Compound) -> Lines {
    let mut lines = vec![(key("create.gui.goggles.fluid_container"), 0)];
    for (i, name, color) in [(0, "experience", "gold"), (1, "super_experience", "blue")] {
        let (_, amount) = tank::read(data, i);
        lines.push((
            colored(own(&format!("blaze_experience.{name}"), Vec::new()), "gray"),
            1,
        ));
        lines.push((filled(amount, blaze::CAPACITY, color), 2));
    }
    lines
}

/// "Not enough Liquid Experience", when the machine can't pay for what it is set to do.
fn insufficient(section: &str, data: &Compound, cost: u32, special: bool) -> Option<(Text, u8)> {
    let held = [0, 1].map(|i| tank::experience(data, i).unwrap_or(0));
    if cost == 0 || blaze::pay(held, cost, special).is_some() {
        return None;
    }
    let has = if special { held[1] } else { held[0].saturating_add(held[1]) };
    let which = if special { "insufficient_super_experience" } else { "insufficient_experience" };
    let args = vec![millibuckets(has), millibuckets(cost)];
    Some((colored(own(&format!("{section}.{which}"), args), "red"), 0))
}

fn cost_line(section: &str, cost: u32, special: bool, cursed: bool) -> (Text, u8) {
    let cost = colored(millibuckets(cost), mode_color(special, cursed));
    (own(&format!("{section}.cost"), vec![cost]), 0)
}

fn cost_in(preview: &Compound) -> u32 {
    tank::int(preview, "Cost").unwrap_or(0).max(0) as u32
}

fn enchanter_lines(data: &Compound, special: bool, sneaking: bool, names: &dyn Names) -> Lines {
    let cursed = tank::flag(data, CURSED);
    let template = tank::compound(data, blaze::TEMPLATE);
    let mode = if template.is_some() { "template" } else { "direct" };
    let mut lines = vec![
        blaze_mode("enchanting", "blaze_enchanter", special, cursed),
        (
            own(
                "enchanting.mode",
                vec![colored(gui(&format!("blaze_enchanter.mode.{mode}")), "aqua")],
            ),
            0,
        ),
    ];
    if let Some(template) = template {
        lines.push((own("enchanting.template", Vec::new()), 0));
        lines.push((colored(names.item(template), "gray"), 1));
    }
    let max = crate::rules::max_enchant_level(special);
    let level = tank::int(data, VALUE).unwrap_or(0).clamp(0, max);
    lines.push(if level > 0 {
        let level = colored(Text::literal(level.to_string()), mode_color(special, cursed));
        (own("enchanting.level", vec![level]), 0)
    } else {
        (colored(own("enchanting.level.not_set", Vec::new()), "red"), 0)
    });
    if special && cursed {
        lines.push((colored(own("enchanting.blocked_super_penalty", Vec::new()), "red"), 0));
    }
    let empty = Compound::new();
    let preview = tank::compound(data, PREVIEW).unwrap_or(&empty);
    match tank::text(preview, "State").as_deref() {
        None => {
            let help = |name: &str| colored(own(&format!("enchanting.{name}.{mode}"), vec![]), "gray");
            lines.push((help("mode_help"), 1));
            lines.push((own("enchanting.requires", Vec::new()), 0));
            lines.push((help("requires"), 1));
        }
        Some("completed") => {
            lines.push((colored(own("enchanting.completed", Vec::new()), "green"), 0));
        }
        Some("ready") => {
            let cost = cost_in(preview);
            lines.push(cost_line("enchanting", cost, special, cursed));
            lines.push((own("enchanting.available_targets", Vec::new()), 0));
            let targets = leveled(preview, "Targets");
            let shown = if sneaking { targets.len() } else { targets.len().min(6) };
            for (id, level) in &targets[..shown] {
                lines.push((full_name(names, id, *level), 1));
            }
            if shown < targets.len() {
                let more = Text::literal((targets.len() - shown).to_string());
                let more = own("enchanting.available_targets.more", vec![more]);
                lines.push((colored(more, "dark_gray"), 1));
            }
            lines.extend(insufficient("enchanting", data, cost, special));
        }
        Some(_) => lines.push((colored(own("enchanting.invalid_item", Vec::new()), "red"), 0)),
    }
    lines
}

fn classic_lines(data: &Compound, special: bool, names: &dyn Names) -> Lines {
    let cursed = tank::flag(data, CURSED);
    let mut lines = vec![blaze_mode("enchanting", "blaze_enchanter", special, cursed)];
    if special && cursed {
        lines.push((colored(own("enchanting.blocked_super_penalty", Vec::new()), "red"), 0));
    }
    let empty = Compound::new();
    let preview = tank::compound(data, PREVIEW).unwrap_or(&empty);
    let targets = leveled(preview, "Targets");
    if targets.is_empty() {
        return lines;
    }
    let header = if targets.len() == 1 { "available_target" } else { "available_targets" };
    lines.push((own(&format!("classic_enchanting.{header}"), Vec::new()), 0));
    for (id, level) in &targets {
        let mut name = Text::literal("").append(full_name(names, id, *level));
        if special {
            // A super machine adds a level, or, tainted, takes a chance on it.
            name = name.append(colored(
                Text::literal(if cursed { " +/-?" } else { " +" }),
                mode_color(special, cursed),
            ));
        }
        lines.push((name, 1));
    }
    let cost = cost_in(preview);
    lines.push(cost_line("enchanting", cost, special, cursed));
    lines.extend(insufficient("enchanting", data, cost, special));
    lines
}

fn refused_lines(preview: &Compound, line: &str, names: &dyn Names) -> Lines {
    let first = tank::compound(preview, "First");
    entries(preview, "Refused")
        .into_iter()
        .filter_map(|entry| {
            let (id, level) = one_leveled(entry)?;
            let why = tank::text(entry, "Why")?;
            let args = match why.as_str() {
                "cannot_apply_to_item" => first.map(|first| names.item(first)),
                "incompatible_with_output" => leveled(entry, "With")
                    .first()
                    .map(|(id, level)| full_name(names, id, *level)),
                _ => None,
            };
            let reason = own(&format!("forging.lost_reason.{why}"), args.into_iter().collect());
            let line = own(
                &format!("forging.result.{line}"),
                vec![full_name(names, &id, level), reason],
            );
            Some((colored(line, "yellow"), 1))
        })
        .collect()
}

fn forger_help(mode: &str) -> Lines {
    let mut lines = vec![
        (colored(own(&format!("forging.mode_help.{mode}"), Vec::new()), "gray"), 1),
        (own("forging.requires", Vec::new()), 0),
    ];
    for which in ["first", "second"] {
        let what = own(&format!("forging.requires.{mode}.{which}"), Vec::new());
        lines.push((
            colored(own(&format!("forging.requires.{which}"), vec![what]), "gray"),
            1,
        ));
    }
    lines
}

fn forger_lines(data: &Compound, special: bool, names: &dyn Names) -> Lines {
    let cursed = tank::flag(data, CURSED);
    let mode = Mode::of(tank::int(data, VALUE).unwrap_or(0)).name();
    let mut lines = vec![
        blaze_mode("forging", "blaze_forger", special, cursed),
        (
            own(
                "forging.mode",
                vec![colored(gui(&format!("blaze_forger.mode.{mode}")), "aqua")],
            ),
            0,
        ),
    ];
    if special && cursed {
        lines.push((colored(own("forging.blocked_super_penalty", Vec::new()), "red"), 0));
    }
    let empty = Compound::new();
    let preview = tank::compound(data, PREVIEW).unwrap_or(&empty);
    let failure = |color: &str| {
        let why = tank::text(preview, "Why").unwrap_or_default();
        colored(own(&format!("forging.failure.{why}"), Vec::new()), color)
    };
    match tank::text(preview, "State").as_deref() {
        None => lines.extend(forger_help(mode)),
        Some("blocked") => {
            lines.push((colored(own("forging.output_blocked", Vec::new()), "yellow"), 0));
        }
        Some("missing") => {
            lines.extend(forger_help(mode));
            lines.push((failure("yellow"), 1));
        }
        Some("ready") => {
            let cost = cost_in(preview);
            lines.push(cost_line("forging", cost, special, cursed));
            lines.push((own("forging.result", Vec::new()), 0));
            for made in entries(preview, "Made") {
                lines.push((colored(names.item(made), "gray"), 1));
                for (id, level) in names.enchantments(made) {
                    lines.push((full_name(names, &id, level), 2));
                }
            }
            for (flag, line) in [("OverCap", "over_cap"), ("Conflicting", "conflicting")] {
                if tank::flag(preview, flag) {
                    let line = own(&format!("forging.{line}"), Vec::new());
                    lines.push((colored(line, "blue"), 1));
                }
            }
            if let Some(Tag::IntArray(change)) = preview.get(&"RepairCost".into())
                && let [before, after] = change[..]
            {
                let number = |n: i32, color| colored(Text::literal(n.to_string()), color);
                let args = vec![number(before, "gray"), number(after, "red")];
                lines.push((colored(own("forging.repair_cost_penalty", args), "red"), 1));
            }
            let lost = refused_lines(preview, "lost_enchantment", names);
            if !lost.is_empty() {
                lines.push((colored(own("forging.lost_enchantments", Vec::new()), "yellow"), 0));
                lines.extend(lost);
            }
            lines.extend(insufficient("forging", data, cost, special));
        }
        Some(_) => {
            lines.push((failure("red"), 0));
            let rejected = refused_lines(preview, "rejected_enchantment", names);
            if !rejected.is_empty() {
                let header = own("forging.rejected_enchantments", Vec::new());
                lines.push((colored(header, "yellow"), 0));
                lines.extend(rejected);
            }
        }
    }
    lines
}

/// The lines of one of the blaze machines; `special` is whether it is seething.
pub fn blaze_lines(
    block: &str,
    data: &Compound,
    special: bool,
    sneaking: bool,
    names: &dyn Names,
) -> Lines {
    let mut lines = match block {
        ENCHANTER => enchanter_lines(data, special, sneaking, names),
        CLASSIC => classic_lines(data, special, names),
        FORGER => forger_lines(data, special, names),
        _ => Vec::new(),
    };
    lines.extend(experience_lines(data));
    lines
}

// The printer ------------------------------------------------------------------------------------

/// What a printer's client read of its template.
pub struct Template {
    pub printing: Printing,
    /// The template item's name, or a written book's title.
    pub name: Text,
    pub author: Option<String>,
    pub enchantments: Vec<(String, i32)>,
    pub recipe_cost: u32,
}

/// `PrinterBlockEntity.addToGoggleTooltip`: its fluid, then what it prints for how much.
pub fn printer_lines(
    data: &Compound,
    ink: Ink,
    template: Option<&Template>,
    names: &dyn Names,
) -> Lines {
    let mut lines = fluid_lines(data, printer::CAPACITY);
    let Some(template) = template else {
        return lines;
    };
    let name = || template.name.clone();
    let arrow = |text: Text| colored(Text::literal("→ ").append(text), "gold");
    let mut push = |line: &str, text: Text| {
        lines.push((own(line, Vec::new()), 0));
        lines.push((text, 1));
    };
    match &template.printing {
        Printing::Address(address) => {
            push("printing.address", arrow(Text::literal(address.clone())));
        }
        Printing::Pattern(_) => push("printing.pattern", colored(name(), "gray")),
        Printing::Copy { .. } => push("printing.copy", colored(name(), "gray")),
        Printing::Name(_) => {
            let mut style = TextStyle::default();
            style.italic = Some(true);
            style.color = Some(ink.hex().unwrap_or("white").into());
            push("printing.custom_name", name().with_style(style));
        }
        Printing::EnchantedBook { .. } | Printing::WrittenBook { .. } => {
            push("printing", colored(name(), "gray"));
            if let Some(author) = &template.author {
                let by = Text::translate("book.byAuthor", vec![Text::literal(author.clone())]);
                lines.push((colored(by, "gray"), 1));
            }
            for (id, level) in &template.enchantments {
                lines.push((full_name(names, id, *level), 1));
            }
        }
        Printing::Banner(pattern) => {
            let pattern = match pattern {
                Tag::String(id) => id.to_string_lossy().replacen(':', ".", 1),
                _ => String::new(),
            };
            let pattern = pattern.strip_prefix("minecraft.").unwrap_or(&pattern).to_owned();
            let colour = ink.colour().unwrap_or("white");
            push(
                "printer.banner_pattern",
                arrow(key(&format!("block.minecraft.banner.{pattern}.{colour}"))),
            );
        }
        Printing::Recipe => push("printing.template", colored(name(), "gray")),
    }
    let cost = match template.printing {
        Printing::Recipe => template.recipe_cost,
        _ => template.printing.cost(ink),
    };
    if cost > 0 {
        let color = if cost > printer::CAPACITY { "red" } else { "green" };
        let cost = own("printing.cost", vec![colored(millibuckets(cost), color)]);
        lines.push((cost, 1));
    } else if ink != Ink::None {
        lines.push((colored(own("printing.incorrect_liquid", Vec::new()), "red"), 0));
    }
    lines
}

/// The machines whose goggles show their one tank, and its size.
pub const TANKS: [(&str, u32); 4] = [
    ("create_enchantment_industry:experience_lantern", 1000),
    ("create_enchantment_industry:grindstone_drain", 1000),
    ("create_enchantment_industry:blaze_composer", crate::KEPT_CAPACITY),
    ("create_enchantment_industry:infuser", crate::KEPT_CAPACITY),
];

/// The recipe cost [`own_keys`] sends, from the server.
pub const RECIPE_COST: &str = RUNNING;

#[cfg(not(test))]
pub use glue::register;

#[cfg(not(test))]
mod glue {
    use super::*;
    use crate::printer::PRINTER;
    use crate::registry;
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};
    use mod_api::{ClientHost, ItemStack};

    struct Client<'a>(&'a dyn ClientHost);

    impl Names for Client<'_> {
        fn enchantment(&self, id: &str) -> Option<(Text, bool, u32)> {
            let found = self.0.enchantments().into_iter().find(|e| e.id == id)?;
            Some((found.description, found.curse, found.max_level))
        }

        fn item(&self, stack: &Compound) -> Text {
            ItemStack::from_nbt(self.0, stack)
                .and_then(|stack| self.0.hover_name(&stack).ok())
                .unwrap_or_else(|| Text::literal(tank::text(stack, "id").unwrap_or_default()))
        }

        fn enchantments(&self, stack: &Compound) -> Vec<(String, i32)> {
            let id = tank::text(stack, "id").unwrap_or_default();
            ItemStack::from_nbt(self.0, stack)
                .map(|stack| registry::enchantments(&stack, &id))
                .unwrap_or_default()
        }
    }

    fn show(lines: &mut Vec<Text>, own: Lines) -> bool {
        lines.extend(own.into_iter().map(|(line, indent)| for_goggles(line, indent)));
        true
    }

    fn blaze(query: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let host = query.host();
        let Some(block) = query.state.block().id(host).map(str::to_owned) else {
            return false;
        };
        let special = query.property("blaze") == Some("seething");
        show(lines, blaze_lines(&block, query.data, special, query.sneaking, &Client(host)))
    }

    fn printer(query: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let host = query.host();
        let template = tank::compound(query.data, crate::printer::TEMPLATE)
            .and_then(|nbt| crate::printer::shown(host, query.data, nbt));
        let ink = Ink::in_tank(host, query.data);
        show(lines, printer_lines(query.data, ink, template.as_ref(), &Client(host)))
    }

    fn one_tank(query: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let block = query.state.block().id(query.host()).map(str::to_owned);
        match TANKS.iter().find(|(id, _)| block.as_deref() == Some(id)) {
            Some((_, capacity)) => show(lines, fluid_lines(query.data, *capacity)),
            None => false,
        }
    }

    pub fn register() {
        for block in [ENCHANTER, CLASSIC, FORGER] {
            register_goggle_tooltip(block, blaze).expect("valid goggle block");
        }
        register_goggle_tooltip(PRINTER, printer).expect("valid goggle block");
        for (block, _) in TANKS {
            register_goggle_tooltip(block, one_tank).expect("valid goggle block");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enchanter::levels_tag;

    struct Fake;

    impl Names for Fake {
        fn enchantment(&self, id: &str) -> Option<(Text, bool, u32)> {
            let max = if id == "a:mending" { 1 } else { 5 };
            Some((Text::literal(format!("<{id}>")), id == "a:curse", max))
        }
        fn item(&self, stack: &Compound) -> Text {
            Text::literal(tank::text(stack, "id").unwrap_or_default())
        }
        fn enchantments(&self, _stack: &Compound) -> Vec<(String, i32)> {
            vec![("a:sharp".into(), 6)]
        }
    }

    fn data(entries: Vec<(&str, Tag)>) -> Compound {
        entries.into_iter().map(|(k, v)| (k.into(), v)).collect()
    }

    fn text(tag: &str) -> Tag {
        Tag::String(tag.into())
    }

    fn plain(lines: &Lines) -> String {
        format!("{lines:?}")
    }

    fn enchanter(level: i32, preview: Compound, held: [u32; 2]) -> Compound {
        data(vec![
            (VALUE, Tag::Int(level)),
            (PREVIEW, Tag::Compound(preview)),
            ("fluids", tank::experience_list(&held)),
        ])
    }

    fn list(n: usize) -> Tag {
        levels_tag(&(0..n).map(|i| (format!("a:e{i}"), 2)).collect::<Vec<_>>())
    }

    #[test]
    fn an_idle_enchanter_says_what_it_needs() {
        let of = |data: &Compound| plain(&blaze_lines(ENCHANTER, data, false, false, &Fake));
        let idle = of(&enchanter(0, Compound::new(), [0, 0]));
        assert!(idle.contains("level.not_set") && idle.contains("requires.direct"));
        assert!(idle.contains("blaze_experience.super_experience"));
        let mut template = enchanter(30, Compound::new(), [0, 0]);
        template.insert(
            blaze::TEMPLATE.into(),
            Tag::Compound(data(vec![("id", text("a:sword"))])),
        );
        let shown = of(&template);
        assert!(shown.contains("a:sword") && shown.contains("mode_help.template"));
    }

    #[test]
    fn an_enchanter_lists_six_targets_until_its_viewer_sneaks() {
        let preview = data(vec![
            ("State", text("ready")),
            ("Cost", Tag::Int(1_395)),
            ("Targets", list(8)),
        ]);
        let machine = enchanter(30, preview, [1_000, 0]);
        let few = blaze_lines(ENCHANTER, &machine, false, false, &Fake);
        let all = blaze_lines(ENCHANTER, &machine, false, true, &Fake);
        assert!(plain(&few).contains("available_targets.more") && !plain(&few).contains("a:e6"));
        assert!(!plain(&all).contains("available_targets.more") && plain(&all).contains("a:e7"));
        assert!(plain(&few).contains("insufficient_experience") && plain(&few).contains("1,395"));
        let rich = enchanter(30, tank::compound(&machine, PREVIEW).unwrap().clone(), [1_000, 395]);
        let rich = plain(&blaze_lines(ENCHANTER, &rich, false, false, &Fake));
        assert!(!rich.contains("insufficient"), "a plain machine pays from both tanks");
    }

    #[test]
    fn a_forger_names_what_it_makes_and_what_is_lost() {
        let lost = Tag::List(vec![Tag::Compound(data(vec![
            ("Id", text("a:curse")),
            ("Level", Tag::Int(1)),
            ("Why", text("cannot_apply_to_item")),
        ]))]);
        let item = || data(vec![("id", text("a:sword"))]);
        let ready = data(vec![
            ("State", text("ready")),
            ("Cost", Tag::Int(10)),
            ("Made", Tag::List(vec![Tag::Compound(item())])),
            ("OverCap", Tag::Byte(1)),
            ("RepairCost", Tag::IntArray(vec![1, 3])),
            ("Refused", lost),
            ("First", Tag::Compound(item())),
        ]);
        let shown = plain(&blaze_lines(FORGER, &enchanter(1, ready, [0, 5]), true, false, &Fake));
        for part in [
            "mode.apply",
            "a:sharp",
            "enchantment.level.6",
            "over_cap",
            "repair_cost_penalty",
            "lost_enchantment",
            "lost_reason.cannot_apply_to_item",
            "insufficient_super_experience",
        ] {
            assert!(shown.contains(part), "{part} in {shown}");
        }
        assert!(!shown.contains("forging.conflicting"));
        let blocked = data(vec![("State", text("blocked"))]);
        let shown = plain(&blaze_lines(FORGER, &enchanter(0, blocked, [0, 0]), false, false, &Fake));
        assert!(shown.contains("output_blocked") && !shown.contains("mode_help"));
    }

    #[test]
    fn a_level_is_left_out_only_where_there_is_no_other() {
        let name = |id, level| format!("{:?}", full_name(&Fake, id, level));
        assert!(!name("a:mending", 1).contains("enchantment.level"));
        assert!(name("a:mending", 2).contains("enchantment.level.2"));
        assert!(name("a:sharp", 1).contains("enchantment.level.1"));
        assert!(name("a:curse", 1).contains("red"));
    }

    #[test]
    fn a_printer_shows_its_cost_or_that_its_fluid_is_wrong() {
        let template = Template {
            printing: Printing::EnchantedBook { cost: 321 },
            name: Text::literal("Book"),
            author: None,
            enchantments: vec![("a:sharp".into(), 3)],
            recipe_cost: 0,
        };
        let of = |fluid: &str, ink| {
            let data = data(vec![("fluids", tank::list(&[(Some(fluid), 50)]))]);
            plain(&printer_lines(&data, ink, Some(&template), &Fake))
        };
        let right = of(tank::EXPERIENCE, Ink::Experience);
        assert!(right.contains("printing.cost") && right.contains("321") && right.contains("a:sharp"));
        let wrong = of("minecraft:water", Ink::Other);
        assert!(wrong.contains("incorrect_liquid") && !wrong.contains("printing.cost"));
        let empty = plain(&printer_lines(&Compound::new(), Ink::None, Some(&template), &Fake));
        assert!(!empty.contains("incorrect_liquid"), "an empty tank isn't the wrong fluid");
    }

    #[test]
    fn clients_get_what_the_goggles_read_and_no_clock() {
        let mut nbt = enchanter(5, data(vec![("State", text("ready"))]), [10, 0]);
        nbt.insert(TIME.into(), Tag::Int(77));
        let tag = own_keys(&nbt);
        assert!(tag.get(&PREVIEW.into()).is_some() && tag.get(&"fluids".into()).is_some());
        assert!(tag.get(&TIME.into()).is_none(), "it would be sent every eight ticks");
        assert!(tank::flag(&tag, WORKING));
    }

    #[test]
    fn a_change_is_sent_at_most_every_eight_ticks() {
        let (a, b) = (enchanter(1, Compound::new(), [0, 0]), enchanter(1, Compound::new(), [1, 0]));
        assert!(due(None, &a, 100));
        let sent = (100, a.clone());
        assert!(!due(Some(&sent), &a, 500), "nothing changed");
        assert!(!due(Some(&sent), &b, 107));
        assert!(due(Some(&sent), &b, 108));
    }
}
