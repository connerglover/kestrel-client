//! One transaction per pointer gesture or valid edit, including visibility.
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub source: String,
    pub visible: [bool; 2],
    pub selected: usize,
}
#[derive(Default)]
pub struct History {
    back: VecDeque<Snapshot>,
    forward: VecDeque<Snapshot>,
    bytes: usize,
}
impl History {
    pub fn status(&self) -> [bool; 2] {
        [!self.back.is_empty(), !self.forward.is_empty()]
    }
    pub fn record(&mut self, previous: Snapshot, source: &str, visible: [bool; 2]) {
        if previous.source == source && previous.visible == visible {
            return;
        }
        self.bytes += previous.source.len();
        self.back.push_back(previous);
        self.forward.clear();
        while self.back.len() > 100 || self.bytes > 8 * 1024 * 1024 {
            if let Some(first) = self.back.pop_front() {
                self.bytes -= first.source.len()
            } else {
                break;
            }
        }
    }
    pub fn step(&mut self, current: Snapshot, redo: bool) -> Option<Snapshot> {
        if redo {
            let next = self.forward.pop_back()?;
            self.bytes += current.source.len();
            self.back.push_back(current);
            Some(next)
        } else {
            let prev = self.back.pop_back()?;
            self.bytes -= prev.source.len();
            self.forward.push_back(current);
            Some(prev)
        }
    }
}
