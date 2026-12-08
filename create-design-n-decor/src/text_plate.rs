//! Text Plate (`dndecor:text_plate`): face-attached placement, GUI editor screen, persistent
//! NBT `"Text"`, and in-world `block_entity_submit` text rendering.

use crate::engine::{face_attached_placement, opposite_dir};
use mod_api::client::widgets::{Button, TextField};
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState,
    ClientHost, Compound, Direction, FluidKey, HostBlockStates, HostSide, InteractionResult,
    LevelSide, PayloadId, PlacementSource, PlayerRef, Registrar, ScreenInitPostEvent,
    ScreenRenderPostEvent, ServerHost, StateForPlacementEvent, Tag, Text, ToClient, ToServer,
    UseWithoutItemEvent, Wire,
};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

const MOD_ID: &str = "dndecor";
const TEXT_PLATE_ID: &str = "dndecor:text_plate";
const MAX_TEXT: usize = 64;
const REACH: f64 = 8.0;

#[derive(Clone, Debug, Wire)]
enum ToServerMessage {
    SetTextPlate { pos: [i32; 3], text: String },
}

#[derive(Clone, Debug, Wire)]
enum ToClientMessage {
    OpenTextPlate { pos: [i32; 3], text: String },
}

#[derive(Debug, Default)]
struct ScreenState {
    pos: [i32; 3],
    text: String,
}

static TO_SERVER: OnceLock<ToServer<ToServerMessage>> = OnceLock::new();
static TO_CLIENT: OnceLock<ToClient<ToClientMessage>> = OnceLock::new();
static SCREEN: Mutex<Option<ScreenState>> = Mutex::new(None);
static WATER: OnceLock<FluidKey> = OnceLock::new();

fn screen() -> MutexGuard<'static, Option<ScreenState>> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn register(r: &mut dyn Registrar) {
    let _ = WATER.set(r.fluid_key("minecraft:water"));
    let be = r
        .block_entity_type("text_plate")
        .blocks(&[TEXT_PLATE_ID])
        .build();
    let key = r.block_key(TEXT_PLATE_ID);
    r.block_part(key, TextPlatePart);
    let _ = r.block_entity_part(&be, TextPlatePart);

    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let to_server = view.play_to_server_typed::<ToServerMessage>(
        PayloadId("dndecor:set_text_plate".into()),
        |msg, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            handle_to_server(host, player, msg);
            Ok(())
        },
    );
    let to_client = view.play_to_client_typed::<ToClientMessage>(
        PayloadId("dndecor:open_text_plate".into()),
        |msg, cx| {
            let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
            handle_to_client(host, msg);
            Ok(())
        },
    );
    let _ = TO_SERVER.set(to_server);
    let _ = TO_CLIENT.set(to_client);
}

fn handle_to_server(host: &mut dyn ServerHost, player: PlayerRef, msg: ToServerMessage) {
    let ToServerMessage::SetTextPlate { pos, text } = msg;
    if text.chars().count() > MAX_TEXT {
        return;
    }
    let Some(at) = player.entity().position(&*host) else {
        return;
    };
    let dist_sq: f64 = (0..3)
        .map(|i| (at[i] - f64::from(pos[i]) - 0.5).powi(2))
        .sum();
    if dist_sq > REACH * REACH {
        return;
    }
    let Some(level) = player.entity().level(&*host) else {
        return;
    };
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    if state.block().id(&*host) != Some(TEXT_PLATE_ID) {
        return;
    }
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let _ = be.merge_data(
        host,
        Compound::from([("Text".into(), Tag::String(text.as_str().into()))]),
    );
    let _ = be.sync(host);
}

fn handle_to_client(host: &mut dyn ClientHost, msg: ToClientMessage) {
    let ToClientMessage::OpenTextPlate { pos, text } = msg;
    *screen() = Some(ScreenState { pos, text });
    host.mod_screen_open(MOD_ID);
}

pub fn open_editor(host: &mut dyn ServerHost, player: PlayerRef, level: mod_api::LevelRef, pos: [i32; 3]) {
    let current = host
        .block_entity(level, pos)
        .and_then(|be| be.data(&*host))
        .and_then(|c| match c.get(&"Text".into()) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        })
        .unwrap_or_default();
    if let Some(ch) = TO_CLIENT.get() {
        let _ = ch.send(
            host,
            player,
            &ToClientMessage::OpenTextPlate { pos, text: current },
        );
    }
}

pub fn screen_init(host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let Some(cur) = screen().as_ref().map(|s| s.text.clone()) else {
        return;
    };
    let x = (event.screen.rect[2] / 2.0 - 110.0).floor();
    let y = (event.screen.rect[3] / 2.0 - 14.0).floor();
    let id = event.widgets.add_text_field(
        TextField::new([x, y, 220.0, 20.0], MAX_TEXT)
            .value(cur)
            .hint(Text::translate("dndecor.sunrise.text_plate.hint", vec![]))
            .on_change(|text, _host| {
                if let Some(s) = screen().as_mut() {
                    s.text = text.to_owned();
                }
            })
            .on_submit(|_text, host| submit(host)),
    );
    event.widgets.set_initial_focus(id);
    event.widgets.add_button(Button::new(
        [x + 60.0, y + 28.0, 100.0, 20.0],
        Text::translate("gui.done", vec![]),
        |_state, host| submit(host),
    ));
}

pub fn screen_render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let title = host
        .translate("dndecor.sunrise.text_plate.title")
        .unwrap_or_else(|| "Edit Text Plate".to_owned());
    let draw = &mut *event.draw;
    let [width, height] = draw.size();
    let centered = (width - draw.text_width(&title)) / 2.0;
    let y = (height / 2.0 - 34.0).floor();
    draw.text(&title, [centered, y], 0xFFFF_FFFF, true);
}

fn submit(host: &mut dyn ClientHost) {
    let payload = screen()
        .as_ref()
        .map(|s| ToServerMessage::SetTextPlate {
            pos: s.pos,
            text: s.text.clone(),
        });
    if let (Some(ch), Some(msg)) = (TO_SERVER.get(), payload) {
        let _ = ch.send(host, &msg);
    }
    host.close_screen();
}

struct TextPlatePart;

#[mod_api::sunrise_part]
impl BlockPart for TextPlatePart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let yaw = match event.context.source {
            PlacementSource::Player { yaw, .. } => yaw,
            _ => 180.0,
        };
        let clicked = match event.context.face {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
        };
        let (face, facing) = face_attached_placement(clicked, yaw);
        // For text_plate on floor/ceiling, face towards player so text reads forward.
        let facing = if face == "wall" {
            facing
        } else {
            opposite_dir(facing)
        };
        let placed = level
            .state_with_property(event.state, "face", face)
            .and_then(|s| level.state_with_property(s, "facing", facing))?;
        let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
        let logged = level.state_with_property(placed, "waterlogged", &water.to_string());
        Some(Some(logged.unwrap_or(placed)))
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let player = host.player(click.player)?;
        open_editor(host, player, level, click.pos);
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for TextPlatePart {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let text = match event.entity.nbt().get(&"Text".into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => return None,
        };
        Some(Compound::from([("Text".into(), Tag::String(text.as_str().into()))]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let data = event.entity.nbt();
        let text = match data.get(&"Text".into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => return,
        };
        if text.is_empty() {
            return;
        }
        let m = host.block_states();
        let face = event.state.property(&m, "face").ok().flatten().unwrap_or("wall");
        let facing = event
            .state
            .property(&m, "facing")
            .ok()
            .flatten()
            .unwrap_or("north");
        let yaw = match facing {
            "north" => 180.0,
            "east" => 90.0,
            "west" => 270.0,
            _ => 0.0,
        };
        let draw = &mut *event.draw;
        let label = Text::literal(text);
        let w = draw.text_width(&label).max(1.0);
        let scale = (56.0 / w).min(1.0) / 64.0;

        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5, 0.5, 0.5]);
        match face {
            "floor" => {
                draw.translate([0.5, 1.0 / 16.0 + 0.005, 0.5]);
                draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0, 0.0, 0.0]);
            }
            "ceiling" => {
                draw.translate([0.5, 15.0 / 16.0 - 0.005, 0.5]);
                draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0, 0.0, 0.0]);
            }
            _ => {
                draw.translate([0.5, 0.5, 1.0 / 16.0 + 0.005]);
            }
        }
        draw.scale([scale, -scale, scale]);
        let _ = draw.text(&label, [-w / 2.0, -4.0], 0xFF1F_1F1F, false, None);
        draw.pop();
    }
}
