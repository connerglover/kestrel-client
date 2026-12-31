//! Launch control: the steps of a start, what the game writes, and a way to stop it.
use crate::{desk::Stop, why::clean};
use kestrel_interface::{Value, clock::local};
use std::{
    collections::VecDeque,
    fs::File,
    io::Read,
    path::Path,
    process::{Child, Command},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

/// How many lines stay in memory, and how many of them show at once.
const KEPT: usize = 5000;
const SHOWN: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Sparrow,
    Warning,
    Error,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    time: String,
    kind: Kind,
    text: String,
}
impl Line {
    fn new(kind: Kind, text: String) -> Self {
        let t = local();
        Self {
            time: format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second),
            kind,
            text,
        }
    }
}

/// Makes lines to read out of what the game writes, which is XML for most of it.
#[derive(Default)]
pub struct Reader {
    rest: Vec<u8>,
    kind: Option<Kind>,
    secrets: Vec<String>,
}
impl Reader {
    /// `secrets` are what nobody should see, such as the session.
    pub fn new(secrets: Vec<String>) -> Self {
        Self {
            secrets,
            ..Self::default()
        }
    }
    fn read(&mut self, bytes: &[u8]) -> Vec<Line> {
        self.rest.extend_from_slice(bytes);
        let Some(end) = self.rest.iter().rposition(|b| *b == b'\n') else {
            return Vec::new();
        };
        let whole: Vec<u8> = self.rest.drain(..=end).collect();
        let whole = String::from_utf8_lossy(&whole);
        whole.lines().filter_map(|l| self.line(l)).collect()
    }
    fn line(&mut self, line: &str) -> Option<Line> {
        let bare = line.trim();
        if bare.starts_with("<log4j:Event ") {
            let level = bare.split("level=\"").nth(1).unwrap_or_default();
            self.kind = Some(match level.split('"').next() {
                Some("ERROR" | "FATAL") => Kind::Error,
                Some("WARN") => Kind::Warning,
                _ => Kind::Plain,
            });
            return None;
        }
        if bare == "</log4j:Event>" {
            self.kind = None;
            return None;
        }
        let mut text = line.trim_end();
        for tag in ["Message", "Throwable"] {
            let (open, close) = (
                format!("<log4j:{tag}><![CDATA["),
                format!("]]></log4j:{tag}>"),
            );
            text = text.trim_start().strip_prefix(&*open).unwrap_or(text);
            text = text.strip_suffix(&*close).unwrap_or(text);
        }
        let mut kind = self.kind.unwrap_or_else(|| {
            let trace = ["at ", "Caused by: ", "Exception in "];
            let bad = trace.iter().any(|t| text.trim_start().starts_with(t))
                || text.split(':').next().is_some_and(|name| {
                    let named = name.ends_with("Exception") || name.ends_with("Error");
                    named && name.contains('.') && !name.contains(' ')
                });
            if bad { Kind::Error } else { Kind::Plain }
        });
        if let Some(own) = text.strip_prefix("[Sparrow] ") {
            (kind, text) = (Kind::Sparrow, own);
        }
        // Twitch closed this long ago, so it fails for everyone.
        if text.contains("twitch") {
            kind = Kind::Plain;
        }
        if text.trim().is_empty() {
            return None;
        }
        let secrets: Vec<&str> = self.secrets.iter().map(|s| &**s).collect();
        let text = clean(text, &secrets).trim_end().replace('\t', "    ");
        Some(Line::new(kind, text))
    }
}

/// Follow a game until it closes, and end it when `stop` is set. Returns its code.
pub fn watch(
    mut child: Child,
    log: &Path,
    mut reader: Reader,
    stop: &Stop,
    mut tell: impl FnMut(Vec<Line>),
) -> Option<i32> {
    let mut file = File::open(log).ok();
    let mut buffer = vec![0; 256 * 1024];
    let mut stopped = false;
    loop {
        let over = child.try_wait();
        let mut ready = false;
        while let Some(n) = file.as_mut().and_then(|f| f.read(&mut buffer).ok())
            && n > 0
        {
            let lines = reader.read(&buffer[..n]);
            ready = true;
            if !lines.is_empty() {
                tell(lines);
            }
        }
        match over {
            Ok(None) => {}
            Ok(Some(status)) => {
                // The last line may lack its end.
                let last = reader.read(b"\n");
                if !last.is_empty() {
                    tell(last);
                }
                return status.code();
            }
            Err(_) => return None,
        }
        if !stopped && stop.0.load(Ordering::Relaxed) {
            stopped = true;
            end(&mut child);
        }
        std::thread::sleep(Duration::from_millis(if ready { 50 } else { 150 }));
    }
}
/// End a process and what it started, since a game can run inside another program.
fn end(child: &mut Child) {
    let id = child.id();
    #[cfg(windows)]
    let mut all = {
        use std::os::windows::process::CommandExt;
        let mut all = Command::new("taskkill");
        all.args(["/F", "/T", "/PID", &id.to_string()]);
        all.creation_flags(0x0800_0000);
        all
    };
    #[cfg(unix)]
    let mut all = {
        // Games start in a group of their own, see `launch::begin`.
        let mut all = Command::new("kill");
        all.args(["-KILL", "--", &format!("-{id}")]);
        all
    };
    let _ = all.output();
    let _ = child.kill();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    Open,
    /// The player ended it before it was open, or after.
    Stopped,
    Forced,
    Crashed,
}

/// What the page of a start shows.
pub struct Control {
    pub state: State,
    profile: String,
    /// Empty for builds that Sparrow knows nothing about.
    steps: Vec<String>,
    /// How long each finished step took, in seconds.
    took: Vec<f64>,
    since: Instant,
    lines: VecDeque<Line>,
    find: String,
    show: String,
    pub stop: Stop,
    pub log: std::path::PathBuf,
}
/// The step that what the game wrote belongs to, after which others follow.
const MARKS: [(usize, &str); 4] = [
    (4, "Reloading ResourceManager"),
    (5, "textures-atlas"),
    (6, "Ready."),
    // Its own half didn't load, and Minecraft goes on without it.
    (6, "Sparrow is off."),
];

impl Control {
    pub fn new(profile: &str, log: std::path::PathBuf, plugins: Option<usize>) -> Self {
        let steps = plugins.map(|n| {
            vec![
                "Check your sign-in".into(),
                "Check Minecraft's files".into(),
                "Start Java".into(),
                "Open the game window".into(),
                "Load resource packs and sounds".into(),
                match n {
                    0 => "Load Sparrow without plugins".into(),
                    1 => "Load Sparrow and 1 plugin".into(),
                    n => format!("Load Sparrow and {n} plugins"),
                },
            ]
        });
        Self {
            state: State::Starting,
            profile: profile.into(),
            steps: steps.unwrap_or_default(),
            took: Vec::new(),
            since: Instant::now(),
            lines: VecDeque::new(),
            find: String::new(),
            show: "all".into(),
            stop: Stop::default(),
            log,
        }
    }
    pub fn note(&mut self, text: impl Into<String>) {
        self.add(Line::new(Kind::Sparrow, text.into()));
    }
    /// Everything before this step is done.
    pub fn reach(&mut self, step: usize) {
        if self.steps.is_empty() && step < 2 {
            return;
        }
        while self.took.len() < step.min(self.steps.len()) {
            self.took.push(self.since.elapsed().as_secs_f64());
            self.since = Instant::now();
        }
        if self.state == State::Starting && self.took.len() == self.steps.len() {
            self.state = State::Open;
        }
    }
    /// The game's process is there. `command` has no sign-in in it.
    pub fn started(&mut self, command: &str, memory: &str) {
        if let Some(step) = self.steps.get_mut(2)
            && let Some(amount) = gigabytes(memory)
        {
            *step = format!("Start Java with {amount} GB");
        }
        self.note(command);
        self.reach(2);
    }
    /// The game wrote something. Returns whether that shows it is open now.
    pub fn wrote(&mut self, lines: Vec<Line>) -> bool {
        let before = self.state;
        for line in lines {
            if !self.steps.is_empty() {
                self.reach(3);
            }
            let mark = |m: &&(usize, &str)| match m.0 {
                6 => line.kind == Kind::Sparrow && line.text.starts_with(m.1),
                _ => line.text.contains(m.1),
            };
            // Resource packs load again whenever the player changes them.
            if let Some((step, _)) = MARKS.iter().find(mark) {
                self.reach(*step);
            }
            self.add(line);
        }
        before == State::Starting && self.state == State::Open
    }
    fn add(&mut self, line: Line) {
        if self.lines.len() == KEPT {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
    pub fn find(&mut self, text: &str) {
        self.find = text.to_lowercase();
    }
    pub fn show(&mut self, what: &str) {
        self.show = what.into();
    }
    fn chosen(&self) -> impl DoubleEndedIterator<Item = &Line> {
        self.lines.iter().filter(|l| {
            let kind = match &*self.show {
                "warnings" => matches!(l.kind, Kind::Warning | Kind::Error),
                "errors" => l.kind == Kind::Error,
                _ => true,
            };
            kind && (self.find.is_empty() || l.text.to_lowercase().contains(&self.find))
        })
    }
    /// The lines that show, for the clipboard.
    pub fn text(&self, secrets: &[&str]) -> String {
        let mut out = String::new();
        for l in self.chosen() {
            out += &format!("{} {}\n", l.time, l.text);
        }
        clean(&out, secrets)
    }
    pub fn data(&self) -> Value {
        let steps = self.steps.iter().enumerate().map(|(n, name)| {
            let (state, time) = match self.took.get(n) {
                Some(took) => ("done", format!("{took:.1} s")),
                None if n > self.took.len() => ("wait", String::new()),
                None if self.state == State::Starting => ("now", String::new()),
                None => ("bad", String::new()),
            };
            Value::map([
                ("name", name.as_str().into()),
                ("state", state.into()),
                ("time", time.as_str().into()),
            ])
        });
        let count = self.chosen().count();
        let lines = self.chosen().skip(count.saturating_sub(SHOWN)).map(|l| {
            let kind = match l.kind {
                Kind::Plain => "plain",
                Kind::Sparrow => "kestrel",
                Kind::Warning => "warning",
                Kind::Error => "error",
            };
            Value::map([
                ("time", l.time.as_str().into()),
                ("kind", kind.into()),
                ("text", l.text.as_str().into()),
            ])
        });
        let state = match self.state {
            State::Starting => "starting",
            State::Open => "open",
            State::Stopped => "stopped",
            State::Forced => "forced",
            State::Crashed => "crashed",
        };
        Value::map([
            ("on", true.into()),
            ("state", state.into()),
            ("opened", (self.took.len() == self.steps.len()).into()),
            ("profile", self.profile.as_str().into()),
            ("step", ((self.took.len() + 1) as f64).into()),
            (
                "seconds",
                self.took.iter().sum::<f64>().round().max(1.).into(),
            ),
            ("steps", steps.collect()),
            ("lines", lines.collect()),
            ("more", (count.saturating_sub(SHOWN) as f64).into()),
            ("find", self.find.as_str().into()),
            ("show", self.show.as_str().into()),
        ])
    }
}
/// `2560M` and `4G` as gigabytes.
fn gigabytes(memory: &str) -> Option<f64> {
    let (number, unit) = memory.split_at_checked(memory.len().checked_sub(1)?)?;
    let number: f64 = number.parse().ok()?;
    match unit {
        "M" | "m" => Some((number / 102.4).round() / 10.),
        "G" | "g" => Some(number),
        _ => None,
    }
}

#[test]
fn the_games_log_becomes_lines_without_secrets() {
    let mut r = Reader::new(vec!["topsecret".into()]);
    let text = "  <log4j:Event logger=\"a\" timestamp=\"1\" level=\"WARN\" thread=\"b\">\n    <log4j:Message><![CDATA[First\nsecond topsecret]]></log4j:Message>\n    <log4j:Throwable><![CDATA[java.io.IOException: gone\r\n\tat a.b(C.java:1)\r\n]]></log4j:Throwable>\n  </log4j:Event>\n[Sparrow] Ready.\njava.lang.OutOfMemoryError: Java heap space\nplain: words\n--accessToken eyJabc\nhal";
    // It arrives in pieces that end anywhere.
    let mut lines = Vec::new();
    for piece in text.as_bytes().chunks(7) {
        lines.extend(r.read(piece));
    }
    lines.extend(r.read(b"f\n"));
    let got: Vec<_> = lines.iter().map(|l| (l.kind, &*l.text)).collect();
    use Kind::*;
    assert_eq!(
        got,
        [
            (Warning, "First"),
            (Warning, "second [removed]"),
            (Warning, "java.io.IOException: gone"),
            (Warning, "    at a.b(C.java:1)"),
            (Sparrow, "Ready."),
            (Error, "java.lang.OutOfMemoryError: Java heap space"),
            (Plain, "plain: words"),
            (Plain, "--accessToken [removed]"),
            (Plain, "half"),
        ]
    );
}

#[test]
fn the_steps_follow_the_log_and_the_log_can_be_searched() {
    let mut c = Control::new("PvP", "log".into(), Some(13));
    let now = |c: &Control| c.data().field("step").num().unwrap();
    assert_eq!(now(&c), 1.);
    c.reach(1);
    c.started("java Main", "2560M");
    assert_eq!(now(&c), 3.);
    let name = c.data().field("steps").list()[2].field("name");
    assert_eq!(&*name.text(), "Start Java with 2.5 GB");
    let line = |kind, text: &str| Line::new(kind, text.into());
    // A player can write the last mark in the chat.
    assert!(!c.wrote(vec![line(Kind::Plain, "[CHAT] Ready.")]));
    assert_eq!(now(&c), 4.);
    c.wrote(vec![line(
        Kind::Plain,
        "Reloading ResourceManager: Default",
    )]);
    c.wrote(vec![
        line(Kind::Plain, "Created: 1024x512 textures-atlas"),
        line(Kind::Error, "Bad thing"),
        line(Kind::Warning, "Odd thing"),
    ]);
    assert_eq!(now(&c), 6.);
    assert!(c.wrote(vec![line(Kind::Sparrow, "Ready.")]));
    assert_eq!(c.state, State::Open);
    // Only once.
    assert!(!c.wrote(vec![line(Kind::Sparrow, "Ready.")]));

    let count = |c: &Control| c.data().field("lines").list().len();
    c.show("warnings");
    assert_eq!(count(&c), 2);
    c.show("errors");
    assert_eq!(count(&c), 1);
    assert!(c.text(&["thing"]).ends_with("Bad [removed]\n"));
    c.show("all");
    c.find("THING");
    assert_eq!(count(&c), 2);
    c.find("");
    c.wrote(vec![line(Kind::Plain, "x"); KEPT + 9]);
    assert_eq!((c.lines.len(), count(&c)), (KEPT, SHOWN));
}

#[cfg(unix)]
#[test]
fn a_frozen_game_ends_with_everything_it_started() {
    use std::os::unix::process::CommandExt;
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    let mut command = Command::new("sh");
    command.args(["-c", "echo here; sleep 60 & echo $!; wait"]);
    command.process_group(0).stdout(File::create(&log).unwrap());
    let child = command.spawn().unwrap();
    let stop = Stop::default();
    let mut all = Vec::new();
    let code = watch(child, &log, Reader::default(), &stop, |lines| {
        all.extend(lines);
        if all.len() == 2 {
            stop.0.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!((code, &*all[0].text), (None, "here"));
    let alive = || {
        let state = std::fs::read_to_string(format!("/proc/{}/stat", all[1].text));
        state.is_ok_and(|s| !s.contains(") Z"))
    };
    let since = Instant::now();
    while alive() {
        assert!(since.elapsed().as_secs() < 5, "What it started goes on");
        std::thread::sleep(Duration::from_millis(20));
    }
}
