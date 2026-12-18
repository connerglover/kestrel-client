use crate::{Error, play::Event, transport::Step, viewport::Viewport};
use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};
use winit::event_loop::ControlFlow;

const MAX_STEPS: usize = 64;
const TURN_BUDGET: Duration = Duration::from_millis(2);
const PLAY_INTERVAL: Duration = Duration::from_millis(2);
const LOGIN_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Turn {
    pub exhausted: bool,
    pub disconnected: bool,
    pub respawned: bool,
    /// Capture became ineligible, even if restored later this turn.
    pub capture_invalidated: bool,
    /// No impulse, riding or sleep change, respawn or disconnect followed this turn's correction.
    pub ready: bool,
    pub steps: usize,
}

pub fn poll_turn<T: Read + Write>(viewport: &mut Viewport<T>) -> Result<Turn, Error> {
    let mut invalidated = false;
    let mut turn = poll_with(Instant::now, |now| {
        let step = viewport.poll(now)?;
        // Release before the next poll. An unload and a replacement column
        // can arrive in one read, and neither may silently restore held keys.
        if matches!(
            step,
            Step::Event(
                Event::Terrain
                    | Event::Correction
                    | Event::Impulse
                    | Event::Riding
                    | Event::Sleeping
                    | Event::Camera
                    | Event::GameMode
                    | Event::Abilities
            )
        ) && !viewport.readiness()?.allows_capture()
        {
            invalidated = true;
            if viewport.is_captured() {
                viewport.set_captured(false)?;
            }
        }
        Ok(step)
    })?;
    turn.capture_invalidated = invalidated || turn.respawned;
    Ok(turn)
}

fn poll_with(
    mut clock: impl FnMut() -> Instant,
    mut step: impl FnMut(Instant) -> Result<Step, Error>,
) -> Result<Turn, Error> {
    let start = clock();
    let mut now = start;
    let mut turn = Turn::default();
    loop {
        match step(now)? {
            Step::Pending => return Ok(turn),
            Step::Eof | Step::Event(Event::Disconnect) => {
                turn.disconnected = true;
                turn.ready = false;
                return Ok(turn);
            }
            Step::Event(Event::Respawn) => {
                turn.respawned = true;
                turn.ready = false;
            }
            Step::Event(Event::Correction) => turn.ready = true,
            Step::Event(Event::Impulse | Event::Riding | Event::Sleeping) => turn.ready = false,
            Step::Progress | Step::Event(_) => {}
        }
        turn.steps += 1;
        if turn.steps == MAX_STEPS {
            break;
        }

        // A poll already in progress can take longer than the budget. Check
        // again before starting another poll and give it the fresh timestamp.
        now = clock();
        if now.duration_since(start) >= TURN_BUDGET {
            break;
        }
    }
    turn.exhausted = true;
    Ok(turn)
}

/// The caller requests any due redraw before waiting for future work.
pub(crate) fn wake(
    now: Instant,
    exhausted: bool,
    playing: bool,
    redraw: Option<Instant>,
) -> ControlFlow {
    if exhausted {
        return ControlFlow::Poll;
    }
    let interval = if playing {
        PLAY_INTERVAL
    } else {
        LOGIN_INTERVAL
    };
    let next_poll = now + interval;
    let next_wake = redraw
        .filter(|deadline| *deadline > now)
        .map_or(next_poll, |deadline| next_poll.min(deadline));
    ControlFlow::WaitUntil(next_wake)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_step_limit_when_work_stays_ready() {
        let start = Instant::now();
        let mut calls = 0;
        let turn = poll_with(
            || start,
            |_| {
                calls += 1;
                Ok(Step::Progress)
            },
        )
        .unwrap();
        assert_eq!(calls, 64);
        assert_eq!(
            turn,
            Turn {
                exhausted: true,
                steps: 64,
                ..Turn::default()
            }
        );
    }

    #[test]
    fn samples_the_clock_before_each_poll_and_honors_the_deadline() {
        let start = Instant::now();
        for (clock_ms, want) in [(vec![0, 1, 2], vec![0, 1]), (vec![0, 5], vec![0])] {
            let mut times = clock_ms
                .into_iter()
                .map(|ms| start + Duration::from_millis(ms));
            let mut polled = Vec::new();
            let turn = poll_with(
                || times.next().unwrap(),
                |now| {
                    polled.push(now.duration_since(start).as_millis());
                    Ok(Step::Progress)
                },
            )
            .unwrap();
            assert_eq!(turn.steps, want.len());
            assert_eq!(polled, want);
            assert!(turn.exhausted);
            assert!(times.next().is_none());
        }
    }

    #[test]
    fn impulse_riding_and_sleep_require_a_later_correction_in_the_burst() {
        let now = Instant::now();
        let correction = Step::Event(Event::Correction);
        for event in [Event::Impulse, Event::Riding, Event::Sleeping] {
            let change = Step::Event(event);
            for (steps, ready) in [
                ([correction, change, Step::Pending], false),
                ([change, correction, Step::Pending], true),
            ] {
                let mut steps = steps.into_iter();
                let turn = poll_with(|| now, |_| Ok(steps.next().unwrap())).unwrap();
                assert_eq!(turn.ready, ready, "{event:?}");
                assert!(!turn.respawned);
            }
        }
    }

    #[test]
    fn keeps_respawn_signal_even_if_a_later_correction_is_ready() {
        let start = Instant::now();
        let correction = Step::Event(Event::Correction);
        let respawn = Step::Event(Event::Respawn);
        let terrain = Step::Event(Event::Terrain);
        for (steps, ready) in [
            ([correction, respawn, terrain, Step::Pending], false),
            ([terrain, respawn, correction, Step::Pending], true),
        ] {
            let mut steps = steps.into_iter();
            let turn = poll_with(|| start, |_| Ok(steps.next().unwrap())).unwrap();
            assert_eq!(
                turn,
                Turn {
                    respawned: true,
                    ready,
                    steps: 3,
                    ..Turn::default()
                }
            );
        }
    }

    #[test]
    fn pending_disconnect_and_eof_yield_without_counting_a_step() {
        let start = Instant::now();
        for (end, disconnected) in [
            (Step::Pending, false),
            (Step::Eof, true),
            (Step::Event(Event::Disconnect), true),
        ] {
            let mut steps = [Step::Progress, end].into_iter();
            let turn = poll_with(|| start, |_| Ok(steps.next().unwrap())).unwrap();
            assert_eq!(
                turn,
                Turn {
                    disconnected,
                    steps: 1,
                    ..Turn::default()
                }
            );
        }
    }

    #[test]
    fn disconnect_retires_a_correction_in_the_same_turn() {
        let now = Instant::now();
        for end in [Step::Eof, Step::Event(Event::Disconnect)] {
            let mut steps = [
                Step::Event(Event::Respawn),
                Step::Event(Event::Correction),
                end,
            ]
            .into_iter();
            let turn = poll_with(|| now, |_| Ok(steps.next().unwrap())).unwrap();
            assert_eq!(
                turn,
                Turn {
                    disconnected: true,
                    respawned: true,
                    steps: 2,
                    ..Turn::default()
                }
            );
        }
    }

    #[test]
    fn backpressure_after_a_full_turn_waits_until_the_terminal_error() {
        let mut now = Instant::now();
        let mut steps = std::iter::repeat_n(Step::Progress, MAX_STEPS)
            .map(Ok)
            .chain([Ok(Step::Pending), Ok(Step::Pending), Err(Error::Timeout)]);
        let mut poll = |now| poll_with(|| now, |_| steps.next().unwrap());
        let full = poll(now).unwrap();
        assert_eq!(wake(now, full.exhausted, true, None), ControlFlow::Poll);
        for _ in 0..2 {
            let blocked = poll(now).unwrap();
            assert_eq!(blocked, Turn::default());
            let next = now + PLAY_INTERVAL;
            assert_eq!(
                wake(now, blocked.exhausted, true, None),
                ControlFlow::WaitUntil(next)
            );
            now = next;
        }
        assert_eq!(poll(now), Err(Error::Timeout));
    }

    #[test]
    fn propagates_poll_errors_immediately() {
        let start = Instant::now();
        let mut steps = [Ok(Step::Progress), Err(Error::Timeout)].into_iter();
        assert_eq!(
            poll_with(|| start, |_| steps.next().unwrap()),
            Err(Error::Timeout)
        );
    }

    #[test]
    fn wake_prioritizes_backlog_and_future_redraws_without_spinning_on_due_redraws() {
        let now = Instant::now();
        let next_ms = |ms| now + Duration::from_millis(ms);
        assert_eq!(wake(now, true, true, None), ControlFlow::Poll);
        assert_eq!(
            wake(now, false, true, Some(next_ms(3))),
            ControlFlow::WaitUntil(next_ms(2))
        );
        assert_eq!(
            wake(now, false, false, None),
            ControlFlow::WaitUntil(next_ms(10))
        );
        assert_eq!(
            wake(now, false, false, Some(next_ms(1))),
            ControlFlow::WaitUntil(next_ms(1))
        );
        for elapsed in [Duration::ZERO, Duration::from_millis(1)] {
            assert_eq!(
                wake(now, false, true, Some(now - elapsed)),
                ControlFlow::WaitUntil(next_ms(2))
            );
        }
    }
}
