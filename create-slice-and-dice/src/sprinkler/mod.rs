//! The Sprinkler: a fluid tank that applies an area action while its fluid lasts.
//!
//! Upstream is `SprinklerBlock`, `SprinklerBlockEntity`, `StaticSprinklerBehaviour`, the
//! `sliceanddice:sprinkler` datapack registry and its action types. The tank is a
//! `ModFluidTanks` declaration, the action cycle runs from the block entity's tick, and the
//! definitions are read from the registry the mod declares.

pub mod actions;
pub mod context;
pub mod data;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockState, ClientHost, Compound,
    DatapackField, DatapackFieldKind, DatapackRegistrySync, DatapackValue, Direction,
    FluidBoxOptions, FluidStack, Host, HostBlockStates, HostFluidStates, HostSide, HostTransaction,
    InteractionResult, LevelHost, LevelRef, ModFluidTanks, Registrar, ServerHost, SupportType, Tag,
    UseItemOnEvent,
};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

/// `StaticSprinklerBehaviour.cooldown`: ticks between two checks.
pub const COOLDOWN: i32 = 40;
/// The saved countdown, upstream's `ProcessingTicks`.
const PROCESSING_TICKS: &str = "ProcessingTicks";
/// The sprinkler's vertical span, upstream's `Vec3i(radius + bonus, 7, radius + bonus)`.
pub const HEIGHT: i32 = 7;
/// The synced client fields: whether the actions run, and the tank's fluid.
const ACTIVE: &str = "Active";
const FLUID: &str = "Fluid";
const FLUID_AMOUNT: &str = "FluidAmount";

/// The floor Sprinkler's item key, resolved at registration for the placement hook.
static FLOOR_ITEM: OnceLock<mod_api::ItemKey> = OnceLock::new();
/// The drip particles this mod asks the client to draw, by id: the vanilla water and lava
/// drips `Fluid.getDripParticle` names. Another fluid's drip is not drawn.
static DRIP_PARTICLES: Mutex<Vec<(&'static str, mod_api::ParticleKey)>> = Mutex::new(Vec::new());

/// What the client was last sent: the running flag and the tank's fluid.
#[derive(Clone, Debug, PartialEq)]
struct Synced {
    active: bool,
    fluid: Option<String>,
    amount: i32,
}

/// One Sprinkler's tick state, upstream's behaviour fields: the definitions running and
/// what the client was last sent.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    running: Vec<String>,
    synced: Option<Synced>,
}

/// The per-block states of one dimension.
type DimensionStates = HashMap<[i32; 3], State>;

/// The per-block states, by dimension.
type StateMap = HashMap<mod_api::LevelKey, DimensionStates>;

static STATES: Mutex<Option<StateMap>> = Mutex::new(None);

fn states() -> std::sync::MutexGuard<'static, Option<StateMap>> {
    STATES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `f` on the dimension's states, adding the dimension only when absent.
fn with_dimension<R>(
    map: &mut StateMap,
    dimension: mod_api::LevelKey,
    f: impl FnOnce(&mut DimensionStates) -> R,
) -> R {
    f(map.entry(dimension).or_default())
}

fn state_of(dimension: mod_api::LevelKey, pos: [i32; 3]) -> State {
    states()
        .as_ref()
        .and_then(|map| map.get(&dimension))
        .and_then(|states| states.get(&pos))
        .cloned()
        .unwrap_or_default()
}

fn set_state(dimension: mod_api::LevelKey, pos: [i32; 3], state: State) {
    let mut guard = states();
    let map = guard.get_or_insert_with(HashMap::new);
    with_dimension(map, dimension, |states| {
        if state == State::default() {
            states.remove(&pos);
        } else {
            states.insert(pos, state);
        }
    });
}

/// Drops every kept state: the server stopped, so its block entities are gone.
pub fn clear_states() {
    *states() = None;
}

fn forget_state(dimension: mod_api::LevelKey, pos: [i32; 3]) {
    if let Some(map) = states().as_mut()
        && let Some(states) = map.get_mut(&dimension)
    {
        states.remove(&pos);
    }
}

pub fn register(r: &mut dyn Registrar, _cx: &mod_api::RegistrationContext) {
    let _ = FLOOR_ITEM.set(r.item_key(crate::ids::FLOOR_SPRINKLER));
    {
        let mut particles = DRIP_PARTICLES
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for id in ["minecraft:dripping_water", "minecraft:dripping_lava"] {
            particles.push((id, r.particle_key(id)));
        }
    }
    let block = r.block_key(crate::ids::SPRINKLER);
    // The tank. Upstream's capability answers only the face its `type` property points at
    // (up for a ceiling Sprinkler, down for a floor one); a declaration's faces are fixed, so
    // both vertical faces reach it here.
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![crate::config::SPRINKLER_CAPACITY];
    tanks.faces = std::array::from_fn(|face| {
        if face == Direction::Up as usize || face == Direction::Down as usize {
            vec![0]
        } else {
            Vec::new()
        }
    });
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    r.block_fluids(&block, tanks);

    let kind = r
        .block_entity_type("sprinkler")
        .blocks(&[crate::ids::SPRINKLER])
        .build();
    if let Err(e) = r.block_entity_part(&kind, SprinklerEntityPart) {
        log::error!("the sprinkler's block entity part was refused: {e:?}");
    }
    r.block_part(block, SprinklerBlockPart);

    #[cfg(not(test))]
    if let Err(error) =
        create::api::goggles::register_goggle_tooltip(crate::ids::SPRINKLER, tank_tooltip)
    {
        log::error!("the sprinkler's goggle tooltip was refused: {error}");
    }

    // The `sliceanddice:sprinkler` registry: a fluid selector, a range bonus and an action.
    if let Err(e) = r.declare_datapack_registry(
        crate::ids::SPRINKLER_REGISTRY,
        DatapackRegistrySync::Required,
        registry_fields(),
    ) {
        log::error!("the sprinkler registry was refused: {e:?}");
    }
}

/// The `sliceanddice:sprinkler` registry's schema: a fluid id or tag, an optional positive
/// `rangeBonus` and an action with its type and parameters.
pub fn registry_fields() -> Vec<DatapackField> {
    vec![
        DatapackField::required(
            "fluid",
            DatapackFieldKind::Record {
                fields: vec![
                    DatapackField::optional("fluid", DatapackFieldKind::Identifier),
                    DatapackField::optional("tag", DatapackFieldKind::Identifier),
                ],
            },
        ),
        DatapackField::with_default(
            "rangeBonus",
            DatapackFieldKind::Int {
                // Upstream's codec is POSITIVE_INT with a default of 0, which its
                // default bypasses; the schema's minimum has to admit the default.
                min: 0,
                max: i64::from(i32::MAX),
            },
            DatapackValue::Int(0),
        ),
        DatapackField::required(
            "action",
            DatapackFieldKind::Record {
                fields: vec![
                    DatapackField::required("type", DatapackFieldKind::Identifier),
                    DatapackField::optional("damage_type", DatapackFieldKind::Identifier),
                    DatapackField::optional(
                        "amount",
                        DatapackFieldKind::Float {
                            min: 0.0,
                            max: f64::MAX,
                        },
                    ),
                    DatapackField::optional(
                        "factor",
                        DatapackFieldKind::Float {
                            min: 0.0,
                            max: f64::MAX,
                        },
                    ),
                    DatapackField::optional("condition", DatapackFieldKind::Identifier),
                ],
            },
        ),
    ]
}

/// The registry declaration, as the game decodes its entry files.
pub fn declaration() -> mod_api::DatapackRegistryDeclaration {
    mod_api::DatapackRegistryDeclaration {
        mod_id: "sliceanddice".into(),
        key: data::REGISTRY.into(),
        fields: registry_fields(),
        sync: DatapackRegistrySync::Required,
    }
}

/// The block-side behaviour.
struct SprinklerBlockPart;

/// The block-entity-side behaviour; a Part type attaches once per target.
struct SprinklerEntityPart;

/// `SprinklerType` of a state, from its `type` property.
pub fn kind_of(host: &dyn Host, state: BlockState) -> context::SprinklerType {
    let states = host.block_states();
    let value = state.property(&states, "type").ok().flatten();
    context::SprinklerType::parse(value)
}

/// The API face of a direction.
fn block_face(direction: Direction) -> mod_api::BlockFace {
    match direction {
        Direction::Down => mod_api::BlockFace::Down,
        Direction::Up => mod_api::BlockFace::Up,
        Direction::North => mod_api::BlockFace::North,
        Direction::South => mod_api::BlockFace::South,
        Direction::West => mod_api::BlockFace::West,
        Direction::East => mod_api::BlockFace::East,
    }
}

/// A block position moved by a direction.
fn offset(pos: [i32; 3], direction: Direction) -> [i32; 3] {
    let (dx, dy, dz) = match direction {
        Direction::Down => (0, -1, 0),
        Direction::Up => (0, 1, 0),
        Direction::North => (0, 0, -1),
        Direction::South => (0, 0, 1),
        Direction::West => (-1, 0, 0),
        Direction::East => (1, 0, 0),
    };
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

/// An `int` from a compound, 0 when absent or another type.
fn int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

/// A `bool` from a compound, false when absent or another type.
fn bool_of(nbt: &Compound, key: &str) -> bool {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(value)) => *value != 0,
        _ => false,
    }
}

/// A string from a compound.
fn string_of(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    }
}

fn tooltip_tank(nbt: &Compound) -> Option<(Option<String>, i32)> {
    if !matches!(nbt.get(&FLUID_AMOUNT.into()), Some(Tag::Int(_))) {
        return None;
    }
    let amount = int(nbt, FLUID_AMOUNT).clamp(0, crate::config::SPRINKLER_CAPACITY);
    let fluid = (amount > 0).then(|| string_of(nbt, FLUID)).flatten();
    Some((fluid, amount))
}

/// A whole number with English grouping, as Create's goggles print amounts
/// (`LangNumberFormat`, `1,000`).
fn grouped(value: i32) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if value < 0 {
        out.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The Sprinkler's goggle lines: Create's `IHaveGoggleInformation.containedFluidTooltip` for its
/// one tank (upstream's `SprinklerBlockEntity.addToGoggleTooltip`), from the synced tank only.
#[cfg(not(test))]
fn tank_tooltip(
    query: &create::api::goggles::TooltipQuery<'_>,
    lines: &mut Vec<mod_api::Text>,
) -> bool {
    use create::api::goggles::for_goggles;
    use mod_api::{Text, text::TextStyle};

    fn styled(text: Text, color: &str) -> Text {
        let mut style = TextStyle::default();
        style.color = Some(color.into());
        text.with_style(style)
    }
    let millibuckets = |amount: i32| {
        Text::literal(grouped(amount)).append(Text::translate("create.generic.unit.millibuckets", vec![]))
    };

    let Some((fluid, amount)) = tooltip_tank(query.data) else {
        return false;
    };
    let capacity = crate::config::SPRINKLER_CAPACITY;
    lines.push(for_goggles(
        Text::translate("create.gui.goggles.fluid_container", vec![]),
        0,
    ));
    let host = query.host();
    let name = fluid.as_deref().map(|id| {
        // `FluidStack.getHoverName`: the fluid type's description id.
        let key = host
            .fluid_key(id)
            .and_then(|key| host.fluid_states().type_properties(key))
            .map(|properties| properties.description_id)
            .unwrap_or_else(|| format!("fluid_type.{}", id.replacen(':', ".", 1)));
        Text::translate(key, vec![])
    });
    match name {
        Some(name) => {
            lines.push(for_goggles(styled(name, "gray"), 1));
            lines.push(for_goggles(
                styled(
                    Text::literal("")
                        .append(styled(millibuckets(amount), "gold"))
                        .append(Text::literal(" / "))
                        .append(styled(millibuckets(capacity), "dark_gray")),
                    "gray",
                ),
                1,
            ));
        }
        None => lines.push(for_goggles(
            styled(
                Text::translate("create.gui.goggles.fluid_container.capacity", vec![])
                    .append(styled(millibuckets(capacity), "gold")),
                "gray",
            ),
            1,
        )),
    }
    true
}

/// What a tank holds: the fluid and the amount, the fluid absent when empty.
#[derive(Clone, Debug, Default, PartialEq)]
struct TankContents {
    fluid: Option<mod_api::FluidResource>,
    amount: u32,
}

impl TankContents {
    /// The contents as a stack, `minecraft:empty` for an empty tank as NeoForge's
    /// `FluidStack.EMPTY` is.
    fn stack(&self) -> Option<FluidStack> {
        let resource = self.fluid.as_ref()?;
        Some(resource.to_stack(self.amount))
    }

    fn is_empty(&self) -> bool {
        self.fluid.is_none() || self.amount == 0
    }
}

/// The tank's contents through `face`, if the block has a fluid handler there.
fn tank_of(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: Direction,
) -> Option<TankContents> {
    let capacity = level.capability(host, &mod_api::FLUIDS, pos, Some(face))?;
    let fluid = capacity.resource(host, 0);
    let amount = capacity.amount(host, 0);
    Some(TankContents { fluid, amount })
}

/// Drains `amount` from the tank in a transaction, returning the drained stack.
fn drain_tank(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: Direction,
    amount: u32,
) -> Option<FluidStack> {
    host.transaction(|host, tx| -> Result<Option<FluidStack>, ()> {
        let Some(capacity) = level.capability(host, &mod_api::FLUIDS, pos, Some(face)) else {
            return Err(());
        };
        let Some(resource) = capacity.resource(host, 0) else {
            return Err(());
        };
        match capacity.extract_at(host, tx, 0, &resource, amount) {
            Ok(0) | Err(_) => Err(()),
            Ok(taken) => Ok(Some(resource.to_stack(taken))),
        }
    })
    .ok()
    .flatten()
}

/// The decoded definitions, read once per data load: the registry changes only on a
/// reload, which [`clear_definitions`] follows.
static DEFINITIONS: Mutex<Option<std::sync::Arc<[data::SprinklerEntry]>>> = Mutex::new(None);

/// Drops the definitions kept from the previous load.
pub fn clear_definitions() {
    *DEFINITIONS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The registry's definitions, decoded, from the cache when the load didn't change.
fn definitions(
    host: &mut dyn ServerHost,
    level: LevelRef,
) -> std::sync::Arc<[data::SprinklerEntry]> {
    if let Some(cached) = DEFINITIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
    {
        return cached;
    }
    let (entries, diagnostic) = read_definitions(host, level);
    let decoded: std::sync::Arc<[data::SprinklerEntry]> = entries.into();
    // A failed read is not kept: the registry may not be published yet, and the next
    // tick reads again.
    if diagnostic.is_empty() {
        *DEFINITIONS.lock().unwrap_or_else(PoisonError::into_inner) = Some(decoded.clone());
    } else {
        log::warn!("sliceanddice: sprinkler definitions: {diagnostic}");
    }
    decoded
}

/// Reads the definitions of the registry, decoded, with a diagnostic of what failed.
fn read_definitions(
    host: &mut dyn ServerHost,
    level: LevelRef,
) -> (Vec<data::SprinklerEntry>, String) {
    let mut ids = Vec::new();
    let mut diagnostic = String::new();
    if let Err(error) = level.visit_datapack_entries(host, data::REGISTRY, &mut |id| {
        ids.push(id.to_owned());
        std::ops::ControlFlow::Continue(())
    }) {
        diagnostic = format!("visit {error:?}");
    }
    let mut out = Vec::new();
    for id in ids {
        let mut parsed = None;
        let read = level.datapack_read(host, data::REGISTRY, &id, &mut |entry| match data::parse(
            &id, entry,
        ) {
            Ok(entry) => parsed = Some(entry),
            Err(why) => diagnostic = format!("parse {id} {why}"),
        });
        if let Err(why) = read {
            diagnostic = format!("read {id} {why:?}");
        }
        out.extend(parsed);
    }
    (out, diagnostic)
}

/// The ids of the definitions `fluid` matches, in registry order
/// (`Sprinkler.findMatching`).
pub fn find_matching(
    definitions: &[data::SprinklerEntry],
    fluid: &str,
    in_tag: impl Fn(&str) -> bool,
) -> Vec<String> {
    definitions
        .iter()
        .filter(|entry| data::matches(&entry.fluid, fluid, &in_tag))
        .map(|entry| entry.id.clone())
        .collect()
}

/// The fluid id of a stack, for matching.
fn fluid_id(host: &dyn Host, stack: &FluidStack) -> Option<String> {
    Some(stack.key()?.id(host)?.to_owned())
}

/// Whether a fluid is in a tag, answered through the loaded tags.
fn in_tag(host: &dyn Host, fluid: &FluidStack, tag: &str) -> bool {
    let Ok(id) = mod_api::Identifier::parse(tag) else {
        return false;
    };
    let Some(key) = host.tags().key(&id) else {
        return false;
    };
    fluid.key().is_some_and(|fluid| {
        host.tags()
            .fluid_in_tag(fluid, key.typed())
            .unwrap_or(false)
    })
}

/// One check, upstream's `SprinklerBehaviour.check`: when the tank holds a use's worth of
/// fluid, find the matching definitions, drain one use, run their stop, start and consume
/// actions, and count down a cooldown; otherwise stop counting down. Returns the new
/// countdown and whether the actions run.
fn check(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    kind: context::SprinklerType,
    dimension: mod_api::LevelKey,
) -> (i32, bool) {
    let used = crate::config::sprinkler_fluid_per_use().max(0) as u32;
    let face = kind.input();
    let Some(tank) = tank_of(host, level, pos, face) else {
        return (0, false);
    };
    // `tank.drain(used, SIMULATE)`: the tank can give a whole use. Upstream keeps the
    // running definitions when it can't: actions stop ticking but no stop action runs, and
    // the same definitions don't start again when fluid returns.
    let active = tank.amount >= used;
    if !active {
        return (0, false);
    }
    // Upstream matches against the simulated drain: with a zero use that is an empty
    // stack, which matches no definition, so nothing starts or consumes for free.
    let simulated = if used == 0 || tank.is_empty() {
        None
    } else {
        tank.stack()
    };
    let definitions = definitions(host, level);
    let matches = match &simulated {
        Some(stack) => match fluid_id(&*host, stack) {
            Some(fluid) => find_matching(&definitions, &fluid, |tag| in_tag(&*host, stack, tag)),
            None => Vec::new(),
        },
        None => Vec::new(),
    };
    let state = state_of(dimension, pos);
    let stopped: Vec<String> = state
        .running
        .iter()
        .filter(|id| !matches.contains(id))
        .cloned()
        .collect();
    let started: Vec<String> = matches
        .iter()
        .filter(|id| !state.running.contains(id))
        .cloned()
        .collect();
    let drained = if used == 0 {
        Some(None)
    } else {
        drain_tank(host, level, pos, face, used).map(Some)
    };
    let Some(drained) = drained else {
        return (0, false);
    };
    for (ids, fluid, phase) in [
        (&stopped, None, actions::Phase::Stop),
        (&started, drained.as_ref(), actions::Phase::Start),
        (&matches, drained.as_ref(), actions::Phase::Consume),
    ] {
        actions::run_all(host, level, pos, kind, &definitions, ids, fluid, phase);
    }
    let mut next = state;
    next.running = matches;
    set_state(dimension, pos, next);
    (COOLDOWN, true)
}

/// `tickSprinklers`: the running definitions' per-tick actions, with the tank's fluid.
fn tick_sprinklers(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    kind: context::SprinklerType,
    dimension: mod_api::LevelKey,
) {
    let state = state_of(dimension, pos);
    if state.running.is_empty() {
        return;
    }
    let tank = tank_of(host, level, pos, kind.input());
    let fluid = tank.as_ref().and_then(TankContents::stack);
    let definitions = definitions(host, level);
    actions::run_all(
        host,
        level,
        pos,
        kind,
        &definitions,
        &state.running,
        fluid.as_ref(),
        actions::Phase::Tick,
    );
}

/// The client fields to send when they changed: the running flag and the tank's fluid.
/// Returns none when the client already has them.
fn client_fields(
    dimension: mod_api::LevelKey,
    pos: [i32; 3],
    active: bool,
    fluid: Option<&str>,
    amount: i32,
) -> Option<Compound> {
    {
        let mut guard = states();
        let map = guard.get_or_insert_with(HashMap::new);
        let states = map.entry(dimension).or_default();
        let state = states.entry(pos).or_default();
        let same = state.synced.as_ref().is_some_and(|synced| {
            synced.active == active && synced.amount == amount && synced.fluid.as_deref() == fluid
        });
        if same {
            return None;
        }
        state.synced = Some(Synced {
            active,
            fluid: fluid.map(str::to_owned),
            amount,
        });
    }
    let mut fields = Compound::new();
    fields.insert(ACTIVE.into(), Tag::Byte(i8::from(active)));
    if let Some(fluid) = fluid {
        fields.insert(FLUID.into(), Tag::String(fluid.into()));
    }
    fields.insert(FLUID_AMOUNT.into(), Tag::Int(amount));
    Some(fields)
}

fn is_wrench_stack(host: &dyn Host, stack: &mod_api::ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench_stack(host, stack);
    #[cfg(test)]
    return stack.item().id(host) == Some("create:wrench");
}

#[mod_api::sunrise_part]
impl BlockPart for SprinklerBlockPart {
    /// `SprinklerBlock.onWrenched` and `IWrenchable.onSneakWrenched`: a wrench cycles the
    /// Sprinkler between the ceiling and the floor form; a sneaking wrench picks it up.
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let host_ref: &dyn Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        let wrench = is_wrench_stack(host_ref, stack);
        let HostSide::Server(host) = host else {
            return wrench.then_some(InteractionResult::Success);
        };
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        if !wrench {
            // A fluid container fills or drains the tank, as NeoForge's bucket hook does
            // on the item's use.
            let side = Direction::ALL
                .into_iter()
                .find(|direction| direction.normal() == click.hit.face);
            if mod_api::fluid_util::interact_with_fluid_handler(
                host, player, click.hand, level, click.pos, side,
            ) {
                return Some(InteractionResult::Success);
            }
            return None;
        }
        if player.may_build(&*host) != Some(true) {
            return None;
        }
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        if sneaking {
            // `onSneakWrenched`: the drops go to the player's inventory, the block is removed
            // without dropping again.
            let drops = level.destroy_block(
                host,
                click.pos,
                true,
                Some(stack),
                Some(player.entity()),
                true,
            );
            if let Ok(Some(drops)) = drops {
                let creative = player.game_mode(host) == Some(mod_api::GameMode::Creative);
                if !creative {
                    for drop in drops {
                        let _ = player.give_stack(host, drop);
                    }
                }
            }
            return Some(InteractionResult::Success);
        }
        let states = host.block_states();
        let current = event.state.property(&states, "type").ok().flatten();
        let next = if context::SprinklerType::parse(current) == context::SprinklerType::Ceiling {
            "floor"
        } else {
            "ceiling"
        };
        let state = event.state.with(&states, "type", next).ok()?;
        let written = level.set_block(
            host,
            click.pos,
            state,
            mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
        );
        if written == Ok(true) {
            let at = center(click.pos);
            let _ = level.play_sound(
                host,
                "create:wrench_rotate",
                at,
                mod_api::SoundSource::Blocks,
                0.8,
                1.0,
                None,
            );
        }
        // IWrenchable answers SUCCESS whether or not the write changed anything.
        Some(InteractionResult::Success)
    }

    /// The running set is the block entity's: drop it when the block is removed, as a new
    /// block entity starts empty.
    fn remove_block(
        &self,
        _level: &dyn mod_api::LevelHost,
        event: &mut mod_api::RemoveBlockEvent,
    ) -> Option<BlockState> {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        forget_state(event.dimension.key(), pos);
        None
    }

    /// `SprinklerBlock.hasAnalogOutputSignal`.
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `ComparatorUtil.levelOfSmartFluidTank`: the tank's fill fraction as a comparator level.
    fn analog_output(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(entity) = level.block_entity(pos) else {
            return;
        };
        let Some(nbt) = level.block_entity_data(entity) else {
            return;
        };
        let amount = tank_nbt(&nbt).1.max(0) as u32;
        event.output = actions::comparator_level(amount, crate::config::SPRINKLER_CAPACITY as u32);
    }

    /// `SprinklerBlock.getCloneItemStack`: the floor form picks the floor item.
    fn clone_item_stack(
        &self,
        host: &dyn Host,
        event: &mut mod_api::CloneItemStackEvent<'_>,
    ) -> Option<mod_api::ItemStack> {
        let states = host.block_states();
        let kind =
            context::SprinklerType::parse(event.state.property(&states, "type").ok().flatten());
        let id = match kind {
            context::SprinklerType::Ceiling => crate::ids::SPRINKLER,
            context::SprinklerType::Floor => crate::ids::FLOOR_SPRINKLER,
        };
        let key = host.item_key(&mod_api::Identifier::parse(id).ok()?)?;
        mod_api::ItemStack::new(key, 1)
    }

    /// `FloorSprinklerItem.getPlacementState`: the floor item places the floor form.
    fn state_for_placement(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        if event.context.item != FLOOR_ITEM.get().copied() {
            return None;
        }
        let host: &dyn mod_api::LevelHost = match &level {
            mod_api::LevelSide::Server(host) => &**host,
            mod_api::LevelSide::Client(host) => &**host,
        };
        let state = host.state_with_property(event.state, "type", "floor")?;
        Some(Some(state))
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SprinklerEntityPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for SprinklerEntityPart {
    /// What the client draws of the Sprinkler when its chunk is sent: the running flag from
    /// the saved countdown, and the tank's fluid. Upstream's renderer reads the synced tank
    /// and behaviour state.
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(update_fields(event.entity.nbt()))
    }

    /// `StaticSprinklerBehaviour.tick`: needs the block behind it, counts down, checks the
    /// tank every cooldown and runs the actions while active.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, state, remaining, tank)) = event.subject.with_view(|view| {
            (
                view.position(),
                view.level(),
                view.state(),
                int(view.nbt(), PROCESSING_TICKS),
                tank_nbt(view.nbt()),
            )
        }) else {
            return;
        };
        let kind = kind_of(event.subject.host(), state);
        let dimension = {
            let host = event.subject.host();
            match level.dimension().id(&*host) {
                Some(id) => match mod_api::LevelKey::parse(id) {
                    Ok(dimension) => dimension,
                    Err(_) => return,
                },
                None => return,
            }
        };
        // The block behind the tank's pipe face must not be sturdy.
        let attached_pos = offset(pos, kind.input().opposite());
        let attached = {
            let host = event.subject.host();
            level.block_face_sturdy(
                host,
                attached_pos,
                block_face(kind.input()),
                SupportType::Full,
            )
        };
        if attached == Some(true) {
            return;
        }
        let (next, active) = {
            let host = event.subject.host();
            if remaining > 1 {
                (remaining - 1, true)
            } else {
                check(host, level, pos, kind, dimension)
            }
        };
        if active {
            let host = event.subject.host();
            tick_sprinklers(host, level, pos, kind, dimension);
        }
        if next != remaining {
            event.subject.with_view(|mut view| {
                view.set_nbt(PROCESSING_TICKS.into(), Some(Tag::Int(next)));
            });
        }
        let fields = client_fields(dimension, pos, active, tank.0.as_deref(), tank.1);
        if let Some(fields) = fields {
            let handle = event.subject.with_view(|mut view| {
                view.set_client_update_fields(fields);
                view.handle()
            });
            if let Some(entity) = handle {
                let host = event.subject.host();
                let _ = entity.sync(host);
                // The comparator's signal changed even though the state did not.
                let _ = level.update_neighbors(
                    host,
                    pos,
                    state,
                    mod_api::NeighbourUpdate::OutputSignal,
                );
            }
        }
    }

    /// The client's half: the drip particles while the actions run.
    fn block_entity_client_tick(&self, event: &mut mod_api::BlockEntityClientTickEvent<'_>) {
        let Some((pos, level, state, active, amount, fluid)) = event.subject.with_view(|view| {
            let nbt = view.nbt();
            (
                view.position(),
                view.level(),
                view.state(),
                bool_of(nbt, ACTIVE),
                int(nbt, FLUID_AMOUNT),
                string_of(nbt, FLUID),
            )
        }) else {
            return;
        };
        if !active || amount <= 0 {
            return;
        }
        let host = event.subject.host();
        let kind = kind_of(host, state);
        let Some(fluid) = fluid.as_deref().and_then(|id| host.fluid_key(id)) else {
            return;
        };
        let Some(properties) = host.fluid_states().type_properties(fluid) else {
            return;
        };
        let Some(particle_id) = properties.drip_particle else {
            return;
        };
        let Some(particle) = registered_particle(&particle_id) else {
            return;
        };
        let options = mod_api::ParticleOptions::simple(particle);
        let at = center(pos);
        match kind {
            context::SprinklerType::Ceiling => {
                let draws =
                    level.with_random(host, |random| (random.next_double(), random.next_double()));
                let (x, z) = match draws {
                    Some((x, z)) => (x * 2.0 - 1.0, z * 2.0 - 1.0),
                    None => return,
                };
                let at = [at[0] + x * 0.3, at[1] + 2.0 / 16.0, at[2] + z * 0.3];
                let _ = host.add_particle(&options, at, [x * 0.2, -0.1, z * 0.2]);
            }
            context::SprinklerType::Floor => {
                let time = animation_ticks(level, host);
                let progress = (time as f32 * 15.0 * std::f32::consts::PI) / 180.0;
                for offset in [0.0_f32, 0.25, 0.5, 0.75] {
                    let radians = progress + offset * std::f32::consts::TAU;
                    let x = f64::from(radians.sin());
                    let z = f64::from(radians.cos());
                    let at = [at[0] + x * 0.5, at[1] + 2.0 / 16.0, at[2] + z * 0.5];
                    let strength = level
                        .with_random(host, |random| random.next_double() * 0.05 + 0.15)
                        .unwrap_or(0.15);
                    let _ = host.add_particle(&options, at, [x * strength, 0.2, z * strength]);
                }
            }
        }
    }

    /// `SprinklerRenderer`: the floor head turns at the behaviour's speed, and a ceiling
    /// Sprinkler shows the fluid it holds.
    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let kind = kind_of(host, event.state);
        let active = bool_of(event.entity.nbt(), ACTIVE);
        let draw = &mut *event.draw;
        match kind {
            context::SprinklerType::Floor => {
                let Some(model) = crate::client::model(crate::client::SPRINKLER_HEAD) else {
                    return;
                };
                let speed = if active { 15.0 } else { 0.0 };
                draw.push();
                draw.spin([0.0, 1.0, 0.0], [0.5, 0.5, 0.5], speed, 0.0);
                let _ = draw.model(model, 0xFFFFFFFF);
                draw.still();
                draw.pop();
            }
            context::SprinklerType::Ceiling => {
                let amount = int(event.entity.nbt(), FLUID_AMOUNT);
                if amount <= 0 {
                    return;
                }
                let Some(fluid) = string_of(event.entity.nbt(), FLUID) else {
                    return;
                };
                let Some(key) = host.fluid_key(&fluid) else {
                    return;
                };
                let stack = FluidStack::new(key, amount.max(0) as u32);
                draw.fluid_box(
                    &stack,
                    [0.25, 11.0 / 16.0, 0.25, 0.75, 12.0 / 16.0, 0.75],
                    // The bottom face is what a player under a ceiling Sprinkler sees.
                    FluidBoxOptions::new(true, 0.0),
                );
            }
        }
    }

    /// The running set is the block's: drop it when its chunk unloads.
    fn on_chunk_unloaded(&self, host: HostSide, event: &mut mod_api::OnChunkUnloadedEvent<'_>) {
        let host_ref: &dyn Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        let Some(level) = event.block_entity.level(host_ref) else {
            return;
        };
        let Some(id) = level.dimension().id(host_ref) else {
            return;
        };
        let Ok(dimension) = mod_api::LevelKey::parse(id) else {
            return;
        };
        forget_state(dimension, event.pos);
    }
}

/// The drip particle registered for `id`.
fn registered_particle(id: &str) -> Option<mod_api::ParticleKey> {
    DRIP_PARTICLES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, key)| *key)
}

/// The tank's fluid and amount in a block entity's saved compound, under `fluids` as the
/// engine stores a mod block's tanks: the primary tank's entry.
fn tank_nbt(nbt: &Compound) -> (Option<String>, i32) {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(entry)) = list.first() else {
        return (None, 0);
    };
    let amount = match entry.get(&"Amount".into()) {
        Some(Tag::Int(amount)) if *amount > 0 => *amount,
        _ => 0,
    };
    let fluid = match entry.get(&"Fluid".into()) {
        Some(Tag::String(fluid)) if fluid.to_string_lossy() != "minecraft:empty" => {
            Some(fluid.to_string_lossy())
        }
        _ => None,
    };
    (fluid, amount)
}

/// The client fields of a saved Sprinkler: its running flag and its tank contents. The
/// amount is always written, 0 when the tank holds nothing, because the tag merges into
/// the client's saved copy: a client that had fluid must be told it is gone.
fn update_fields(nbt: &Compound) -> Compound {
    let (fluid, amount) = tank_nbt(nbt);
    let mut tag = Compound::new();
    tag.insert(
        ACTIVE.into(),
        Tag::Byte(i8::from(int(nbt, PROCESSING_TICKS) > 0)),
    );
    if let Some(fluid) = fluid {
        tag.insert(FLUID.into(), Tag::String(fluid.as_str().into()));
    }
    tag.insert(FLUID_AMOUNT.into(), Tag::Int(amount));
    tag
}

/// The block's centre: `BlockPos.getCenter`.
fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

/// The animation clock in ticks, for the floor head's turn: the level's game time,
/// upstream's `AnimationTickHolder.getRenderTime` without the partial tick.
fn animation_ticks(level: LevelRef, host: &mut dyn ClientHost) -> f64 {
    level.game_time(&*host).unwrap_or(0) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, fluid: data::FluidSelector) -> data::SprinklerEntry {
        data::SprinklerEntry {
            id: id.into(),
            fluid,
            range_bonus: 0,
            action: data::Action::Fertilizer,
        }
    }

    #[test]
    fn matching_keeps_registry_order_and_every_match() {
        let definitions = vec![
            entry("a", data::FluidSelector::Fluid("minecraft:water".into())),
            entry(
                "b",
                data::FluidSelector::Tag("sliceanddice:moisturizing".into()),
            ),
            entry("c", data::FluidSelector::Fluid("minecraft:lava".into())),
        ];
        let matches = find_matching(&definitions, "minecraft:water", |tag| {
            tag == "sliceanddice:moisturizing"
        });
        assert_eq!(matches, vec!["a".to_owned(), "b".to_owned()]);
        assert!(find_matching(&definitions, "minecraft:milk", |_| false).is_empty());
    }
}
#[cfg(test)]
mod tank_tests {
    use super::*;

    #[test]
    fn the_shipped_definitions_decode_and_parse() {
        let declaration = declaration();
        for (name, text) in [
            (
                "burn",
                include_str!("../../data/sliceanddice/sliceanddice/sprinkler/burn.json"),
            ),
            (
                "experience",
                include_str!("../../data/sliceanddice/sliceanddice/sprinkler/experience.json"),
            ),
            (
                "fertilize",
                include_str!("../../data/sliceanddice/sliceanddice/sprinkler/fertilize.json"),
            ),
            (
                "lead",
                include_str!("../../data/sliceanddice/sliceanddice/sprinkler/lead.json"),
            ),
            (
                "potion",
                include_str!("../../data/sliceanddice/sliceanddice/sprinkler/potion.json"),
            ),
            (
                "rain",
                include_str!("../../data/sliceanddice/sliceanddice/sprinkler/rain.json"),
            ),
        ] {
            // The conditions are stripped by the loader; the entry JSON is read without them.
            let mut json: mod_api::serde_json::Value =
                mod_api::serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            if let Some(object) = json.as_object_mut() {
                object.remove("neoforge:conditions");
            }
            let entry = declaration
                .decode_entry(&json.to_string())
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            data::parse(&format!("sliceanddice:{name}"), &entry)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    #[test]
    fn the_tank_amount_reads_the_engine_storage() {
        assert_eq!(tank_nbt(&Compound::new()), (None, 0));
        let entry = Compound::from([
            ("Fluid".into(), Tag::String("minecraft:water".into())),
            ("Amount".into(), Tag::Int(150)),
        ]);
        let saved = Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(entry)]))]);
        assert_eq!(tank_nbt(&saved).1, 150);
        let empty = Compound::from([(
            "fluids".into(),
            Tag::List(vec![Tag::Compound(Compound::from([(
                "Amount".into(),
                Tag::Int(0),
            )]))]),
        )]);
        assert_eq!(tank_nbt(&empty).1, 0);
    }

    #[test]
    fn an_emptied_tank_sends_a_zero_amount() {
        let saved = Compound::from([
            ("ProcessingTicks".into(), Tag::Int(5)),
            (
                "fluids".into(),
                Tag::List(vec![Tag::Compound(Compound::from([
                    ("Fluid".into(), Tag::String("minecraft:water".into())),
                    ("Amount".into(), Tag::Int(150)),
                ]))]),
            ),
        ]);
        let fields = update_fields(&saved);
        assert_eq!(fields.get(&"Active".into()), Some(&Tag::Byte(1)));
        assert_eq!(
            fields.get(&"Fluid".into()),
            Some(&Tag::String("minecraft:water".into()))
        );
        assert_eq!(fields.get(&"FluidAmount".into()), Some(&Tag::Int(150)));
        // A tank with no entry left must still send an amount, 0, or the client keeps
        // drawing the fluid it last had.
        let empty = Compound::from([("ProcessingTicks".into(), Tag::Int(0))]);
        let fields = update_fields(&empty);
        assert_eq!(fields.get(&"Active".into()), Some(&Tag::Byte(0)));
        assert_eq!(fields.get(&"FluidAmount".into()), Some(&Tag::Int(0)));
    }

    #[test]
    fn goggles_read_only_the_synced_tank_and_ignore_stale_fluid_names() {
        assert_eq!(tooltip_tank(&Compound::new()), None);
        let mut synced = Compound::from([
            (FLUID.into(), Tag::String("minecraft:water".into())),
            (FLUID_AMOUNT.into(), Tag::Int(150)),
        ]);
        assert_eq!(
            tooltip_tank(&synced),
            Some((Some("minecraft:water".into()), 150))
        );
        synced.insert(FLUID_AMOUNT.into(), Tag::Int(0));
        assert_eq!(tooltip_tank(&synced), Some((None, 0)));
    }

    #[test]
    fn goggle_amounts_are_grouped_as_create_prints_them() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(300), "300");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(1234567), "1,234,567");
        assert_eq!(grouped(-4000), "-4,000");
    }
}
