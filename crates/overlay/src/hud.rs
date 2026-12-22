//! What shows over the game while playing. Its look comes from a theme's hud.kui.
use crate::{menu::load, options::Result};
use kestrel_interface::{Contract, Ui, Value, gpu::Renderer};
use kestrel_plugins::Row;
use std::{collections::BTreeMap, path::Path, rc::Rc};

pub const FILE: &str = "hud.kui";
const SCREEN: &str = "hud";
pub const CONTRACT: Contract = Contract {
    data: &[
        "fps", "keys", "place", "server", "calm", "plugins", "shown", "gui",
    ],
    actions: &[],
};

/// Movement keys, as a plugin decided to show them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub forward: bool,
    pub left: bool,
    pub back: bool,
    pub right: bool,
    pub jump: bool,
}

/// Values a HUD can show. `None` means no enabled plugin provides it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub fps: Option<u16>,
    pub keys: Option<Keys>,
    /// Block position of the player.
    pub place: [i32; 3],
    pub facing: &'static str,
    /// Address and delay in milliseconds, on a server.
    pub server: Option<(String, u32)>,
    pub calm: bool,
    /// What each plugin that is on shows, by its id.
    pub plugins: BTreeMap<String, Vec<Row>>,
}

/// A picture that the game draws itself, where the theme leaves room for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub what: Picture,
    /// Its top left corner and width, in the window's pixels.
    pub at: [f32; 2],
    pub size: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    /// `left` is how much use an item has left, from 0 to 1.
    Item {
        id: i32,
        kind: i32,
        left: f32,
    },
    Effect(i32),
}
impl Picture {
    /// From the name that themes pass on as an element's `piece`.
    fn read(name: &str) -> Option<Self> {
        let mut words = name.split(' ');
        let (what, id) = (words.next()?, words.next()?.parse().ok()?);
        match what {
            "item" => Some(Self::Item {
                id,
                kind: words.next()?.parse().ok()?,
                left: words.next()?.parse().ok()?,
            }),
            "effect" => Some(Self::Effect(id)),
            _ => None,
        }
    }
}

fn row(row: &Row) -> Value {
    match row {
        Row::Text { label, value } => Value::map([
            ("kind", "text".into()),
            ("label", label.as_str().into()),
            ("value", value.as_str().into()),
        ]),
        Row::Key { name, down } => Value::map([
            ("kind", "key".into()),
            ("name", name.as_str().into()),
            ("on", (*down).into()),
        ]),
        Row::Item {
            id,
            kind,
            left,
            value,
        } => Value::map([
            ("kind", "item".into()),
            (
                "picture",
                format!("item {id} {kind} {left}").as_str().into(),
            ),
            ("left", f64::from(*left).into()),
            ("value", value.as_str().into()),
        ]),
        Row::Effect { id, name, value } => Value::map([
            ("kind", "effect".into()),
            ("picture", format!("effect {id}").as_str().into()),
            ("name", name.as_str().into()),
            ("value", value.as_str().into()),
        ]),
    }
}
/// `keys` tells whether a key is held and `has` whether the plugin shows it.
fn plugin(rows: &[Row]) -> Value {
    let keys = |held: bool| {
        let keys = rows.iter().filter_map(|r| match r {
            Row::Key { name, down } => Some((name.clone(), (*down || !held).into())),
            _ => None,
        });
        Value::Map(Rc::new(keys.collect()))
    };
    Value::map([
        ("on", (!rows.is_empty()).into()),
        ("rows", rows.iter().map(row).collect()),
        ("keys", keys(true)),
        ("has", keys(false)),
    ])
}

/// How large the game draws its own HUD here, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gui {
    /// One of the game's own pixels.
    pub unit: f32,
    pub chat: [f32; 2],
    pub board: [f32; 2],
    /// How far down the scoreboard starts.
    pub board_top: f32,
}
impl Gui {
    fn data(&self) -> Value {
        if self.unit <= 0. {
            return Value::Null;
        }
        let n = |n: f32| Value::from(f64::from(n));
        let size = |s: [f32; 2]| Value::map([("w", n(s[0])), ("h", n(s[1]))]);
        let [w, h] = self.board;
        let board = Value::map([("w", n(w)), ("h", n(h)), ("top", n(self.board_top))]);
        Value::map([
            ("unit", n(self.unit)),
            ("chat", size(self.chat)),
            ("board", if w > 0. { board } else { Value::Null }),
        ])
    }
}

/// A part of the HUD that the game draws, where the theme puts it.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub name: String,
    /// In logical pixels.
    pub at: [f32; 2],
    pub width: f32,
    pub shown: bool,
}

fn data(s: &Shown, gui: &Gui) -> BTreeMap<String, Value> {
    let keys = s.keys.unwrap_or_default();
    let [x, y, z] = s.place.map(|v| Value::from(f64::from(v)));
    let (address, ping) = s.server.clone().unwrap_or_default();
    [
        (
            "fps",
            Value::map([
                ("on", s.fps.is_some().into()),
                ("value", f64::from(s.fps.unwrap_or(0)).into()),
            ]),
        ),
        (
            "keys",
            Value::map([
                ("on", s.keys.is_some().into()),
                ("forward", keys.forward.into()),
                ("left", keys.left.into()),
                ("back", keys.back.into()),
                ("right", keys.right.into()),
                ("jump", keys.jump.into()),
            ]),
        ),
        (
            "place",
            Value::map([("x", x), ("y", y), ("z", z), ("facing", s.facing.into())]),
        ),
        (
            "server",
            Value::map([
                ("on", s.server.is_some().into()),
                ("address", address.as_str().into()),
                ("ping", f64::from(ping).into()),
            ]),
        ),
        ("calm", s.calm.into()),
        ("gui", gui.data()),
        (
            "plugins",
            Value::Map(Rc::new(
                s.plugins
                    .iter()
                    .map(|(k, v)| (k.clone(), plugin(v)))
                    .collect(),
            )),
        ),
        (
            "shown",
            s.plugins.keys().map(|k| Value::from(k.as_str())).collect(),
        ),
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into()
}

pub struct Hud {
    ui: Ui,
    renderer: Renderer,
    shown: Shown,
    gui: Gui,
    size: [f32; 2],
    stale: bool,
    pub problem: String,
}

impl Hud {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: wgpu::TextureFormat,
        folder: Option<&Path>,
    ) -> Result<Self> {
        let (theme, problem) = load(folder, FILE, SCREEN, CONTRACT)?;
        let (shown, gui) = (Shown::default(), Gui::default());
        Ok(Self {
            ui: Ui::new(
                Rc::new(theme),
                SCREEN,
                data(&shown, &gui),
                &Default::default(),
            ),
            renderer: Renderer::new(device, queue, output),
            shown,
            gui,
            size: [0.; 2],
            stale: true,
            problem,
        })
    }

    /// Bring it up to date. Returns whether it looks different from the last frame.
    pub fn update(&mut self, now: f64, size: [f32; 2], shown: Shown) -> bool {
        let moving = self.ui.moving();
        let changed = self.feed(shown) | (self.size != size);
        self.size = size;
        if changed || moving || self.stale {
            self.ui.update(now, size);
        }
        std::mem::take(&mut self.stale) || changed || moving
    }
    /// Take in new values without arranging anything yet.
    pub fn feed(&mut self, shown: Shown) -> bool {
        let changed = self.shown != shown;
        if changed {
            self.ui.calm = shown.calm;
            self.ui.set_data(data(&shown, &self.gui));
            self.shown = shown;
        }
        changed
    }
    /// Say how large the game's own parts are.
    pub fn measure(&mut self, gui: Gui) {
        if self.gui != gui {
            self.gui = gui;
            self.ui.set_datum("gui", gui.data());
            self.stale = true;
        }
    }
    /// Where the theme puts the parts that the game draws.
    pub fn pieces(&self) -> Vec<Piece> {
        let all = self.ui.pieces().into_iter();
        all.map(|(name, area, _, shown)| Piece {
            name,
            at: [area.x, area.y],
            width: area.w,
            shown,
        })
        .collect()
    }
    /// What an editor works on.
    pub fn parts(&mut self) -> (&mut Ui, &mut Renderer) {
        self.stale = true;
        (&mut self.ui, &mut self.renderer)
    }
    /// Load the look again, from another folder or a changed file.
    pub fn reload(&mut self, folder: Option<&Path>) -> Result<()> {
        let (theme, problem) = load(folder, FILE, SCREEN, CONTRACT)?;
        self.ui.change_theme(Rc::new(theme));
        (self.problem, self.stale) = (problem, true);
        Ok(())
    }
    /// Items and effects for the game to draw over the HUD.
    pub fn pictures(&self, dpi: f32) -> Vec<Drawn> {
        let all = self.ui.pieces().into_iter().filter(|p| p.3);
        all.filter_map(|(name, area, _, _)| {
            Some(Drawn {
                what: Picture::read(&name)?,
                at: [area.x * dpi, area.y * dpi],
                size: area.w * dpi,
            })
        })
        .collect()
    }
    pub fn draw(
        &mut self,
        dpi: f32,
        size: [u32; 2],
        behind: &wgpu::TextureView,
        output: &wgpu::TextureView,
    ) {
        self.renderer
            .draw_over(&mut self.ui, dpi, size, Some(behind), output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hud_rests_until_something_changes() {
        let (theme, problem) = load(None, "hud.kui", SCREEN, CONTRACT).unwrap();
        assert!(problem.is_empty());
        let keys = |down| {
            let key = |name: &str, down| Row::Key {
                name: name.into(),
                down,
            };
            vec![key("forward", down), key("jump", false)]
        };
        let text = Row::Text {
            label: "FPS".into(),
            value: "240".into(),
        };
        let item = Row::Item {
            id: 310,
            kind: 0,
            left: 0.5,
            value: "181".into(),
        };
        let mut shown = Shown {
            plugins: [
                ("fps", vec![text.clone()]),
                ("keystrokes", keys(false)),
                ("armor", vec![item]),
                ("someone_elses", vec![text]),
            ]
            .map(|(k, v)| (k.to_string(), v))
            .into(),
            ..Default::default()
        };
        let mut ui = Ui::new(
            Rc::new(theme),
            SCREEN,
            data(&shown, &Gui::default()),
            &Default::default(),
        );
        for i in 0..5 {
            ui.update(f64::from(i), [1280., 720.]);
        }
        assert!(!ui.moving());
        // Only the helmet has a picture, and a plugin the theme doesn't know still shows.
        let pieces = ui.pieces();
        assert_eq!(pieces.len(), 1);
        let helmet = Picture::Item {
            id: 310,
            kind: 0,
            left: 0.5,
        };
        assert_eq!(Picture::read(&pieces[0].0), Some(helmet));
        assert!(pieces[0].1.x > 1000. && pieces[0].1.w == 20.);
        assert_eq!(Picture::read("item 310"), None);
        shown.plugins.insert("keystrokes".into(), keys(true));
        ui.set_data(data(&shown, &Gui::default()));
        ui.update(5.01, [1280., 720.]);
        assert!(ui.moving(), "A pressed key lights up");
    }
}
