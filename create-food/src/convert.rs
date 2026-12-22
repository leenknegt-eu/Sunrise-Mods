//! Working on placed food with a held item: [`crate::recipes`] applied to the world.
//!
//! - A display block's servings are transformed (`FoodBlock.tryTransform`), and so is a food
//!   that is a block itself, such as a whole cake (`BlockFoodConversion`).
//! - A tool works the food on a plate as on a cutting board, a rolling pin as a press
//!   (`PlateSliceInteraction`).
//! - An item is emptied into, or filled from, a large bowl or Create's basin
//!   (`BowlDippingInteraction`, `BasinFluidInteraction`).
//!
//! Upstream's config defaults apply: all of it is on, and nothing is excluded.

use crate::content_data::{self, DisplayDef};
use crate::display::{self, DisplayKind};
use crate::recipes::{self, Book, Dip, Emptied, Kitchen, Outcome};
use crate::{generic, util};
use mod_api::{
    BlockClick, BlockState, BlockUpdateFlags, EquipmentSlot, FLUIDS, Flow, FluidResource,
    FluidStack, Hand, Host, HostBlockStates, HostSide, HostTransaction, Identifier,
    InteractionResult, ItemStack, LevelRef, LivingRef, PlayerRef, RecipeInput, ResourceHandler,
    ServerHost, SoundSource, Tag, UseItemOnBlockEvent, UsePhase,
};
use std::sync::Arc;

const BUCKET: &str = "minecraft:bucket";
/// The empty containers.
const CONTAINERS: [&str; 5] = [
    "createfood:plate_block",
    "createfood:small_plate_block",
    "createfood:bowl_block",
    "createfood:large_bowl_block",
    "createfood:bottle_block",
];
const BASIN: &str = "create:basin";

/// The game's recipes and items behind [`recipes::resolve`].
struct Live<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    book: Arc<Book>,
    /// Uncertain results: a server's draws, or a client's guess that they are all made.
    seed: Option<u64>,
}

/// The next number from 0 to 1 of `seed` (SplitMix64).
fn draw(seed: &mut u64) -> f32 {
    *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

impl<'a> Live<'a> {
    fn new(host: &'a dyn Host, level: LevelRef, seed: Option<u64>) -> Self {
        Self {
            host,
            level,
            book: recipes::book(),
            seed,
        }
    }

    fn rolls(seed: &mut Option<u64>) -> impl FnMut() -> f32 {
        move || seed.as_mut().map_or(0.0, draw)
    }
}

/// `DippingRecipes.findEmptyingRecipe`: a filled bucket by its fluid, else by recipe.
fn emptied(
    host: &dyn Host,
    book: &Book,
    stack: &ItemStack,
    roll: &mut dyn FnMut() -> f32,
) -> Option<Emptied> {
    let id = stack.item().id(host)?;
    if let Some(fluid) = stack.item().bucket_fluid(&host.block_states())
        && let Some(fluid) = fluid.id(host).filter(|id| *id != "minecraft:empty")
    {
        return Some(Emptied {
            fluid: fluid.to_owned(),
            amount: 1000,
            container: util::stack_of(host, BUCKET, 1),
        });
    }
    book.emptied(id, roll)
}

impl Kitchen for Live<'_> {
    fn emptied(&mut self, item: &ItemStack) -> Option<Emptied> {
        emptied(self.host, &self.book, item, &mut Self::rolls(&mut self.seed))
    }

    fn dipped(&mut self, item: &ItemStack, fluid: &str, available: u32) -> Option<Dip> {
        let id = item.item().id(self.host)?;
        self.book
            .dipped(id, fluid, available, &mut Self::rolls(&mut self.seed))
    }

    fn applied(
        &mut self,
        base: &ItemStack,
        held: &ItemStack,
    ) -> Option<(ItemStack, Vec<ItemStack>)> {
        let (base, held) = (base.item().id(self.host)?, held.item().id(self.host)?);
        self.book
            .applied(base, held, &mut Self::rolls(&mut self.seed))
    }

    fn crafted(
        &mut self,
        row: Vec<ItemStack>,
        shapeless: bool,
    ) -> Option<(ItemStack, Vec<ItemStack>)> {
        let crafting = Identifier::parse("minecraft:crafting").ok()?;
        let input = RecipeInput::Crafting {
            width: row.len() as _,
            height: 1,
            slots: row.into_iter().map(Some).collect(),
        };
        let matched = self.level.recipe_for(self.host, &crafting, &input).ok()??;
        if shapeless {
            let id = matched.recipe.to_string();
            let recipes = self.host.recipes_of_type("minecraft:crafting");
            let recipe = recipes.iter().find(|recipe| recipe.id == id)?;
            if recipe.json["type"].as_str() != Some("minecraft:crafting_shapeless") {
                return None;
            }
        }
        Some((
            matched.output,
            matched.remainders.into_iter().flatten().collect(),
        ))
    }
}

/// A seed for one click's uncertain results.
fn seed(host: &mut dyn ServerHost, level: LevelRef) -> Option<u64> {
    let bits = level.with_random(host, |random| random.next_double().to_bits());
    Some(bits.unwrap_or(0))
}

/// The display block of the same family as `kind` that serves `item`
/// (`FoodBlock.displayBlockFor`).
fn display_block_for(item: &str, kind: DisplayKind) -> Option<&'static DisplayDef> {
    content_data::DISPLAY
        .iter()
        .find(|def| def.kind == kind && def.item == item)
}

/// What a conversion does to a display block of `servings`, `times` held items used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    /// The block becomes `block` with this many servings.
    Become { block: &'static str, servings: u32 },
    /// The results are handed over and this many servings stay.
    Leave(u32),
}

/// How many held items are used: as many as there are servings for.
fn times(held: u32, servings: u32, each: u32) -> u32 {
    held.min(servings / each.max(1))
}

fn change(outcome: &Outcome, result: &str, kind: DisplayKind, servings: u32, times: u32) -> Change {
    let used = times * outcome.servings;
    let made = times * outcome.result.count();
    let target = outcome
        .converts_block
        .then(|| display_block_for(result, kind))
        .flatten()
        .filter(|def| used == servings && made <= u32::from(def.max_stack));
    match target {
        Some(def) => Change::Become {
            block: def.block,
            servings: made,
        },
        None => Change::Leave(servings.saturating_sub(used)),
    }
}

/// `FoodBlock.tryTransform` on the clicking client: whether the server will do something.
pub fn would_transform(
    host: &dyn Host,
    click: &BlockClick<'_>,
    shown: ItemStack,
    servings: i32,
) -> bool {
    let (Some(held), Some(level)) = (click.stack, host.level(click.dimension.key().id())) else {
        return false;
    };
    let servings = u32::try_from(servings).unwrap_or(0);
    recipes::resolve(&mut Live::new(host, level, None), &shown, held, servings)
        .is_some_and(|outcome| times(held.count(), servings, outcome.servings) > 0)
}

/// `FoodBlock.tryTransform` on the server, for a display block of `kind` showing `shown`.
pub fn transform(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    state: BlockState,
    kind: DisplayKind,
    shown: ItemStack,
    servings: i32,
) -> bool {
    let (Some(held), Some(level), Some(player)) = (
        click.stack,
        host.level(click.dimension.key().id()),
        host.player(click.player),
    ) else {
        return false;
    };
    let servings = u32::try_from(servings).unwrap_or(0);
    let seed = seed(host, level);
    let Some(outcome) =
        recipes::resolve(&mut Live::new(&*host, level, seed), &shown, held, servings)
    else {
        return false;
    };
    let times = times(held.count(), servings, outcome.servings);
    let Some(result) = util::item_id(host, &outcome.result).filter(|_| times > 0) else {
        return false;
    };
    let sound = sound_for(host, held, &outcome);
    let mut hand = use_held(host, player, click.hand, held, times, &outcome);
    let facing = display::facing(host, state);
    match change(&outcome, &result, kind, servings, times) {
        Change::Become { block, servings } => {
            let servings = servings.to_string();
            set_block(host, level, click.pos, block, &facing, Some(&servings));
        }
        Change::Leave(left) => {
            hand.give(host, &outcome.result, times, false);
            if left > 0 {
                util::set_prop(host, level, click.pos, "stack_size", &left.to_string());
            } else {
                display::revert(host, level, click.pos, state, kind, true, &facing);
            }
        }
    }
    play(host, level, click.pos, sound, 0.9, 1.0);
    true
}

/// The clicking hand after the held item was used, filled by the first container given back.
struct Giver {
    player: PlayerRef,
    hand: Hand,
    empty: bool,
}

impl Giver {
    /// `FoodConversion.giveCopies`: `times` copies of `stack`, in stacks of their own size.
    fn give(&mut self, host: &mut dyn ServerHost, stack: &ItemStack, times: u32, to_hand: bool) {
        let max = max_stack_size(host, stack);
        let mut left = stack.count() * times;
        while left > 0 {
            let count = left.min(max);
            left -= count;
            let mut part = stack.clone();
            if part.set_count(count).is_err() {
                return;
            }
            if to_hand
                && self.empty
                && LivingRef::new(self.player.entity())
                    .set_hand_item(host, self.hand, Some(part.clone()))
                    == Ok(true)
            {
                self.empty = false;
                continue;
            }
            util::give(host, self.player, part);
        }
    }
}

fn max_stack_size(host: &dyn Host, stack: &ItemStack) -> u32 {
    match host.item_default_component(stack.item(), "minecraft:max_stack_size") {
        Some(Tag::Int(size)) => u32::try_from(size).unwrap_or(1).max(1),
        _ => 64,
    }
}

/// Takes `times` of the held item and gives back what each leaves; creative keeps its item and
/// gets nothing back.
fn use_held(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    held: &ItemStack,
    times: u32,
    outcome: &Outcome,
) -> Giver {
    let consumes = util::consumes_item(player.game_mode(&*host));
    let mut giver = Giver {
        player,
        hand,
        empty: consumes && held.count() <= times,
    };
    if !consumes {
        return giver;
    }
    util::shrink_hand(host, player, hand, held, times);
    let leftovers = if outcome.reconcile {
        recipes::reconcile(outcome.leftovers.clone(), host.item_crafting_remainder(held))
    } else {
        outcome.leftovers.clone()
    };
    for left in &leftovers {
        giver.give(host, left, times, true);
    }
    giver
}

/// `FoodConversion.soundFor`.
fn sound_for(host: &dyn Host, held: &ItemStack, outcome: &Outcome) -> &'static str {
    let taken = !outcome.converts_block;
    let container = outcome.leftovers.first().unwrap_or(held).item().id(host);
    let bucket = held.item().bucket_fluid(&host.block_states()).is_some();
    let drink = emptied(host, &recipes::book(), held, &mut || 0.0).is_some();
    conversion_sound(container.unwrap_or(""), taken, bucket, drink)
}

fn conversion_sound(container: &str, taken: bool, bucket: bool, drink: bool) -> &'static str {
    match container {
        "minecraft:glass_bottle" if taken => "minecraft:item.bottle.fill",
        "minecraft:glass_bottle" => "minecraft:item.bottle.empty",
        _ if container == BUCKET || bucket => {
            if taken {
                "minecraft:item.bucket.fill"
            } else {
                "minecraft:item.bucket.empty"
            }
        }
        "minecraft:bowl" => DIP_SOUND,
        _ if drink => DIP_SOUND,
        _ => "minecraft:block.item_frame.add_item",
    }
}

/// The spout's, as upstream plays with Create installed.
const DIP_SOUND: &str = "create:spout";

fn play(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sound: &str,
    volume: f32,
    pitch: f32,
) -> bool {
    let at = pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch, None)
}

/// A pitch from 0.9 to 1.1.
fn varied(host: &mut dyn ServerHost, level: LevelRef) -> f32 {
    0.9 + 0.2 * level.with_random(host, |r| r.next_float()).unwrap_or(0.5)
}

/// Sets `block` at `pos` in its default state, facing and serving as given.
fn set_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    block: &str,
    facing: &str,
    servings: Option<&str>,
) -> bool {
    let Some(mut state) = host.block_key(block).and_then(|k| host.block_state_default(k)) else {
        return false;
    };
    let facts = host.block_states();
    for (name, value) in [("facing", Some(facing)), ("stack_size", servings)] {
        if let Some(value) = value
            && let Ok(with) = state.with(&facts, name, value)
        {
            state = with;
        }
    }
    level
        .set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// The mod's `use_item_on_block`: plate work before anything else, then the blocks that have no
/// interaction of their own.
pub fn use_item_on_block(mut host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
    let click = event.click;
    let done = match (&mut host, event.phase) {
        (HostSide::Server(host), UsePhase::ItemBeforeBlock) => slice(*host, click),
        (HostSide::Client(host), UsePhase::ItemBeforeBlock) => {
            would_slice(*host, click)
        }
        (HostSide::Server(host), UsePhase::Block) => {
            transform_block(*host, click) || basin(*host, click)
        }
        (HostSide::Client(host), UsePhase::Block) => {
            would_transform_block(*host, click) || would_pour_in_basin(*host, click)
        }
        _ => false,
    };
    if !done {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

// ---- Food that is a block itself ----

/// Whether a block's own states let it be worked on: a bitten cake is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whole {
    /// It has servings and none are gone.
    Servings,
    Plain,
    Bitten,
}

fn whole(bites: Option<&str>, servings: Option<&str>) -> Whole {
    match (bites, servings) {
        (Some("0"), _) | (None, Some(_)) => Whole::Servings,
        (Some(_), _) => Whole::Bitten,
        (None, None) => Whole::Plain,
    }
}

/// What the held item makes of the clicked food block, and the new block's id.
fn block_outcome(
    host: &dyn Host,
    click: &BlockClick<'_>,
    seed: Option<u64>,
) -> Option<(Outcome, BlockState, String)> {
    let held = click.stack?;
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(host, click.pos)?;
    let id = state.block().id(host)?;
    // The display and container blocks have interactions of their own.
    if content_data::DISPLAY.binary_search_by(|def| def.block.cmp(id)).is_ok()
        || CONTAINERS.contains(&id)
        || id == generic::PLATE
        || id == generic::BOWL
    {
        return None;
    }
    let whole = whole(
        util::prop(host, state, "bites").as_deref(),
        util::prop(host, state, "servings").as_deref(),
    );
    let shown = ItemStack::of(host.block_item(state.block())?);
    let eligible = id.starts_with("createfood:")
        || block_in_tag(host, state, "createfood:display_interaction_blocks")
        || whole == Whole::Servings
        || host.item_default_component(shown.item(), "minecraft:food").is_some()
        || util::in_tag(host, &shown, "c:foods");
    if whole == Whole::Bitten || !eligible {
        return None;
    }
    let outcome = recipes::resolve(&mut Live::new(host, level, seed), &shown, held, 1)
        .filter(|outcome| outcome.converts_block)?;
    // Only a result that is a block can take its place.
    let block = host.item_block(outcome.result.item())?;
    let block = block.id(host).filter(|id| *id != "minecraft:air")?.to_owned();
    Some((outcome, state, block))
}

fn block_in_tag(host: &dyn Host, state: BlockState, tag: &str) -> bool {
    Identifier::parse(tag)
        .ok()
        .and_then(|tag| host.tags().key(&tag))
        .is_some_and(|tag| host.tags().block_in_tag(state.block(), tag.typed()) == Some(true))
}

fn would_transform_block(host: &dyn Host, click: &BlockClick<'_>) -> bool {
    block_outcome(host, click, None).is_some()
}

fn transform_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let (Some(held), Some(level), Some(player)) = (
        click.stack,
        host.level(click.dimension.key().id()),
        host.player(click.player),
    ) else {
        return false;
    };
    let seed = seed(host, level);
    let Some((outcome, state, block)) = block_outcome(&*host, click, seed) else {
        return false;
    };
    let sound = sound_for(host, held, &outcome);
    let facing = display::facing(host, state);
    if !set_block(host, level, click.pos, &block, &facing, None) {
        return false;
    }
    use_held(host, player, click.hand, held, 1, &outcome);
    play(host, level, click.pos, sound, 0.9, 1.0);
    true
}

// ---- Tools on a plate ----

/// The offhand's stack.
pub fn in_offhand(host: &dyn Host, player: PlayerRef) -> Option<ItemStack> {
    player
        .with_inventory(host, |view| {
            view.get(crate::handcraft::OFFHAND_SLOT)
                .and_then(|s| s.project())
        })
        .flatten()
}

/// The tools a click works with: the clicking hand's, and after the main hand's the offhand's.
fn tools(host: &dyn Host, click: &BlockClick<'_>) -> Vec<(Hand, ItemStack)> {
    let clicking = click.stack.map(|stack| (click.hand, stack.clone()));
    let other = (click.hand == Hand::Main)
        .then(|| in_offhand(host, host.player(click.player)?))
        .flatten()
        .map(|stack| (Hand::Off, stack));
    clicking.into_iter().chain(other).collect()
}

/// The food lying on the clicked plate, and its display block if it has one of its own.
fn on_plate(
    host: &dyn Host,
    click: &BlockClick<'_>,
) -> Option<(BlockState, ItemStack, Option<&'static DisplayDef>)> {
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(host, click.pos)?;
    let id = state.block().id(host)?;
    if id == generic::PLATE {
        let shown = host
            .block_entity(level, click.pos)?
            .item_slot(host, generic::SLOT)
            .ok()??;
        return Some((state, shown, None));
    }
    let at = content_data::DISPLAY
        .binary_search_by(|def| def.block.cmp(id))
        .ok()?;
    let def = &content_data::DISPLAY[at];
    Some((state, util::stack_of(host, def.item, 1)?, Some(def)))
}

/// Whether a recipe works `shown` with `tool`.
fn works(host: &dyn Host, shown: &ItemStack, tool: &ItemStack) -> bool {
    let (Some(shown), Some(id)) = (shown.item().id(host), tool.item().id(host)) else {
        return false;
    };
    recipes::book()
        .worked(shown, id, util::in_tag(host, tool, "c:tools/rolling_pin"))
        .next()
        .is_some()
}

/// `PlateSliceInteraction.couldSlice`.
pub fn would_slice(host: &dyn Host, click: &BlockClick<'_>) -> bool {
    on_plate(host, click).is_some_and(|(_, shown, _)| {
        tools(host, click)
            .iter()
            .any(|(_, tool)| works(host, &shown, tool))
    })
}

/// `PlateSliceInteraction.trySlice` with the first tool that makes something.
pub fn slice(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some((state, shown, def)) = on_plate(&*host, click) else {
        return false;
    };
    tools(&*host, click).into_iter().any(|(hand, tool)| {
        works(&*host, &shown, &tool) && slice_with(host, click, hand, &tool, state, &shown, def)
    })
}

/// Works the plate with one tool: the first recipe that makes something.
fn slice_with(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    hand: Hand,
    tool: &ItemStack,
    state: BlockState,
    shown: &ItemStack,
    def: Option<&'static DisplayDef>,
) -> bool {
    let (Some(level), Some(player)) = (
        host.level(click.dimension.key().id()),
        host.player(click.player),
    ) else {
        return false;
    };
    let (Some(shown), Some(tool_id)) = (util::item_id(host, shown), util::item_id(host, tool))
    else {
        return false;
    };
    let mut seed = seed(host, level).unwrap_or(0);
    let pin = util::in_tag(host, tool, "c:tools/rolling_pin");
    let made = recipes::book()
        .worked(&shown, &tool_id, pin)
        .map(|recipe| recipes::rolled(&recipe.outputs, &mut || draw(&mut seed)))
        .find(|made| !made.is_empty());
    let Some(made) = made else {
        return false;
    };
    let facing = display::facing(host, state);
    match def {
        None => {
            // The worked item is used up: it leaves its slot before the plate is emptied.
            let Some(entity) = host.block_entity(level, click.pos) else {
                return false;
            };
            let cleared = host.transaction(|host, tx| {
                entity
                    .set_item_slot(host, tx, generic::SLOT, None)
                    .map_err(|_| ())
            });
            if cleared.is_err() {
                return false;
            }
            drop_all(host, level, click.pos, &made);
            let plate = generic::empty_form(generic::PLATE);
            set_block(host, level, click.pos, plate, &facing, None);
        }
        Some(def) => {
            let servings = util::stack_size(host, state);
            let single = match made.as_slice() {
                [one] if servings == 1 && one.count() == 1 => util::item_id(host, one),
                _ => None,
            };
            let next = single.and_then(|item| display_block_for(&item, def.kind));
            if let Some(next) = next {
                set_block(host, level, click.pos, next.block, &facing, Some("1"));
            } else {
                drop_all(host, level, click.pos, &made);
                if servings > 1 {
                    let left = (servings - 1).to_string();
                    util::set_prop(host, level, click.pos, "stack_size", &left);
                } else {
                    display::revert(host, level, click.pos, state, def.kind, false, &facing);
                }
            }
        }
    }
    if util::consumes_item(player.game_mode(&*host)) {
        let slot = match hand {
            Hand::Off => EquipmentSlot::OffHand,
            _ => EquipmentSlot::MainHand,
        };
        let _ = LivingRef::new(player.entity()).hurt_and_break(host, slot, 1);
    }
    let pitch = varied(host, level);
    if !play(host, level, click.pos, "farmersdelight:block.cutting_board.knife_cut", 1.0, pitch) {
        play(host, level, click.pos, "minecraft:block.wool.hit", 1.0, pitch);
    }
    true
}

fn drop_all(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stacks: &[ItemStack]) {
    let [x, y, z] = pos.map(f64::from);
    for stack in stacks {
        let _ = level.spawn_item(host, x + 0.5, y + 0.75, z + 0.5, stack.clone(), 10);
    }
}

// ---- Fluids: the large bowl and Create's basin ----

fn is_basin(host: &dyn Host, click: &BlockClick<'_>) -> bool {
    host.level(click.dimension.key().id())
        .and_then(|level| level.block_state(host, click.pos))
        .and_then(|state| state.block().id(host))
        == Some(BASIN)
}

fn basin(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let sneaking = host
        .player(click.player)
        .and_then(|player| player.entity().is_shift_key_down(&*host))
        == Some(true);
    // Buckets and other fluid containers are Create's own to handle.
    let bucket = click
        .stack
        .is_none_or(|held| held.item().bucket_fluid(&host.block_states()).is_some());
    !sneaking && !bucket && is_basin(&*host, click) && exchange(host, click)
}

/// The client knows the held item, not whether the basin has room or the fluid it is dipped in.
fn would_pour_in_basin(host: &dyn Host, click: &BlockClick<'_>) -> bool {
    let sneaking = host
        .player(click.player)
        .and_then(|player| player.entity().is_shift_key_down(host))
        == Some(true);
    !sneaking && is_basin(host, click) && holds_drink(host, click.stack)
}

/// Whether the held item is one a recipe empties.
pub fn holds_drink(host: &dyn Host, held: Option<&ItemStack>) -> bool {
    held.is_some_and(|held| {
        held.item()
            .id(host)
            .is_some_and(|id| recipes::book().emptied(id, &mut || 0.0).is_some())
    })
}

/// Empties the held item into the clicked tanks, or else fills one of it from them.
pub fn exchange(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let (Some(held), Some(level), Some(player)) = (
        click.stack,
        host.level(click.dimension.key().id()),
        host.player(click.player),
    ) else {
        return false;
    };
    let Some(tanks) = level.capability(host, &FLUIDS, click.pos, None) else {
        return false;
    };
    let Some(id) = util::item_id(host, held) else {
        return false;
    };
    let book = recipes::book();
    let mut seed = seed(host, level).unwrap_or(0);
    let poured = emptied(&*host, &book, held, &mut || draw(&mut seed));
    let consumes = util::consumes_item(player.game_mode(&*host));
    let mut giver = Giver {
        player,
        hand: click.hand,
        empty: consumes && held.count() <= 1,
    };
    if let Some(poured) = poured
        && let Some(fluid) = host.fluid_key(&poured.fluid)
    {
        let fluid = FluidResource::of(&FluidStack::new(fluid, poured.amount));
        let went = host.transaction(|host, tx| match tanks.insert(host, tx, &fluid, poured.amount) {
            Ok(amount) if amount == poured.amount => Ok(()),
            _ => Err(()),
        });
        if went.is_ok() {
            if consumes {
                util::shrink_hand(host, player, click.hand, held, 1);
                if let Some(container) = &poured.container {
                    giver.give(host, container, 1, true);
                }
            }
            play(host, level, click.pos, "minecraft:item.bucket.empty", 1.0, 1.0);
            return true;
        }
    }
    for tank in 0..tanks.size(host) {
        let Some(fluid) = tanks.resource(host, tank) else {
            continue;
        };
        let amount = tanks.amount(host, tank);
        if fluid.to_stack(1).has_components() {
            continue;
        }
        let Some(name) = fluid.fluid().key().and_then(|f| f.id(&*host)).map(str::to_owned) else {
            continue;
        };
        let Some(dip) = book.dipped(&id, &name, amount, &mut || draw(&mut seed)) else {
            continue;
        };
        let taken = host.transaction(|host, tx| match tanks.extract(host, tx, &fluid, dip.amount) {
            Ok(amount) if amount == dip.amount => Ok(()),
            _ => Err(()),
        });
        if taken.is_err() {
            continue;
        }
        if consumes {
            util::shrink_hand(host, player, click.hand, held, 1);
        }
        giver.give(host, &dip.result, 1, false);
        let pitch = varied(host, level);
        play(host, level, click.pos, DIP_SOUND, 0.9, pitch);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn outcome(count: u32, servings: u32, converts_block: bool) -> Outcome {
        let mut host = FakeHost::new();
        let id = Identifier::parse("test:food").unwrap();
        host.registries.resolve_items(vec![id.clone()]).unwrap();
        Outcome {
            result: ItemStack::new(host.item_key(&id).unwrap(), count).unwrap(),
            leftovers: Vec::new(),
            converts_block,
            reconcile: false,
            servings,
        }
    }

    /// Two display blocks of one family, the first with a limit above 2.
    fn roomy() -> &'static DisplayDef {
        content_data::DISPLAY
            .iter()
            .find(|def| def.kind == DisplayKind::Plate && def.max_stack > 2)
            .unwrap()
    }

    #[test]
    fn as_many_held_items_are_used_as_there_are_servings_for() {
        assert_eq!(times(64, 6, 1), 6);
        assert_eq!(times(2, 6, 1), 2);
        assert_eq!(times(64, 7, 3), 2);
        assert_eq!(times(64, 2, 3), 0);
    }

    #[test]
    fn a_fully_converted_plate_serves_the_result() {
        let def = roomy();
        let max = u32::from(def.max_stack);
        let become_it = |servings| Change::Become { block: def.block, servings };
        let of = |o: &Outcome, servings, times| change(o, def.item, def.kind, servings, times);
        let whole = outcome(1, 1, true);
        assert_eq!(of(&whole, 2, 2), become_it(2));
        // Some servings are left as they were, so the results are handed over.
        assert_eq!(of(&whole, 3, 2), Change::Leave(1));
        // More than the new block holds.
        assert_eq!(of(&whole, max + 1, max + 1), Change::Leave(0));
        // A serving taken into a container leaves the food as it is.
        assert_eq!(of(&outcome(1, 1, false), 2, 1), Change::Leave(1));
        // Another family has no block for it.
        assert_eq!(
            change(&whole, "minecraft:stone", def.kind, 1, 1),
            Change::Leave(0)
        );
        assert_eq!(of(&outcome(3, 3, true), 3, 1), become_it(3));
    }

    #[test]
    fn a_bitten_cake_is_not_worked_on() {
        assert_eq!(whole(Some("0"), None), Whole::Servings);
        assert_eq!(whole(Some("3"), None), Whole::Bitten);
        assert_eq!(whole(None, Some("2")), Whole::Servings);
        assert_eq!(whole(None, None), Whole::Plain);
    }

    #[test]
    fn the_sound_follows_the_container() {
        let sound = conversion_sound;
        assert_eq!(sound("minecraft:glass_bottle", true, false, false), "minecraft:item.bottle.fill");
        assert_eq!(sound("minecraft:glass_bottle", false, false, true), "minecraft:item.bottle.empty");
        assert_eq!(sound("minecraft:bucket", false, true, true), "minecraft:item.bucket.empty");
        assert_eq!(sound("minecraft:bowl", false, false, false), DIP_SOUND);
        assert_eq!(sound("minecraft:apple", false, false, true), DIP_SOUND);
        assert_eq!(
            sound("minecraft:apple", false, false, false),
            "minecraft:block.item_frame.add_item"
        );
    }

    #[test]
    fn the_draws_are_spread_between_none_and_all() {
        let mut seed = 7;
        let draws: Vec<f32> = (0..2000).map(|_| draw(&mut seed)).collect();
        assert!(draws.iter().all(|d| (0.0..1.0).contains(d)));
        let low = draws.iter().filter(|d| **d < 0.25).count();
        assert!((400..600).contains(&low), "{low}");
    }
}
