//! Trusted winit input for one play window.

use crate::{
    Error,
    controls::Key,
    grab::{self, Request},
    play::{Event, Readiness},
    transport::{Input, Pump, Step},
};
use kestrel_scene::session::{Epoch, Scene};
use std::{
    io::{Read, Write},
    time::Instant,
};
use winit::{
    event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowId,
};

// Initial host sensitivity in degrees per raw motion unit.
const DEGREES_PER_UNIT: f64 = 0.15;

/// Physical fields from the trusted window backend. Never deserialize these
/// from user content or expose this path to plugins. No typed text is needed.
#[derive(Clone, Copy, Debug)]
pub struct KeyStroke {
    pub physical_key: PhysicalKey,
    pub state: ElementState,
    pub repeat: bool,
    pub synthetic: bool,
}

fn keyboard(key: PhysicalKey, state: ElementState, repeat: bool, synthetic: bool) -> Option<Input> {
    if repeat || synthetic {
        return None;
    }
    let direction = match key {
        PhysicalKey::Code(KeyCode::Enter) if state.is_pressed() => {
            return Some(Input::RequestRespawn);
        }
        PhysicalKey::Code(KeyCode::ShiftLeft) => return Some(Input::Sneak(state.is_pressed())),
        PhysicalKey::Code(KeyCode::KeyW) => Key::Forward,
        PhysicalKey::Code(KeyCode::KeyS) => Key::Backward,
        PhysicalKey::Code(KeyCode::KeyA) => Key::Left,
        PhysicalKey::Code(KeyCode::KeyD) => Key::Right,
        PhysicalKey::Code(code) if state.is_pressed() => {
            let slot = match code {
                KeyCode::Digit1 => 0,
                KeyCode::Digit2 => 1,
                KeyCode::Digit3 => 2,
                KeyCode::Digit4 => 3,
                KeyCode::Digit5 => 4,
                KeyCode::Digit6 => 5,
                KeyCode::Digit7 => 6,
                KeyCode::Digit8 => 7,
                KeyCode::Digit9 => 8,
                _ => return None,
            };
            return Some(Input::SelectSlot(slot));
        }
        _ => return None,
    };
    Some(Input::Key(direction, state.is_pressed()))
}

fn relative_look((x, y): (f64, f64)) -> Option<Input> {
    let yaw = (x * DEGREES_PER_UNIT) as f32;
    let pitch = (y * DEGREES_PER_UNIT) as f32;
    (yaw.is_finite() && pitch.is_finite()).then_some(Input::Look(yaw, pitch))
}

// Provisional touchpad sensitivity in physical pixels per hotbar step.
const PIXELS_PER_SLOT: f64 = 40.0;

#[derive(Default)]
struct Wheel {
    lines: f64,
    pixels: f64,
}

impl Wheel {
    fn scroll(&mut self, delta: MouseScrollDelta, phase: TouchPhase) -> Option<Input> {
        match phase {
            TouchPhase::Started => *self = Self::default(),
            TouchPhase::Moved => {}
            // A final delta can finish a step without retaining the fraction.
            TouchPhase::Ended => return std::mem::take(self).accumulate(delta),
            TouchPhase::Cancelled => {
                *self = Self::default();
                return None;
            }
        }
        self.accumulate(delta)
    }

    fn accumulate(&mut self, delta: MouseScrollDelta) -> Option<Input> {
        // Accumulate in the source units. A change of unit starts a new gesture.
        let steps = match delta {
            MouseScrollDelta::LineDelta(x, y) if x.is_finite() && y.is_finite() && y != 0.0 => {
                self.pixels = 0.0;
                let mut lines = self.lines + f64::from(y);
                // Coalesced Windows deltas can arrive as 4.2 then 0.8,
                // rounded separately to f32. Allow two rounding errors
                // at 32768 / 120 lines, well below one 1/120-line tick.
                let nearest = lines.round();
                if (lines - nearest).abs() <= 1.0 / 32768.0 {
                    lines = nearest;
                }
                self.lines = lines.fract();
                lines.trunc()
            }
            MouseScrollDelta::PixelDelta(pos)
                if pos.x.is_finite() && pos.y.is_finite() && pos.y != 0.0 =>
            {
                self.lines = 0.0;
                let pixels = self.pixels + pos.y;
                self.pixels = pixels % PIXELS_PER_SLOT;
                (pixels / PIXELS_PER_SLOT).trunc()
            }
            _ => return None,
        };
        // Up goes to the preceding slot. Send one bounded relative request,
        // even when the backend coalesces many detents into a single event.
        let offset = (-steps % 9.0) as i8;
        (offset != 0).then_some(Input::ScrollSlot(offset))
    }
}

struct Capture {
    epoch: Epoch,
    wheel: Wheel,
}

/// Keep one adapter with the play window and route its events here in order.
/// Capture is granted by the trusted host following explicit user action.
/// The host owns pointer capture and releases it when capture ends.
pub struct DesktopInput {
    window: WindowId,
    focused: bool,
    capture: Option<Capture>,
    // A held button outlives capture. In particular the press that acquires
    // the pointer cannot become an action after the host grants capture.
    primary_down: bool,
    secondary_down: bool,
}

impl DesktopInput {
    pub fn new(window: WindowId) -> Self {
        Self {
            window,
            focused: false,
            capture: None,
            primary_down: false,
            secondary_down: false,
        }
    }

    /// Check every window event, even while unfocused or waiting for a frame.
    /// Raw device buttons may duplicate the press and carry no window ID.
    pub(crate) fn request(&mut self, window: WindowId, event: &WindowEvent) -> Option<Request> {
        if self.window != window {
            return None;
        }
        grab::request(event, &mut self.primary_down)
            .filter(|request| *request != Request::Primary || self.focused)
    }

    /// Track right-button edges across capture changes without granting a
    /// pointer grab. Only the current capture may act on a change.
    pub(crate) fn secondary(
        &mut self,
        scene: &Scene,
        window: WindowId,
        event: &WindowEvent,
    ) -> Option<bool> {
        let WindowEvent::MouseInput {
            button: MouseButton::Right,
            state,
            ..
        } = event
        else {
            return None;
        };
        let down = state.is_pressed();
        if self.window != window || self.secondary_down == down {
            return None;
        }
        self.secondary_down = down;
        self.is_captured(scene).then_some(down)
    }

    pub fn is_captured(&self, scene: &Scene) -> bool {
        self.focused
            && self
                .capture
                .as_ref()
                .is_some_and(|capture| scene.is_current(&capture.epoch))
    }

    /// Pass false before opening menus, releasing the pointer, or detaching.
    /// Require a settled pose and a supported player mode, except for respawn.
    /// The desktop host also requires a presented, eligible frame.
    pub fn set_captured<T: Read + Write>(
        &mut self,
        pump: &mut Pump<T>,
        scene: &Scene,
        captured: bool,
    ) -> Result<(), Error> {
        if !captured {
            if self.capture.take().is_some() {
                pump.input(scene, Input::Focus(false))?;
            }
        } else if self.focused && !self.is_captured(scene) {
            self.capture = None;
            let session = pump.session(scene)?;
            let readiness = session.readiness();
            if !matches!(
                readiness,
                Readiness::WaitingPosition | Readiness::WaitingCorrection
            ) && (session.walking_permitted() || readiness == Readiness::Dead)
            {
                pump.input(scene, Input::Focus(true))?;
                self.capture = Some(Capture {
                    epoch: scene.epoch(),
                    wheel: Wheel::default(),
                });
            }
        }
        Ok(())
    }

    fn forward<T: Read + Write>(
        &mut self,
        pump: &mut Pump<T>,
        scene: &Scene,
        input: Option<Input>,
    ) -> Result<(), Error> {
        if self.is_captured(scene)
            && let Some(input) = input
            && let Err(error) = pump.input(scene, input)
        {
            self.capture = None;
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn keyboard_event<T: Read + Write>(
        &mut self,
        pump: &mut Pump<T>,
        scene: &Scene,
        window: WindowId,
        stroke: KeyStroke,
    ) -> Result<(), Error> {
        if self.window != window {
            return Ok(());
        }
        let input = keyboard(
            stroke.physical_key,
            stroke.state,
            stroke.repeat,
            stroke.synthetic,
        );
        if matches!(input, Some(Input::SelectSlot(_)))
            && let Some(capture) = &mut self.capture
        {
            capture.wheel = Wheel::default();
        }
        self.forward(pump, scene, input)
    }

    /// Route events for the play window, including every focus change.
    pub fn window_event<T: Read + Write>(
        &mut self,
        pump: &mut Pump<T>,
        scene: &Scene,
        window: WindowId,
        event: &WindowEvent,
    ) -> Result<(), Error> {
        if self.window != window {
            return Ok(());
        }
        match event {
            WindowEvent::Focused(true) => self.focused = true,
            WindowEvent::Focused(false) | WindowEvent::Destroyed | WindowEvent::CloseRequested => {
                self.focused = false;
                self.set_captured(pump, scene, false)?;
            }
            WindowEvent::Occluded(true)
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. } => {
                self.set_captured(pump, scene, false)?;
            }
            // Only the window path owns scrolling. Raw wheel events may be
            // duplicates and do not identify the window under the pointer.
            WindowEvent::MouseWheel { delta, phase, .. } if self.is_captured(scene) => {
                let input = self
                    .capture
                    .as_mut()
                    .and_then(|c| c.wheel.scroll(*delta, *phase));
                self.forward(pump, scene, input)?;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                self.keyboard_event(
                    pump,
                    scene,
                    window,
                    KeyStroke {
                        physical_key: event.physical_key,
                        state: event.state,
                        repeat: event.repeat,
                        synthetic: *is_synthetic,
                    },
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    /// MouseMotion is relative even on backends that also report CursorMoved.
    pub fn device_event<T: Read + Write>(
        &mut self,
        pump: &mut Pump<T>,
        scene: &Scene,
        event: &DeviceEvent,
    ) -> Result<(), Error> {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.forward(pump, scene, relative_look(*delta))?;
        }
        Ok(())
    }

    /// Poll here so respawn and teardown also release the desktop input gate.
    pub fn poll<T: Read + Write>(
        &mut self,
        pump: &mut Pump<T>,
        scene: &mut Scene,
        now: Instant,
    ) -> Result<Step, Error> {
        let result = pump.poll(scene, now);
        match result {
            Ok(Step::Event(Event::Respawn | Event::Impulse)) => {
                self.set_captured(pump, scene, false)?
            }
            Ok(Step::Eof | Step::Event(Event::Disconnect)) | Err(_) => self.capture = None,
            Ok(Step::Event(event)) if self.capture.is_some() => {
                let session = pump.session(scene)?;
                if !session.walking_permitted() && session.readiness() != Readiness::Dead {
                    self.set_captured(pump, scene, false)?;
                } else if matches!(event, Event::HeldItem | Event::Correction)
                    && let Some(capture) = &mut self.capture
                {
                    capture.wheel = Wheel::default();
                }
            }
            _ => {}
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MouseScrollDelta::{LineDelta, PixelDelta};
    use TouchPhase::{Cancelled, Ended, Moved, Started};
    use winit::dpi::PhysicalPosition;

    #[test]
    fn primary_requires_a_new_press_in_the_focused_window() {
        use ElementState::{Pressed, Released};
        use winit::event::MouseButton::{Left, Right};

        let window = WindowId::dummy();
        let other = WindowId::from(u64::from(window) ^ 1);
        let mut input = DesktopInput::new(window);
        let button = |button, state| WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            button,
            state,
        };
        let press = button(Left, Pressed);
        let release = button(Left, Released);
        input.focused = true;
        assert_eq!(input.request(window, &press), Some(Request::Primary));
        assert_eq!(input.request(other, &release), None);
        assert_eq!(input.request(window, &button(Right, Released)), None);
        assert_eq!(input.request(window, &press), None);
        assert_eq!(input.request(window, &release), None);
        assert_eq!(input.request(other, &press), None);
        assert_eq!(input.request(window, &button(Right, Pressed)), None);
        assert_eq!(input.request(window, &press), Some(Request::Primary));
        assert_eq!(input.request(window, &press), None);

        input.focused = false;
        assert_eq!(input.request(window, &release), None);
        assert_eq!(input.request(window, &press), None);
        input.focused = true;
        assert_eq!(input.request(window, &press), None);
        input.focused = false;
        assert_eq!(input.request(window, &release), None);
        input.focused = true;
        assert_eq!(input.request(window, &press), Some(Request::Primary));
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_secondary_tracks_edges_across_focus_and_capture_changes() {
        use ElementState::{Pressed, Released};
        use MouseButton::{Left, Right};
        use kestrel_studio::capture::{FORMAT, Offscreen};

        let gpu = Offscreen::rgba8(true).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
        let window = WindowId::dummy();
        let other = WindowId::from(u64::from(window) ^ 1);
        let mut input = DesktopInput::new(window);
        let button = |button, state| WindowEvent::MouseInput {
            device_id: winit::event::DeviceId::dummy(),
            button,
            state,
        };
        let press = button(Right, Pressed);
        let release = button(Right, Released);
        let capture = || Capture {
            epoch: scene.epoch(),
            wheel: Wheel::default(),
        };
        input.focused = true;
        assert_eq!(input.secondary(&scene, window, &press), None);
        input.capture = Some(capture());
        assert_eq!(input.secondary(&scene, window, &press), None);
        input.capture = None;
        assert_eq!(input.secondary(&scene, window, &release), None);
        input.capture = Some(capture());
        assert_eq!(input.secondary(&scene, other, &press), None);
        assert_eq!(
            input.secondary(&scene, window, &button(Left, Pressed)),
            None
        );
        assert_eq!(input.secondary(&scene, window, &press), Some(true));
        assert_eq!(input.secondary(&scene, other, &release), None);
        assert_eq!(
            input.secondary(&scene, window, &button(Left, Released)),
            None
        );
        assert_eq!(input.secondary(&scene, window, &press), None);
        assert_eq!(input.secondary(&scene, window, &release), Some(false));
        assert_eq!(input.secondary(&scene, window, &release), None);

        input.focused = false;
        assert_eq!(input.secondary(&scene, window, &press), None);
        input.focused = true;
        assert_eq!(input.secondary(&scene, window, &press), None);
        input.focused = false;
        assert_eq!(input.secondary(&scene, window, &release), None);
        input.focused = true;
        assert_eq!(input.secondary(&scene, window, &press), Some(true));
        scene.reset();
        assert_eq!(input.secondary(&scene, window, &release), None);
        assert_eq!(input.secondary(&scene, window, &press), None);
    }

    fn scroll_lines(wheel: &mut Wheel, y: f32) -> Option<i8> {
        wheel.scroll(LineDelta(0.0, y), Moved).map(|input| {
            let Input::ScrollSlot(offset) = input else {
                panic!("unexpected wheel action")
            };
            offset
        })
    }

    #[test]
    fn wheel_preserves_fractional_detents_across_coalesced_events() {
        for sign in [-1.0_f32, 1.0] {
            for (first, second, total) in [(4.2, 0.8, 5), (0.8, 4.2, 5), (272.1, 0.9, 3)] {
                let mut wheel = Wheel::default();
                let a = scroll_lines(&mut wheel, sign * first).unwrap_or(0);
                let b = scroll_lines(&mut wheel, sign * second).unwrap_or(0);
                assert_eq!((a + b) % 9, -sign as i8 * total);
            }
            for parts in [12, 120] {
                let mut wheel = Wheel::default();
                let tick = sign / parts as f32;
                for _ in 1..parts {
                    assert!(scroll_lines(&mut wheel, tick).is_none());
                }
                assert_eq!(scroll_lines(&mut wheel, tick), Some(-sign as i8));
            }
        }
    }

    #[test]
    fn wheel_combines_signed_lines_and_wraps_whole_hotbars() {
        let mut wheel = Wheel::default();
        for (y, expected) in [
            (0.9, None),
            (0.1, Some(-1)),
            (-0.75, None),
            (0.25, None),
            (-2.5, Some(3)),
            (18.5, None),
            (10.5, Some(-2)),
            (-17.0, Some(8)),
        ] {
            assert_eq!(scroll_lines(&mut wheel, y), expected, "delta {y}");
        }
    }

    #[test]
    fn wheel_fractions_stay_with_their_gesture_and_unit() {
        let mut wheel = Wheel::default();
        let pixels = |y| PixelDelta(PhysicalPosition::new(0.0, y));
        assert!(wheel.scroll(LineDelta(0.0, 0.75), Moved).is_none());
        assert!(wheel.scroll(pixels(30.0), Moved).is_none());
        assert!(wheel.scroll(pixels(30.0), Started).is_none());
        assert!(matches!(
            wheel.scroll(pixels(20.0), Ended),
            Some(Input::ScrollSlot(-1))
        ));
        assert!(wheel.scroll(pixels(35.0), Moved).is_none());
        assert!(wheel.scroll(pixels(80.0), Cancelled).is_none());
        assert!(wheel.scroll(pixels(35.0), Moved).is_none());
        assert!(matches!(
            wheel.scroll(pixels(-115.0), Moved),
            Some(Input::ScrollSlot(2))
        ));
    }

    #[test]
    fn invalid_and_sideways_wheel_events_do_not_poison_partial_input() {
        let mut wheel = Wheel::default();
        for delta in [
            LineDelta(0.0, -0.5),
            LineDelta(f32::NAN, 2.0),
            LineDelta(1.0, f32::INFINITY),
            PixelDelta(PhysicalPosition::new(123.0, 0.0)),
            PixelDelta(PhysicalPosition::new(0.0, f64::NEG_INFINITY)),
        ] {
            assert!(wheel.scroll(delta, Moved).is_none());
        }
        assert!(matches!(
            wheel.scroll(LineDelta(0.0, -0.5), Moved),
            Some(Input::ScrollSlot(1))
        ));
    }

    #[test]
    fn maps_only_unsynthesized_initial_physical_presses_and_releases() {
        let bindings = [
            (KeyCode::KeyW, Key::Forward),
            (KeyCode::KeyA, Key::Left),
            (KeyCode::KeyS, Key::Backward),
            (KeyCode::KeyD, Key::Right),
        ];
        for (code, direction) in bindings {
            let physical = PhysicalKey::Code(code);
            for state in [ElementState::Pressed, ElementState::Released] {
                assert!(matches!(
                    keyboard(physical, state, false, false),
                    Some(Input::Key(key, held)) if key == direction && held == state.is_pressed()
                ));
                assert!(keyboard(physical, state, true, false).is_none());
                assert!(keyboard(physical, state, false, true).is_none());
            }
        }
        assert!(
            keyboard(
                PhysicalKey::Code(KeyCode::ArrowUp),
                ElementState::Pressed,
                false,
                false,
            )
            .is_none()
        );
    }

    #[test]
    fn only_physical_left_shift_presses_and_releases_change_sneak() {
        use ElementState::{Pressed, Released};
        let left = PhysicalKey::Code(KeyCode::ShiftLeft);
        let right = PhysicalKey::Code(KeyCode::ShiftRight);
        for (state, expected) in [(Pressed, true), (Released, false)] {
            assert!(matches!(
                keyboard(left, state, false, false),
                Some(Input::Sneak(held)) if held == expected
            ));
            assert!(keyboard(right, state, false, false).is_none());
            assert!(keyboard(left, state, true, false).is_none());
            assert!(keyboard(left, state, false, true).is_none());
        }
    }

    #[test]
    fn only_fresh_physical_digit_presses_select_hotbar_slots() {
        use ElementState::{Pressed, Released};
        use KeyCode::*;
        let digits = [
            Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
        ];
        for (slot, code) in digits.into_iter().enumerate() {
            let key = PhysicalKey::Code(code);
            assert!(matches!(
                keyboard(key, Pressed, false, false),
                Some(Input::SelectSlot(index)) if usize::from(index) == slot
            ));
            assert!(keyboard(key, Released, false, false).is_none());
            assert!(keyboard(key, Pressed, true, false).is_none());
            assert!(keyboard(key, Pressed, false, true).is_none());
        }
        for code in [Digit0, Numpad1, Numpad9, F1] {
            assert!(keyboard(PhysicalKey::Code(code), Pressed, false, false).is_none());
        }
    }

    #[test]
    fn only_a_fresh_physical_enter_press_requests_respawn() {
        use ElementState::{Pressed, Released};
        let enter = PhysicalKey::Code(KeyCode::Enter);
        assert!(matches!(
            keyboard(enter, Pressed, false, false),
            Some(Input::RequestRespawn)
        ));
        assert!(keyboard(enter, Released, false, false).is_none());
        assert!(keyboard(enter, Pressed, true, false).is_none());
        assert!(keyboard(enter, Pressed, false, true).is_none());
        for key in [KeyCode::NumpadEnter, KeyCode::Space] {
            assert!(keyboard(PhysicalKey::Code(key), Pressed, false, false).is_none());
        }
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_enter_after_death_requires_current_window_focus_and_capture() {
        use kestrel_studio::capture::{FORMAT, Offscreen};
        use std::{collections::VecDeque, io, time::Duration};

        struct Peer {
            incoming: VecDeque<u8>,
            sent: Vec<u8>,
        }
        impl Read for Peer {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.incoming.is_empty() {
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                self.incoming.read(buf)
            }
        }
        impl Write for Peer {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.sent.write(buf)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        // Join, absolute position at the origin, then zero health.
        let mut peer = Peer {
            incoming: VecDeque::from(b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0".to_vec()),
            sent: Vec::new(),
        };
        peer.incoming.extend([34, 8]);
        peer.incoming.extend([0; 33]);
        peer.incoming.extend([10, 6, 0, 0, 0, 0, 17, 0, 0, 0, 0]);
        // Attach the local player to vehicle 7 after death and leave it attached.
        peer.incoming
            .extend([10, 0x1b, 0, 0, 0, 0x42, 0, 0, 0, 7, 0]);
        let gpu = Offscreen::rgba8(true).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
        let now = Instant::now();
        let mut pump = Pump::start(&mut scene, &mut peer, Default::default(), now);
        let window = WindowId::dummy();
        let mut input = DesktopInput::new(window);
        let press = KeyStroke {
            physical_key: PhysicalKey::Code(KeyCode::Enter),
            state: ElementState::Pressed,
            repeat: false,
            synthetic: false,
        };
        assert!(matches!(
            input.poll(&mut pump, &mut scene, now),
            Ok(Step::Event(Event::Join(_)))
        ));
        // Write and flush Client Settings before reading the correction.
        for _ in 0..2 {
            assert_eq!(input.poll(&mut pump, &mut scene, now), Ok(Step::Progress));
        }
        assert_eq!(
            input.poll(&mut pump, &mut scene, now),
            Ok(Step::Event(Event::Correction))
        );
        input
            .window_event(&mut pump, &scene, window, &WindowEvent::Focused(true))
            .unwrap();
        input.set_captured(&mut pump, &scene, true).unwrap();
        for _ in 0..2 {
            assert_eq!(input.poll(&mut pump, &mut scene, now), Ok(Step::Progress));
        }
        assert_eq!(
            input.poll(&mut pump, &mut scene, now),
            Ok(Step::Event(Event::Vitals))
        );
        assert!(input.is_captured(&scene));
        assert_eq!(
            input.poll(&mut pump, &mut scene, now),
            Ok(Step::Event(Event::Riding))
        );
        let session = pump.session(&scene).unwrap();
        assert!(!session.walking_permitted());
        assert_eq!(session.readiness(), Readiness::Dead);
        assert!(input.is_captured(&scene));

        input
            .window_event(&mut pump, &scene, window, &WindowEvent::Focused(false))
            .unwrap();
        input
            .keyboard_event(&mut pump, &scene, window, press)
            .unwrap();
        input
            .window_event(&mut pump, &scene, window, &WindowEvent::Focused(true))
            .unwrap();
        assert!(!input.is_captured(&scene));
        input
            .keyboard_event(&mut pump, &scene, window, press)
            .unwrap();
        input.set_captured(&mut pump, &scene, true).unwrap();
        assert!(input.is_captured(&scene));
        let other = WindowId::from(u64::from(window) ^ 1);
        input
            .keyboard_event(&mut pump, &scene, other, press)
            .unwrap();
        let later = now + Duration::from_millis(50);
        assert_eq!(input.poll(&mut pump, &mut scene, later), Ok(Step::Pending));

        input
            .keyboard_event(&mut pump, &scene, window, press)
            .unwrap();
        for _ in 0..4 {
            assert!(matches!(
                input.poll(&mut pump, &mut scene, later + Duration::from_millis(50)),
                Ok(Step::Progress | Step::Pending)
            ));
        }
        scene.reset();
        assert!(!input.is_captured(&scene));
        input
            .keyboard_event(&mut pump, &scene, window, press)
            .unwrap();
        drop(pump);
        let mut expected = b"\x0b\x15\x05en_US\x06\x02\x00\x00".to_vec();
        expected.extend([34, 6]);
        expected.extend([0; 33]);
        expected.extend([2, 0x16, 0]);
        assert_eq!(peer.sent, expected);
    }

    #[test]
    fn maps_finite_raw_mouse_motion_with_screen_axis_signs() {
        let Some(Input::Look(yaw, pitch)) = relative_look((100.0, -20.0)) else {
            panic!("expected look input");
        };
        assert_eq!((yaw, pitch), (15.0, -3.0));
        for delta in [(f64::NAN, 1.0), (1.0, f64::INFINITY), (f64::MAX, 0.0)] {
            assert!(relative_look(delta).is_none());
        }
    }
}
