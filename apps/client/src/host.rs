//! Native play loop for a trusted supervisor. A live account implementation
//! is deliberately separate. There is no alternate identity or offline login.
pub use crate::schedule::{Turn, poll_turn};
use crate::{
    display::Display,
    grab::{self, Grab, Request},
    online::{Account, Cancellation},
    play::Readiness,
    resource_update, schedule,
    surface::{self, Skip},
    terrain::Terrain,
    trial::Report,
    viewport::{self, Options, Viewport},
};
use std::{
    io::{Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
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
    UploadBudget,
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
pub struct Pending<T>(LoginJob<Viewport<T>>);

type LoginResult<V> = std::result::Result<(V, Instant), crate::Error>;

struct LoginJob<V> {
    job: Option<JoinHandle<LoginResult<V>>>,
    cancel: Arc<AtomicBool>,
    selection: Cancellation,
    deadline: Instant,
}

impl<T> Pending<T> {
    pub fn take_ready(&mut self) -> Result<Option<Viewport<T>>> {
        self.0.take_ready()
    }
}

impl<V> LoginJob<V> {
    fn check_delivery(&mut self) -> Result<()> {
        let error = if Instant::now() >= self.deadline {
            crate::Error::Timeout
        } else if self.selection.cancelled() {
            crate::Error::Closed
        } else {
            return Ok(());
        };
        self.cancel.store(true, Ordering::Release);
        // Retire any completed stream even if the caller retains Pending.
        // An active worker still owns its own cancellation flag.
        self.job = None;
        Err(Error::Client(error))
    }

    fn take_ready(&mut self) -> Result<Option<V>> {
        self.check_delivery()?;
        let job = self.job.as_ref().ok_or(Error::Worker)?;
        if !job.is_finished() {
            return Ok(None);
        }
        let (result, effective_deadline) = self
            .job
            .take()
            .ok_or(Error::Worker)?
            .join()
            .map_err(|_| Error::Worker)??;
        // Authorization may shorten the deadline. Both the grant and the
        // selection must still be valid when the host collects the result.
        self.deadline = self.deadline.min(effective_deadline);
        self.check_delivery()?;
        Ok(Some(result))
    }
}

impl<V> Drop for LoginJob<V> {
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
    let selection = account.selection_cancellation();
    if selection.cancelled() {
        account.abort_login();
        return Err(Error::Client(crate::Error::Closed));
    }
    let device = device.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    let worker_selection = selection.clone();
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
                (Cancellation::from_flag(worker_cancel), worker_selection),
            )
        })
        .map_err(|_| Error::Worker)?;
    Ok(Pending(LoginJob {
        job: Some(job),
        cancel,
        selection,
        deadline,
    }))
}

/// Owned by the supervisor. Each connection needs a new account approval,
/// terrain selection, presentation settings and absolute login deadline.
pub struct Launch<A> {
    pub account: A,
    pub terrain: Terrain,
    /// Optional, single-session receiver for selections decoded by the supervisor.
    pub resources: Option<resource_update::Receiver>,
    pub options: Options,
    pub deadline: Instant,
    /// Historical harness field. Requests to run retired movement trials
    /// are rejected before window creation or account use.
    pub trial: Option<SyncSender<Report>>,
}

impl<A> Launch<A> {
    pub(crate) fn validate(&self) -> Result<()> {
        if Instant::now() >= self.deadline {
            return Err(Error::Client(crate::Error::Timeout));
        }
        if self.trial.is_some() {
            return Err(Error::Client(crate::Error::Phase));
        }
        // A standalone test viewport can hold a zero budget. A play window
        // has no external caller to resume publication after such a pause.
        if self.options.sections == 0
            || self.options.upload.regions == 0
            || self.options.upload.bytes == 0
        {
            return Err(Error::UploadBudget);
        }
        self.options.validate_camera()?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    WindowClosed,
    Disconnected,
}

/// One reply to the supervisor after complete teardown. Drop to exit.
/// The supervisor may transfer this to its own worker or UI thread.
pub struct Reconnect<A> {
    reply: Option<Reply<A>>,
}

type Reply<A> = Box<dyn FnOnce(Option<Launch<A>>) -> Result<()> + Send>;

impl<A> Reconnect<A> {
    pub(crate) fn new(
        reply: impl FnOnce(Option<Launch<A>>) -> Result<()> + Send + 'static,
    ) -> Self {
        Self {
            reply: Some(Box::new(reply)),
        }
    }

    /// Only after a new explicit user decision. No previous selection is retained.
    pub fn open(mut self, next: Launch<A>) -> Result<()> {
        let reply = self.reply.take().ok_or(Error::Worker)?;
        reply(Some(next))
    }
}

impl<A> Drop for Reconnect<A> {
    fn drop(&mut self) {
        if let Some(reply) = self.reply.take() {
            let _ = reply(None);
        }
    }
}

/// One session. A supervisor which supports returning to the launcher uses
/// run_supervised instead. Both functions own the process's single winit loop.
pub fn run_local<A>(account: A, terrain: Terrain, options: Options, deadline: Instant) -> Result<()>
where
    A: Account + Send + 'static,
    A::Channel: Send + 'static,
{
    run_supervised(
        Launch {
            account,
            terrain,
            options,
            deadline,
            resources: None,
            trial: None,
        },
        |_, _| {},
    )
}

/// Run on the main thread. The callback must return promptly. Send the
/// one-use reply to the trusted supervisor and let the event loop sleep
/// until it decides. Neither a failed login nor a host fault permits retry.
pub fn run_supervised<A>(
    first: Launch<A>,
    mut on_end: impl FnMut(Ended, Reconnect<A>),
) -> Result<()>
where
    A: Account + Send + 'static,
    A::Channel: Send + 'static,
{
    first.validate()?;
    let events = EventLoop::<Option<Box<Launch<A>>>>::with_user_event()
        .build()
        .map_err(|_| Error::Window)?;
    let proxy = events.create_proxy();
    let build = |launch: Launch<A>| {
        App::new(
            move |window, display: &Display| {
                begin(
                    window,
                    &display.device,
                    display.format,
                    launch.terrain,
                    launch.account,
                    launch.deadline,
                )
            },
            launch.options,
            launch.deadline,
            launch.resources,
            launch.trial,
        )
    };
    let mut driver = Driver {
        active: Some(build(first)),
        build,
        resumed: false,
        notify: &mut |reason| {
            let sender = proxy.clone();
            on_end(
                reason,
                Reconnect::new(move |next| {
                    sender
                        .send_event(next.map(Box::new))
                        .map_err(|_| Error::Window)
                }),
            );
        },
        error: None,
    };
    let result = events.run_app(&mut driver);
    driver.shutdown();
    result.map_err(|_| Error::Window)?;
    driver.error.map_or(Ok(()), Err)
}

#[derive(Default)]
struct Recovery {
    consecutive: u8,
    retry: Option<Instant>,
    presented: bool,
}

impl Recovery {
    fn submitted(&mut self, readiness: Readiness) {
        self.consecutive = 0;
        self.retry = None;
        // Terrain can still stream and draw while user input is ineligible.
        self.presented = readiness.allows_capture();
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
    start: Option<(F, Instant)>,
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
    position_deadline: Option<Instant>,
    ended: Option<Ended>,
    resources: Option<resource_update::Receiver>,
    trial: Option<SyncSender<Report>>,
}

impl<F, T> App<F, T>
where
    F: FnOnce(WindowId, &Display) -> Result<Pending<T>>,
    T: Read + Write,
{
    fn new(
        start: F,
        options: Options,
        deadline: Instant,
        resources: Option<resource_update::Receiver>,
        trial: Option<SyncSender<Report>>,
    ) -> Self {
        Self {
            start: Some((start, deadline)),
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
            position_deadline: None,
            ended: None,
            resources,
            trial,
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

    fn shutdown(&mut self) -> Result<()> {
        self.resources = None;
        self.pending = None;
        let released = self.release();
        // Always finish releasing the display, even if session cleanup fails.
        // A failed teardown must never offer a reconnect or publish a trial.
        let closed = match self.play.take() {
            Some(mut play) if self.ended == Some(Ended::Disconnected) => Ok(play.take_trial()),
            Some(play) if self.ended == Some(Ended::WindowClosed) && self.trial.is_some() => {
                play.close_trial()
            }
            Some(play) => play.close().map(|()| None),
            None => Ok(None),
        };
        self.display = None;
        self.window = None;
        let trial = self.trial.take();
        released?;
        if let (Some(sender), Some(report)) = (trial, closed?) {
            // The consumer may have cancelled. Never stall shutdown or a
            // later session waiting for evidence collection.
            let _ = sender.try_send(report);
        }
        Ok(())
    }

    fn deferred_deadline(&self, now: Instant) -> Result<Option<Instant>> {
        match &self.start {
            Some((_, end)) if now >= *end => Err(Error::Client(crate::Error::Timeout)),
            Some((_, end)) => Ok(Some(*end)),
            None => Ok(None),
        }
    }

    fn resume(&mut self, events: &ActiveEventLoop) -> Result<()> {
        if !self.suspended {
            return Ok(());
        }
        self.deferred_deadline(Instant::now())?;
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
        if let Some((start, _)) = self.start.take() {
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
                // A deferred batch may fit on a fresh frame. If an individual
                // batch exceeds the entire budget, report it to the supervisor
                // instead of leaving the mesh queue permanently blocked.
                if frame.encoded.gpu.deferred_bytes > self.options.upload.bytes {
                    return Err(Error::UploadBudget);
                }
                self.recovery.submitted(play.readiness()?);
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

    // Keepalives may arrive forever without a spawn or respawn position.
    // Only an actual position makes the hidden play window usable.
    fn check_position(&mut self, ready: bool, now: Instant) -> Result<()> {
        if self.position_deadline.is_some_and(|end| now >= end) {
            return Err(Error::Client(crate::Error::Timeout));
        }
        if ready {
            self.position_deadline = None;
        } else {
            self.position_deadline
                .get_or_insert_with(|| now + Duration::from_secs(30));
        }
        Ok(())
    }

    fn turn(&mut self, events: &ActiveEventLoop) -> Result<()> {
        // A launch received during OS suspension has no worker or stream yet.
        if let Some(end) = self.deferred_deadline(Instant::now())? {
            events.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(end));
            return Ok(());
        }
        if let Some(worker) = &mut self.pending
            && let Some(mut play) = worker.take_ready()?
        {
            self.pending = None;
            let window = self.window.as_ref().ok_or(Error::Window)?;
            if let Some(resources) = self.resources.take() {
                play = play.with_resource_updates(resources);
            }
            if self.trial.is_some() {
                play.begin_trial()?;
            }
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
                self.ended = Some(Ended::Disconnected);
                return Ok(());
            }
            exhausted = turn.exhausted;
            let readiness = play.readiness()?;
            let positioned = readiness != Readiness::WaitingPosition;
            if turn.capture_invalidated || !readiness.allows_capture() {
                self.recovery.presented = false;
            }
            let release = turn.respawned || (self.grab.is_some() && !play.is_captured());
            self.check_position(positioned, Instant::now())?;
            if release {
                self.release()?;
            }
            if !positioned && self.shown {
                window.set_visible(false);
                self.shown = false;
            }
            if !self.suspended && positioned {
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
                if self.play.is_some() && matches!(event, WindowEvent::CloseRequested) {
                    self.ended = Some(Ended::WindowClosed);
                } else {
                    // Never start another attempt on top of a cancelling worker.
                    events.exit();
                }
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
        match play.host_window_event(id, &event)? {
            Some(Request::Release) => self.release()?,
            Some(Request::Primary)
                if self.grab.is_none()
                    && self.focused
                    && window.has_focus()
                    && !self.suspended
                    && !self.occluded
                    && self.shown
                    && self.recovery.presented
                    && self.display.as_ref().is_some_and(|display| !display.lost())
                    && window.is_minimized() != Some(true)
                    && play.readiness()?.allows_capture() =>
            {
                let mut guard = match Grab::acquire(window) {
                    Ok(guard) => guard,
                    Err(grab::GrabError::Release(_)) => return Err(Error::Release),
                    Err(_) => return Ok(()),
                };
                play.set_captured(true)?;
                if play.is_captured() {
                    self.grab = Some(guard);
                } else {
                    guard.release().map_err(|_| Error::Release)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

// Keep the winit loop alive across sessions, but no old window, surface,
// input state, login worker or viewport survives a handoff.
struct Driver<'a, A, F, T> {
    active: Option<App<F, T>>,
    build: fn(Launch<A>) -> App<F, T>,
    resumed: bool,
    notify: &'a mut dyn FnMut(Ended),
    error: Option<Error>,
}

impl<A, F, T> Driver<'_, A, F, T>
where
    F: FnOnce(WindowId, &Display) -> Result<Pending<T>>,
    T: Read + Write,
{
    fn shutdown(&mut self) {
        if let Some(mut app) = self.active.take() {
            if self.error.is_some() {
                app.trial = None;
            }
            if let Err(error) = app.shutdown() {
                self.error.get_or_insert(error);
            }
        }
    }

    fn dispatch(
        &mut self,
        events: &ActiveEventLoop,
        operation: impl FnOnce(&mut App<F, T>) -> Result<()>,
    ) {
        if events.exiting() {
            return;
        }
        let Some(app) = &mut self.active else {
            return;
        };
        let result = operation(app);
        self.finish_turn(result, events.exiting());
        if self.error.is_some() {
            events.exit();
        } else if self.active.is_none() && !events.exiting() {
            events.set_control_flow(winit::event_loop::ControlFlow::Wait);
        }
    }

    fn finish_turn(&mut self, result: Result<()>, exiting: bool) {
        if let Err(error) = result {
            self.error.get_or_insert(error);
        }
        let ended = self.active.as_ref().and_then(|app| app.ended);
        if exiting || self.error.is_some() || ended.is_some() {
            self.shutdown();
            if let Some(reason) = ended
                && !exiting
                && self.error.is_none()
            {
                (self.notify)(reason);
            }
        }
    }

    fn accept(&mut self, launch: Launch<A>) -> Result<()> {
        if self.active.is_some() || self.error.is_some() {
            return Err(Error::Worker);
        }
        launch.validate()?;
        self.active = Some((self.build)(launch));
        Ok(())
    }
}

impl<A: 'static, F, T> ApplicationHandler<Option<Box<Launch<A>>>> for Driver<'_, A, F, T>
where
    F: FnOnce(WindowId, &Display) -> Result<Pending<T>>,
    T: Read + Write,
{
    fn user_event(&mut self, events: &ActiveEventLoop, next: Option<Box<Launch<A>>>) {
        if events.exiting() {
            return;
        }
        let Some(launch) = next else {
            events.exit();
            return;
        };
        if let Err(error) = self.accept(*launch) {
            self.error = Some(error);
            events.exit();
        } else if self.resumed {
            // No second OS resume notification is required after a disconnect.
            self.dispatch(events, |app| app.resume(events));
        }
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.resumed = true;
        self.dispatch(events, |app| app.resume(events));
    }
    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.resumed = false;
        self.dispatch(events, |app| {
            app.suspended = true;
            app.focused = false;
            app.release()?;
            app.display = None;
            Ok(())
        });
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        self.dispatch(events, |app| app.turn(events));
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.dispatch(events, |app| app.event(events, id, event));
    }
    fn device_event(&mut self, events: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        self.dispatch(events, |app| {
            if let Some(play) = &mut app.play {
                play.device_event(&event)?;
            }
            Ok(())
        });
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_is_checked_after_login_before_delivery() {
        for revoke in [true, false] {
            let revoked = Arc::new(AtomicBool::new(false));
            let stream = Arc::new(());
            let retained = Arc::downgrade(&stream);
            let deadline = Instant::now() + Duration::from_secs(30);
            let mut login = LoginJob {
                job: Some(thread::spawn(move || Ok((stream, deadline)))),
                cancel: Arc::new(AtomicBool::new(false)),
                selection: Cancellation::from_flag(revoked.clone()),
                deadline,
            };
            while !login.job.as_ref().unwrap().is_finished() {
                assert!(Instant::now() < login.deadline);
                thread::yield_now();
            }
            // The worker has already returned a successful connection.
            if revoke {
                revoked.store(true, Ordering::Release);
                assert_eq!(login.take_ready(), Err(Error::Client(crate::Error::Closed)));
                assert!(login.cancel.load(Ordering::Acquire));
            } else {
                let delivered = login.take_ready().unwrap().unwrap();
                assert!(Arc::ptr_eq(&retained.upgrade().unwrap(), &delivered));
                assert_eq!(login.take_ready(), Err(Error::Worker));
            }
            assert!(retained.upgrade().is_none());
        }
    }

    #[test]
    fn completed_login_cannot_outlive_the_shorter_authorization() {
        let stream = Arc::new(());
        let retained = Arc::downgrade(&stream);
        let launch = Instant::now() + Duration::from_secs(30);
        let mut login = LoginJob {
            // The credential expires at the instant the worker returns.
            job: Some(thread::spawn(move || Ok((stream, Instant::now())))),
            cancel: Arc::new(AtomicBool::new(false)),
            selection: Cancellation::default(),
            deadline: launch,
        };
        loop {
            match login.take_ready() {
                Ok(None) => thread::yield_now(),
                outcome => {
                    assert_eq!(outcome, Err(Error::Client(crate::Error::Timeout)));
                    break;
                }
            }
        }
        assert!(Instant::now() < launch);
        assert!(login.cancel.load(Ordering::Acquire));
        assert!(retained.upgrade().is_none());
        assert_eq!(
            login.take_ready(),
            Err(Error::Client(crate::Error::Timeout))
        );
    }

    #[test]
    fn revoked_selection_cancels_a_worker_without_waiting_for_it() {
        let (resume, wait) = std::sync::mpsc::channel();
        let revoked = Arc::new(AtomicBool::new(false));
        let mut login = LoginJob {
            job: Some(thread::spawn(move || {
                wait.recv_timeout(Duration::from_secs(30)).unwrap();
                Ok(((), Instant::now() + Duration::from_secs(30)))
            })),
            cancel: Arc::new(AtomicBool::new(false)),
            selection: Cancellation::from_flag(revoked.clone()),
            deadline: Instant::now() + Duration::from_secs(30),
        };
        assert_eq!(login.take_ready(), Ok(None));
        revoked.store(true, Ordering::Release);
        assert_eq!(login.take_ready(), Err(Error::Client(crate::Error::Closed)));
        assert!(login.cancel.load(Ordering::Acquire));
        resume.send(()).unwrap();
    }

    fn launch(sections: usize) -> Launch<()> {
        Launch {
            account: (),
            resources: None,
            trial: None,
            terrain: Terrain::load(None, &[]).unwrap(),
            deadline: Instant::now() + Duration::from_secs(30),
            options: Options {
                eye_height: 1.5,
                fov_y: 1.,
                far: 128.,
                sections,
                upload: Default::default(),
                observe: None,
            },
        }
    }

    type Stub = fn(WindowId, &Display) -> Result<Pending<std::io::Cursor<Vec<u8>>>>;
    fn build(launch: Launch<()>) -> App<Stub, std::io::Cursor<Vec<u8>>> {
        App::new(
            |_, _| panic!("no worker before resume"),
            launch.options,
            launch.deadline,
            launch.resources,
            launch.trial,
        )
    }

    #[test]
    fn unstarted_session_retires_pending_pack_selection_before_reconnect() {
        let (sender, resources) = resource_update::channel();
        let mut request = launch(8);
        request.resources = Some(resources);
        let mut app = build(request);
        let worker = sender.begin().unwrap();
        app.shutdown().unwrap();
        assert_eq!(
            worker.complete(Terrain::load(None, &[])),
            Err(resource_update::Rejected::Closed)
        );
        assert!(build(launch(8)).resources.is_none());
    }

    #[test]
    fn observer_rejects_trial_before_startup() {
        let mut request = launch(1);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        request.trial = Some(tx);
        assert_eq!(request.validate(), Err(Error::Client(crate::Error::Phase)));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn standalone_launch_requires_nonzero_publication_and_upload_limits() {
        let mut request = launch(0);
        assert_eq!(request.validate(), Err(Error::UploadBudget));
        request.options.sections = 1;
        request.options.upload.regions = 0;
        assert_eq!(request.validate(), Err(Error::UploadBudget));
        request.options.upload.regions = 1;
        request.options.upload.bytes = 0;
        assert_eq!(request.validate(), Err(Error::UploadBudget));
        request.options.upload.bytes = 4096;
        assert_eq!(request.validate(), Ok(()));
    }

    #[test]
    fn one_shot_reply_wakes_once_on_accept_drop_or_failed_send() {
        for accept in [false, true] {
            let (tx, rx) = std::sync::mpsc::channel();
            let reply = Reconnect::new(move |next| {
                tx.send(next.map(|l: Launch<()>| l.options.sections))
                    .unwrap();
                Ok(())
            });
            if accept {
                reply.open(launch(7)).unwrap();
            } else {
                drop(reply);
            }
            assert_eq!(rx.into_iter().collect::<Vec<_>>(), [accept.then_some(7)]);
        }
        let reply = Reconnect::new(|next| {
            assert!(next.is_some());
            Err(Error::Window)
        });
        assert_eq!(reply.open(launch(3)), Err(Error::Window));
    }

    #[test]
    fn a_delayed_reconnect_cannot_extend_its_deadline_or_keep_resources_alive() {
        let mut driver = Driver {
            active: None,
            build,
            resumed: false,
            notify: &mut |_| panic!("an expired launch must not offer another reconnect"),
            error: None,
        };
        let (requests, receiver) = resource_update::channel();
        let ticket = requests.begin().unwrap();
        let mut next = launch(2);
        next.resources = Some(receiver);
        let deadline = next.deadline;
        next.validate().unwrap();

        let (send, receive) = std::sync::mpsc::channel();
        Reconnect::new(move |choice| send.send(choice).map_err(|_| Error::Window))
            .open(next)
            .unwrap();
        driver.accept(receive.recv().unwrap().unwrap()).unwrap();
        // The OS is still suspended when the original deadline passes.
        let app = driver.active.as_ref().unwrap();
        assert!(app.suspended && app.pending.is_none());
        let result = app.deferred_deadline(deadline).map(|_| ());
        driver.finish_turn(result, false);
        assert_eq!(driver.error, Some(Error::Client(crate::Error::Timeout)));
        assert!(driver.active.is_none());
        assert_eq!(
            ticket.check_current(),
            Err(resource_update::Rejected::Closed)
        );
    }

    #[test]
    fn clean_handoff_resets_session_and_bounds_suspended_launch() {
        let notices = std::cell::RefCell::new(Vec::new());
        let mut host = Driver {
            active: Some(build(launch(1))),
            build,
            resumed: false,
            notify: &mut |reason| notices.borrow_mut().push(reason),
            error: None,
        };
        assert_eq!(host.accept(launch(2)), Err(Error::Worker));
        let old = host.active.as_mut().unwrap();
        old.focused = true;
        old.shown = true;
        old.recovery.submitted(Readiness::Ready);
        old.ended = Some(Ended::Disconnected);
        host.finish_turn(Ok(()), false);
        assert!(host.active.is_none());
        assert_eq!(*notices.borrow(), [Ended::Disconnected]);
        let mut expired = launch(3);
        expired.deadline = Instant::now();
        assert_eq!(
            host.accept(expired),
            Err(Error::Client(crate::Error::Timeout))
        );
        let (sender, receiver) = resource_update::channel();
        let mut invalid = launch(3);
        invalid.resources = Some(receiver);
        invalid.options.fov_y = f32::NAN;
        let queued = sender.begin().unwrap();
        assert_eq!(
            host.accept(invalid),
            Err(Error::Client(crate::Error::Coordinates))
        );
        assert!(host.active.is_none());
        assert_eq!(
            queued.check_current(),
            Err(resource_update::Rejected::Closed)
        );
        let next = launch(4);
        let end = next.deadline;
        host.accept(next).unwrap();
        let app = host.active.as_mut().unwrap();
        assert!(app.suspended && !app.focused && !app.shown && !app.recovery.presented);
        assert!(app.play.is_none() && app.grab.is_none() && app.display.is_none());
        assert_eq!(app.options.sections, 4);
        assert_eq!(app.deferred_deadline(Instant::now()), Ok(Some(end)));
        assert_eq!(
            app.deferred_deadline(end),
            Err(Error::Client(crate::Error::Timeout))
        );
        app.start.take();
        assert_eq!(app.deferred_deadline(end), Ok(None));
        app.ended = Some(Ended::WindowClosed);
        host.finish_turn(Ok(()), false);
        assert_eq!(
            *notices.borrow(),
            [Ended::Disconnected, Ended::WindowClosed]
        );
    }

    #[test]
    fn invisible_session_cannot_wait_forever_for_spawn_or_respawn() {
        let mut app = build(launch(1));
        let start = Instant::now();
        app.check_position(false, start).unwrap();
        let end = start + Duration::from_secs(30);
        app.check_position(false, end - Duration::from_millis(1))
            .unwrap();
        assert_eq!(
            app.check_position(false, end),
            Err(Error::Client(crate::Error::Timeout))
        );
        let mut app = build(launch(2));
        app.check_position(false, start).unwrap();
        app.check_position(true, start + Duration::from_secs(5))
            .unwrap();
        app.check_position(false, end).unwrap();
        assert_eq!(
            app.check_position(false, end + Duration::from_secs(30)),
            Err(Error::Client(crate::Error::Timeout))
        );
    }

    #[test]
    fn a_late_correction_cannot_clear_the_position_deadline() {
        let start = Instant::now();
        let wait = Duration::from_secs(30);
        let tick = Duration::from_millis(1);
        let mut app = build(launch(1));
        app.check_position(false, start).unwrap();
        app.check_position(true, start + wait - tick).unwrap();
        assert_eq!(app.position_deadline, None);

        // A respawn starts its own wait. A late turn may already contain
        // a correction when the host checks for a usable position.
        let respawn = start + wait;
        app.check_position(false, respawn).unwrap();
        let end = respawn + wait;
        for now in [end, end + tick] {
            assert_eq!(
                app.check_position(true, now),
                Err(Error::Client(crate::Error::Timeout))
            );
            assert_eq!(app.position_deadline, Some(end));
        }
    }

    #[test]
    fn errors_and_process_exit_suppress_reconnect() {
        for exiting in [true, false] {
            let mut host = Driver {
                active: Some(build(launch(1))),
                build,
                resumed: true,
                notify: &mut |_| panic!("unexpected reconnect request"),
                error: None,
            };
            host.active.as_mut().unwrap().ended = Some(Ended::Disconnected);
            host.finish_turn(if exiting { Ok(()) } else { Err(Error::Release) }, exiting);
            assert!(host.active.is_none());
            if !exiting {
                assert_eq!(host.error, Some(Error::Release));
                assert_eq!(host.accept(launch(2)), Err(Error::Worker));
            }
        }
    }

    #[test]
    fn unsupported_frames_can_draw_but_cannot_arm_capture() {
        let mut state = Recovery::default();
        for status in [
            Readiness::Unsupported,
            Readiness::WaitingTerrain,
            Readiness::WaitingCorrection,
            Readiness::WaitingPosition,
        ] {
            state.submitted(Readiness::Ready);
            assert!(state.presented);
            state.submitted(status);
            assert!(!state.presented);
            assert!(state.due(Instant::now()));
        }
        state.submitted(Readiness::Dead);
        assert!(state.presented, "focused Enter must still be reachable");
    }

    #[test]
    fn recovery_requires_a_fresh_frame_and_has_a_retry_limit() {
        let mut state = Recovery::default();
        let now = Instant::now();
        assert!(!state.presented);
        state.submitted(Readiness::Ready);
        assert!(state.presented);
        for delay in [25, 50, 100] {
            state.failed(now).unwrap();
            assert!(!state.presented);
            assert!(!state.due(now + Duration::from_millis(delay - 1)));
            assert!(state.due(now + Duration::from_millis(delay)));
        }
        assert_eq!(state.failed(now), Err(Error::RecoveryLimit));
        state.submitted(Readiness::Ready);
        assert!(state.presented && state.due(now));
        assert_eq!(state.consecutive, 0);
    }
}
