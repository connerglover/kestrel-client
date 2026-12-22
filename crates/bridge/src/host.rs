//! Kestrel's menu, HUD and plugins, driven by the official game.
use crate::{
    block::Block,
    share::{FORMAT, Share},
};
use kestrel_overlay::{Ask, Hud, Info, Keys, Menu, Options, Shown, Status, menu::chosen_theme};
use kestrel_runtime::{Capability, Display, Frame, Plugin, Worker, bundled::GUESTS};
use std::{path::Path, time::Instant};

// What the add-on should do after a frame.
const RESUME: i32 = 1;
const QUIT: i32 = 2;
const MORE: i32 = 4;
/// Changed options follow in the block.
const CHANGED: i32 = 8;

pub struct Host {
    share: Share,
    options: Options,
    menu: Menu,
    hud: Hud,
    plugins: Vec<(Capability, Worker)>,
    fps: Option<u16>,
    keys: Option<Keys>,
    start: Instant,
    /// Whether the menu was open in the last frame.
    open: bool,
}

/// Plugins the player turned on in the launcher.
fn enabled() -> Vec<String> {
    let all = || GUESTS.iter().map(|g| g.id.to_string()).collect();
    let Some(file) = std::env::var_os("KESTREL_LAUNCH") else {
        return all();
    };
    let details = std::fs::read(file).unwrap_or_default();
    let details: serde_json::Value = serde_json::from_slice(&details).unwrap_or_default();
    let list = details.get("plugins").and_then(|p| p.as_array());
    let names = list.into_iter().flatten();
    names.filter_map(|p| Some(p.as_str()?.into())).collect()
}

fn start(folder: &Path, notices: &mut Vec<String>) -> Vec<(Capability, Worker)> {
    let on = enabled();
    let mut plugins = Vec::new();
    for guest in GUESTS.iter().filter(|g| on.iter().any(|id| id == g.id)) {
        let bytes = guest.read_verified(folder).map_err(|e| e.to_string());
        let worker = bytes.and_then(|b| {
            let plugin = Plugin::load(&b, guest.capability).map_err(|e| e.to_string())?;
            Worker::spawn(plugin).map_err(|e| e.to_string())
        });
        match worker {
            Ok(w) => plugins.push((guest.capability, w)),
            Err(e) => notices.push(format!("The {} plugin didn't start. {e}", guest.id)),
        }
    }
    plugins
}

fn facing(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.).round() as i32).rem_euclid(4) as usize]
}

/// Names for the key codes the game's window library uses.
fn key_name(code: i32) -> Option<&'static str> {
    Some(match code {
        1 => "escape",
        14 => "backspace",
        15 => "tab",
        28 | 156 => "enter",
        57 => "space",
        199 => "home",
        200 => "arrowup",
        203 => "arrowleft",
        205 => "arrowright",
        207 => "end",
        208 => "arrowdown",
        _ => return None,
    })
}

impl Host {
    pub fn open(block: &mut Block) -> Result<Self, String> {
        let (addon, game) = (block.text()?, block.text()?);
        let (addon, game) = (Path::new(&addon), Path::new(&game));
        let share = Share::open()?;
        let theme = chosen_theme();
        let (options, notice) = Options::open(&game.join("kestrel-options.json"), 70.)?;
        let mut notices: Vec<_> = notice.into_iter().collect();
        let (d, q) = (&share.device, &share.queue);
        let mut menu = Menu::new(d, q, FORMAT, theme.as_deref(), &options)?;
        menu.more = true;
        // The original game still draws its own world.
        menu.looks = false;
        let hud = Hud::new(d, q, FORMAT, theme.as_deref())?;
        if !hud.problem.is_empty() {
            notices.push(hud.problem.clone());
        }
        let plugins = start(&addon.join("plugins"), &mut notices);
        if !notices.is_empty() {
            menu.say(notices.join(" "));
        }
        Ok(Self {
            share,
            options,
            menu,
            hud,
            plugins,
            fps: None,
            keys: None,
            start: Instant::now(),
            open: false,
        })
    }

    pub fn input(&mut self, block: &mut Block) -> Result<i32, String> {
        match block.int()? {
            0 => {
                let at = [block.num()?, block.num()?];
                self.menu.pointer_moved(Some(at));
            }
            1 => self.menu.pointer(block.on()?),
            2 => self.menu.wheel(block.num()?),
            3 => {
                let (code, shift, repeat) = (block.int()?, block.on()?, block.on()?);
                if let Some(name) = key_name(code) {
                    self.menu.key(name, shift, repeat);
                }
            }
            _ => {}
        }
        Ok(0)
    }

    /// Give each plugin its one value and collect what it wants shown.
    fn sample(&mut self, frame: Frame) {
        self.plugins.retain_mut(|(kind, worker)| {
            let _ = worker.submit(frame);
            match worker.poll() {
                Ok(Some(Display::Fps(n))) => self.fps = Some(n),
                Ok(Some(Display::Keys(bits))) => {
                    self.keys = Some(Keys {
                        forward: bits & 1 != 0,
                        left: bits & 2 != 0,
                        back: bits & 4 != 0,
                        right: bits & 8 != 0,
                        jump: bits & 16 != 0,
                    });
                }
                Ok(None) => {
                    if *kind == Capability::Keys && self.keys.is_none() {
                        self.keys = Some(Keys::default());
                    }
                }
                Err(_) => {
                    match kind {
                        Capability::Fps => self.fps = None,
                        Capability::Keys => self.keys = None,
                    }
                    return false;
                }
            }
            true
        });
    }

    pub fn frame(&mut self, block: &mut Block) -> Result<i32, String> {
        let size = [block.int()?, block.int()?].map(|n| n.clamp(0, 16384) as u32);
        let dpi = block.num()?.clamp(0.5, 8.);
        let (playing, open) = (block.on()?, block.on()?);
        let plugin = Frame {
            fps: block.int()?.clamp(0, u16::MAX.into()) as u16,
            actions: block.int()? as u8,
            focused: playing,
        };
        let place = [block.num()?, block.num()?, block.num()?].map(|n| n.floor() as i32);
        let yaw = block.num()?;
        let ping = block.int()?;
        let (address, player, mode) = (block.text()?, block.text()?, block.text()?);
        // The game's own options, which its other menus can change too.
        let (fullscreen, vsync, invert) = (block.on()?, block.on()?, block.on()?);
        let (sensitivity, fov) = (block.num()?, block.num()?);
        if size.contains(&0) {
            return Ok(0);
        }
        self.sample(plugin);
        let now = self.start.elapsed().as_secs_f64();
        let logical = size.map(|n| n as f32 / dpi);

        if open && !self.open {
            self.menu.rewind();
            for (id, value) in [
                ("fullscreen", fullscreen),
                ("vsync", vsync),
                ("invert", invert),
            ] {
                if self.options.on(id) != value {
                    self.options.press(id);
                }
            }
            self.options.set_num("sensitivity", f64::from(sensitivity));
            self.options.set_num("fov", f64::from(fov));
        }
        if !open
            && self.open
            && let Err(e) = self.options.save()
        {
            self.menu.say(e);
        }
        self.open = open;
        if open {
            let info = Info {
                player,
                mode,
                seed: None,
                status: Status::Paused,
            };
            let before = self.options.revision;
            let asks = self.menu.work(&mut self.options);
            self.menu.update(now, logical, &info, &self.options);
            let menu = &mut self.menu;
            self.share
                .over(size, |behind, output| menu.draw(dpi, size, behind, output))?;
            let mut answer = 0;
            for ask in asks {
                answer |= match ask {
                    Ask::Resume => RESUME,
                    Ask::Quit => QUIT,
                    Ask::More => MORE,
                    Ask::Respawn | Ask::Save | Ask::Discard => 0,
                };
            }
            if self.options.revision != before {
                answer |= CHANGED;
                block.rewind();
                for id in ["fullscreen", "vsync", "invert"] {
                    block.put_int(self.options.on(id).into());
                }
                block.put_num(self.options.num("sensitivity"));
                block.put_num(self.options.lens("fov"));
            }
            return Ok(answer);
        }
        if playing {
            let shown = Shown {
                fps: self.fps,
                keys: self.keys,
                place,
                facing: facing(yaw),
                server: (ping >= 0).then_some((address, ping as u32)),
                calm: self.options.on("calm"),
            };
            self.hud.update(now, logical, shown);
            let hud = &mut self.hud;
            self.share
                .over(size, |behind, output| hud.draw(dpi, size, behind, output))?;
        }
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_follow_the_games_angles() {
        let all = [0., 90., 180., 270., -90., 720., 44.].map(facing);
        assert_eq!(
            all,
            ["south", "west", "north", "east", "east", "south", "south"]
        );
    }
}
