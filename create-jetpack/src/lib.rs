//! Create Jetpack native mod for Sunrise, compatible with `create-sunrise`.

mod engine;

use engine::{JetpackRegistry, is_jetpack_item};
use mod_api::{
    self, EquipmentSlot, Flow, Hooks, HostSide, InteractionResult, PlayerTickPostEvent, Registrar,
    RegistrationContext, RightClickItemEvent, ServerHost, ServerStoppedEvent, Text,
};
use std::cell::RefCell;

thread_local! {
    static JETPACKS: RefCell<JetpackRegistry> = RefCell::new(JetpackRegistry::default());
}

#[derive(Default)]
struct CreateJetpack;

#[mod_api::sunrise_mod]
impl Hooks for CreateJetpack {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let id = "create_jetpack:copy_components_mechanical_crafting";
        r.register_recipe_type(id);
        r.register_raw_recipe_serializer(id, id);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        JETPACKS.with_borrow_mut(JetpackRegistry::clear);
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        if !held_id.as_deref().is_some_and(is_jetpack_item) {
            return Flow::Continue;
        }
        if let Some(player) = host.player(click.player) {
            let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
            let msg = JETPACKS.with_borrow_mut(|reg| {
                let st = reg.players.entry(click.player).or_default();
                if sneaking {
                    st.hover_on = !st.hover_on;
                    if st.hover_on { "Jetpack Hover: Enabled" } else { "Jetpack Hover: Disabled" }
                } else {
                    st.engine_on = !st.engine_on;
                    if st.engine_on { "Jetpack Engine: Enabled" } else { "Jetpack Engine: Disabled" }
                }
            });
            let _ = player.tell(host, Text::literal(msg));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        let uuid = player.uuid();
        let ent = player.entity();
        let Some(living) = host.living(ent) else {
            return;
        };
        let wearing = living
            .with_equipment(&*host, EquipmentSlot::Chest, |s| {
                s.item().id(&*host).map(str::to_owned)
            })
            .flatten()
            .is_some_and(|id| is_jetpack_item(&id));
        if !wearing {
            return;
        }
        if ent.on_ground(&*host) == Some(true) {
            if player.is_creative(&*host) == Some(true) {
                JETPACKS.with_borrow_mut(|r| r.players.entry(uuid).or_default().recharge(100));
            }
            return;
        }
        let vel = ent.velocity(&*host).unwrap_or([0.0, 0.0, 0.0]);
        let sneaking = ent.is_shift_key_down(&*host) == Some(true);
        let next_vy = JETPACKS.with_borrow_mut(|r| {
            r.players
                .entry(uuid)
                .or_default()
                .tick_flight(vel[1] > 0.05 && !sneaking, sneaking, vel[1])
        });
        if let Some(vy) = next_vy {
            ent.set_velocity(host, [vel[0], vy, vel[2]]);
        }
    }
}
