//! Kestrel's menu, HUD and plugins, driven by the official game.
use crate::{
    block::Block,
    share::{FORMAT, Share},
    world::{Look, World},
};
use kestrel_overlay::{Ask, Hud, Info, Keys, Menu, Options, Shown, Status, menu::chosen_theme};
use kestrel_runtime::{Capability, Display, Frame, Plugin, Worker, bundled::GUESTS};
use serde_json::json;
use std::{path::Path, time::Instant};

// What the add-on should do after a frame.
const RESUME: i32 = 1;
const QUIT: i32 = 2;
const MORE: i32 = 4;
const RESPAWN: i32 = 8;
/// The player chose a look that Kestrel draws.
const WORLD: i32 = 16;
/// Requests follow in the block, as a JSON list of names and values.
const ASKS: i32 = 32;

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
    world: Option<World>,
    /// The world the game just drew, until the hand is there too.
    look: Option<(Look, [u32; 2])>,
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
        211 => "delete",
        _ => return None,
    })
}

/// Letters that do something together with Ctrl.
fn letter_name(code: i32) -> Option<char> {
    Some(match code {
        30 => 'a',
        33 => 'f',
        37 => 'k',
        45 => 'x',
        46 => 'c',
        47 => 'v',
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
            world: None,
            look: None,
        })
    }

    /// Whether Kestrel should draw the world.
    pub fn wants(&self) -> i32 {
        if self.options.shaders() { WORLD } else { 0 }
    }
    pub fn atlas(&mut self, block: &mut Block, pixels: &[u8]) -> Result<i32, String> {
        let (d, q) = (&self.share.device, &self.share.queue);
        // Let go of the old one first, since both can be large.
        self.world = None;
        self.world = Some(World::open(d, q, &self.options, block, pixels)?);
        Ok(0)
    }
    fn drawn(&mut self) -> Result<&mut World, String> {
        self.world
            .as_mut()
            .ok_or_else(|| "The world came before its pictures.".into())
    }
    pub fn feed(&mut self, block: &mut Block) -> Result<i32, String> {
        self.drawn()?.feed(block)?;
        Ok(0)
    }
    pub fn mesh(&mut self, block: &mut Block, data: &[u8]) -> Result<i32, String> {
        let at = [block.int()?, block.int()?, block.int()?];
        let layer = block.int()?.clamp(0, 3) as usize;
        self.drawn()?.mesh(at, layer, data);
        Ok(0)
    }
    /// Camera settings that the game applies itself.
    pub fn lens(&mut self, block: &mut Block) -> Result<i32, String> {
        block.rewind();
        let world = self.drawn()?;
        for id in [
            "distance",
            "shoulder",
            "bobbing",
            "hand",
            "hand_fov",
            "shadows",
            "shadow_range",
        ] {
            block.put_num(world.lens(id));
        }
        Ok(0)
    }
    /// The game drew its world. Answers how wide a picture from the sun should
    /// be, or 0 for none. The game draws that next and then calls `leave_sun`.
    pub fn keep(&mut self, block: &mut Block) -> Result<i32, String> {
        let size = [block.int()?, block.int()?].map(|n| n.clamp(1, 16384) as u32);
        let look = Look::read(block)?;
        let world = self
            .world
            .as_mut()
            .ok_or("The world came before its pictures.")?;
        if let Some(problem) = world.settle(&self.options) {
            self.menu.say(problem);
        }
        self.share.keep(size, look.depth())?;
        let sun = world.sun_view(&look);
        self.look = Some((look, size));
        let Some((matrix, wide)) = sun else {
            return Ok(0);
        };
        self.share.enter_sun(wide)?;
        block.rewind();
        for n in matrix.as_flattened() {
            block.put_num(*n);
        }
        Ok(wide as i32)
    }
    pub fn leave_sun(&mut self) -> Result<i32, String> {
        self.share.leave_sun()?;
        Ok(0)
    }
    /// The game drew the hand. Draw the world around everything it drew.
    pub fn world(&mut self, block: &mut Block) -> Result<i32, String> {
        let hand = [block.num()?, block.num()?];
        let depth = [block.num()?, block.num()?];
        let seconds = self.start.elapsed().as_secs_f64();
        let (look, size) = self.look.take().ok_or("The hand came before the world.")?;
        let world = self
            .world
            .as_mut()
            .ok_or("The world came before its pictures.")?;
        self.share.around(depth, |things, output| {
            world.draw(&look, seconds, size, things, hand, output);
        })?;
        Ok(0)
    }

    /// News from the game for the menu.
    pub fn tell(&mut self, news: &[u8]) -> Result<i32, String> {
        let news = std::str::from_utf8(news).map_err(|e| e.to_string())?;
        self.menu.tell(news, &mut self.options)?;
        Ok(0)
    }

    pub fn input(&mut self, block: &mut Block) -> Result<i32, String> {
        match block.int()? {
            0 => {
                let at = [block.num()?, block.num()?];
                self.menu.pointer_moved(Some(at));
            }
            1 => self.menu.pointer(block.on()?),
            // Notches, and turning the wheel away from you is positive.
            2 => self.menu.wheel(block.num()? * -60.),
            3 => {
                let (code, shift) = (block.int()?, block.on()?);
                let (ctrl, repeat) = (block.on()?, block.on()?);
                let letter = u32::try_from(block.int()?).ok().and_then(char::from_u32);
                if ctrl && let Some(letter) = letter_name(code) {
                    self.menu.command(letter);
                } else if let Some(name) = key_name(code) {
                    self.menu.key(name, shift, repeat);
                } else if let Some(c) = letter.filter(|c| !c.is_control())
                    && self.menu.typing()
                {
                    self.menu.insert(c.encode_utf8(&mut [0; 4]));
                }
            }
            4 => self.menu.insert(&block.text()?),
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
        let (playing, kind) = (block.on()?, block.int()?);
        let open = kind != 0;
        let plugin = Frame {
            fps: block.int()?.clamp(0, u16::MAX.into()) as u16,
            actions: block.int()? as u8,
            focused: playing,
        };
        let place = [block.num()?, block.num()?, block.num()?].map(|n| n.floor() as i32);
        let yaw = block.num()?;
        let ping = block.int()?;
        let (address, player, mode) = (block.text()?, block.text()?, block.text()?);
        if size.contains(&0) {
            return Ok(self.wants());
        }
        self.sample(plugin);
        let now = self.start.elapsed().as_secs_f64();
        let logical = size.map(|n| n as f32 / dpi);

        if open && !self.open {
            self.menu.rewind();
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
                status: match kind {
                    1 => Status::Home,
                    3 => Status::Dead,
                    _ => Status::Paused,
                },
            };
            let asks = self.menu.work(&mut self.options);
            self.menu.update(now, logical, &info, &self.options);
            let menu = &mut self.menu;
            self.share
                .over(size, |behind, output| menu.draw(dpi, size, behind, output))?;
            let mut answer = self.wants();
            for ask in asks {
                answer |= match ask {
                    Ask::Resume => RESUME,
                    Ask::Quit => QUIT,
                    Ask::More => MORE,
                    Ask::Respawn => RESPAWN,
                    Ask::Save | Ask::Discard => 0,
                };
            }
            let options = self.options.take_changed();
            let options = options.into_iter().map(|(id, v)| json!(["option", id, v]));
            let asked = self.menu.take_requests().into_iter().map(|r| {
                let name = std::iter::once(json!(r.name));
                name.chain(r.args).collect::<serde_json::Value>()
            });
            let all: Vec<_> = options.chain(asked).collect();
            if !all.is_empty() {
                answer |= ASKS;
                block.rewind();
                block.put_text(&serde_json::Value::from(all).to_string());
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
        Ok(self.wants())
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
