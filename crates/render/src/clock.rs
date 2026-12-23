//! Where the time of a frame goes. Whoever draws says which part comes next, and
//! the time until the next change belongs to that part, on the processor and on
//! the graphics card.
use std::{cell::RefCell, rc::Rc, time::Instant};
use wgpu as g;

/// What a frame is made of. The numbers are part of the add-on's calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Part {
    /// Everything that no other part claims.
    Game,
    Terrain,
    Shadows,
    Creatures,
    /// Light, sky, particles and the lens.
    Light,
    Water,
    /// The HUD and menus.
    Hud,
    /// The frame rate limit holds the next frame back.
    Limit,
    /// The processor waits for the graphics card or the display.
    Card,
}
pub const PARTS: usize = 9;
impl Part {
    pub const ALL: [Self; PARTS] = [
        Self::Game,
        Self::Terrain,
        Self::Shadows,
        Self::Creatures,
        Self::Light,
        Self::Water,
        Self::Hud,
        Self::Limit,
        Self::Card,
    ];
    pub fn read(number: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(number).ok()?).copied()
    }
}
/// Milliseconds by part.
pub type Times = [f32; PARTS];

/// Marks in one frame. A frame with more leaves the rest out.
const MARKS: u32 = 96;
/// Frames that can be on their way back from the card.
const SLOTS: usize = 5;

/// One frame's marks on the card.
struct Slot {
    set: g::QuerySet,
    solved: g::Buffer,
    back: g::Buffer,
    /// What comes after each mark, or nothing at the end of Kestrel's work.
    marks: Vec<Option<Part>>,
    frame: u64,
    state: State,
}
#[derive(Clone, Copy, PartialEq)]
enum State {
    Free,
    Marking,
    Sent,
}
struct Card {
    device: g::Device,
    queue: g::Queue,
    period: f32,
    slots: Vec<Slot>,
    here: Option<usize>,
    /// Frames in which Kestrel drew nothing.
    idle: Vec<u64>,
    done: (
        std::sync::mpsc::Sender<usize>,
        std::sync::mpsc::Receiver<usize>,
    ),
}

/// Shared by everything that draws.
#[derive(Clone)]
pub struct Clock(Rc<RefCell<Inner>>);
struct Inner {
    spent: Times,
    part: Part,
    since: Instant,
    card: Option<Card>,
    frame: u64,
}

/// What the card has to offer for this, of what it can do.
pub(crate) fn features(all: g::Features) -> g::Features {
    let wanted = g::Features::TIMESTAMP_QUERY | g::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if all.contains(wanted) {
        wanted
    } else {
        g::Features::empty()
    }
}

impl Card {
    fn new(device: &g::Device, queue: &g::Queue) -> Option<Self> {
        if features(device.features()).is_empty() {
            return None;
        }
        let bytes = u64::from(MARKS) * 8;
        let slot = |_| {
            let buffer = |usage| {
                device.create_buffer(&g::BufferDescriptor {
                    label: Some("times"),
                    size: bytes,
                    usage: usage | g::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            Slot {
                set: device.create_query_set(&g::QuerySetDescriptor {
                    label: Some("times"),
                    ty: g::QueryType::Timestamp,
                    count: MARKS,
                }),
                solved: buffer(g::BufferUsages::QUERY_RESOLVE | g::BufferUsages::COPY_SRC),
                back: buffer(g::BufferUsages::MAP_READ),
                marks: Vec::new(),
                frame: 0,
                state: State::Free,
            }
        };
        Some(Self {
            device: device.clone(),
            queue: queue.clone(),
            period: queue.get_timestamp_period(),
            slots: (0..SLOTS).map(slot).collect(),
            here: None,
            idle: Vec::new(),
            done: std::sync::mpsc::channel(),
        })
    }
    fn mark(&mut self, encoder: &mut g::CommandEncoder, part: Option<Part>) {
        let Some(slot) = self.here.map(|i| &mut self.slots[i]) else {
            return;
        };
        let at = slot.marks.len() as u32;
        if at < MARKS && slot.marks.last() != Some(&part) {
            encoder.write_timestamp(&slot.set, at);
            slot.marks.push(part);
        }
    }
    /// Send the marks of the frame that ends back to the processor.
    fn finish(&mut self) {
        let Some(at) = self.here.take() else { return };
        let slot = &mut self.slots[at];
        let count = slot.marks.len() as u32;
        slot.state = State::Free;
        if count < 2 {
            self.idle.push(slot.frame);
            return;
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&slot.set, 0..count, &slot.solved, 0);
        encoder.copy_buffer_to_buffer(&slot.solved, 0, &slot.back, 0, u64::from(count) * 8);
        self.queue.submit([encoder.finish()]);
        slot.state = State::Sent;
        let send = self.done.0.clone();
        let part = slot.back.slice(..u64::from(count) * 8);
        part.map_async(g::MapMode::Read, move |_| {
            let _ = send.send(at);
        });
    }
    fn begin(&mut self, frame: u64) -> bool {
        self.here = self.slots.iter().position(|s| s.state == State::Free);
        if let Some(slot) = self.here.map(|i| &mut self.slots[i]) {
            slot.marks.clear();
            slot.frame = frame;
            slot.state = State::Marking;
        }
        self.here.is_some()
    }
    fn take(&mut self) -> Vec<(u64, Times)> {
        let period = self.period;
        let done: Vec<_> = self.done.1.try_iter().collect();
        let read = |at: usize| {
            let slot = &mut self.slots[at];
            slot.state = State::Free;
            let bytes = u64::from(slot.marks.len() as u32) * 8;
            let ticks: Option<Vec<u64>> =
                slot.back.slice(..bytes).get_mapped_range().ok().map(|b| {
                    b.to_vec()
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|b| u64::from_ne_bytes(*b))
                        .collect()
                });
            slot.back.unmap();
            let marks: Vec<_> = slot.marks.iter().copied().zip(ticks?).collect();
            Some((slot.frame, between(&marks, period)))
        };
        let idle = std::mem::take(&mut self.idle);
        let idle = idle.into_iter().map(|frame| (frame, [0.; PARTS]));
        done.into_iter().filter_map(read).chain(idle).collect()
    }
}
/// Add up the time between marks. `period` is the length of a tick in nanoseconds.
pub fn between(marks: &[(Option<Part>, u64)], period: f32) -> Times {
    let mut all = [0.; PARTS];
    for two in marks.windows(2) {
        if let Some(part) = two[0].0 {
            let ticks = two[1].1.saturating_sub(two[0].1);
            // Longer than that, the card was busy with something else.
            let ms = ticks as f32 * period / 1e6;
            all[part as usize] += if ms < 1000. { ms } else { 0. };
        }
    }
    all
}

impl Clock {
    pub fn new(device: &g::Device, queue: &g::Queue) -> Self {
        Self(Rc::new(RefCell::new(Inner {
            spent: [0.; PARTS],
            part: Part::Game,
            since: Instant::now(),
            card: Card::new(device, queue),
            frame: 0,
        })))
    }
    /// From here on the processor works on this part. Answers what it was before.
    pub fn turn(&self, part: Part) -> Part {
        let mut c = self.0.borrow_mut();
        let now = Instant::now();
        let took = now.duration_since(c.since).as_secs_f32() * 1000.;
        let was = c.part;
        c.spent[was as usize] += took;
        (c.part, c.since) = (part, now);
        was
    }
    pub fn part(&self) -> Part {
        self.0.borrow().part
    }
    /// The same for the processor and the graphics card.
    pub fn mark(&self, encoder: &mut g::CommandEncoder, part: Part) {
        self.turn(part);
        if let Some(card) = &mut self.0.borrow_mut().card {
            card.mark(encoder, Some(part));
        }
    }
    /// Kestrel's work on the card is over for now.
    pub fn rest(&self, encoder: &mut g::CommandEncoder) {
        if let Some(card) = &mut self.0.borrow_mut().card {
            card.mark(encoder, None);
        }
    }
    /// Mark the card's work in an encoder of its own, around drawing that brings one.
    pub fn alone(&self, part: Option<Part>) {
        let mut c = self.0.borrow_mut();
        if let Some(card) = c.card.as_mut().filter(|c| c.here.is_some()) {
            let mut encoder = card.device.create_command_encoder(&Default::default());
            card.mark(&mut encoder, part);
            card.queue.submit([encoder.finish()]);
        }
    }
    /// Whether this frame's work on the card is measured.
    pub fn samples(&self) -> bool {
        let c = self.0.borrow();
        c.card.as_ref().is_some_and(|c| c.here.is_some())
    }
    /// A frame is over. Answers what the processor spent on it, and its number.
    /// `next` says whether to measure the card in the one that starts.
    pub fn frame(&self, next: bool) -> (u64, Times) {
        self.turn(self.part());
        let mut c = self.0.borrow_mut();
        let over = c.frame;
        c.frame += 1;
        let frame = c.frame;
        if let Some(card) = &mut c.card {
            card.finish();
            if next {
                card.begin(frame);
            }
        }
        (over, std::mem::take(&mut c.spent))
    }
    /// Whether this card can tell how long things take.
    pub fn knows_card(&self) -> bool {
        self.0.borrow().card.is_some()
    }
    /// What the card spent on earlier frames, by their numbers.
    pub fn answers(&self) -> Vec<(u64, Times)> {
        let mut c = self.0.borrow_mut();
        c.card.as_mut().map(Card::take).unwrap_or_default()
    }
}

#[test]
fn time_belongs_to_the_last_mark() {
    use Part::*;
    let marks = [
        (Some(Terrain), 100),
        (Some(Water), 1_100),
        (None, 1_600),
        (Some(Terrain), 9_000),
        (None, 9_500),
    ];
    let all = between(&marks, 1000.);
    assert_eq!((all[Terrain as usize], all[Water as usize]), (1.5, 0.5));
    assert_eq!(all.iter().sum::<f32>(), 2.);
    // A counter that started over says nothing.
    assert_eq!(between(&[(Some(Hud), 5), (None, 3)], 1.), [0.; PARTS]);
    for (i, part) in Part::ALL.iter().enumerate() {
        assert_eq!((*part as usize, Part::read(i as i32)), (i, Some(*part)));
    }
    assert_eq!((Part::read(-1), Part::read(PARTS as i32)), (None, None));
}
