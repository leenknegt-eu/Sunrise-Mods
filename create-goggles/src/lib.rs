//! Create Goggles native mod for Sunrise, compatible with `create-sunrise`.
//!
//! When wearing any Create Goggles helmet, right-clicking a `create:*` kinetic machine with an
//! empty hand prints its live theoretical speed (RPM) and overstress status from Create's
//! `create:kinetic` block entity data.

mod engine;

use engine::is_goggle_helmet;
use mod_api::{
    self, EquipmentSlot, Flow, Hand, Hooks, HostSide, InteractionResult, RightClickBlockEvent, Tag,
    Text,
};

#[derive(Default)]
struct CreateGoggles;

#[mod_api::sunrise_mod]
impl Hooks for CreateGoggles {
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
            .with_equipment(&*host, EquipmentSlot::Head, |s| {
                s.item().id(&*host).map(str::to_owned)
            })
            .flatten()
            .is_some_and(|id| is_goggle_helmet(&id));
        if !has_goggles {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        if let Some(tag) = host.block_entity(level, click.pos).and_then(|be| be.data(&*host)) {
            if let Some(Tag::Float(theory_bits)) = tag.get(&"Theory".into()) {
                let rpm = f32::from_bits(*theory_bits);
                let over = matches!(tag.get(&"Over".into()), Some(Tag::Byte(b)) if *b != 0);
                let status = if over { "OVERSTRESSED" } else { "OK" };
                let _ = player.tell(
                    host,
                    Text::literal(format!("Goggles Readout: {rpm:.1} RPM ({status})")),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
}
