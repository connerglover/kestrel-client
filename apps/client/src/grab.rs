//! Pointer capture owned by one trusted play window.

use std::{fmt, sync::Arc};
use winit::{
    error::ExternalError,
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window},
};

#[derive(Debug)]
pub enum GrabError {
    WindowUnavailable,
    Acquire {
        locked: ExternalError,
        confined: ExternalError,
    },
    Release(ExternalError),
}

impl fmt::Display for GrabError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WindowUnavailable => formatter.write_str("play window unavailable for capture"),
            Self::Acquire { locked, confined } => {
                write!(
                    formatter,
                    "could not capture cursor (locked: {locked}, confined: {confined})"
                )
            }
            Self::Release(error) => write!(formatter, "could not release cursor: {error}"),
        }
    }
}

impl std::error::Error for GrabError {}

pub(crate) struct Grab(Guard<Arc<Window>>);

impl Grab {
    /// The host grants capture only for an explicit action in focused play.
    pub(crate) fn acquire(window: Arc<Window>) -> Result<Self, GrabError> {
        Guard::acquire(window).map(Self)
    }

    pub(crate) fn release(&mut self) -> Result<(), GrabError> {
        self.0.release()
    }
}

trait Cursor {
    fn can_capture(&self) -> bool;
    fn set_grab(&self, mode: CursorGrabMode) -> Result<(), ExternalError>;
    fn set_visible(&self, visible: bool);
}

impl Cursor for Arc<Window> {
    fn can_capture(&self) -> bool {
        let size = self.inner_size();
        size.width != 0 && size.height != 0 && self.is_minimized() != Some(true) && self.has_focus()
    }

    fn set_grab(&self, mode: CursorGrabMode) -> Result<(), ExternalError> {
        self.set_cursor_grab(mode)
    }

    fn set_visible(&self, visible: bool) {
        self.set_cursor_visible(visible);
    }
}

struct Guard<C: Cursor> {
    cursor: C,
    active: bool,
}

impl<C: Cursor> Guard<C> {
    fn acquire(cursor: C) -> Result<Self, GrabError> {
        // Focus can change during a platform call, before the host receives
        // the corresponding window event. Never carry a stale click forward.
        if !cursor.can_capture() {
            return Err(GrabError::WindowUnavailable);
        }
        if let Err(locked) = cursor.set_grab(CursorGrabMode::Locked) {
            if !cursor.can_capture() {
                return Err(GrabError::WindowUnavailable);
            }
            cursor
                .set_grab(CursorGrabMode::Confined)
                .map_err(|confined| GrabError::Acquire { locked, confined })?;
        }
        let mut guard = Self {
            cursor,
            active: true,
        };
        if guard.cursor.can_capture() {
            guard.cursor.set_visible(false);
            if guard.cursor.can_capture() {
                return Ok(guard);
            }
        }
        guard.release()?;
        Err(GrabError::WindowUnavailable)
    }

    fn release(&mut self) -> Result<(), GrabError> {
        if self.active {
            self.cursor.set_visible(true);
            self.cursor
                .set_grab(CursorGrabMode::None)
                .map_err(GrabError::Release)?;
            self.active = false;
            // Winit cannot report visibility errors. Reassert after the grab is gone.
            self.cursor.set_visible(true);
        }
        Ok(())
    }
}

impl<C: Cursor> Drop for Guard<C> {
    fn drop(&mut self) {
        if self.release().is_err() {
            let _ = self.release();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Request {
    Primary,
    Release,
}

// Use one physical edge for both acquiring the grab and acting while grabbed.
// Losing capture while held must never make a repeat eligible for either.
pub(crate) fn request(event: &WindowEvent, primary_down: &mut bool) -> Option<Request> {
    match event {
        WindowEvent::MouseInput {
            state,
            button: MouseButton::Left,
            ..
        } => {
            let was_down = std::mem::replace(primary_down, state.is_pressed());
            (state.is_pressed() && !was_down).then_some(Request::Primary)
        }
        WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } if event.physical_key == PhysicalKey::Code(KeyCode::Escape)
            && event.state == ElementState::Pressed
            && !event.repeat =>
        {
            Some(Request::Release)
        }
        WindowEvent::Focused(false)
        | WindowEvent::Occluded(true)
        | WindowEvent::CloseRequested
        | WindowEvent::Destroyed => Some(Request::Release),
        WindowEvent::Resized(size) if size.width == 0 || size.height == 0 => Some(Request::Release),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};
    use winit::{dpi::PhysicalSize, event::DeviceId};

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Grab(CursorGrabMode),
        Visible(bool),
    }

    use Call::{Grab as Mode, Visible};
    use CursorGrabMode::{Confined, Locked, None as Ungrab};

    #[derive(Default)]
    struct FakeCursor {
        calls: RefCell<Vec<Call>>,
        results: RefCell<VecDeque<bool>>,
        lose_focus_after: Option<usize>,
    }

    impl FakeCursor {
        fn new<const N: usize>(results: [bool; N]) -> Rc<Self> {
            Rc::new(Self {
                results: RefCell::new(results.into()),
                ..Self::default()
            })
        }

        fn interrupted<const N: usize>(after: usize, results: [bool; N]) -> Rc<Self> {
            Rc::new(Self {
                results: RefCell::new(results.into()),
                lose_focus_after: Some(after),
                ..Self::default()
            })
        }

        fn expect_calls(&self, calls: &[Call]) {
            assert_eq!(self.calls.borrow().as_slice(), calls);
            assert!(self.results.borrow().is_empty());
        }
    }

    impl Cursor for Rc<FakeCursor> {
        fn can_capture(&self) -> bool {
            self.lose_focus_after
                .is_none_or(|limit| self.calls.borrow().len() < limit)
        }

        fn set_grab(&self, mode: CursorGrabMode) -> Result<(), ExternalError> {
            self.calls.borrow_mut().push(Mode(mode));
            if self.results.borrow_mut().pop_front().expect("extra grab") {
                Ok(())
            } else {
                Err(ExternalError::Ignored)
            }
        }

        fn set_visible(&self, visible: bool) {
            self.calls.borrow_mut().push(Visible(visible));
        }
    }

    #[test]
    fn acquires_lock_and_explicit_release_is_idempotent() {
        let cursor = FakeCursor::new([true, true]);
        let mut guard = Guard::acquire(Rc::clone(&cursor)).unwrap();
        guard.release().unwrap();
        guard.release().unwrap();
        drop(guard);
        cursor.expect_calls(&[
            Mode(Locked),
            Visible(false),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
        ]);
    }

    #[test]
    fn falls_back_to_confinement_and_retries_a_failed_drop_release() {
        let cursor = FakeCursor::new([false, true, false, true]);
        drop(Guard::acquire(Rc::clone(&cursor)).unwrap());
        cursor.expect_calls(&[
            Mode(Locked),
            Mode(Confined),
            Visible(false),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
        ]);
    }

    #[test]
    fn acquisition_failure_preserves_visibility_and_reports_both_errors() {
        let cursor = FakeCursor::new([false, false]);
        assert!(matches!(
            Guard::acquire(Rc::clone(&cursor)),
            Err(GrabError::Acquire {
                locked: ExternalError::Ignored,
                confined: ExternalError::Ignored,
            }),
        ));
        cursor.expect_calls(&[Mode(Locked), Mode(Confined)]);
    }

    #[test]
    fn explicit_release_failure_stays_armed_for_drop() {
        let cursor = FakeCursor::new([true, false, true]);
        let mut guard = Guard::acquire(Rc::clone(&cursor)).unwrap();
        assert!(matches!(
            guard.release(),
            Err(GrabError::Release(ExternalError::Ignored))
        ));
        drop(guard);
        cursor.expect_calls(&[
            Mode(Locked),
            Visible(false),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
        ]);
    }

    #[test]
    fn lost_focus_prevents_initial_grab_and_confinement_fallback() {
        let cursor = FakeCursor::interrupted(0, []);
        assert!(Guard::acquire(Rc::clone(&cursor)).is_err());
        cursor.expect_calls(&[]);
        let cursor = FakeCursor::interrupted(1, [false]);
        assert!(Guard::acquire(Rc::clone(&cursor)).is_err());
        cursor.expect_calls(&[Mode(Locked)]);
    }

    #[test]
    fn losing_focus_during_confinement_rolls_back_before_hiding() {
        let cursor = FakeCursor::interrupted(2, [false, true, true]);
        assert!(Guard::acquire(Rc::clone(&cursor)).is_err());
        cursor.expect_calls(&[
            Mode(Locked),
            Mode(Confined),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
        ]);
    }

    #[test]
    fn losing_focus_while_hiding_reports_failed_rollback_and_retries() {
        let cursor = FakeCursor::interrupted(2, [true, false, true]);
        assert!(matches!(
            Guard::acquire(Rc::clone(&cursor)),
            Err(GrabError::Release(ExternalError::Ignored))
        ));
        cursor.expect_calls(&[
            Mode(Locked),
            Visible(false),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
            Mode(Ungrab),
            Visible(true),
        ]);
    }

    #[test]
    fn click_intent_and_window_lifecycle() {
        let mut down = false;
        let mut request = |event: &WindowEvent| super::request(event, &mut down);
        let mouse = |button, state| WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button,
        };
        assert_eq!(
            request(&mouse(MouseButton::Left, ElementState::Pressed)),
            Some(Request::Primary)
        );
        for event in [
            mouse(MouseButton::Left, ElementState::Released),
            mouse(MouseButton::Right, ElementState::Pressed),
            WindowEvent::Focused(true),
            WindowEvent::Occluded(false),
            WindowEvent::Resized(PhysicalSize::new(1, 1)),
        ] {
            assert_eq!(request(&event), None);
        }
        for event in [
            WindowEvent::Focused(false),
            WindowEvent::Occluded(true),
            WindowEvent::CloseRequested,
            WindowEvent::Destroyed,
            WindowEvent::Resized(PhysicalSize::new(0, 1)),
            WindowEvent::Resized(PhysicalSize::new(1, 0)),
        ] {
            assert_eq!(request(&event), Some(Request::Release));
        }
    }

    #[test]
    fn primary_requires_release_before_recapture() {
        let mut down = false;
        let click = |state| WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button: MouseButton::Left,
        };
        let press = click(ElementState::Pressed);
        let release = click(ElementState::Released);
        for event in [
            WindowEvent::Focused(false),
            WindowEvent::Occluded(true),
            WindowEvent::Resized(PhysicalSize::new(900, 600)),
        ] {
            assert_eq!(request(&press, &mut down), Some(Request::Primary));
            let _ = request(&event, &mut down);
            let _ = request(&WindowEvent::Focused(true), &mut down);
            assert_eq!(request(&press, &mut down), None);
            assert_eq!(request(&release, &mut down), None);
        }
    }
}
