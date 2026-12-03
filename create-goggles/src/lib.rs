//! Create Goggles native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Wearing any Create Goggles helmet — or any helmet trimmed with `creategoggles:goggle` —
//! renders a Create-style kinetic HUD overlay right of the crosshair when looking at a `create:*`
//! kinetic block, and also shows the live readout on empty-handed right-click.

mod engine;
mod placement;

use engine::{is_addon_goggle_helmet, is_goggle_helmet, is_goggle_trim, kinetic_tooltip_lines};
use mod_api::{
    self, ClientHost, CrosshairTarget, DrawContext, EquipmentSlot, Flow, GuiLayerPlacement, Hand,
    Hooks, HostSide, ItemStack, RegisterGuiLayersEvent, RegistrationContext, RightClickBlockEvent,
    Tag, Text,
};
use std::cell::Cell;

thread_local! {
    /// Block currently hovered for fade-in animation `(pos, start_game_time)`.
    static HOVER: Cell<Option<([i32; 3], i64)>> = const { Cell::new(None) };
}

#[derive(Default)]
struct CreateGoggles;

/// Whether `stack` has the `creategoggles:goggle` armor trim applied.
fn has_goggle_trim(stack: &ItemStack) -> bool {
    let Some(comps) = stack.components() else {
        return false;
    };
    let Some(Tag::Compound(trim)) = comps.as_nbt().get(&"minecraft:trim".into()) else {
        return false;
    };
    match trim.get(&"pattern".into()) {
        Some(Tag::String(s)) => is_goggle_trim(&s.to_string_lossy()),
        Some(Tag::Compound(c)) => match c.get(&"asset_id".into()) {
            Some(Tag::String(s)) => is_goggle_trim(&s.to_string_lossy()),
            _ => false,
        },
        _ => false,
    }
}

fn draw_goggle_overlay(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(head) = host
        .living(player.entity())
        .and_then(|l| l.with_equipment(host, EquipmentSlot::Head, |s| s.project()))
        .flatten()
    else {
        HOVER.set(None);
        return;
    };
    let head_id = head.item().id(host).unwrap_or("");
    // Create itself renders its own overlay for `create:goggles`; only draw for addon helmets
    // or any helmet trimmed with `creategoggles:goggle`.
    let addon_goggles =
        head_id != "create:goggles" && (is_addon_goggle_helmet(head_id) || has_goggle_trim(&head));
    if !addon_goggles {
        HOVER.set(None);
        return;
    }

    let Some(CrosshairTarget::Block { pos, state, .. }) = host.crosshair_target() else {
        HOVER.set(None);
        return;
    };
    let block_pos = [pos.x, pos.y, pos.z];
    let Some(level) = host.level(host.dimension()) else {
        HOVER.set(None);
        return;
    };
    let Some(tag) = host.block_entity(level, block_pos).and_then(|be| be.data(host)) else {
        HOVER.set(None);
        return;
    };
    let Some(Tag::Float(theory_bits)) = tag.get(&"Theory".into()) else {
        HOVER.set(None);
        return;
    };
    let rpm = f32::from_bits(*theory_bits);
    let over = matches!(tag.get(&"Over".into()), Some(Tag::Byte(b)) if *b != 0);

    let block_id = state.block().id(host).unwrap_or("create:kinetic");
    let block_label = block_id
        .split_once(':')
        .and_then(|(ns, path)| host.translate(&format!("block.{ns}.{path}")))
        .unwrap_or_else(|| block_id.to_owned());

    let lines = kinetic_tooltip_lines(&block_label, rpm, over);
    let now = level.game_time(host).unwrap_or(0);
    let since = match HOVER.get() {
        Some((at, start)) if at == block_pos => start,
        _ => {
            HOVER.set(Some((block_pos, now)));
            now
        }
    };
    let fade = ((now - since) as f32 / 12.0).clamp(0.0, 1.0);
    let line_width = |draw: &dyn DrawContext, l: &[(String, u32)]| -> f32 {
        l.iter().map(|(t, _)| draw.text_width(t)).sum()
    };
    let [width, height] = draw.size();
    let w = lines
        .iter()
        .map(|l| line_width(draw, l))
        .fold(0.0f32, f32::max)
        .ceil();
    let h = 8.0 + (lines.len().saturating_sub(1) as f32) * 10.0 + if lines.len() > 1 { 2.0 } else { 0.0 };
    let slide = (1.0 - fade).powi(3) * 8.0;
    let x = ((width / 2.0 + 20.0).min(width - w - 20.0).floor() + slide) + 12.0;
    let y = (height / 2.0).min(height - h - 20.0).floor() - 12.0;

    let alpha = |argb: u32| -> u32 {
        let a = ((argb >> 24) as f32 * fade).round() as u32;
        (a << 24) | (argb & 0xFF_FFFF)
    };
    let bg = alpha(0xB410_0010);
    let border_top = alpha(0x5050_00FF);
    let border_bottom = alpha(0x5028_007F);
    draw.fill([x - 3.0, y - 4.0, w + 6.0, 1.0], bg);
    draw.fill([x - 3.0, y + h + 3.0, w + 6.0, 1.0], bg);
    draw.fill([x - 3.0, y - 3.0, w + 6.0, h + 6.0], bg);
    draw.fill([x - 4.0, y - 3.0, 1.0, h + 6.0], bg);
    draw.fill([x + w + 3.0, y - 3.0, 1.0, h + 6.0], bg);
    draw.fill([x - 3.0, y - 3.0, w + 6.0, 1.0], border_top);
    draw.fill([x - 3.0, y + h + 2.0, w + 6.0, 1.0], border_bottom);
    draw.fill([x - 3.0, y - 2.0, 1.0, h + 4.0], border_top);
    draw.fill([x + w + 2.0, y - 2.0, 1.0, h + 4.0], border_bottom);

    let text_alpha = ((fade * 255.0).round() as u32).max(5) << 24;
    let mut ty = y;
    for (idx, line) in lines.iter().enumerate() {
        let mut tx = x;
        for (text, rgb) in line {
            draw.text(text, [tx, ty], text_alpha | rgb, true);
            tx += draw.text_width(text);
        }
        ty += if idx == 0 { 12.0 } else { 10.0 };
    }
}

#[mod_api::sunrise_mod]
impl Hooks for CreateGoggles {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
    }

    fn register_gui_layers(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        event.layers.register(
            "creategoggles:goggle_overlay".into(),
            GuiLayerPlacement::Above("minecraft:crosshair".into()),
            Box::new(draw_goggle_overlay),
        );
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main || click.stack.is_some() {
            return Flow::Continue;
        }
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(living) = host.living(player.entity()) else {
            return Flow::Continue;
        };
        let has_goggles = living
            .with_equipment(&*host, EquipmentSlot::Head, |s| s.project())
            .flatten()
            .is_some_and(|stack| {
                let id = stack.item().id(&*host).unwrap_or("");
                is_goggle_helmet(id) || has_goggle_trim(&stack)
            });
        if !has_goggles {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        if let Some(tag) = host
            .block_entity(level, click.pos)
            .and_then(|be| be.data(&*host))
            && let Some(Tag::Float(theory_bits)) = tag.get(&"Theory".into())
        {
            let rpm = f32::from_bits(*theory_bits);
            let over = matches!(tag.get(&"Over".into()), Some(Tag::Byte(b)) if *b != 0);
            let status = if over { "OVERSTRESSED" } else { "OK" };
            let _ = player.action_bar(
                host,
                Text::literal(format!("Goggles Readout: {rpm:.1} RPM ({status})")),
            );
        }
        Flow::Continue
    }
}
