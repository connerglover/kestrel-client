//! The viewer supplies elapsed time. Replies never enter the recorded stream.
use std::{
    collections::VecDeque,
    io::{self, ErrorKind, Read, Write},
    time::Duration,
};

pub(crate) struct Playback {
    frames: VecDeque<(u32, Vec<u8>)>,
    offset: usize,
    elapsed: Duration,
}

impl Playback {
    pub(super) fn new(tape: Vec<(u32, Vec<u8>)>) -> Self {
        Self {
            frames: tape.into(),
            offset: 0,
            elapsed: Duration::ZERO,
        }
    }

    /// Elapsed since the start of this tape. An older sample cannot rewind it.
    pub(crate) fn advance(&mut self, elapsed: Duration) {
        self.elapsed = self.elapsed.max(elapsed);
    }

    pub(crate) fn pending(&self) -> Option<Duration> {
        self.frames
            .front()
            .map(|(ms, _)| Duration::from_millis(u64::from(*ms)))
    }
}

impl Read for Playback {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        // EOF would disconnect the pump and clear the final scene.
        let Some((at_ms, frame)) = self.frames.front() else {
            return Err(ErrorKind::WouldBlock.into());
        };
        if self.elapsed < Duration::from_millis(u64::from(*at_ms)) {
            return Err(ErrorKind::WouldBlock.into());
        }
        if frame.is_empty() {
            return Err(ErrorKind::InvalidData.into());
        }
        let count = (&frame[self.offset..]).read(output)?;
        self.offset += count;
        if self.offset == frame.len() {
            self.frames.pop_front();
            self.offset = 0;
        }
        Ok(count)
    }
}

impl Write for Playback {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        io::sink().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        io::sink().flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocked(stream: &mut Playback) {
        assert_eq!(
            stream.read(&mut [0; 8]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
    }

    #[test]
    fn exact_elapsed_time_releases_one_frame_per_read_in_order() {
        let mut stream = Playback::new(vec![(10, vec![2, 0, 1]), (10, vec![2, 0, 2])]);
        blocked(&mut stream);
        stream.advance(Duration::from_micros(9_999));
        blocked(&mut stream);
        stream.advance(Duration::from_millis(10));
        let mut output = [0; 8];
        for id in [1, 2] {
            assert_eq!(stream.read(&mut output).unwrap(), 3);
            assert_eq!(output[..3], [2, 0, id]);
        }
        blocked(&mut stream);
        stream.advance(Duration::MAX);
        blocked(&mut stream);
    }

    #[test]
    fn partial_frame_survives_clock_changes_and_discarded_replies() {
        let mut stream = Playback::new(vec![(0, vec![2, 0, 5]), (20, vec![2, 0, 6])]);
        let mut output = [0; 8];
        assert_eq!(stream.read(&mut output[..1]).unwrap(), 1);
        assert_eq!(output[0], 2);
        assert_eq!(stream.read(&mut []).unwrap(), 0);
        stream.write_all(&[2, 0, 5]).unwrap();
        stream.flush().unwrap();
        stream.advance(Duration::from_millis(20));
        stream.advance(Duration::ZERO);
        assert_eq!(stream.read(&mut output).unwrap(), 2);
        assert_eq!(output[..2], [0, 5]);
        assert_eq!(stream.read(&mut output).unwrap(), 3);
        assert_eq!(output[..3], [2, 0, 6]);
        blocked(&mut stream);
    }

    #[test]
    fn empty_tape_holds_but_empty_frame_is_invalid() {
        blocked(&mut Playback::new(vec![]));
        let mut stream = Playback::new(vec![(0, vec![])]);
        assert_eq!(
            stream.read(&mut [0]).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }
}
