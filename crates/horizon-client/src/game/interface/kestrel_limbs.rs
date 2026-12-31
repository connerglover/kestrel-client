//! What players do and hold, for [`horizon_client::mobs::limbs`]. As in Sparrow's `Limbs.java`
//! and `Old.java`.
use super::{Game, kestrel_changes::change};
use horizon_assets::item_model::DisplayContext;
use horizon_client::{
    cit::Hand,
    items::ItemStack,
    mobs::{
        Mob, Species,
        limbs::{self, Act},
        render::held_item_stack,
    },
};
use horizon_core::use_animation::UseAnimation;
use std::cell::Cell;

const TOOL: i32 = 1;
const BOW: i32 = 2;
const ROD: i32 = 4;
const FOOD: i32 = 8;
const POTION: i32 = 16;
const REST: i32 = 64;

thread_local! {
    static LAST: Cell<f64> = const { Cell::new(0.) };
}

/// The place of the plugin's switch for a flat item, or 0 for those that 1.7 didn't have.
fn kind(id: &str, food: bool) -> i32 {
    let id = id.trim_start_matches("minecraft:");
    let ends = |all: &[&str]| all.iter().any(|e| id.ends_with(e));
    match id {
        "crossbow" | "trident" | "mace" | "spyglass" | "shield" | "brush" => 0,
        _ if id.ends_with("_spear") => 0,
        "bow" => BOW,
        "fishing_rod" => ROD,
        _ if id.ends_with("_on_a_stick") => ROD,
        "stick" | "bone" | "blaze_rod" | "breeze_rod" => TOOL,
        _ if ends(&["_sword", "_pickaxe", "_axe", "_shovel", "_hoe"]) => TOOL,
        _ if ends(&["potion"]) => POTION,
        _ if food => FOOD,
        _ => REST,
    }
}
fn wrap(degrees: f32) -> f32 {
    (degrees + 180.).rem_euclid(360.) - 180.
}

impl Game<'_> {
    /// With every frame, before the players are drawn.
    pub(super) fn kestrel_limbs(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        let passed = (now - LAST.replace(now)).clamp(0., 0.05) as f32;
        let kinds = change("limbs").unwrap_or(0.) as i32;
        let old = change("old_third").filter(|n| *n > 0.);
        let items = old.map_or(0, |_| change("old_items").unwrap_or(0.) as i32);
        if kinds == 0 && items == 0 {
            limbs::set(None);
            return;
        }
        let glide = change("limbs_glide").unwrap_or(0.);
        let players = self.mobs.iter().enumerate();
        let players = players.filter(|(_, m)| &*m.kind.id == "minecraft:player");
        let mut all: Vec<Option<usize>> = players.map(|(i, _)| Some(i)).collect();
        all.push(None);
        let mut acts = std::collections::HashMap::new();
        for who in all {
            let Some(m) = who.map_or(self.player_model.as_ref(), |i| self.mobs.get(i)) else {
                continue;
            };
            let mut act = Act {
                kinds,
                glide,
                ..Act::default()
            };
            let stack = held_item_stack(&m.extra, false).filter(|_| items != 0);
            if let Some(stack) = stack {
                self.kestrel_old(m, &stack, items, &mut act);
            }
            let id = m.id;
            let turned = self.kestrel_acts(m, who.is_none(), &mut act);
            acts.insert(id, act);
            // Screens turn the player's own picture themselves.
            let own = who.is_none();
            let m = who.map_or(self.player_model.as_mut(), |i| self.mobs.get_mut(i));
            if let (Some(m), Some(to)) = (m, turned)
                && !(own && self.screen != super::Screen::Playing)
            {
                m.body_yaw += wrap(to - m.body_yaw) * (1. - (-passed * 1000. / 60.).exp());
                m.previous_body_yaw = m.body_yaw;
            }
        }
        limbs::set(Some(acts));
    }
    /// What they do, and which way their body faces for that.
    fn kestrel_acts(&self, m: &Mob, own: bool, act: &mut Act) -> Option<f32> {
        if act.kinds == 0 {
            return None;
        }
        let vehicle = if own { self.riding } else { m.extra.mount };
        act.pace = (m.position.x - m.previous.x).hypot(m.position.z - m.previous.z) as f32;
        if let Some(id) = vehicle {
            let horse = |m: &&Mob| {
                m.id == id
                    && matches!(
                        m.species(),
                        Species::Horse
                            | Species::Donkey
                            | Species::Mule
                            | Species::SkeletonHorse
                            | Species::ZombieHorse
                    )
            };
            act.rides = if self.boats.iter().any(|b| b.id == id) {
                limbs::BOAT
            } else if self.mobs.iter().find(horse).is_some() {
                limbs::HORSE
            } else {
                0
            };
            return None;
        }
        let uses = m.extra.using_item > 0;
        let aims = matches!(m.extra.use_animation, UseAnimation::Block | UseAnimation::Bow);
        if act.kinds & limbs::TURN != 0 && uses && aims {
            return Some(m.head_yaw);
        }
        let flies = own && self.player.as_ref().is_some_and(|p| p.flying);
        let ground = match &self.player {
            Some(p) if own => p.ground.on_ground,
            _ => m.on_ground,
        };
        if act.kinds & limbs::CLIMB == 0 || ground || flies || m.extra.fall_flying {
            return None;
        }
        let [x, y, z] = [m.position.x, m.position.y, m.position.z].map(|n| n.floor() as i32);
        let state = self.world.block(x, y, z);
        let climbing = self.world_climbing().get(state);
        act.climbs = climbing.is_some_and(|c| c.is_climbable());
        let state = self.pack.assets.registry.state(state).filter(|_| act.climbs)?;
        if &*state.name != "minecraft:ladder" {
            return None;
        }
        // A ladder faces away from its wall.
        let to = match state.properties.get("facing")?.as_str() {
            "north" => 0.,
            "east" => 90.,
            "south" => 180.,
            _ => 270.,
        };
        (wrap(m.head_yaw - to).abs() <= 75.).then_some(to)
    }
    /// How 1.7 held this.
    fn kestrel_old(&self, m: &Mob, stack: &ItemStack, items: i32, act: &mut Act) {
        let info = self.items().get(&stack.item);
        let food = info.is_some_and(|i| horizon_client::item_sync::food(stack, i.food).is_some());
        let kind = kind(&stack.item, food);
        if items & kind == 0 {
            return;
        }
        let display = DisplayContext::ThirdPersonRightHand;
        let state = self.resolve_item_in_hand(stack, display, None, 0, Hand::Main);
        // Blocks were held as they are now.
        let Some(layer) = { state.layers.first() }.filter(|l| !l.uses_block_light) else {
            return;
        };
        let blocks = m.extra.using_item > 0
            && !m.extra.using_off_hand
            && m.extra.use_animation == UseAnimation::Block;
        act.held = limbs::old(kind, blocks, layer.matrix);
        act.straight = kind == TOOL && blocks;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_have_the_switch_of_their_kind() {
        let of = |id| kind(id, false);
        assert_eq!(of("minecraft:diamond_sword"), TOOL);
        assert_eq!(of("minecraft:carrot_on_a_stick"), ROD);
        assert_eq!(of("minecraft:splash_potion"), POTION);
        assert_eq!(of("minecraft:iron_spear"), 0);
        assert_eq!(kind("minecraft:apple", true), FOOD);
        assert_eq!(of("minecraft:paper"), REST);
    }
}
