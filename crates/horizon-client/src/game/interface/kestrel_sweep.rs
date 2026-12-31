//! Holding the button while passing over slots, and the wheel, as in Sparrow's `Boxes.java`.
//! The game itself already leaves one item in each slot that a right click passes over.
use super::{Game, Screen, kestrel_changes::on, kestrel_views::tell_note};
use horizon_client::{items::ItemStack, menu::Input};
use std::cell::Cell;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};

#[derive(Clone, Copy, PartialEq)]
enum Sweep {
    Move,
    Gather,
}
thread_local! {
    /// What the slots do that the pointer passes, and the last one it was over.
    static SWEEP: Cell<Option<(Sweep, Option<usize>)>> = const { Cell::new(None) };
}

/// The two parts of a screen that things go between, or 0.
fn part(slot: usize, bag_only: bool) -> i32 {
    match slot {
        // What was made only goes the usual way.
        200 | 309 | 650 => 0,
        0..9 => 2,
        9..36 if bag_only => 1,
        9..36 => 2,
        _ if bag_only => 0,
        _ => 1,
    }
}

impl Game<'_> {
    /// An event of the window, before anything else acts on it.
    pub(super) fn kestrel_sweeps(&mut self, event: &WindowEvent) {
        if self.screen != Screen::Inventory || self.title.is_some() || !on("quick_items") {
            SWEEP.set(None);
            return;
        }
        match event {
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let slot = self.inventory_target().0;
                let begins = slot.is_some_and(|s| s != 200 && self.slot_view(s).is_some());
                let how = if self.has_shift_down() {
                    Sweep::Move
                } else {
                    Sweep::Gather
                };
                SWEEP.set((begins && self.carried.is_none()).then_some((how, slot)));
            }
            WindowEvent::MouseInput { .. } => SWEEP.set(None),
            WindowEvent::CursorMoved { .. } => {
                let Some((how, last)) = SWEEP.get() else {
                    return;
                };
                let slot = self.inventory_target().0;
                if slot != last {
                    SWEEP.set(Some((how, slot)));
                    if let Some(slot) = slot.filter(|s| *s != 200) {
                        self.kestrel_passes(slot, how);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if up != 0. {
                    self.kestrel_wheel(up < 0.);
                }
            }
            _ => {}
        }
    }
    pub(super) fn kestrel_click(&mut self, slot: usize, button: i32, input: Input) {
        self.click_open_inventory(Some(slot), button, input);
        if self.remote.is_none()
            && let Some(key) = self.container
        {
            self.container_changed(key);
        }
    }
    fn kestrel_passes(&mut self, slot: usize, how: Sweep) {
        let Some(there) = self.slot_view(slot) else {
            return;
        };
        match (how, &self.carried) {
            (Sweep::Move, None) => self.kestrel_click(slot, 0, Input::QuickMove),
            (Sweep::Gather, Some(held))
                if held.same_item_same_components(&there)
                    && held.count + there.count <= self.max_stack(held) =>
            {
                // Everything goes into the slot and then back into the hand.
                if self.quick_craft_accepts(slot, 0, 0) {
                    self.kestrel_click(slot, 0, Input::Pickup);
                    self.kestrel_click(slot, 0, Input::Pickup);
                }
            }
            _ => {}
        }
    }
    /// One step of the wheel over a slot: down gives one item to the other part, and up takes
    /// one from there.
    fn kestrel_wheel(&mut self, gives: bool) {
        let Some(slot) = self.inventory_target().0.filter(|_| self.carried.is_none()) else {
            return;
        };
        // The wheel chooses what comes out of a bundle.
        let Some(stack) = { self.slot_view(slot) }.filter(|s| !s.item.ends_with("bundle")) else {
            return;
        };
        let all = self.slots();
        let bag_only = all
            .iter()
            .all(|s| *s < 36 || *s == 200 || (100..104).contains(s) || (560..=564).contains(s));
        let here = part(slot, bag_only);
        let others = all
            .into_iter()
            .filter(|s| here != 0 && part(*s, bag_only) == 3 - here);
        let (mut same, mut empty) = (Vec::new(), Vec::new());
        let most = self.max_stack(&stack);
        for other in others {
            match self.slot_view(other) {
                Some(s) if s.same_item_same_components(&stack) && (!gives || s.count < most) => {
                    same.push(other);
                }
                None if gives => empty.push(other),
                _ => {}
            }
        }
        if !gives {
            if let Some(from) = same.first().copied().filter(|_| stack.count < most) {
                self.kestrel_one(from, &[slot]);
            }
            return;
        }
        same.append(&mut empty);
        self.kestrel_one(slot, &same);
    }
    /// Put what is in one slot into another. What was there, or didn't fit, comes back.
    fn kestrel_move(&mut self, from: usize, to: usize) {
        self.kestrel_click(from, 0, Input::Pickup);
        self.kestrel_click(to, 0, Input::Pickup);
        if self.carried.is_some() {
            self.kestrel_click(from, 0, Input::Pickup);
        }
    }
    /// What is in the open box. Only the player's own worlds have buttons for all of it.
    pub(super) fn kestrel_sorts(&self) -> bool {
        self.integrated.is_some() && self.carried.is_none()
    }
    /// Join stacks and put them in the order of their names, all with clicks of the game's own.
    pub(super) fn kestrel_sort(&mut self) {
        // A bundle would swallow what is put on it, so each one stays where it is.
        let bundle = |s: &ItemStack| s.item.ends_with("bundle");
        let all: Vec<usize> = (300..300 + self.open_container_size())
            .filter(|slot| !self.slot_view(*slot).is_some_and(|s| bundle(&s)))
            .collect();
        for (i, to) in all.iter().enumerate() {
            for from in &all[i + 1..] {
                let [Some(there), Some(more)] = [to, from].map(|s| self.slot_view(*s)) else {
                    continue;
                };
                if there.same_item_same_components(&more) && there.count < self.max_stack(&there) {
                    self.kestrel_move(*from, *to);
                }
            }
        }
        for (i, to) in all.iter().enumerate() {
            let left = all[i..].iter().filter_map(|slot| {
                let stack = self.slot_view(*slot)?;
                let name = self.stack_hover_name(&stack).to_lowercase();
                Some((name, stack.item.to_string(), u32::MAX - stack.count, *slot))
            });
            // Of several alike the first one goes first, so what is in order stays.
            let Some((.., from)) = left.min() else { return };
            if from != *to {
                self.kestrel_move(from, *to);
            }
        }
    }
    /// Everything that fits goes to the player.
    pub(super) fn kestrel_take_all(&mut self) {
        let mut full = false;
        for slot in 300..300 + self.open_container_size() {
            if self.slot_view(slot).is_some() {
                self.kestrel_click(slot, 0, Input::QuickMove);
                full |= self.slot_view(slot).is_some();
            }
        }
        if full {
            tell_note("Your inventory is full. The rest stays here.");
        }
    }
    /// One item goes to the first of these slots that takes it. The rest goes back.
    pub(super) fn kestrel_one(&mut self, from: usize, to: &[usize]) {
        if to.is_empty() {
            return;
        }
        self.kestrel_click(from, 0, Input::Pickup);
        if self.carried.is_none() {
            return;
        }
        if let Some(to) = to.iter().find(|s| self.quick_craft_accepts(**s, 1, 0)) {
            self.kestrel_click(*to, 1, Input::Pickup);
        }
        if self.carried.is_some() {
            self.kestrel_click(from, 0, Input::Pickup);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn things_go_between_the_bag_and_the_rest() {
        let own = |slot| super::part(slot, true);
        assert_eq!([own(3), own(20), own(101), own(560)], [2, 1, 0, 0]);
        let chest = |slot| super::part(slot, false);
        assert_eq!([chest(3), chest(20), chest(305), chest(200)], [2, 2, 1, 0]);
    }
}
