//! What the player put into the pause menu and the main menu, and what those widgets show.
use crate::media::clock;
use kestrel_interface::Value;
use kestrel_plugins::{About, about, live::Game};

/// Kestrel's own: the id, the name and the sizes, its usual one first.
const OWN: &[(&str, &str, &[&str])] = &[
    ("media", "Media player", &["large", "wide"]),
    ("clock", "Clock", &["small", "wide"]),
    ("session", "This session", &["small", "wide"]),
    ("computer", "Computer", &["wide", "small"]),
    ("notes", "Notes for this world", &["wide", "large", "small"]),
    ("timer", "Timer", &["small"]),
    ("shots", "Latest screenshots", &["wide", "large"]),
    ("place", "Where you are", &["small", "wide"]),
    ("goal", "Next goal", &["wide", "small"]),
    ("pvp", "PvP today", &["wide", "small"]),
    ("quick", "Your favorite settings", &["large", "wide"]),
    ("saved", "Saved places", &["wide", "large"]),
];
/// These are about the open world, so the main menu doesn't offer them.
const WORLD: &[&str] = &["notes", "place", "goal", "saved"];
/// A plugin that has a widget, with its rows and whether it is on.
pub struct Extra<'a> {
    pub about: &'a About,
    pub on: bool,
    /// The widget is all it has, so they come and go together.
    pub only: bool,
    pub rows: Value,
}
pub type List = Vec<(String, String)>;

pub fn name<'a>(id: &str, extras: &'a [Extra]) -> &'a str {
    let own = OWN.iter().find(|o| o.0 == id).map(|o| o.1);
    let extra = || extras.iter().find(|e| e.about.id == id);
    own.or_else(|| Some(&*extra()?.about.name))
        .unwrap_or_default()
}

fn sizes<'a>(id: &str, extras: &'a [Extra]) -> Vec<&'a str> {
    if let Some(own) = OWN.iter().find(|o| o.0 == id) {
        return own.2.to_vec();
    }
    let extra = extras.iter().find(|e| e.about.id == id);
    let own = extra.map_or(&[][..], |e| &e.about.sizes);
    match own {
        [] => vec![about::SIZES[0]],
        all => all.iter().map(String::as_str).collect(),
    }
}
/// The widgets that show. A plugin that was turned on elsewhere comes last, and
/// one that is off leaves its place in the list for later.
fn shown(list: &List, extras: &[Extra]) -> List {
    let there =
        |id: &str| OWN.iter().any(|o| o.0 == id) || extras.iter().any(|e| e.on && e.about.id == id);
    let mut all: List = Vec::new();
    for (id, size) in list {
        let sizes = sizes(id, extras);
        let known = sizes.contains(&size.as_str());
        if there(id) && !all.iter().any(|w| w.0 == *id) {
            let size = if known { size.as_str() } else { sizes[0] };
            all.push((id.clone(), size.into()));
        }
    }
    for e in extras.iter().filter(|e| e.on && e.only) {
        if !all.iter().any(|w| w.0 == e.about.id) {
            let size = sizes(&e.about.id, extras)[0];
            all.push((e.about.id.clone(), size.into()));
        }
    }
    all
}
pub fn has(list: &List, id: &str) -> bool {
    list.iter().any(|w| w.0 == id)
}

/// Change the list the way the player asked. Answers with a plugin to turn on or off.
pub fn act(
    list: &mut List,
    action: &str,
    args: &[Value],
    extras: &[Extra],
) -> Option<(String, bool)> {
    let id = args.first().map(|a| a.text().to_string())?;
    let mut all = shown(list, extras);
    let at = all.iter().position(|w| w.0 == id);
    let extra = extras.iter().find(|e| e.about.id == id);
    let plugin = extra.is_some();
    let mut switch = None;
    match (action, at) {
        ("widget_add", None) if plugin || OWN.iter().any(|o| o.0 == id) => {
            let size = sizes(&id, extras)[0].to_string();
            all.push((id.clone(), size));
            switch = plugin.then(|| (id.clone(), true));
        }
        ("widget_remove", Some(at)) => {
            all.remove(at);
            switch = extra.is_some_and(|e| e.only).then(|| (id.clone(), false));
        }
        ("widget_size", Some(at)) => {
            let sizes = sizes(&id, extras);
            let now = sizes.iter().position(|s| *s == all[at].1).unwrap_or(0);
            all[at].1 = sizes[(now + 1) % sizes.len()].into();
        }
        ("widget_move", Some(at)) => {
            let to = args.get(1).and_then(Value::num).unwrap_or(0.).max(0.) as usize;
            let one = all.remove(at);
            all.insert(to.min(all.len()), one);
        }
        _ => return None,
    }
    // Plugins that are off right now keep their sizes.
    let rest = list.drain(..).filter(|w| w.0 != id && !has(&all, &w.0));
    let rest: Vec<_> = rest.collect();
    all.extend(rest);
    *list = all;
    switch
}

/// What themes see. `example` is the plugin that shows how to make one.
pub fn data(list: &List, extras: &[Extra], example: &str, home: bool) -> Value {
    let name = |id: &str| name(id, extras);
    let all = shown(list, extras);
    let one = |(id, size): &(String, String)| {
        let extra = extras.iter().find(|e| e.about.id == *id);
        let (wide, high) = match &**size {
            "wide" => (2., 1.),
            "large" => (2., 2.),
            _ => (1., 1.),
        };
        Value::map([
            ("id", id.as_str().into()),
            ("name", name(id).into()),
            ("size", size.as_str().into()),
            ("sizes", (sizes(id, extras).len() as f64).into()),
            ("wide", wide.into()),
            ("high", high.into()),
            ("plugin", extra.is_some().into()),
            (
                "opens",
                extra.is_some_and(|e| e.about.screen.is_some()).into(),
            ),
            ("rows", extra.map(|e| e.rows.clone()).unwrap_or_default()),
        ])
    };
    let left = |id: &str| Value::map([("id", id.into()), ("name", name(id).into())]);
    let offered = |id: &str| !(has(&all, id) || home && WORLD.contains(&id));
    let own = OWN.iter().filter(|o| offered(o.0));
    let other = extras.iter().filter(|e| !has(&all, &e.about.id));
    // The language has no spaces at the start of a line, so say how many there are.
    let lines = example.lines().filter(|l| !l.starts_with("// SPDX"));
    let lines = lines.map(|l| {
        let text = l.trim_start();
        Value::map([
            ("text", text.into()),
            ("deep", ((l.len() - text.len()) as f64).into()),
        ])
    });
    Value::map([
        ("list", all.iter().map(one).collect()),
        ("more", own.map(|o| left(o.0)).collect()),
        ("plugins", other.map(|e| left(&e.about.id)).collect()),
        ("example", lines.collect()),
        ("code", example.into()),
    ])
}

/// Further than this between two looks is a jump to another place and not a way.
const JUMP: f64 = 10.;
/// What happened since the game started, and the timer.
#[derive(Default)]
pub struct Session {
    /// In seconds.
    played: f64,
    /// In blocks.
    went: f64,
    deaths: u32,
    mined: i32,
    last: Option<(f64, [f64; 2], bool)>,
    /// When the timer is over.
    timer: Option<f64>,
}
impl Session {
    pub fn see(&mut self, now: f64, game: &Game, mined: i32) {
        let p = &game.player;
        let (at, alive) = ([p.x, p.z], p.health > 0.);
        if let Some((then, was, lived)) = self.last.replace((now, at, alive)) {
            // Longer than that, no world was open in between.
            if now - then < 2. {
                self.played += now - then;
            }
            let far = (at[0] - was[0]).hypot(at[1] - was[1]);
            if far < JUMP {
                self.went += far;
            }
            self.deaths += u32::from(lived && !alive);
        }
        self.mined = mined;
    }
    /// Add this many seconds to the timer, or stop it with 0.
    pub fn time(&mut self, now: f64, seconds: f64) {
        let end = self.timer.unwrap_or(now).max(now) + seconds;
        self.timer = (seconds > 0.).then(|| end.min(now + 86399.));
    }
    /// Whether the timer just ended.
    pub fn rings(&mut self, now: f64) -> bool {
        self.timer.take_if(|t| *t <= now).is_some()
    }
    /// `half` is for AM and PM, and `times` has how long the last frames took.
    pub fn data(&self, now: f64, game: &Game, half: bool, times: &[f32]) -> Value {
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let a = &game.always;
        let day = DAYS[a.weekday.rem_euclid(7) as usize];
        let month = MONTHS[(a.month - 1).rem_euclid(12) as usize];
        let time = if half {
            let hour = if a.hour % 12 == 0 { 12 } else { a.hour % 12 };
            let half = if a.hour < 12 { "AM" } else { "PM" };
            format!("{hour}:{:02} {half}", a.minute)
        } else {
            format!("{}:{:02}", a.hour, a.minute)
        };
        let minutes = (self.played / 60.) as u64;
        let played = match minutes / 60 {
            0 => format!("{minutes} min"),
            h => format!("{h} h {} min", minutes % 60),
        };
        let went = if self.went < 1000. {
            format!("{:.0} m", self.went)
        } else {
            format!("{:.1} km", self.went / 1000.)
        };
        let c = &game.card;
        let card = if c.heat > 0. {
            format!("{:.0}\u{b0}", c.heat)
        } else if c.load >= 0. && !c.name.str().is_empty() {
            format!("{:.0}%", c.load)
        } else {
            String::new()
        };
        let memory = 100. * f64::from(a.memory) / f64::from(a.memory_most.max(1));
        let seen = times.iter().filter(|t| **t > 0.).count().max(1);
        let frame = times.iter().sum::<f32>() / seen as f32;
        let p = &game.player;
        let [x, y, z] = [p.x, p.y, p.z].map(|n| n.floor() as i32);
        let world = &game.world;
        let timer = self.timer.map_or(0., |t| (t - now).max(0.).ceil());
        let text = |s: String| Value::from(s.as_str());
        Value::map([
            ("date", text(format!("{day}, {month} {}", a.day))),
            ("time", text(time)),
            ("played", text(played)),
            ("went", text(went)),
            ("mined", f64::from(self.mined).into()),
            ("deaths", f64::from(self.deaths).into()),
            ("fps", f64::from(a.fps).into()),
            ("card", text(card)),
            ("memory", text(format!("{memory:.0}%"))),
            ("frame", text(format!("{frame:.1} ms"))),
            ("place", text(format!("{x}, {y}, {z}"))),
            ("biome", world.biome.str().into()),
            ("day", f64::from(world.age / 24000 + 1).into()),
            ("timer", text(clock(timer))),
            ("timing", self.timer.is_some().into()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(id: &str, sizes: &[&str]) -> About {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "note": "A test", "group": about::PAUSE, "sizes": sizes,
        }))
        .unwrap()
    }

    #[test]
    fn widgets_keep_their_places_and_follow_plugins() {
        let (counter, list) = (about("counter", &[]), about("tasks", &["wide", "small"]));
        let extras = |counter_on, list_on| {
            let extra = |about, on| Extra {
                about,
                on,
                only: true,
                rows: Value::Null,
            };
            [extra(&counter, counter_on), extra(&list, list_on)]
        };
        let pair = |id: &str, size: &str| (id.to_string(), size.to_string());
        let mut all: List = vec![pair("media", "large"), pair("clock", "huge")];
        let ids = |all: &List, e: &[Extra]| {
            let shown = shown(all, e).into_iter();
            shown
                .map(|(id, size)| format!("{id} {size}"))
                .collect::<Vec<_>>()
        };
        // One that was turned on in the list of plugins shows too.
        assert_eq!(
            ids(&all, &extras(true, false)),
            ["media large", "clock small", "counter small"]
        );
        let on = act(
            &mut all,
            "widget_add",
            &["tasks".into()],
            &extras(false, false),
        );
        assert_eq!(on, Some(("tasks".into(), true)));
        act(
            &mut all,
            "widget_size",
            &["tasks".into()],
            &extras(false, true),
        );
        act(
            &mut all,
            "widget_move",
            &["tasks".into(), 0.0.into()],
            &extras(false, true),
        );
        assert_eq!(
            ids(&all, &extras(false, true)),
            ["tasks small", "media large", "clock small"]
        );
        // While the plugin is off, others can move without it being forgotten.
        act(
            &mut all,
            "widget_move",
            &["clock".into(), 0.0.into()],
            &extras(false, false),
        );
        assert_eq!(
            ids(&all, &extras(false, false)),
            ["clock small", "media large"]
        );
        assert!(has(&all, "tasks"));
        let off = act(
            &mut all,
            "widget_remove",
            &["tasks".into()],
            &extras(false, true),
        );
        assert_eq!(off, Some(("tasks".into(), false)));
        assert!(!has(&all, "tasks"));
        assert_eq!(
            act(
                &mut all,
                "widget_add",
                &["gone".into()],
                &extras(true, true)
            ),
            None
        );
        let data = data(&all, &extras(true, false), "// SPDX\n  a\n", false);
        assert_eq!(data.field("list").list().len(), 3);
        assert_eq!(data.field("plugins").list().len(), 1);
        assert_eq!(
            data.field("example").list()[0].field("deep").num(),
            Some(2.)
        );
        // The main menu has no open world.
        let more = |home| super::data(&all, &[], "", home).field("more").list().len();
        assert_eq!(more(false) - more(true), WORLD.len());
    }

    #[test]
    fn a_session_counts_time_ways_and_deaths() {
        let mut s = Session::default();
        let mut game = Game::default();
        game.player.health = 20.;
        for step in 0..10 {
            game.player.x = f64::from(step) * 3.;
            s.see(f64::from(step), &game, step);
        }
        // Through a portal, then dead for two looks.
        game.player.x = 5000.;
        s.see(10., &game, 12);
        game.player.health = 0.;
        s.see(11., &game, 12);
        s.see(12., &game, 12);
        // An hour in the main menu.
        s.see(3612., &game, 12);
        assert_eq!((s.played, s.went, s.deaths), (12., 27., 1));
        s.time(100., 300.);
        s.time(110., 300.);
        game.always.hour = 0;
        game.always.month = 12;
        game.always.day = 23;
        game.always.weekday = 3;
        let data = s.data(160., &game, true, &[4., 6.]);
        let get = |what: &str| data.field(what).text().to_string();
        let shown = ["timer", "time", "date", "went", "mined", "frame"].map(get);
        assert_eq!(
            shown,
            [
                "9:00",
                "12:00 AM",
                "Wednesday, December 23",
                "27 m",
                "12",
                "5.0 ms"
            ]
        );
        assert!(!s.rings(699.) && s.rings(700.) && !s.rings(701.));
        s.time(800., 60.);
        s.time(801., 0.);
        assert!(!s.rings(9999.));
    }
}
