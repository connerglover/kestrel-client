//! What shows over the game while playing. Its look comes from a theme's hud.kui.
use crate::{menu::load, options::Result};
use kestrel_interface::{Contract, Ui, Value, gpu::Renderer};
use std::{collections::BTreeMap, path::Path, rc::Rc};

const SCREEN: &str = "hud";
const CONTRACT: Contract = Contract {
    data: &["fps", "keys", "place", "server", "calm"],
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
}

fn data(s: &Shown) -> BTreeMap<String, Value> {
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
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into()
}

pub struct Hud {
    ui: Ui,
    renderer: Renderer,
    shown: Shown,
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
        let (theme, problem) = load(folder, "hud.kui", SCREEN, CONTRACT)?;
        let shown = Shown::default();
        Ok(Self {
            ui: Ui::new(Rc::new(theme), SCREEN, data(&shown), &Default::default()),
            renderer: Renderer::new(device, queue, output),
            shown,
            size: [0.; 2],
            stale: true,
            problem,
        })
    }

    /// Bring it up to date. Returns whether it looks different from the last frame.
    pub fn update(&mut self, now: f64, size: [f32; 2], shown: Shown) -> bool {
        let moving = self.ui.moving();
        let changed = self.shown != shown || self.size != size;
        if changed {
            self.ui.calm = shown.calm;
            self.ui.set_data(data(&shown));
            (self.shown, self.size) = (shown, size);
        }
        if changed || moving || self.stale {
            self.ui.update(now, size);
        }
        std::mem::take(&mut self.stale) || changed || moving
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
        let mut shown = Shown {
            fps: Some(240),
            keys: Some(Keys::default()),
            ..Default::default()
        };
        let mut ui = Ui::new(Rc::new(theme), SCREEN, data(&shown), &Default::default());
        for i in 0..5 {
            ui.update(f64::from(i), [1280., 720.]);
        }
        assert!(!ui.moving());
        shown.keys = Some(Keys {
            forward: true,
            ..Default::default()
        });
        ui.set_data(data(&shown));
        ui.update(5.01, [1280., 720.]);
        assert!(ui.moving(), "A pressed key lights up");
    }
}
