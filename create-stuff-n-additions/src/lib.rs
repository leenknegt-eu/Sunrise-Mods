//! Create Stuff 'N Additions native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod jar_recipes;

use engine::{is_sa_gadget, is_sa_jetpack, jetpack_lift_velocity};
use mod_api::{
    self, EquipmentSlot, Flow, Hooks, HostSide, InteractionResult, PlayerTickPostEvent,
    RightClickItemEvent, SoundSource, Text,
};

#[derive(Default)]
struct StuffNAdditions;

#[mod_api::sunrise_mod]
impl Hooks for StuffNAdditions {
    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("create_sa", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        if let Some(ref id) = held_id {
            if is_sa_gadget(id) {
                if let Some(player) = host.player(click.player) {
                    if id == "create_sa:grapplin_whisk" {
                        let ent = player.entity();
                        let v = ent.velocity(&*host).unwrap_or([0.0; 3]);
                        ent.set_velocity(host, [v[0], (v[1] + 0.65).min(0.9), v[2]]);
                        player.play_sound(host, "minecraft:entity.fishing_bobber.throw", SoundSource::Players, 0.8, 1.2);
                    } else if id == "create_sa:flamethrower" {
                        player.play_sound(host, "minecraft:item.firecharge.use", SoundSource::Players, 0.8, 1.0);
                    }
                    let _ = player.tell(host, Text::literal(format!("Activated {id}")));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }
        Flow::Continue
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let player = event.player;
        let ent = player.entity();
        let Some(living) = host.living(ent) else {
            return;
        };
        let chest = living
            .with_equipment(&*host, EquipmentSlot::Chest, |s| {
                s.item().id(&*host).map(str::to_owned)
            })
            .flatten();
        let Some(ref chest_id) = chest else {
            return;
        };
        if !is_sa_jetpack(chest_id) || ent.on_ground(&*host) == Some(true) {
            return;
        }
        let vel = ent.velocity(&*host).unwrap_or([0.0; 3]);
        let sneaking = ent.is_shift_key_down(&*host) == Some(true);
        if vel[1] > 0.05 && !sneaking {
            let high_tier = chest_id.contains("brass") || chest_id.contains("netherite");
            let vy = jetpack_lift_velocity(vel[1], high_tier);
            ent.set_velocity(host, [vel[0], vy, vel[2]]);
        }
    }
}
