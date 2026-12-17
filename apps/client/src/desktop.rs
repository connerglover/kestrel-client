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
        PhysicalKey::Code(KeyCode::KeyW) => Key::Forward,
        PhysicalKey::Code(KeyCode::KeyS) => Key::Backward,
        PhysicalKey::Code(KeyCode::KeyA) => Key::Left,
        PhysicalKey::Code(KeyCode::KeyD) => Key::Right,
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
    /// Entering play requires focus and a session with an initial pose.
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
            if pump.session(scene)?.pose().is_some() {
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
            Ok(Step::Event(Event::Respawn)) => self.set_captured(pump, scene, false)?,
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
