//! Trusted winit input for one play window.

use crate::{
    Error,
    controls::Key,
    play::Event,
    transport::{Input, Pump, Step},
};
use kestrel_scene::session::{Epoch, Scene};
use std::{
    io::{Read, Write},
    time::Instant,
};
use winit::{
    event::{DeviceEvent, ElementState, WindowEvent},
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

/// Keep one adapter with the play window and route its events here in order.
/// Capture is granted by the trusted host following explicit user action.
/// The host owns pointer capture and releases it when capture ends.
pub struct DesktopInput {
    window: WindowId,
    focused: bool,
    capture: Option<Epoch>,
}

impl DesktopInput {
    pub fn new(window: WindowId) -> Self {
        Self {
            window,
            focused: false,
            capture: None,
        }
    }

    pub fn is_captured(&self, scene: &Scene) -> bool {
        self.focused
            && self
                .capture
                .as_ref()
                .is_some_and(|epoch| scene.is_current(epoch))
    }

    /// Pass false before opening menus, releasing the pointer, or detaching.
    /// Require a pose that is not awaiting correction after external motion.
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
            use crate::play::Readiness;
            if !matches!(
                pump.session(scene)?.readiness(),
                Readiness::WaitingPosition | Readiness::WaitingCorrection
            ) {
                pump.input(scene, Input::Focus(true))?;
                self.capture = Some(scene.epoch());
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
            _ => {}
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut expected = vec![34, 6];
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
