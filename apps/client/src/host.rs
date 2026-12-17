//! Native play loop for a trusted supervisor. A live account implementation
//! is deliberately separate. There is no alternate identity or offline login.
pub use crate::schedule::{Turn, poll_turn};
use crate::{
    display::Display,
    grab::{self, Grab, Request},
    online::Account,
    schedule,
    surface::{self, Skip},
    terrain::Terrain,
    viewport::{self, Options, Viewport},
};
use std::{
    io::{Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Window,
    Worker,
    Display,
    RecoveryLimit,
    Release,
    Client(crate::Error),
}

impl From<crate::Error> for Error {
    fn from(error: crate::Error) -> Self {
        Self::Client(error)
    }
}

type Result<T> = std::result::Result<T, Error>;

/// A single background login. Dropping it cancels subsequent operations.
/// An in-progress account or socket operation must honor the shared deadline.
pub struct Pending<T> {
    job: Option<JoinHandle<std::result::Result<Viewport<T>, crate::Error>>>,
    cancel: Arc<AtomicBool>,
    deadline: Instant,
}

impl<T> Pending<T> {
    pub fn take_ready(&mut self) -> Result<Option<Viewport<T>>> {
        if Instant::now() >= self.deadline {
            self.cancel.store(true, Ordering::Release);
            return Err(Error::Client(crate::Error::Timeout));
        }
        let job = self.job.as_ref().ok_or(Error::Worker)?;
        if !job.is_finished() {
            return Ok(None);
        }
        let result = self
            .job
            .take()
            .ok_or(Error::Worker)?
            .join()
            .map_err(|_| Error::Worker)??;
        Ok(Some(result))
    }
}

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// Move only the trusted service and graphics handles to the worker.
/// The event loop keeps sole ownership of the window and its surface.
pub fn begin<A>(
    window: WindowId,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    terrain: Terrain,
    mut account: A,
    deadline: Instant,
) -> Result<Pending<impl Read + Write + Send + use<A>>>
where
    A: Account + Send + 'static,
    A::Channel: Send + 'static,
{
    if Instant::now() >= deadline {
        return Err(Error::Client(crate::Error::Timeout));
    }
    let device = device.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    let job = thread::Builder::new()
        .name("kestrel-login".into())
        .spawn(move || {
            viewport::connect_until(
                window,
                &device,
                format,
                terrain,
                &mut account,
                deadline,
                Some(worker_cancel),
            )
        })
        .map_err(|_| Error::Worker)?;
    Ok(Pending {
        job: Some(job),
        cancel,
        deadline,
    })
}

/// Launch once on the main thread, after the supervisor has confirmed
/// permission for this exact isolated server and normal account path.
/// The host never retries a failed login or changes accounts on its own.
pub fn run_local<A>(account: A, terrain: Terrain, options: Options, deadline: Instant) -> Result<()>
where
    A: Account + Send + 'static,
    A::Channel: Send + 'static,
{
    let events = EventLoop::new().map_err(|_| Error::Window)?;
    let mut app = App::new(
        move |window, display: &Display| {
            begin(
                window,
                &display.device,
                display.format,
                terrain,
                account,
                deadline,
            )
        },
        options,
    );
    let result = events.run_app(&mut app);
    app.shutdown();
    result.map_err(|_| Error::Window)?;
    app.error.map_or(Ok(()), Err)
}

#[derive(Default)]
struct Recovery {
    consecutive: u8,
    retry: Option<Instant>,
    presented: bool,
}

impl Recovery {
    fn submitted(&mut self) {
        self.consecutive = 0;
        self.retry = None;
        self.presented = true;
    }

    fn failed(&mut self, now: Instant) -> Result<()> {
        self.presented = false;
        if self.consecutive >= 3 {
            return Err(Error::RecoveryLimit);
        }
        self.retry = Some(now + Duration::from_millis(25 << self.consecutive));
        self.consecutive += 1;
        Ok(())
    }

    fn due(&self, now: Instant) -> bool {
        self.retry.is_none_or(|deadline| now >= deadline)
    }
}

struct App<F, T> {
    start: Option<F>,
    pending: Option<Pending<T>>,
    play: Option<Viewport<T>>,
    options: Options,
    grab: Option<Grab>,
    display: Option<Display>,
    window: Option<Arc<Window>>,
    focused: bool,
    suspended: bool,
    occluded: bool,
    shown: bool,
    rebind: bool,
    resize: bool,
    recovery: Recovery,
    error: Option<Error>,
}

impl<F, T> App<F, T>
where
    F: FnOnce(WindowId, &Display) -> Result<Pending<T>>,
    T: Read + Write,
{
    fn new(start: F, options: Options) -> Self {
        Self {
            start: Some(start),
            pending: None,
            play: None,
            options,
            grab: None,
            display: None,
            window: None,
            focused: false,
            suspended: true,
            occluded: false,
            shown: false,
            rebind: false,
            resize: false,
            recovery: Recovery::default(),
            error: None,
        }
    }

    fn release(&mut self) -> Result<()> {
        self.recovery.presented = false;
        // Always release the OS grab even if the stream has already closed.
        let logical = self
            .play
            .as_mut()
            .map(|p| p.set_captured(false))
            .transpose();
        if let Some(mut grab) = self.grab.take() {
            grab.release().map_err(|_| Error::Release)?;
        }
        logical?;
        Ok(())
    }

    fn shutdown(&mut self) {
        self.pending = None;
        if let Err(e) = self.release() {
            self.error.get_or_insert(e);
        }
        if let Some(play) = self.play.take() {
            let _ = play.close();
        }
        self.display = None;
        self.window = None;
    }

    fn stop(&mut self, events: &ActiveEventLoop, error: Option<Error>) {
        if let Some(e) = error {
            self.error.get_or_insert(e);
        }
        self.shutdown();
        events.exit();
    }

    fn resume(&mut self, events: &ActiveEventLoop) -> Result<()> {
        if !self.suspended {
            return Ok(());
        }
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("Kestrel")
                .with_inner_size(LogicalSize::new(1280., 720.))
                .with_visible(false);
            let window = events.create_window(attrs).map_err(|_| Error::Window)?;
            self.window = Some(Arc::new(window));
        }
        let window = self.window.as_ref().ok_or(Error::Window)?;
        let display = Display::new(window.clone(), events).map_err(|_| Error::Display)?;
        if let Some(start) = self.start.take() {
            self.pending = Some(start(window.id(), &display)?);
        } else {
            self.rebind = true;
        }
        self.display = Some(display);
        self.suspended = false;
        self.focused = window.has_focus();
        if let Some(play) = &mut self.play {
            play.window_event(window.id(), &WindowEvent::Focused(self.focused))?;
        }
        self.occluded = false;
        self.resize = window.inner_size().width == 0 || window.inner_size().height == 0;
        Ok(())
    }

    fn rebuild(&mut self, events: &ActiveEventLoop) -> Result<()> {
        self.release()?;
        self.display = None;
        let window = self.window.as_ref().ok_or(Error::Window)?;
        self.display = Some(Display::new(window.clone(), events).map_err(|_| Error::Display)?);
        self.rebind = true;
        self.resize = false;
        Ok(())
    }

    fn draw(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let now = Instant::now();
        if self.play.is_none() || self.suspended || self.occluded || !self.recovery.due(now) {
            return Ok(());
        }
        let window = self.window.as_ref().ok_or(Error::Window)?.clone();
        let size: [u32; 2] = window.inner_size().into();
        if size.contains(&0) || window.is_minimized() == Some(true) {
            return self.release();
        }
        let display = self.display.as_mut().ok_or(Error::Display)?;
        if display.lost() {
            self.recovery.failed(now)?;
            return self.rebuild(events);
        }
        if self.resize {
            if display.configure(size).is_err() {
                self.recovery.failed(now)?;
                return self.rebuild(events);
            }
            self.resize = false;
        }
        let play = self.play.as_mut().ok_or(Error::Worker)?;
        if self.rebind {
            play.rebind(&display.device, &display.queue, display.format)?;
            self.rebind = false;
        }
        let Ok(target) = display.target(size) else {
            self.recovery.failed(now)?;
            return self.rebuild(events);
        };
        match play.present(&target, now, &self.options, || window.pre_present_notify()) {
            Ok(Ok(frame)) => {
                self.recovery.submitted();
                self.resize = frame.suboptimal;
            }
            Ok(Err(Skip::WaitingForPosition)) => self.release()?,
            Ok(Err(reason @ (Skip::Occluded | Skip::TimedOut))) => {
                if reason == Skip::Occluded {
                    self.release()?;
                }
                self.recovery.retry = Some(now + Duration::from_millis(50));
            }
            Ok(Err(Skip::Outdated)) => {
                self.release()?;
                self.resize = true;
                self.recovery.failed(now)?;
            }
            Ok(Err(Skip::Lost)) => {
                self.release()?;
                self.recovery.failed(now)?;
                if self
                    .display
                    .as_mut()
                    .ok_or(Error::Display)?
                    .recreate(window)
                    .is_err()
                {
                    self.rebuild(events)?;
                }
            }
            Err(surface::Error::Viewport(e)) => return Err(e.into()),
            Err(surface::Error::Validation) => return Err(Error::Display),
        }
        Ok(())
    }

    fn turn(&mut self, events: &ActiveEventLoop) -> Result<()> {
        if let Some(worker) = &mut self.pending
            && let Some(mut play) = worker.take_ready()?
        {
            self.pending = None;
            let window = self.window.as_ref().ok_or(Error::Window)?;
            play.window_event(
                window.id(),
                &WindowEvent::Focused(self.focused && !self.suspended),
            )?;
            self.play = Some(play);
        }
        let mut exhausted = false;
        let mut redraw = None;
        if self.play.is_some() {
            let window = self.window.as_ref().ok_or(Error::Window)?.clone();
            let size = window.inner_size();
            let minimized =
                window.is_minimized() == Some(true) || size.width == 0 || size.height == 0;
            // A missed focus or minimize event must not leave a queued step
            // eligible to start writing on this turn.
            if (minimized && self.recovery.presented)
                || (self.grab.is_some()
                    && (minimized
                        || !window.has_focus()
                        || self.display.as_ref().is_none_or(Display::lost)))
            {
                self.release()?;
            }
            let play = self.play.as_mut().ok_or(Error::Worker)?;
            let turn = poll_turn(play)?;
            if turn.disconnected {
                self.stop(events, None);
                return Ok(());
            }
            exhausted = turn.exhausted;
            let ready = play.has_position()?;
            if turn.respawned || (self.grab.is_some() && !play.is_captured()) {
                self.release()?;
            }
            if !ready && self.shown {
                window.set_visible(false);
                self.shown = false;
            }
            if !self.suspended && ready {
                if !self.shown {
                    window.set_visible(true);
                    self.shown = true;
                }
                if !minimized && !self.occluded {
                    if self.recovery.due(Instant::now()) {
                        window.request_redraw();
                    } else {
                        redraw = self.recovery.retry;
                    }
                }
            }
        }
        events.set_control_flow(schedule::wake(
            Instant::now(),
            exhausted,
            self.play.is_some(),
            redraw,
        ));
        Ok(())
    }

    fn event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) -> Result<()> {
        let Some(window) = self.window.clone().filter(|w| w.id() == id) else {
            return Ok(());
        };
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                self.stop(events, None);
                return Ok(());
            }
            WindowEvent::Focused(value) => self.focused = value,
            WindowEvent::Occluded(value) => self.occluded = value,
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.resize = true;
                self.release()?;
            }
            WindowEvent::RedrawRequested => return self.draw(events),
            _ => {}
        }
        let Some(play) = &mut self.play else {
            return Ok(());
        };
        play.window_event(id, &event)?;
        match grab::request(&event) {
            Some(Request::Release) => self.release()?,
            Some(Request::Capture)
                if self.grab.is_none()
                    && self.focused
                    && window.has_focus()
                    && !self.suspended
                    && !self.occluded
                    && self.shown
                    && self.recovery.presented
                    && self.display.as_ref().is_some_and(|display| !display.lost())
                    && window.is_minimized() != Some(true)
                    && play.has_position()? =>
            {
                if let Ok(mut guard) = Grab::acquire(window) {
                    play.set_captured(true)?;
                    if play.is_captured() {
                        self.grab = Some(guard);
                    } else {
                        guard.release().map_err(|_| Error::Release)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl<F, T> ApplicationHandler for App<F, T>
where
    F: FnOnce(WindowId, &Display) -> Result<Pending<T>>,
    T: Read + Write,
{
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if !events.exiting()
            && let Err(e) = self.resume(events)
        {
            self.stop(events, Some(e));
        }
    }
    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.suspended = true;
        self.focused = false;
        if let Err(e) = self.release() {
            self.stop(events, Some(e));
        }
        self.display = None;
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if !events.exiting()
            && let Err(e) = self.turn(events)
        {
            self.stop(events, Some(e));
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if !events.exiting()
            && let Err(e) = self.event(events, id, event)
        {
            self.stop(events, Some(e));
        }
    }
    fn device_event(&mut self, events: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if !events.exiting()
            && let Some(play) = &mut self.play
            && let Err(e) = play.device_event(&event)
        {
            self.stop(events, Some(e.into()));
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_requires_a_fresh_frame_and_has_a_retry_limit() {
        let mut state = Recovery::default();
        let now = Instant::now();
        assert!(!state.presented);
        state.submitted();
        assert!(state.presented);
        for delay in [25, 50, 100] {
            state.failed(now).unwrap();
            assert!(!state.presented);
            assert!(!state.due(now + Duration::from_millis(delay - 1)));
            assert!(state.due(now + Duration::from_millis(delay)));
        }
        assert_eq!(state.failed(now), Err(Error::RecoveryLimit));
        state.submitted();
        assert!(state.presented && state.due(now));
        assert_eq!(state.consecutive, 0);
    }
}
