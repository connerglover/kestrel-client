// SPDX-License-Identifier: GPL-3.0-only
//! Keep the worker deadline loop independent of synchronous GPU waits.
//! The epoch and sequence checks stay on the worker side of this private queue.
use crate::supervisor::Displays;
use kestrel_core::{profile::DisplaySet, session::Dispatch};
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "display supervisor failed";
const DISABLED: &str = "display disabled";
const BUSY: &str = "display sample already in flight";
const EXPIRED: &str = "display sample expired";
const MAX_AGE: Duration = Duration::from_millis(50);

enum Sample {
    Fps(u16),
    Actions(u64, u16),
    Guarded(u64, u16, Dispatch),
    Skipped(u64, u16),
}

struct Queued {
    sample: Sample,
    deadline: Instant,
}

impl Queued {
    fn fresh(self, now: Instant) -> Option<Self> {
        (now < self.deadline).then_some(self)
    }
}

pub struct Pump {
    selected: DisplaySet,
    requests: SyncSender<Queued>,
    replies: Receiver<Sample>,
    thread: JoinHandle<Result<()>>,
    action_frame: Option<(u64, u16, Instant)>,
    fps_pending: Option<Instant>,
}

impl Pump {
    pub fn start_selected(set: DisplaySet) -> Result<Self> {
        if !set.fps && !set.keys {
            return Err(DISABLED);
        }
        Self::spawn(set, Displays::start_selected(set)?)
    }

    fn spawn(selected: DisplaySet, displays: Displays) -> Result<Self> {
        let (requests, inbox) = mpsc::sync_channel(2);
        let (outbox, replies) = mpsc::sync_channel(2);
        let thread = thread::Builder::new()
            .name("display-supervisor".into())
            .spawn(move || drive(displays, inbox, outbox))
            .map_err(|_| FAILED)?;
        Ok(Self {
            selected,
            requests,
            replies,
            thread,
            action_frame: None,
            fps_pending: None,
        })
    }

    fn enqueue(&mut self, sample: Sample) -> Result<()> {
        // Deny before reserving queue space or creating pending state.
        let action = match &sample {
            Sample::Fps(_) => {
                if !self.selected.fps {
                    return Err(DISABLED);
                }
                if self.fps_pending.is_some() {
                    return Err(BUSY);
                }
                None
            }
            Sample::Actions(frame, mask) | Sample::Guarded(frame, mask, _) => {
                if !self.selected.keys {
                    return Err(DISABLED);
                }
                if self.action_frame.is_some() {
                    return Err(BUSY);
                }
                Some((*frame, *mask))
            }
            Sample::Skipped(..) => return Err(FAILED),
        };
        // Count time in both queues and any intervening GPU waits.
        let deadline = Instant::now() + MAX_AGE;
        self.requests
            .try_send(Queued { sample, deadline })
            .map_err(|_| FAILED)?;
        if let Some((frame, mask)) = action {
            self.action_frame = Some((frame, mask, deadline));
        } else {
            self.fps_pending = Some(deadline);
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn actions(&mut self, frame: u64, mask: u16) -> Result<()> {
        self.enqueue(Sample::Actions(frame, mask))
    }

    pub fn actions_guarded(&mut self, frame: u64, mask: u16, dispatch: Dispatch) -> Result<()> {
        if dispatch.mask() != mask {
            return Err(FAILED);
        }
        self.enqueue(Sample::Guarded(frame, mask, dispatch))
    }

    pub fn fps(&mut self, rate: u16) -> Result<()> {
        self.enqueue(Sample::Fps(rate))
    }

    pub fn poll(&mut self, mut action: impl FnMut(u64, u16) -> bool) -> Result<Option<u16>> {
        self.poll_guarded(|frame, mask, skipped| !skipped && action(frame, mask))
    }

    pub fn poll_guarded(
        &mut self,
        action: impl FnMut(u64, u16, bool) -> bool,
    ) -> Result<Option<u16>> {
        self.poll_with_clock(action, Instant::now)
    }

    fn poll_with_clock(
        &mut self,
        mut action: impl FnMut(u64, u16, bool) -> bool,
        clock: impl Fn() -> Instant,
    ) -> Result<Option<u16>> {
        let mut rate = None;
        loop {
            let reply = self.replies.try_recv();
            let now = clock();
            if self.fps_pending.is_some_and(|deadline| now >= deadline)
                || self
                    .action_frame
                    .is_some_and(|(_, _, deadline)| now >= deadline)
            {
                return Err(EXPIRED);
            }
            let skipped = matches!(&reply, Ok(Sample::Skipped(..)));
            match reply {
                Ok(Sample::Fps(n)) if self.fps_pending.is_some() && rate.is_none() => {
                    rate = Some(n);
                }
                Ok(Sample::Actions(frame, mask) | Sample::Skipped(frame, mask))
                    if self
                        .action_frame
                        .is_some_and(|(id, value, _)| (id, value) == (frame, mask)) =>
                {
                    self.action_frame = None;
                    if !action(frame, mask, skipped) {
                        return Err("stale display sample");
                    }
                }
                Err(TryRecvError::Empty) => {
                    // Keep checking FPS until delivery, even across callbacks.
                    if rate.is_some() {
                        self.fps_pending = None;
                    }
                    return Ok(rate);
                }
                _ => return Err(FAILED),
            }
        }
    }

    pub fn finish(self) -> Result<()> {
        drop(self.requests);
        self.thread.join().map_err(|_| FAILED)?
    }
}

fn drive(
    mut displays: Displays,
    inbox: Receiver<Queued>,
    outbox: SyncSender<Sample>,
) -> Result<()> {
    let mut frame = None;
    let mut rate = false;
    let mut closing = false;
    loop {
        if closing && frame.is_none() && !rate {
            return displays.finish();
        }
        let msg = if closing {
            thread::sleep(Duration::from_millis(1));
            None
        } else if frame.is_some() || rate {
            match inbox.recv_timeout(Duration::from_millis(1)) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    closing = true;
                    None
                }
            }
        } else {
            match inbox.recv() {
                Ok(msg) => Some(msg),
                Err(_) => return displays.finish(),
            }
        };
        // An expired request remains pending on the caller side. Its poll
        // fails the diagnostic while the workers can still shut down cleanly.
        if let Some(Queued { sample, deadline }) =
            msg.and_then(|queued| queued.fresh(Instant::now()))
        {
            match sample {
                Sample::Guarded(id, mask, dispatch) => {
                    displays.request_actions_until(mask, deadline, Some(dispatch))?;
                    frame = Some(id);
                }
                #[cfg(test)]
                Sample::Actions(id, mask) => {
                    displays.request_actions_until(mask, deadline, None)?;
                    frame = Some(id);
                }
                Sample::Fps(n) => {
                    displays.request_fps_until(n, deadline)?;
                    rate = true;
                }
                _ => return Err(FAILED),
            }
        }
        if let Some((mask, skipped)) = displays.poll_action_outcome()? {
            let id = frame.take().ok_or(FAILED)?;
            let outcome = if skipped {
                Sample::Skipped(id, mask)
            } else {
                Sample::Actions(id, mask)
            };
            outbox.try_send(outcome).map_err(|_| FAILED)?;
        }
        if let Some(n) = displays.poll_fps()? {
            rate = false;
            outbox.try_send(Sample::Fps(n)).map_err(|_| FAILED)?;
        }
    }
}

#[cfg(test)]
#[path = "pump/drive_tests.rs"]
mod drive_tests;

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Pump, SyncSender<Sample>, Receiver<Queued>) {
        let (requests, inbox) = mpsc::sync_channel(2);
        let (outbox, replies) = mpsc::sync_channel(2);
        (
            Pump {
                selected: DisplaySet {
                    fps: true,
                    keys: true,
                },
                requests,
                replies,
                action_frame: None,
                fps_pending: None,
                thread: thread::spawn(|| Ok(())),
            },
            outbox,
            inbox,
        )
    }
    #[test]
    fn empty_selection_cannot_start_a_pump() {
        let disabled = DisplaySet {
            fps: false,
            keys: false,
        };
        assert!(matches!(Pump::start_selected(disabled), Err(DISABLED)));
    }

    #[test]
    fn disabled_roles_cannot_consume_queue_space_or_create_pending_samples() {
        for fps in [false, true] {
            let (mut pump, _tx, rx) = fixture();
            pump.selected = DisplaySet { fps, keys: !fps };
            for _ in 0..3 {
                let result = if fps {
                    pump.actions(41, 3)
                } else {
                    pump.fps(125)
                };
                assert_eq!(result, Err(DISABLED));
            }
            assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
            assert!(pump.action_frame.is_none());
            assert!(pump.fps_pending.is_none());
            pump.finish().unwrap();
        }
    }

    #[test]
    fn single_outstanding_per_role_and_reversed_completion() {
        let (mut pump, tx, _rx) = fixture();
        pump.fps(125).unwrap();
        pump.actions(41, 3).unwrap();
        assert_eq!(pump.fps(0), Err(BUSY));
        assert_eq!(pump.actions(42, 0), Err(BUSY));
        assert_eq!(pump.poll(|_, _| panic!()), Ok(None));
        tx.send(Sample::Actions(41, 3)).unwrap();
        tx.send(Sample::Fps(125)).unwrap();
        assert_eq!(pump.poll(|f, m| (f, m) == (41, 3)), Ok(Some(125)));
        assert_eq!(pump.poll(|_, _| panic!()), Ok(None));
        pump.finish().unwrap();
    }
    #[test]
    fn wrong_frame_never_reaches_binding() {
        let (mut pump, tx, _rx) = fixture();
        pump.actions(41, 3).unwrap();
        tx.send(Sample::Actions(40, 3)).unwrap();
        assert!(pump.poll(|_, _| panic!()).is_err());
    }

    #[test]
    fn queued_expiry_stops_dispatch_and_fails_poll_without_a_reply() {
        assert_eq!(MAX_AGE, Duration::from_millis(50));
        for actions in [false, true] {
            let (mut pump, _tx, rx) = fixture();
            if actions {
                pump.actions(41, 3).unwrap();
            } else {
                pump.fps(125).unwrap();
            }
            let queued = rx.try_recv().unwrap();
            let deadline = queued.deadline;
            assert!(queued.fresh(deadline).is_none());
            assert_eq!(
                pump.poll_with_clock(|_, _, _| panic!(), || deadline),
                Err(EXPIRED)
            );
            // A display age failure alone does not signal an unclean exit.
            pump.finish().unwrap();
        }
    }

    #[test]
    fn buffered_replies_require_delivery_strictly_before_the_deadline() {
        for actions in [false, true] {
            for expired in [false, true] {
                let (mut pump, tx, rx) = fixture();
                if actions {
                    pump.actions(41, 3).unwrap();
                } else {
                    pump.fps(125).unwrap();
                }
                let queued = rx.try_recv().unwrap();
                let deadline = queued.deadline;
                let timely = deadline - Duration::from_nanos(1);
                tx.send(queued.fresh(timely).unwrap().sample).unwrap();
                let mut applied = None;
                let result = pump.poll_with_clock(
                    |frame, mask, skipped| {
                        assert!(!skipped);
                        applied = Some((frame, mask));
                        true
                    },
                    || if expired { deadline } else { timely },
                );
                if expired {
                    assert_eq!(result, Err(EXPIRED));
                    assert_eq!(applied, None);
                } else if actions {
                    assert_eq!(result, Ok(None));
                    assert_eq!(applied, Some((41, 3)));
                } else {
                    assert_eq!(result, Ok(Some(125)));
                    assert_eq!(applied, None);
                }
            }
        }
    }

    #[test]
    fn fps_cannot_expire_inside_an_action_callback_and_still_bind() {
        use std::cell::Cell;
        let (mut pump, tx, rx) = fixture();
        pump.fps(125).unwrap();
        pump.actions(41, 3).unwrap();
        let fps = rx.try_recv().unwrap();
        let deadline = fps.deadline;
        let now = Cell::new(deadline - Duration::from_nanos(1));
        tx.send(fps.sample).unwrap();
        tx.send(rx.try_recv().unwrap().sample).unwrap();
        assert_eq!(
            pump.poll_with_clock(
                |_, _, _| {
                    now.set(deadline);
                    true
                },
                || now.get(),
            ),
            Err(EXPIRED)
        );
    }
}
