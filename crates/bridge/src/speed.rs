//! How fast the game runs and where its time goes. Everything is measured while
//! someone plays and stays on this computer.
use kestrel_interface::Value;
use kestrel_overlay::Options;
use kestrel_render::{
    Drawn, Part,
    clock::{PARTS, Times},
};
use std::{
    collections::VecDeque,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

/// Seconds that the numbers in the menu are about.
const KEPT: f32 = 20.;
const MOST: usize = 20_000;
/// Measured frames of the graphics card that count.
const CARDS: usize = 240;
const BARS: usize = 60;
/// Seconds that a recording takes.
const RECORD: f64 = 60.;
/// Longer than that, something else held the game up, such as another program.
const PAUSE: f32 = 1000.;

/// One frame, in milliseconds.
#[derive(Clone, Copy, Debug)]
struct One {
    ms: f32,
    cpu: Times,
    /// The game finished some terrain in it.
    built: bool,
}
/// What some frames have in common.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sum {
    pub frames: usize,
    pub ms: f32,
    pub cpu: Times,
    /// What the graphics card spent, if it can tell. The game's half includes
    /// gaps in which the card waits for more.
    pub card: Option<Times>,
    /// Kestrel's half of that, which comes in one piece.
    pub own: Option<f32>,
}
impl Sum {
    fn of<'a>(frames: impl Iterator<Item = &'a One>, cards: &VecDeque<[Times; 2]>) -> Self {
        let mut sum = Self::default();
        for f in frames {
            sum.frames += 1;
            sum.ms += f.ms;
            (0..PARTS).for_each(|i| sum.cpu[i] += f.cpu[i]);
        }
        let n = sum.frames.max(1) as f32;
        sum.ms /= n;
        sum.cpu = sum.cpu.map(|v| v / n);
        if !cards.is_empty() {
            let n = cards.len() as f32;
            let half = |h: usize, i: usize| cards.iter().map(|c| c[h][i]).sum::<f32>() / n;
            sum.card = Some(std::array::from_fn(|i| half(0, i) + half(1, i)));
            sum.own = Some((0..PARTS).map(|i| half(1, i)).sum());
        }
        sum
    }
    fn limit(&self) -> f32 {
        self.cpu[Part::Limit as usize]
    }
    fn wait(&self) -> f32 {
        self.cpu[Part::Card as usize]
    }
    /// How long the processor worked.
    fn busy(&self) -> f32 {
        (self.ms - self.limit() - self.wait()).max(0.)
    }
    /// Whether the graphics card holds the game back, as far as anyone can tell.
    fn by_card(&self) -> bool {
        self.wait() > self.ms * 0.08 || self.own.is_some_and(|o| o > self.ms * 0.8)
    }
    fn card_whole(&self) -> Option<f32> {
        self.card.map(|c| c.iter().sum())
    }
}

/// What the card spent on a frame, until both of its halves have answered.
struct Half {
    frame: u64,
    parts: [Option<Times>; 2],
}

pub struct Speed {
    /// When the last frame ended, in seconds.
    last: Option<f64>,
    /// Whether the HUD was drawn in this frame and in the one before.
    playing: [bool; 2],
    frames: VecDeque<One>,
    whole: f32,
    halves: VecDeque<Half>,
    cards: VecDeque<[Times; 2]>,
    /// The numbers of the last frames that count.
    counted: VecDeque<u64>,
    /// The same since adaptive quality changed something.
    fresh: Vec<One>,
    fresh_cards: VecDeque<[Times; 2]>,
    pub adapt: Adapt,
    /// The game finished some terrain since the last frame.
    built: bool,
    sections: [u32; 2],
    drawn: Drawn,
    record: Option<Record>,
    kept: Option<Record>,
    /// The panel over the game, which doesn't change with every frame.
    panel: (f64, Value),
    /// A setting changed since, so the numbers are about something else.
    pub stale: bool,
}
impl Default for Speed {
    fn default() -> Self {
        Self {
            last: None,
            playing: [false; 2],
            frames: VecDeque::new(),
            whole: 0.,
            halves: VecDeque::new(),
            cards: VecDeque::new(),
            counted: VecDeque::new(),
            fresh: Vec::new(),
            fresh_cards: VecDeque::new(),
            built: false,
            adapt: Adapt::default(),
            sections: [0; 2],
            drawn: Drawn::default(),
            record: None,
            kept: None,
            panel: (0., Value::Null),
            stale: false,
        }
    }
}
/// The two halves of what the card does.
#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Game,
    Kestrel,
}

impl Speed {
    /// The game shows its HUD, and no menu is in the way.
    pub fn plays(&mut self) {
        self.playing[0] = true;
    }
    /// A menu came up, and opening it is no part of playing.
    pub fn stops(&mut self) {
        self.playing[0] = false;
    }
    /// The game finished a piece of terrain.
    pub fn builds(&mut self) {
        self.built = true;
    }
    /// After joining a world the game builds terrain in most frames, for half a
    /// minute or more. Such frames say little about the rest.
    fn loading(&self) -> bool {
        let built = self.frames.iter().filter(|f| f.built).count();
        built * 2 > self.frames.len()
    }
    /// What Kestrel drew in this frame.
    pub fn drew(&mut self, (sections, drawn): ([u32; 2], Drawn)) {
        (self.sections, self.drawn) = (sections, drawn);
    }
    pub fn recording(&self) -> bool {
        self.record.is_some()
    }
    /// A frame ended. Answers something to say, such as that a recording is done.
    pub fn over(&mut self, now: f64, frame: u64, cpu: Times) -> Option<String> {
        let ms = self.last.replace(now).map(|l| ((now - l) * 1000.) as f32);
        let built = std::mem::take(&mut self.built);
        let playing = std::mem::take(&mut self.playing[0]);
        let before = std::mem::replace(&mut self.playing[1], playing);
        let ms = ms.filter(|ms| playing && before && *ms < PAUSE)?;
        let one = One { ms, cpu, built };
        self.counted.push_back(frame);
        if self.counted.len() > 64 {
            self.counted.pop_front();
        }
        self.frames.push_back(one);
        self.whole += ms;
        while self.whole > KEPT * 1000. || self.frames.len() > MOST {
            self.whole -= self.frames.pop_front().map_or(self.whole, |f| f.ms);
        }
        if self.fresh.len() < MOST {
            self.fresh.push(one);
        }
        let record = self.record.as_mut()?;
        if record.frames.is_empty() {
            record.frames.push((0., frame, one));
            return Some("Recording for 60 seconds.".into());
        }
        record.length += f64::from(ms) / 1000.;
        record.frames.push((record.length, frame, one));
        if record.length < RECORD {
            return None;
        }
        self.kept = self.record.take();
        Some("The recording is done. Save it from Speed in the menu.".into())
    }
    /// The card finished a frame. The game's half and Kestrel's come on their own.
    pub fn card(&mut self, frame: u64, from: From, times: Times) {
        let at = self.halves.iter().position(|h| h.frame == frame);
        let at = at.unwrap_or_else(|| {
            let parts = [None; 2];
            self.halves.push_back(Half { frame, parts });
            self.halves.len() - 1
        });
        self.halves[at].parts[from as usize] = Some(times);
        if let [Some(a), Some(b)] = self.halves[at].parts {
            self.halves.remove(at);
            // Menus take time too, but that says nothing about playing.
            if !self.counted.contains(&frame) {
                return;
            }
            let both = std::array::from_fn(|i| a[i] + b[i]);
            for list in [&mut self.cards, &mut self.fresh_cards] {
                list.push_back([a, b]);
                if list.len() > CARDS {
                    list.pop_front();
                }
            }
            for record in self.record.iter_mut().chain(&mut self.kept) {
                record.cards.push((frame, both));
            }
        }
        // One that never got its other half.
        if self.halves.len() > 16 {
            self.halves.pop_front();
        }
    }
    /// Another look or profile. Older numbers say nothing about it.
    pub fn forget(&mut self) {
        self.frames.clear();
        self.whole = 0.;
        self.cards.clear();
        self.stale = false;
        self.renew();
    }
    fn renew(&mut self) {
        self.fresh.clear();
        self.fresh_cards.clear();
    }

    /// Let adaptive quality follow what was measured. Answers what it changes
    /// about the look, whenever that is something new.
    pub fn adapt(&mut self, now: f64, options: &Options) -> Option<Values> {
        let on = options.on("adaptive") && options.shaders();
        if !on {
            let was = std::mem::take(&mut self.adapt);
            return (was.level > 0).then(Values::new);
        }
        let ms: f32 = self.fresh.iter().map(|f| f.ms).sum();
        if ms < 700. || self.fresh.len() < 15 {
            return None;
        }
        let rungs = ladder(options.plain_look(), options.text("adaptive_may"));
        let sum = Sum::of(self.fresh.iter(), &self.fresh_cards);
        self.renew();
        let aim = Aim {
            ms: 1000. / options.num("adaptive_fps").max(1.),
            vsync: options.on("vsync"),
            rungs: rungs.len(),
        };
        self.adapt.step(now, &sum, &aim).then(|| {
            let at = self.adapt.level.checked_sub(1);
            at.and_then(|i| rungs.get(i).cloned()).unwrap_or_default()
        })
    }

    fn known(&self, hz: u32) -> bool {
        !self.stale && !self.loading() && self.whole > 2000. && hz > 0
    }
    /// Whether the card draws the look fast enough for a display, if that is known.
    pub fn fits(&self, hz: u32, options: &Options) -> Option<bool> {
        // While quality is lowered, nobody knows what all of it would take.
        if !options.shaders() || !self.known(hz) || self.adapt.level > 0 {
            return None;
        }
        Some(self.sum().own? < 1000. / hz as f32)
    }
    /// How much of the time for one picture the processor needs.
    pub fn busy(&self, hz: u32) -> Option<f32> {
        self.known(hz)
            .then(|| self.sum().busy() * hz as f32 / 1000.)
    }
    /// The next step that would help, if there is one.
    pub fn step(&self, options: &Options) -> Option<Step> {
        let known = !self.stale && !self.loading() && self.whole > 1000.;
        advice(&self.sum(), options).step.filter(|_| known)
    }
    pub fn sum(&self) -> Sum {
        Sum::of(self.frames.iter(), &self.cards)
    }
    /// Frames per second over the slowest part of all frames, such as 0.01. Too
    /// few frames say nothing about it.
    fn low(&self, part: f32) -> Option<f32> {
        let count = (self.frames.len() as f32 * part).ceil() as usize;
        if (self.frames.len() as f32) < 1. / part - 0.5 {
            return None;
        }
        let mut all: Vec<_> = self.frames.iter().map(|f| f.ms).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        Some(1000. * count as f32 / all[..count].iter().sum::<f32>())
    }
    /// The slowest frame in each slice of the last seconds, newest last.
    fn bars(&self, seconds: f32) -> Value {
        let slice = seconds * 1000. / BARS as f32;
        let mut bars = [0_f32; BARS];
        let mut ago = 0.;
        let (mut whole, mut count) = (0., 0);
        for f in self.frames.iter().rev() {
            let at = (ago / slice) as usize;
            if at >= BARS {
                break;
            }
            let bar = &mut bars[BARS - 1 - at];
            *bar = bar.max(f.ms);
            (whole, count) = (whole + f.ms, count + 1);
            ago += f.ms;
        }
        let usual = whole / count.max(1) as f32;
        // One long pause shouldn't flatten all others.
        let top = bars.iter().fold(usual * 2.5, |a, b| a.max(*b));
        let top = top.min(usual * 5.).max(0.01);
        let bar = |ms: &f32| {
            Value::map([
                ("high", f64::from((ms / top).min(1.)).into()),
                ("slow", (*ms > usual * 2.).into()),
            ])
        };
        bars.iter().map(bar).collect()
    }

    /// Everything the menu shows, except for the advice about this computer.
    pub fn data(&self, options: &Options) -> Value {
        let sum = self.sum();
        let state = [
            ("recording", Value::from(self.recording())),
            ("kept", self.kept.is_some().into()),
            ("ready", (self.whole > 1000. && sum.frames >= 30).into()),
        ];
        if !state[2].1.truthy() {
            return Value::map(state);
        }
        let fps = |ms: f32| format!("{:.0} FPS", 1000. / ms.max(0.001));
        let low = |part| {
            self.low(part)
                .map_or(String::new(), |f| format!("{f:.0} FPS"))
        };
        let said = match self.stale {
            true => Advice {
                title: "Your settings changed",
                note: "Play for a few seconds to see the difference. These numbers are from before.".into(),
                step: None,
            },
            false if self.loading() => Advice {
                title: "Terrain is still loading",
                note: "The game builds the world around you, which takes time in every frame. Play on for a moment.".into(),
                step: None,
            },
            false => advice(&sum, options),
        };
        let row = |(part, name): &(Part, &str)| {
            let i = *part as usize;
            let (cpu, card) = (sum.cpu[i], sum.card.map(|c| c[i]));
            (cpu >= 0.005 || card.is_some_and(|c| c >= 0.005)).then(|| {
                Value::map([
                    ("name", (*name).into()),
                    ("processor", millis(cpu).as_str().into()),
                    ("card", card.map_or("–".into(), millis).as_str().into()),
                ])
            })
        };
        let wait = sum.limit() + sum.wait();
        let waits = (wait >= 0.05).then(|| {
            Value::map([
                ("name", "Waiting".into()),
                ("processor", millis(wait).as_str().into()),
                ("card", "".into()),
            ])
        });
        let more = [
            ("fps", fps(sum.ms).as_str().into()),
            ("ms", millis(sum.ms).as_str().into()),
            ("low", low(0.01).as_str().into()),
            ("lowest", low(0.001).as_str().into()),
            ("bars", self.bars(10.)),
            ("title", said.title.into()),
            ("note", said.note.as_str().into()),
            ("lower", said.step.map_or("", |s| s.label).into()),
            ("rows", NAMES.iter().filter_map(row).chain(waits).collect()),
            ("counts", self.counts(options).as_str().into()),
            ("knows_card", sum.card.is_some().into()),
        ];
        Value::map(state.into_iter().chain(more))
    }
    /// What the F3 screen says about it.
    pub fn facts(&self) -> Vec<(&'static str, String)> {
        let mut all = Vec::new();
        if let Some(low) = self.low(0.01) {
            all.push(("fps_low", format!("{low:.0} FPS")));
        }
        if self.drawn.draws > 0 {
            let [drawn, hidden] = self.sections.map(grouped);
            all.push((
                "gfx_sections",
                format!("{drawn} sections, {hidden} hidden behind others"),
            ));
            all.push(("gfx_triangles", grouped(self.drawn.triangles)));
        }
        if let Some(own) = self.sum().own {
            all.push(("gfx_card", format!("{own:.1} ms")));
        }
        all
    }
    fn counts(&self, options: &Options) -> String {
        if self.drawn.draws == 0 {
            return String::new();
        }
        let triangles = match self.drawn.triangles {
            n if n >= 1_000_000 => format!("{:.1} million", n as f32 / 1e6),
            n => grouped(n),
        };
        let [drawn, hidden] = self.sections.map(grouped);
        let draws = grouped(self.drawn.draws);
        let mut text = format!("{draws} draws, {triangles} triangles. {drawn} sections drawn");
        if options.on("skip_hidden") && self.sections[1] > 0 {
            let _ = write!(text, ", {hidden} hidden behind others");
        }
        text + "."
    }
    /// What the panel over the game shows, a few times a second.
    pub fn panel(&mut self, now: f64, options: &Options) -> Value {
        if !options.on("speed_panel") {
            return Value::Null;
        }
        if now - self.panel.0 < 0.2 && self.panel.1.truthy() {
            return self.panel.1.clone();
        }
        let mut whole = 0.;
        let recent = self.frames.iter().rev().take_while(|f| {
            whole += f.ms;
            whole < 1000.
        });
        let recent: Vec<_> = recent.copied().collect();
        let sum = Sum::of(recent.iter(), &self.cards);
        if recent.is_empty() {
            return Value::Null;
        }
        let card = |part: Part| sum.card.map_or("–".into(), |c| millis(c[part as usize]));
        let whole = sum.card_whole().map_or("–".into(), millis);
        let rows = [
            ("Processor", millis(sum.busy())),
            ("Graphics card", whole),
            ("Shadows", card(Part::Shadows)),
        ];
        let kept = if options.shaders() { 3 } else { 2 };
        let rows = rows[..kept].iter().map(|(name, time)| {
            Value::map([("name", (*name).into()), ("time", time.as_str().into())])
        });
        let lowered = if self.adapt.level > 0 {
            let wanted = options.num("adaptive_fps");
            format!("Quality is lowered right now, {wanted:.0} FPS wanted")
        } else {
            String::new()
        };
        let shown = Value::map([
            ("fps", format!("{:.0}", 1000. / sum.ms).as_str().into()),
            ("ms", millis(sum.ms).as_str().into()),
            ("bars", self.bars(5.)),
            ("rows", rows.collect()),
            ("lowered", lowered.as_str().into()),
            ("recording", self.recording().into()),
        ]);
        self.panel = (now, shown.clone());
        shown
    }

    /// Record the next minute, or stop.
    pub fn record(&mut self, about: String) {
        self.record = match self.record {
            Some(_) => None,
            None => Some(Record {
                about,
                ..Default::default()
            }),
        };
    }
    /// Write the last recording to a new file in this folder.
    pub fn save(&self, folder: &Path, name: &str) -> Result<PathBuf, String> {
        let kept = self.kept.as_ref().ok_or("Nothing was recorded yet.")?;
        let error = |e: std::io::Error| format!("Could not save the recording. {e}");
        fs::create_dir_all(folder).map_err(error)?;
        let place = |n: u32| match n {
            1 => folder.join(format!("{name}.csv")),
            n => folder.join(format!("{name} {n}.csv")),
        };
        let path = (1..).map(place).find(|p| !p.exists());
        let path = path.ok_or("Could not find a name for the recording.")?;
        fs::write(&path, kept.text()).map_err(error)?;
        Ok(path)
    }
}

const NAMES: [(Part, &str); 7] = [
    (Part::Terrain, "Terrain"),
    (Part::Shadows, "Shadows"),
    (Part::Creatures, "Creatures"),
    (Part::Light, "Light and effects"),
    (Part::Water, "Water and glass"),
    (Part::Hud, "HUD and menus"),
    (Part::Game, "The game itself"),
];
fn millis(ms: f32) -> String {
    format!("{ms:.*} ms", if ms < 9.95 { 2 } else { 1 })
}
/// 12345 as 12,345.
fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// One minute of frames.
#[derive(Default)]
struct Record {
    about: String,
    length: f64,
    /// When each frame ended, its number and its times.
    frames: Vec<(f64, u64, One)>,
    cards: Vec<(u64, Times)>,
}
impl Record {
    /// A table for a spreadsheet, after one line that says what it is about.
    fn text(&self) -> String {
        let mut out = format!("{}\nSeconds,Frame ms", self.about.replace(['\n', ','], " "));
        for who in ["processor", "graphics card"] {
            for (_, name) in NAMES {
                let _ = write!(out, ",{name} on the {who} ms");
            }
            if who == "processor" {
                out += ",Waiting for the limit ms,Waiting for the card or display ms";
            }
        }
        out.push('\n');
        let mut cards = self.cards.clone();
        cards.sort_by_key(|c| c.0);
        for (at, frame, one) in &self.frames {
            let _ = write!(out, "{at:.4},{:.3}", one.ms);
            for (part, _) in NAMES {
                let _ = write!(out, ",{:.3}", one.cpu[part as usize]);
            }
            for part in [Part::Limit, Part::Card] {
                let _ = write!(out, ",{:.3}", one.cpu[part as usize]);
            }
            // The card isn't asked about every frame.
            let card = cards.binary_search_by_key(frame, |c| c.0);
            for (part, _) in NAMES {
                match card {
                    Ok(i) => _ = write!(out, ",{:.3}", cards[i].1[part as usize]),
                    Err(_) => out.push(','),
                }
            }
            out.push('\n');
        }
        out
    }
}

pub type Values = std::collections::BTreeMap<String, serde_json::Value>;

/// One setting, one step lower.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub label: &'static str,
    /// Why it helps.
    pub said: &'static str,
    /// What to say once it is done.
    pub done: &'static str,
    pub id: &'static str,
    pub to: serde_json::Value,
}
pub struct Advice {
    title: &'static str,
    note: String,
    pub step: Option<Step>,
}

/// What holds the frame rate back, and what would help the most.
pub fn advice(sum: &Sum, options: &Options) -> Advice {
    // Less than this is always there.
    let much = sum.ms * 0.08;
    let whole = sum.card_whole();
    let worked = sum.busy().max(whole.unwrap_or(sum.busy())).max(0.01);
    // Quick frames wait for the limit even when slow ones miss it. It only holds
    // the game back if the game really gets there.
    let most = options.num("max_fps");
    if sum.limit() > much && 1000. / sum.ms > most * 0.94 {
        return Advice {
            title: "The frame rate limit holds it back",
            note: format!(
                "This computer has time for about {:.0} FPS here. The limit is in Display.",
                1000. / worked
            ),
            step: None,
        };
    }
    if options.on("vsync") && sum.wait() > much && whole.is_none_or(|w| w < sum.ms * 0.85) {
        return Advice {
            title: "Your display is the limit",
            note: "Every picture waits for its turn. For the least mouse delay, stop matching the display's refresh rate in Display.".into(),
            step: None,
        };
    }
    let by_card = sum.by_card();
    let times = if by_card { sum.card } else { Some(sum.cpu) };
    let title = if by_card {
        "Your graphics card is the limit"
    } else {
        "Your processor is the limit"
    };
    let Some(times) = times else {
        return Advice {
            title,
            note: "This driver doesn't say how long each part takes.".into(),
            step: lower(Part::Shadows, options).or_else(|| lower(Part::Light, options)),
        };
    };
    let mut parts = NAMES;
    parts.sort_by(|a, b| times[b.0 as usize].total_cmp(&times[a.0 as usize]));
    let (part, name) = parts[0];
    let first = format!(
        "{name} {} the most time, {} of {}.",
        if matches!(
            name,
            "Shadows" | "Creatures" | "HUD and menus" | "Light and effects"
        ) {
            "take"
        } else {
            "takes"
        },
        millis(times[part as usize]),
        millis(sum.ms)
    );
    // The largest one that can be lowered, if it is worth it.
    let worth = |p: &&(Part, &str)| times[p.0 as usize] > sum.ms * 0.1;
    let mut found = parts.iter().filter(worth);
    let step = found.find_map(|p| lower(p.0, options));
    let Some(step) = step else {
        return Advice {
            title,
            note: first,
            step: None,
        };
    };
    Advice {
        title,
        note: format!("{first} {}", step.said),
        step: Some(step),
    }
}

/// The next lower value of a choice, by its place in this list.
fn below(values: &Values, id: &str, all: &[&'static str]) -> Option<serde_json::Value> {
    let now = values.get(id)?.as_str()?;
    let at = all.iter().position(|v| *v == now)?;
    Some(all[at.checked_sub(1)?].into())
}
const DETAIL: [&str; 4] = ["1024", "2048", "4096", "8192"];
const BOUNCE: [&str; 5] = ["Off", "Low", "Medium", "High", "Ultra"];
fn number(values: &Values, id: &str) -> f64 {
    values.get(id).and_then(|v| v.as_f64()).unwrap_or(0.)
}
fn is(values: &Values, id: &str, wanted: &str) -> bool {
    values.get(id).and_then(|v| v.as_str()) == Some(wanted)
}

/// One step that makes a part cheaper.
pub fn lower(part: Part, options: &Options) -> Option<Step> {
    let look = options.plain_look();
    let step = |label, said, done, id, to| {
        Some(Step {
            label,
            said,
            done,
            id,
            to,
        })
    };
    let far = || {
        let view = f64::from(options.num("view"));
        (view > 6.).then(|| Step {
            label: "Lower render distance",
            said: "Fewer chunks take less time.",
            done: "The world shows 2 chunks less far.",
            id: "view",
            to: (view - 2.).into(),
        })
    };
    let on = |id: &str| look.get(id) == Some(&true.into());
    match part {
        Part::Terrain | Part::Game | Part::Creatures => far(),
        _ if !options.shaders() => None,
        Part::Shadows if on("shadows") => {
            let (label, said) = ("Lower shadows", "Coarser ones are faster.");
            let done = "Shadows are one step lower.";
            if let Some(to) = below(look, "shadow_detail", &DETAIL) {
                step(label, said, done, "shadow_detail", to)
            } else if number(look, "shadow_range") > 32. {
                let to = number(look, "shadow_range") - 16.;
                step(label, said, done, "shadow_range", to.into())
            } else {
                let done = "Shadows are off.";
                step(
                    "Turn off shadows",
                    "Without them there is more time for the rest.",
                    done,
                    "shadows",
                    false.into(),
                )
            }
        }
        Part::Light => {
            if let Some(to) = below(look, "bounce", &BOUNCE) {
                let (label, said) = ("Lower bounce light", "Less bounce light is faster.");
                step(label, said, "Bounce light is one step lower.", "bounce", to)
            } else if is(look, "reflections", "Everything") {
                let (label, said) = ("Lower reflections", "Reflections only in water are faster.");
                step(
                    label,
                    said,
                    "Only water reflects now.",
                    "reflections",
                    "Water".into(),
                )
            } else if is(look, "clouds", "Volumetric") {
                let done = "Clouds are flat now.";
                step(
                    "Use flat clouds",
                    "Flat clouds are faster.",
                    done,
                    "clouds",
                    "Flat".into(),
                )
            } else if number(look, "shafts") > 0. {
                let (label, said) = (
                    "Turn off light shafts",
                    "Without light shafts it is faster.",
                );
                step(label, said, "Light shafts are off.", "shafts", 0.0.into())
            } else if number(look, "scale") > 0.6 {
                let to = ((number(look, "scale") - 0.1) * 20.).round() / 20.;
                let (label, said) = (
                    "Lower the resolution",
                    "A slightly lower resolution is faster.",
                );
                step(label, said, "The resolution is lower.", "scale", to.into())
            } else {
                None
            }
        }
        Part::Water if is(look, "water", "Realistic") => step(
            "Use simple water",
            "Simple water is faster.",
            "Water is simple now.",
            "water",
            "Simple".into(),
        ),
        _ => None,
    }
}

/// What adaptive quality may change, from the least to the most. Each entry holds
/// everything up to it. `rays` stays out, since changing it takes a moment.
pub fn ladder(look: &Values, may: &str) -> Vec<Values> {
    let mut now = look.clone();
    let mut all: Vec<Values> = Vec::new();
    let mut lowered = Values::new();
    let mut rung = |now: &mut Values, new: Vec<(&str, Option<serde_json::Value>)>| {
        let mut any = false;
        for (id, to) in new {
            if let Some(to) = to.filter(|to| now.get(id) != Some(to)) {
                now.insert(id.into(), to.clone());
                lowered.insert(id.into(), to);
                any = true;
            }
        }
        if any {
            all.push(lowered.clone());
        }
    };
    let least = |now: &Values, id: &str, to: f64| (number(now, id) > to).then(|| to.into());
    // Only what makes the same picture coarser. Turning off reflections, clouds
    // or light in the air would make it another look while playing.
    let effects = may != "Shadows only";
    let bounce = |now: &Values| {
        let to = below(now, "bounce", &BOUNCE).filter(|v| *v != "Off");
        ("bounce", to.filter(|_| effects))
    };
    let shadows = look.get("shadows") == Some(&true.into());
    for _ in 0..3 {
        let new = vec![bounce(&now)];
        rung(&mut now, new);
        if shadows && !is(&now, "shadow_detail", "2048") {
            let to = below(&now, "shadow_detail", &DETAIL);
            rung(&mut now, vec![("shadow_detail", to)]);
        }
    }
    if shadows {
        let to = below(&now, "shadow_detail", &DETAIL);
        rung(&mut now, vec![("shadow_detail", to)]);
        let to = least(&now, "shadow_range", 48.);
        rung(&mut now, vec![("shadow_range", to)]);
    }
    if may == "Resolution too" {
        let whole = number(look, "scale");
        for part in [0.85, 0.7, 0.6] {
            let to = ((whole * part * 20.).round() / 20.).max(0.25);
            let to = least(&now, "scale", to);
            rung(&mut now, vec![("scale", to)]);
        }
    }
    all
}

struct Aim {
    ms: f32,
    vsync: bool,
    rungs: usize,
}
/// How far quality is lowered right now.
#[derive(Clone, Debug)]
pub struct Adapt {
    pub level: usize,
    /// When it last changed, and when it last went up.
    since: f64,
    raised: Option<f64>,
    /// Seconds to wait before trying more again. Grows when that was too much.
    patience: f64,
}
impl Default for Adapt {
    fn default() -> Self {
        Self {
            level: 0,
            since: 0.,
            raised: None,
            patience: PATIENCE,
        }
    }
}
const PATIENCE: f64 = 4.;
impl Adapt {
    /// Answers whether the level changed.
    fn step(&mut self, now: f64, sum: &Sum, aim: &Aim) -> bool {
        let before = self.level;
        self.level = self.level.min(aim.rungs);
        let slow = sum.ms > aim.ms * 1.04;
        // Only the card's work gets less. When the processor or a limit holds the
        // game back, lower quality wouldn't help.
        let full = match sum.own {
            Some(own) => own > aim.ms * 0.7 && (own > sum.ms * 0.8 || sum.by_card() && !aim.vsync),
            None => sum.by_card() && !aim.vsync && sum.limit() < sum.ms * 0.05,
        };
        let waited = now - self.since;
        if slow && full {
            if self.level < aim.rungs {
                // It was too early to go up.
                if self.raised.take().is_some_and(|r| now - r < 8.) {
                    self.patience = (self.patience * 2.).min(120.);
                }
                self.level += 1;
            }
        } else if self.level > 0 {
            let room = sum.own.is_some_and(|w| w < aim.ms * 0.6);
            // A card with little to do slows down, so its times can look worse
            // than they are. Then only trying helps.
            if waited > self.patience && (room || (!slow && waited > self.patience * 5.)) {
                self.level -= 1;
                self.raised = Some(now);
            }
        }
        if self.raised.is_some_and(|r| now - r > 60.) {
            (self.raised, self.patience) = (None, PATIENCE);
        }
        if self.level != before {
            self.since = now;
        }
        self.level != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(change: impl FnOnce(&mut Options)) -> Options {
        let dir = tempfile::tempdir().unwrap();
        let mut o = Options::open(&dir.path().join("o.json"), 70.).unwrap().0;
        o.preset("enhanced2");
        if o.on("vsync") {
            o.press("vsync");
        }
        change(&mut o);
        o
    }
    fn times(all: &[(Part, f32)]) -> Times {
        let mut t = [0.; PARTS];
        all.iter().for_each(|(p, ms)| t[*p as usize] = *ms);
        t
    }
    /// Play so many frames of this length.
    fn play(s: &mut Speed, at: &mut f64, frames: usize, ms: f32, cpu: Times, card: Option<Times>) {
        for i in 0..frames {
            *at += f64::from(ms) / 1000.;
            let number = (*at * 1e5) as u64;
            s.plays();
            s.over(*at, number, cpu);
            if let Some(card) = card.filter(|_| i % 4 == 0) {
                s.card(number, From::Game, [0.; PARTS]);
                s.card(number, From::Kestrel, card);
            }
        }
    }

    #[test]
    fn only_frames_of_the_game_count() {
        let (mut s, o) = (Speed::default(), options(|_| ()));
        assert!(!s.data(&o).field("ready").truthy());
        let mut at = 0.;
        play(&mut s, &mut at, 1000, 4., [0.; PARTS], None);
        // A menu was open for a while.
        for _ in 0..50 {
            at += 0.03;
            s.over(at, 7, [0.; PARTS]);
            s.card(7, From::Game, [9.; PARTS]);
            s.card(7, From::Kestrel, [9.; PARTS]);
        }
        assert!(s.cards.is_empty(), "The menu's own frames don't count");
        play(&mut s, &mut at, 10, 20., [0.; PARTS], None);
        assert_eq!(s.frames.len(), 1008);
        let data = s.data(&o);
        assert_eq!(&*data.field("fps").text(), "241 FPS");
        // The slowest 1% are 11 frames, 9 of them slow.
        assert_eq!(&*data.field("low").text(), "59 FPS");
        assert_eq!(&*data.field("lowest").text(), "50 FPS");
        assert_eq!(data.field("bars").list().len(), BARS);
        assert!(data.field("bars").list()[BARS - 1].field("slow").truthy());
        // Only the last seconds stay.
        play(&mut s, &mut at, 3000, 10., [0.; PARTS], None);
        assert!(
            (1990..=2000).contains(&s.frames.len()),
            "{}",
            s.frames.len()
        );
        s.forget();
        assert!(!s.data(&o).field("ready").truthy());
    }

    #[test]
    fn loading_a_world_says_nothing_about_the_computer() {
        let (mut s, o) = (Speed::default(), options(|_| ()));
        let (mut at, cpu) = (0., times(&[(Part::Terrain, 11.)]));
        let light = times(&[(Part::Light, 3.)]);
        for _ in 0..300 {
            s.builds();
            play(&mut s, &mut at, 1, 12., cpu, None);
        }
        play(&mut s, &mut at, 5, 12., cpu, Some(light));
        let title = |s: &Speed| s.data(&o).field("title").text().to_string();
        assert_eq!(title(&s), "Terrain is still loading");
        assert!(s.step(&o).is_none() && s.fits(60, &o).is_none() && s.busy(60).is_none());
        play(&mut s, &mut at, 400, 12., cpu, Some(light));
        assert_eq!(title(&s), "Your processor is the limit");
        assert!(s.step(&o).is_some() && s.fits(60, &o) == Some(true));
        assert_eq!((s.fits(400, &o), s.busy(50)), (Some(false), Some(0.6)));
    }

    #[test]
    fn it_says_what_holds_the_game_back() {
        let said = |o: &Options, ms, cpu: &[(Part, f32)], card: Option<&[(Part, f32)]>| {
            let sum = Sum {
                frames: 100,
                ms,
                cpu: times(cpu),
                card: card.map(times),
                own: card.map(|c| c.iter().map(|p| p.1).sum()),
            };
            let a = advice(&sum, o);
            (a.title, a.note, a.step)
        };
        let o = options(|_| ());
        let card = [(Part::Shadows, 3.), (Part::Light, 1.), (Part::Hud, 0.2)];
        let (title, note, step) =
            said(&o, 4.5, &[(Part::Game, 2.), (Part::Card, 2.5)], Some(&card));
        assert_eq!(title, "Your graphics card is the limit");
        assert_eq!(
            note,
            "Shadows take the most time, 3.00 ms of 4.50 ms. Coarser ones are faster."
        );
        let step = step.unwrap();
        assert_eq!((step.id, step.to), ("shadow_detail", "1024".into()));
        let busy = [(Part::Game, 4.), (Part::Terrain, 0.3)];
        let (title, note, step) = said(&o, 4.5, &busy, Some(&[(Part::Light, 1.)]));
        assert_eq!(title, "Your processor is the limit");
        assert!(
            note.starts_with("The game itself takes the most time"),
            "{note}"
        );
        assert_eq!(step.unwrap().id, "view");
        let (title, note, step) = said(&o, 8., &[(Part::Limit, 6.), (Part::Game, 2.)], Some(&card));
        assert_eq!(title, "The frame rate limit holds it back");
        assert!(note.contains("about 238 FPS") && step.is_none(), "{note}");
        let v = options(|o| o.press("vsync"));
        let (title, ..) = said(&v, 16.6, &[(Part::Card, 12.)], Some(&card));
        assert_eq!(title, "Your display is the limit");
        // Without the card's answers.
        let (title, note, step) = said(&o, 4.5, &[(Part::Card, 2.5)], None);
        assert_eq!(title, "Your graphics card is the limit");
        assert!(note.contains("doesn't say") && step.is_some());
        // The original look has no shadows of Kestrel's to lower.
        let plain = options(|o| o.preset("fancy"));
        assert!(lower(Part::Shadows, &plain).is_none() && lower(Part::Light, &plain).is_none());
    }

    #[test]
    fn lowering_a_part_ends() {
        let mut o = options(|o| o.preset("photoreal4"));
        for part in [Part::Shadows, Part::Light, Part::Terrain] {
            let mut steps = 0;
            while let Some(step) = lower(part, &o) {
                let before = (o.look().clone(), o.num("view"));
                assert!(o.set(step.id, step.to.clone()), "{step:?}");
                assert_ne!(before, (o.look().clone(), o.num("view")), "{step:?}");
                steps += 1;
                assert!(steps < 20, "{step:?}");
            }
            assert!(steps > 0);
        }
    }

    #[test]
    fn the_ladder_only_goes_down() {
        let o = options(|o| o.preset("photoreal4"));
        let few = ladder(o.look(), "Shadows only");
        let some = ladder(o.look(), "Effects");
        let all = ladder(o.look(), "Resolution too");
        assert!(few.len() < some.len() && some.len() < all.len());
        let shadows = |v: &Values| v.keys().all(|k| k.starts_with("shadow_"));
        assert!(few.iter().all(shadows) && !some.iter().all(shadows));
        assert!(all.iter().all(|v| !v.contains_key("rays")));
        assert!(
            all.windows(2)
                .all(|w| w[0] != w[1] && w[0].len() <= w[1].len())
        );
        assert_eq!(all.last().unwrap()["scale"], 0.6);
        // The look stays the same one.
        let kept = ["reflections", "clouds", "shafts"];
        assert!(all.iter().all(|v| kept.iter().all(|k| !v.contains_key(*k))));
        assert!(all.iter().all(|v| v.get("bounce") != Some(&"Off".into())));
        // What is already as low as it gets isn't a step.
        let low = options(|o| o.preset("enhanced1"));
        assert!(ladder(low.look(), "Effects").is_empty());
    }

    #[test]
    fn quality_follows_the_card_and_comes_back() {
        let mut o = options(|o| {
            o.preset("photoreal4");
            o.press("adaptive");
            o.set("adaptive_fps", 200.into());
        });
        let (mut s, mut at) = (Speed::default(), 10.);
        let heavy = times(&[(Part::Shadows, 5.), (Part::Light, 3.)]);
        let cpu = times(&[(Part::Game, 2.), (Part::Card, 6.)]);
        let mut levels = Vec::new();
        for _ in 0..3 {
            play(&mut s, &mut at, 100, 8., cpu, Some(heavy));
            if let Some(new) = s.adapt(at, &o) {
                o.ease(new);
            }
            levels.push(s.adapt.level);
        }
        assert_eq!(levels, [1, 2, 3]);
        // The settings stay as the player chose them.
        assert_eq!(o.plain_look()["bounce"], "Ultra");
        assert_eq!(o.look()["bounce"], "Medium");
        assert!(s.panel(at, &o) == Value::Null);
        o.press("speed_panel");
        let said = s.panel(at, &o);
        assert_eq!(
            &*said.field("lowered").text(),
            "Quality is lowered right now, 200 FPS wanted"
        );
        // With time left it comes back, one step after another.
        let light = times(&[(Part::Shadows, 1.), (Part::Light, 1.)]);
        let calm = times(&[(Part::Game, 2.), (Part::Limit, 3.)]);
        for _ in 0..40 {
            play(&mut s, &mut at, 200, 5., calm, Some(light));
            if let Some(new) = s.adapt(at, &o) {
                o.ease(new);
            }
        }
        assert_eq!((s.adapt.level, o.look()), (0, o.plain_look()));
        // A slow processor or a slow display is no reason to lower anything.
        for cpu in [times(&[(Part::Game, 16.)]), times(&[(Part::Card, 14.)])] {
            play(&mut s, &mut at, 100, 16., cpu, Some(light));
            assert!(s.adapt(at, &o).is_none());
        }
        // Turned off, everything is as it was.
        play(&mut s, &mut at, 100, 8., cpu, Some(heavy));
        o.ease(s.adapt(at, &o).unwrap());
        o.press("adaptive");
        assert_eq!(s.adapt(at, &o), Some(Values::new()));
        assert_eq!(s.adapt(at, &o), None);
    }

    #[test]
    fn going_up_too_early_takes_longer_the_next_time() {
        let aim = Aim {
            ms: 5.,
            vsync: false,
            rungs: 5,
        };
        let sum = |card: f32, ms: f32| Sum {
            frames: 100,
            ms,
            cpu: times(&[(Part::Card, ms - 2.), (Part::Game, 2.)]),
            card: Some(times(&[(Part::Light, card)])),
            own: Some(card),
        };
        let (mut a, mut now, mut changes) = (Adapt::default(), 100., 0);
        for _ in 0..600 {
            now += 1.;
            // One level is enough, and without it the card is too slow.
            let now_sum = if a.level > 0 {
                sum(3., 5.)
            } else {
                sum(7., 7.)
            };
            changes += u32::from(a.step(now, &now_sum, &aim));
        }
        assert!(
            (4..=30).contains(&changes),
            "{changes} changes in 10 minutes"
        );
    }

    #[test]
    fn a_minute_is_recorded_and_saved() {
        let (mut s, mut at) = (Speed::default(), 0.);
        let dir = tempfile::tempdir().unwrap();
        assert!(s.save(dir.path(), "a").is_err());
        s.record("Balanced, 1920 x 1080".into());
        let card = times(&[(Part::Light, 1.5)]);
        play(
            &mut s,
            &mut at,
            3100,
            10.,
            times(&[(Part::Game, 2.)]),
            Some(card),
        );
        assert!(s.recording());
        play(
            &mut s,
            &mut at,
            3100,
            10.,
            times(&[(Part::Game, 2.)]),
            Some(card),
        );
        assert!(!s.recording());
        let one = s.save(&dir.path().join("new"), "a").unwrap();
        let two = s.save(&dir.path().join("new"), "a").unwrap();
        assert_ne!(one, two);
        let text = fs::read_to_string(one).unwrap();
        let rows: Vec<Vec<&str>> = text
            .lines()
            .skip(1)
            .map(|l| l.split(',').collect())
            .collect();
        assert!((6000..6010).contains(&rows.len()), "{}", rows.len());
        assert!(
            text.starts_with("Balanced  1920 x 1080\nSeconds,Frame ms,Terrain on the processor ms")
        );
        assert!(rows.iter().all(|r| r.len() == rows[0].len()));
        assert!(rows.iter().any(|r| r.contains(&"1.500")));
        // Asking again before it began calls it off.
        s.record(String::new());
        s.record(String::new());
        assert!(!s.recording());
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(
            [0, 999, 1000, 1_234_567].map(grouped),
            ["0", "999", "1,000", "1,234,567"]
        );
        assert_eq!(
            [0.004, 9.94, 12.34].map(millis),
            ["0.00 ms", "9.94 ms", "12.3 ms"]
        );
    }
}
