//! Changes the HUD and the menus from inside the game.
use kestrel_editor::{Editor, Mods, Out, Setup, Stage};
use kestrel_interface::{Contract, Ui, Value, gpu::Renderer, ui::Area};
use kestrel_overlay::{
    hud::{self, Drawn},
    menu, merge, style,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// Where the game's looks come from.
pub struct Looks {
    /// The theme folder that the launcher chose, if it has one.
    theme: Option<PathBuf>,
    /// The profile's folder, or Kestrel's without a launcher. Changes go here when the theme has no file for them.
    home: PathBuf,
}
impl Looks {
    pub fn new(theme: Option<PathBuf>, home: &Path) -> Self {
        let home = home.into();
        Self { theme, home }
    }
    fn in_theme(&self, file: &str) -> Option<&Path> {
        self.theme.as_deref().filter(|f| f.join(file).is_file())
    }
    /// The folder to load a file from. `None` stands for Kestrel's own.
    pub fn folder(&self, file: &str) -> Option<&Path> {
        let own = || self.changed(file).then_some(&*self.home);
        self.in_theme(file).or_else(own)
    }
    /// Whether the player changed Kestrel's own version.
    pub fn changed(&self, file: &str) -> bool {
        self.in_theme(file).is_none() && self.home.join(file).is_file()
    }
    /// Go back to Kestrel's own version. The player's is kept under another name.
    pub fn original(&self, file: &str) -> Result<String, String> {
        let kept = format!("old-{file}");
        fs::rename(self.home.join(file), self.home.join(&kept))
            .map_err(|e| format!("Could not put it back. {e}"))?;
        Ok(kept)
    }
    /// Bring what is new in Kestrel's file into the player's copy of it. The copy as
    /// it was stays beside it. Returns whether something changed.
    pub fn update(&self, file: &str) -> Result<bool, String> {
        if !self.changed(file) {
            return Ok(false);
        }
        let failed = |e| format!("Could not bring your {file} up to date. {e}");
        let read = |name: &str| fs::read_to_string(self.home.join(name));
        let mine = read(file).map_err(failed)?;
        let now = menu::original(file);
        // Someone whose own file is broken has to see that first.
        if menu::check(Some(&self.home), file, &mine).is_err() {
            return Ok(false);
        }
        let from = match read(&base(file)) {
            Ok(from) => from,
            Err(_) => merge::guess(file, &mine),
        };
        let plain = |text: &str| text.replace('\r', "");
        let same = plain(&from) == plain(now);
        let mut new = if same {
            plain(&mine)
        } else {
            merge::merge(&from, &mine, now)
        };
        let whole = merge::restore(&new, &plain(now));
        if menu::check(Some(&self.home), file, &whole).is_ok() {
            new = whole;
        }
        if same && new == plain(&mine) {
            return self.keep(&self.home, &base(file), now).map(|()| false);
        }
        if let Err(e) = menu::check(Some(&self.home), file, &new) {
            return Err(format!("New parts could not be added to your {file}. {e}"));
        }
        self.keep(&self.home, &format!("before-{file}"), &mine)?;
        self.keep(&self.home, file, &new)?;
        self.keep(&self.home, &base(file), now)?;
        Ok(true)
    }
    /// The folder that changes to a file go to.
    fn place(&self, file: &str) -> &Path {
        self.in_theme(file).unwrap_or(&self.home)
    }
    fn save(&self, file: &str, text: &str) -> Result<(), String> {
        let folder = self.place(file);
        if folder == self.home && !self.changed(file) {
            // A later version can tell from this what the player changed.
            self.keep(folder, &base(file), menu::original(file))?;
        }
        self.keep(folder, file, text)
    }
    fn keep(&self, folder: &Path, file: &str, text: &str) -> Result<(), String> {
        // Replace the file in one step, so a crash can't leave half of it.
        let (new, to) = (folder.join(format!("{file}.new")), folder.join(file));
        fs::write(&new, text)
            .and_then(|()| fs::rename(&new, to))
            .map_err(|e| format!("Could not save your changes. {e}"))
    }
}

/// The file that holds what a changed one was made from.
fn base(file: &str) -> String {
    format!("from-{file}")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum What {
    Hud,
    Menu,
}
impl What {
    pub fn file(self) -> &'static str {
        match self {
            Self::Hud => hud::FILE,
            Self::Menu => menu::FILE,
        }
    }
    fn contract(self) -> Contract {
        match self {
            Self::Hud => hud::CONTRACT,
            Self::Menu => menu::CONTRACT,
        }
    }
}

pub struct Arrange {
    pub what: What,
    pub editor: Editor,
    stage: Stage,
    /// How the HUD's look and the plugins were in each version of the editor's
    /// history, and the version now.
    pub kept: BTreeMap<u64, (style::Hud, serde_json::Value)>,
    pub version: u64,
}
/// What the clipboard has to do, and whether the editor closed.
#[derive(Default)]
pub struct After {
    pub copy: Option<String>,
    pub paste: bool,
    pub closed: bool,
    /// Changes to the host's own settings, in their order.
    pub asks: Vec<Out>,
}
impl Arrange {
    pub fn open(what: What, looks: &Looks, ui: &mut Ui, stage: Stage) -> Result<Self, String> {
        let file = what.file();
        // Kestrel's own takes the place of a file that isn't there yet.
        let folder = looks.place(file).to_path_buf();
        let text = menu::read(Some(&folder), file).map_err(|e| e.to_string())?;
        let text = String::from_utf8(text).map_err(|e| e.to_string())?;
        let setup = Setup {
            pack: true,
            folder: folder.clone(),
            title: if what == What::Hud { "HUD" } else { "Menus" },
            text: &text,
            first: Some(menu::original(file)),
            read: Box::new(move |name| menu::read(Some(&folder), name)),
            contract: what.contract(),
            simple: what == What::Hud,
            windowed: false,
        };
        let editor = Editor::new(setup, ui)?;
        Ok(Self {
            what,
            editor,
            stage,
            kept: BTreeMap::new(),
            version: 0,
        })
    }
    /// Save changes and pass on what else the editor asked for.
    pub fn work(&mut self, looks: &Looks) -> After {
        let mut after = After::default();
        for out in self.editor.take() {
            match out {
                Out::Save(text) => {
                    if let Err(e) = looks.save(self.what.file(), &text) {
                        self.editor.say(e);
                    }
                }
                Out::Copy(text) => after.copy = Some(text),
                Out::Paste => after.paste = true,
                Out::Close => after.closed = true,
                Out::Do(..) | Out::Back(_) | Out::Other => after.asks.push(out),
                Out::Picture | Out::Minimize | Out::Maximize => {}
            }
        }
        after
    }
    /// What the game draws for the HUD, where the editor shows it.
    pub fn pictures(&self, all: Vec<Drawn>, dpi: f32) -> Vec<Drawn> {
        let place = |[x, y, w, h]: [f32; 4]| {
            let to = self.editor.shows_at(Area { x, y, w, h })?;
            Some([to.x, to.y, to.w, to.h].map(|n| n * dpi))
        };
        let one = |d: Drawn| {
            Some(Drawn {
                at: place(d.at)?,
                clip: self.editor.clipped(d.clip).map(|n| n * dpi),
                ..d
            })
        };
        all.into_iter().filter_map(one).collect()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        page: &mut Renderer,
        dpi: f32,
        size: [u32; 2],
        behind: &wgpu::TextureView,
        output: &wgpu::TextureView,
    ) {
        self.stage
            .draw(&mut self.editor, page, ui, dpi, size, Some(behind), output);
    }
}

/// The plugins whose elements only have something to show sometimes.
pub fn examples(ids: impl Iterator<Item = String>) -> Value {
    let game = ["item_name", "titles", "boss_bar"].map(String::from);
    let all = ids.chain(game).map(|id| Value::from(id.as_str()));
    all.collect()
}

pub fn mods(ctrl: bool, shift: bool) -> Mods {
    Mods {
        ctrl,
        shift,
        alt: false,
    }
}

/// The game's own HUD parts: name, size and place in the game's pixels.
pub struct Own {
    /// The size of the game's screen, in its own pixels.
    pub screen: [f32; 2],
    pub chat: [f32; 2],
    pub board: [f32; 2],
    pub board_top: f32,
}
impl Own {
    pub const NAMES: [&str; 5] = ["hotbar", "vitals", "chat", "scoreboard", "boss"];

    fn area(&self, name: &str) -> [f32; 3] {
        let [w, h] = self.screen;
        let left = (w / 2.).floor() - 91.;
        match name {
            "hotbar" => [left, h - 22., 182.],
            "vitals" => [left, h - 49., 182.],
            "chat" => [0., h - 28. - self.chat[1], self.chat[0]],
            "scoreboard" => [w - 1. - self.board[0], self.board_top, self.board[0]],
            _ => [left, 2., 182.],
        }
    }
    /// How the game has to draw one of its parts: 0 as always, 1 at another
    /// place and size, 2 not at all.
    pub fn place(&self, name: &str, unit: f32, pieces: &[hud::Piece]) -> (i32, [f32; 3]) {
        let still = (0, [0., 0., 1.]);
        let Some(p) = pieces.iter().find(|p| p.name == name) else {
            return still;
        };
        if !p.shown {
            return (2, still.1);
        }
        let [x, y, w] = self.area(name);
        if w <= 0. || unit <= 0. || p.width <= 0. {
            return still;
        }
        let (at, scale) = (p.at.map(|n| n / unit), p.width / unit / w);
        // The theme rounds differently than the game.
        let same = |a: f32, b: f32| (a - b).abs() < 1.;
        if same(at[0], x) && same(at[1], y) && (scale - 1.).abs() < 0.01 {
            return still;
        }
        (1, [at[0] - x * scale, at[1] - y * scale, scale])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moved_parts_land_where_the_theme_puts_them() {
        let own = Own {
            screen: [427., 240.],
            chat: [324., 90.],
            board: [0., 0.],
            board_top: 0.,
        };
        let piece = |at, width, shown| hud::Piece {
            name: "hotbar".into(),
            at,
            width,
            shown,
        };
        let place = |p| own.place("hotbar", 2., &[p]);
        assert_eq!(place(piece([245., 436.], 364., true)).0, 0);
        assert_eq!(place(piece([245., 436.], 364., false)).0, 2);
        let (how, [x, y, s]) = place(piece([20., 40.], 728., true));
        assert_eq!((how, s), (1, 2.));
        assert_eq!([x + s * 122., y + s * 218.], [10., 20.]);
        assert_eq!(own.place("scoreboard", 2., &[]).0, 0);
    }

    #[test]
    fn a_changed_hud_gets_what_is_new() {
        let home = std::env::temp_dir().join(format!("kestrel-update-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let looks = Looks::new(None, &home);
        assert_eq!(looks.update(hud::FILE), Ok(false));
        let old = include_str!("../../../themes/kestrel/past/hud-2.kui").replace('\r', "");
        let mine = old.replace(
            "bottom: 12  Plate(plugins.sprint",
            "bottom: 99  Plate(plugins.sprint",
        );
        assert_ne!(old, mine);
        fs::write(home.join(hud::FILE), &mine).unwrap();
        assert_eq!(looks.update(hud::FILE), Ok(true));
        let read = |name| fs::read_to_string(home.join(name)).unwrap();
        let new = read(hud::FILE);
        assert!(new.contains("bottom: 99") && new.contains("Graph(plugins.frame_graph)"));
        assert_eq!(read("before-hud.kui"), mine);
        // That was all.
        assert_eq!(looks.update(hud::FILE), Ok(false));
        assert_eq!(read(hud::FILE), new);
        // A deleted place comes back, and a moved one stays where it is.
        let now = menu::original(hud::FILE).replace('\r', "");
        let cps = now.lines().find(|l| l.contains("if plugins.cps.on {"));
        let moved = now.replace("left: 8  top: y0 ", "left: 70  top: y0 ");
        assert_ne!(moved, now);
        let without = moved.replace(&format!("{}\n", cps.unwrap()), "");
        assert_ne!(without, moved);
        fs::write(home.join(hud::FILE), &without).unwrap();
        assert_eq!(looks.update(hud::FILE), Ok(true));
        assert_eq!(read(hud::FILE), moved);
        assert_eq!(looks.update(hud::FILE), Ok(false));
        fs::write(home.join(hud::FILE), &new).unwrap();
        // A new copy knows what it was made from.
        looks.original(hud::FILE).unwrap();
        looks.save(hud::FILE, &new).unwrap();
        assert_eq!(read("from-hud.kui"), menu::original(hud::FILE));
        // A broken one stays as it is, so the player sees what is wrong.
        fs::write(home.join(hud::FILE), "screen hud {").unwrap();
        assert_eq!(looks.update(hud::FILE), Ok(false));
        assert_eq!(read(hud::FILE), "screen hud {");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn changes_go_to_the_theme_or_the_data_folder() {
        let base = std::env::temp_dir().join(format!("kestrel-looks-{}", std::process::id()));
        let (theme, home) = (base.join("theme"), base.join("home"));
        fs::create_dir_all(&theme).unwrap();
        fs::create_dir_all(&home).unwrap();
        let looks = Looks::new(Some(theme.clone()), &home);
        assert_eq!(looks.folder(hud::FILE), None);
        looks.save(hud::FILE, "mine").unwrap();
        assert_eq!(looks.folder(hud::FILE), Some(&*home));
        assert!(looks.original(hud::FILE).is_ok() && !looks.changed(hud::FILE));
        fs::write(theme.join(hud::FILE), "theirs").unwrap();
        looks.save(hud::FILE, "changed").unwrap();
        assert_eq!(
            fs::read_to_string(theme.join(hud::FILE)).unwrap(),
            "changed"
        );
        assert!(!looks.changed(hud::FILE));
        fs::remove_dir_all(base).unwrap();
    }
}
