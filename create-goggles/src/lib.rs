//! Create Goggles native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Wearing any Create Goggles helmet — or any helmet trimmed with `creategoggles:goggle` —
//! renders a Create-style kinetic HUD overlay right of the crosshair when looking at a `create:*`
//! kinetic block, and also shows the live readout on empty-handed right-click.

mod create_kinetics;
mod engine;
mod placement;

use engine::{is_addon_goggle_helmet, is_goggle_helmet, is_goggle_trim, kinetic_tooltip_lines};
use mod_api::{
    self, BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags, BreakBlockEvent,
    ClientHost, Compound, CrosshairTarget, DrawContext, EquipmentSlot, Flow, GuiLayerPlacement,
    Hand, Hooks, HostSide, InteractionResult, ItemPart, ItemStack, OnBlockPlacedByEvent,
    RegisterGuiLayersEvent, Registrar, RegistrationContext, RightClickBlockEvent, ServerHost,
    SoundSource, Tag, Text, UseWithoutItemEvent,
};
use std::cell::Cell;

const AIR_KEY: &str = "Air";
const CAP_KEY: &str = "CapacityEnchantment";

const BACKTANK_PAIRS: [(&str, &str); 5] = [
    ("creategoggles:chainmail_backtank", "creategoggles:chainmail_backtank_placeable"),
    ("creategoggles:diamond_backtank", "creategoggles:diamond_backtank_placeable"),
    ("creategoggles:golden_backtank", "creategoggles:golden_backtank_placeable"),
    ("creategoggles:iron_backtank", "creategoggles:iron_backtank_placeable"),
    ("creategoggles:leather_backtank", "creategoggles:leather_backtank_placeable"),
];

fn max_air(cap_level: i32) -> i32 {
    900 + cap_level.max(0) * 300
}

fn stack_air(stack: &ItemStack) -> i32 {
    match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => match c.get(&AIR_KEY.into()) {
            Some(Tag::Int(v)) => (*v).max(0),
            _ => 0,
        },
        _ => 0,
    }
}

fn stack_cap_level(stack: &ItemStack) -> i32 {
    let ench = stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:enchantments".into()));
    match ench {
        Some(Tag::Compound(c)) => {
            let levels = match c.get(&"levels".into()) {
                Some(Tag::Compound(inner)) => inner,
                _ => c,
            };
            match levels.get(&"create:capacity".into()) {
                Some(Tag::Int(v)) => (*v).max(0),
                _ => 0,
            }
        }
        _ => 0,
    }
}

fn set_stack_air(stack: &mut ItemStack, air: i32) {
    let mut custom = match stack
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert(AIR_KEY.into(), Tag::Int(air.max(0)));
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    let _ = stack.apply_components(&patch);
}

struct BacktankPart;

#[mod_api::sunrise_part]
impl ItemPart for BacktankPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let air = stack_air(&event.stack);
        let cap = stack_cap_level(&event.stack);
        if let Some(be) = host.block_entity(event.level, event.pos) {
            let _ = be.merge_data(
                host,
                Compound::from([
                    (AIR_KEY.into(), Tag::Int(air)),
                    (CAP_KEY.into(), Tag::Int(cap)),
                ]),
            );
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for BacktankPart {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let state = level.block_state(&*host, click.pos)?;
        let block_id = state.block().id(&*host)?;
        let (_, item_id) = BACKTANK_PAIRS.iter().find(|(b, _)| *b == block_id)?;
        let player = host.player(click.player)?;
        let living = host.living(player.entity())?;
        let already = living
            .with_equipment(&*host, EquipmentSlot::Chest, |s| s.project())
            .flatten();
        if already.is_some() {
            let air = host
                .block_entity(level, click.pos)
                .and_then(|be| be.data(&*host))
                .and_then(|d| match d.get(&AIR_KEY.into()) {
                    Some(Tag::Int(a)) => Some(*a),
                    _ => None,
                })
                .unwrap_or(0);
            let _ = player.action_bar(host, Text::literal(format!("Backtank Air: {air}")));
            return Some(InteractionResult::Success);
        }
        let air = host
            .block_entity(level, click.pos)
            .and_then(|be| be.data(&*host))
            .and_then(|d| match d.get(&AIR_KEY.into()) {
                Some(Tag::Int(a)) => Some(*a),
                _ => None,
            })
            .unwrap_or(0);
        let item_key = host.item_key(&mod_api::Identifier::parse(item_id).ok()?)?;
        let mut stack = ItemStack::new(item_key, 1)?;
        set_stack_air(&mut stack, air);
        let _ = living.set_equipment(host, EquipmentSlot::Chest, Some(stack));
        let _ = level.destroy_block(host, click.pos, false, None, Some(player.entity()), false);
        level.play_sound(
            host,
            "minecraft:item.armor.equip_iron",
            [
                f64::from(click.pos[0]) + 0.5,
                f64::from(click.pos[1]) + 0.5,
                f64::from(click.pos[2]) + 0.5,
            ],
            SoundSource::Blocks,
            0.8,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for BacktankPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, air, cap)) = event.subject.with_view(|v| {
            let nbt = v.nbt();
            let air = match nbt.get(&AIR_KEY.into()) {
                Some(Tag::Int(a)) => *a,
                _ => 0,
            };
            let cap = match nbt.get(&CAP_KEY.into()) {
                Some(Tag::Int(c)) => *c,
                _ => 0,
            };
            (v.position(), v.level(), air, cap)
        }) else {
            return;
        };
        let cap_max = max_air(cap);
        if air >= cap_max {
            return;
        }
        let rpm = create_kinetics::own_or_adjacent_rpm(level, pos);
        let step = ((rpm / 16.0).ceil() as i32).max(0);
        if step <= 0 {
            return;
        }
        let next = (air + step).min(cap_max);
        event
            .subject
            .with_view(|mut v| v.set_nbt(AIR_KEY.into(), Some(Tag::Int(next))));
    }
}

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
    // PR1 client reads first (for Create's blocks), falling back to synced NBT for addon kinetic parts.
    let (rpm, over) = if let Some(t) = create_kinetics::client_theoretical_speed(host, level, block_pos) {
        let ov = create_kinetics::client_overstressed(host, level, block_pos).unwrap_or(false);
        (t, ov)
    } else if let Some(tag) = host.block_entity(level, block_pos).and_then(|be| be.data(host))
        && let Some(Tag::Float(theory_bits)) = tag.get(&"Theory".into())
    {
        let ov = matches!(tag.get(&"Over".into()), Some(Tag::Byte(b)) if *b != 0);
        (f32::from_bits(*theory_bits), ov)
    } else {
        HOVER.set(None);
        return;
    };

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
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        let blocks: Vec<&str> = BACKTANK_PAIRS.iter().map(|(b, _)| *b).collect();
        for &(block_id, item_id) in &BACKTANK_PAIRS {
            let bk = r.block_key(block_id);
            r.block_part(bk, BacktankPart);
            let ik = r.item_key(item_id);
            r.item_part(ik, BacktankPart);
        }
        let be = r
            .block_entity_type("goggle_backtank")
            .blocks(&blocks)
            .build();
        let _ = r.block_entity_part(&be, BacktankPart);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{KineticPart, register_part};
            for block_id in blocks {
                let _ = register_part(r, block_id, &be, |_| {
                    Some(KineticPart::half(mod_api::Direction::Up).with_impact(4.0))
                });
            }
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        if player.is_creative(&*host) == Some(true) {
            return Flow::Continue;
        }
        let Some(level) = player.entity().level(&*host) else {
            return Flow::Continue;
        };
        let pos = event.pos;
        let Some(block_id) = level
            .block_state(&*host, pos)
            .and_then(|s| s.block().id(&*host).map(str::to_owned))
        else {
            return Flow::Continue;
        };
        let Some(&(_, item_id)) = BACKTANK_PAIRS.iter().find(|(b, _)| *b == block_id) else {
            return Flow::Continue;
        };
        let air = host
            .block_entity(level, pos)
            .and_then(|be| be.data(&*host))
            .and_then(|d| match d.get(&AIR_KEY.into()) {
                Some(Tag::Int(a)) => Some(*a),
                _ => None,
            })
            .unwrap_or(0);
        if let Ok(ident) = mod_api::Identifier::parse(item_id)
            && let Some(item_key) = host.item_key(&ident)
            && let Some(mut stack) = ItemStack::new(item_key, 1)
        {
            set_stack_air(&mut stack, air);
            let _ = level.destroy_block(host, pos, false, None, Some(player.entity()), false);
            let _ = level.spawn_item(
                host,
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
                stack,
                10,
            );
            let _ = BlockUpdateFlags::NEIGHBORS;
            return Flow::Cancel;
        }
        Flow::Continue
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
        if let Some(rpm) = create_kinetics::theoretical_speed(level, click.pos) {
            let msg = if let Some(s) = create_kinetics::stress(level, click.pos) {
                let status = if s.overstressed { "OVERSTRESSED" } else { "OK" };
                format!(
                    "Goggles Readout: {rpm:.1} RPM | {:.0}/{:.0} SU ({status})",
                    s.impact, s.capacity
                )
            } else {
                format!("Goggles Readout: {rpm:.1} RPM")
            };
            let _ = player.action_bar(host, Text::literal(msg));
        }
        Flow::Continue
    }
}
