//! Pictures that both the game's OpenGL and Kestrel's own device can use
//! without passing through the processor.
use crate::{
    card::Which,
    gl::{Gl, Kind, Picture},
};
use kestrel_render::{Clock, Part, clock::Times};
use std::{cell::RefCell, collections::VecDeque, time::Duration};

/// How this system's own device shares them.
#[cfg_attr(target_os = "macos", path = "share/metal.rs")]
#[cfg_attr(not(target_os = "macos"), path = "share/vulkan.rs")]
mod device;
use device::Signals;
pub use device::{FORMAT, NAME};

struct Side {
    gl: Picture,
    view: wgpu::TextureView,
}
struct Pair {
    size: [u32; 2],
    game: Side,
    done: Side,
    /// How far away the game's own things are, then the hand and how far away
    /// that is. Made when first needed.
    layers: Option<[Side; 3]>,
    /// What the hand is made of, and its color without light.
    parts: Option<[Side; 2]>,
    /// For Minecraft's own picture: its blocks and how deep they are, how deep
    /// everything is by the time water comes, and that water.
    flat: Option<[Side; 4]>,
    /// The HUD alone, which stays as it is until something on it changes.
    layer: Option<Side>,
}
/// What the game drew itself, before Kestrel adds the world. Each has a color
/// and a distance.
pub struct Things {
    pub world: [wgpu::TextureView; 2],
    pub hand: [wgpu::TextureView; 2],
    /// What the hand is made of and its color without light, if the game said.
    pub parts: Option<[wgpu::TextureView; 2]>,
    /// Depth as seen from the sun, if the game drew that.
    pub casts: Option<wgpu::TextureView>,
}
pub struct Share {
    gl: Gl,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Some drivers can't share signals. Then both wait for each other.
    signals: Option<Signals>,
    pair: Option<Pair>,
    /// Whether the game said what this frame's hand is made of.
    handed: bool,
    /// The game's things seen from the sun, and how wide that picture is.
    casts: Option<(u32, Side)>,
    /// Whether `casts` belongs to this frame.
    cast: bool,
    pub card: Option<Which>,
    /// Where the time goes.
    pub clock: Clock,
    /// Whether the card has memory of its own.
    pub strong: bool,
    /// Work the card may not have finished, oldest first.
    sent: RefCell<VecDeque<wgpu::SubmissionIndex>>,
}
/// Most work to have waiting. A frame has one to three parts.
const WAITING: usize = 6;

fn text(e: impl std::fmt::Display) -> String {
    format!("Could not share the game's picture. {e}")
}
impl Share {
    /// Needs the game's OpenGL context on this thread.
    pub fn open() -> Result<Self, String> {
        let gl = Gl::load()?;
        gl.forget_errors();
        let (device, queue) = device::open(&gl)?;
        let signals = Signals::open(&gl, &device)?;
        let strong = device.adapter_info().device_type == wgpu::DeviceType::DiscreteGpu;
        Ok(Self {
            card: device::which(&device),
            clock: Clock::new(&device, &queue),
            strong,
            gl,
            device,
            queue,
            signals,
            pair: None,
            casts: None,
            cast: false,
            handed: false,
            sent: RefCell::default(),
        })
    }

    /// From here on the time belongs to this part. Answers what it was before.
    pub fn mark(&self, part: Part) -> Part {
        self.gl.mark(Some(part));
        self.clock.turn(part)
    }
    /// See `Gl::draws_into`.
    pub fn draws_into(&self, frame: Option<u32>) {
        self.gl.draws_into(frame);
    }
    /// A frame is over. Answers its number and what the processor spent on it.
    /// `next` says whether to measure the card in the one that starts.
    pub fn frame(&self, next: bool) -> (u64, Times) {
        let next = next && self.clock.knows_card() && self.gl.knows_times();
        let (over, times) = self.clock.frame(next);
        self.gl.frame(self.clock.samples().then_some(over + 1));
        (over, times)
    }
    /// What the card spent on earlier frames: the game's part, then Kestrel's.
    pub fn answers(&self) -> [Vec<(u64, Times)>; 2] {
        [self.gl.answers(), self.clock.answers()]
    }

    fn side(&self, size: [u32; 2], what: Kind, first: wgpu::TextureUses) -> Result<Side, String> {
        let (gl, texture) = device::picture(&self.gl, &self.device, size, what, first)?;
        Ok(Side {
            gl,
            view: texture.create_view(&Default::default()),
        })
    }

    fn fit(&mut self, size: [u32; 2]) -> Result<(), String> {
        if self.pair.as_ref().is_none_or(|p| p.size != size) {
            if let Some(old) = self.pair.take() {
                // Neither device may still be using the old ones.
                self.gl.finish();
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(text)?;
                self.gl.delete(&old.game.gl);
                self.gl.delete(&old.done.gl);
                for old in old.layers.into_iter().flatten() {
                    self.gl.delete(&old.gl);
                }
                for old in old.parts.into_iter().flatten() {
                    self.gl.delete(&old.gl);
                }
                for old in old.flat.into_iter().flatten().chain(old.layer) {
                    self.gl.delete(&old.gl);
                }
            }
            self.gl.forget_errors();
            self.pair = Some(Pair {
                size,
                game: self.side(size, Kind::Color, wgpu::TextureUses::RESOURCE)?,
                done: self.side(size, Kind::Color, wgpu::TextureUses::UNINITIALIZED)?,
                layers: None,
                parts: None,
                flat: None,
                layer: None,
            });
        }
        Ok(())
    }

    /// Keep what the game drew of its world. `depth` holds the two numbers of
    /// the game's projection that shape its depth.
    pub fn keep(&mut self, size: [u32; 2], depth: [f32; 2]) -> Result<(), String> {
        self.cast = false;
        self.handed = false;
        self.fit(size)?;
        if self.pair.as_ref().is_some_and(|p| p.layers.is_none()) {
            self.gl.forget_errors();
            let first = wgpu::TextureUses::RESOURCE;
            let layers = [
                self.side(size, Kind::Distance, first)?,
                self.side(size, Kind::Color, first)?,
                self.side(size, Kind::Distance, first)?,
            ];
            if let Some(pair) = &mut self.pair {
                pair.layers = Some(layers);
            }
        }
        if let Some(pair) = &self.pair
            && let Some([distance, ..]) = &pair.layers
        {
            self.gl.measure(&distance.gl, depth)?;
            self.gl.keep(&pair.game.gl);
        }
        Ok(())
    }

    /// The game draws what its hand is made of until `leave_hand`. `sheet` is the
    /// size of the block pictures.
    pub fn enter_hand(&mut self, sheet: [u32; 2]) -> Result<(), String> {
        let Some(size) = self.pair.as_ref().map(|p| p.size) else {
            return Err("The hand came before the world.".into());
        };
        if self.pair.as_ref().is_some_and(|p| p.parts.is_none()) {
            self.gl.forget_errors();
            let first = wgpu::TextureUses::RESOURCE;
            let parts = [
                self.side(size, Kind::Numbers, first)?,
                self.side(size, Kind::Color, first)?,
            ];
            if let Some(pair) = &mut self.pair {
                pair.parts = Some(parts);
            }
        }
        if let Some([parts, bare]) = self.pair.as_ref().and_then(|p| p.parts.as_ref()) {
            self.gl.enter_hand([&parts.gl, &bare.gl], sheet)?;
            self.handed = true;
        }
        Ok(())
    }
    pub fn shimmer(&self, on: bool) {
        self.gl.shimmer(on);
    }
    pub fn leave_hand(&self) {
        self.gl.leave_hand();
    }

    /// The game draws as the sun sees it until `leave_sun`.
    pub fn enter_sun(&mut self, size: u32) -> Result<(), String> {
        if self.casts.as_ref().is_none_or(|c| c.0 != size) {
            if let Some((_, old)) = self.casts.take() {
                self.gl.finish();
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(text)?;
                self.gl.delete(&old.gl);
            }
            self.gl.forget_errors();
            let side = self.side([size; 2], Kind::Distance, wgpu::TextureUses::RESOURCE)?;
            self.casts = Some((size, side));
        }
        self.gl.enter_sun(size as i32)
    }
    pub fn leave_sun(&mut self) -> Result<(), String> {
        self.gl.leave_sun(self.casts.as_ref().map(|c| &c.1.gl))?;
        self.cast = true;
        Ok(())
    }

    /// Draw the world around what the game drew itself. Everything since `keep`
    /// is the hand, with its own numbers for `depth`.
    pub fn around(
        &mut self,
        depth: [f32; 2],
        draw: impl FnOnce(Things, &wgpu::TextureView),
    ) -> Result<(), String> {
        let Some(pair) = &self.pair else {
            return Ok(());
        };
        let Some([distance, hand, hand_distance]) = &pair.layers else {
            return Ok(());
        };
        self.gl.measure(&hand_distance.gl, depth)?;
        self.gl.keep(&hand.gl);
        let casts = self.casts.as_ref().filter(|_| self.cast).map(|c| &c.1);
        let mut all = vec![&pair.game.gl, &distance.gl, &hand.gl, &hand_distance.gl];
        all.extend(casts.map(|c| &c.gl));
        let parts = pair.parts.as_ref().filter(|_| self.handed);
        all.extend(parts.iter().flat_map(|p| p.iter().map(|s| &s.gl)));
        let part = self.clock.part();
        self.gl.hand_over(&all, self.names()[0]);
        self.turn(|| {
            let things = Things {
                world: [pair.game.view.clone(), distance.view.clone()],
                hand: [hand.view.clone(), hand_distance.view.clone()],
                parts: parts.map(|p| p.each_ref().map(|s| s.view.clone())),
                casts: casts.map(|c| c.view.clone()),
            };
            draw(things, &pair.done.view);
        })?;
        self.clock.turn(part);
        self.gl.take_back(&pair.done.gl, self.names()[1], part);
        Ok(())
    }

    /// Draw the blocks of Minecraft's own picture, with the depth of each pixel.
    pub fn blocks(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce([&wgpu::TextureView; 2]),
    ) -> Result<(), String> {
        self.fit(size)?;
        if self.pair.as_ref().is_some_and(|p| p.flat.is_none()) {
            self.gl.forget_errors();
            let (own, game) = (
                wgpu::TextureUses::UNINITIALIZED,
                wgpu::TextureUses::RESOURCE,
            );
            let flat = [
                self.side(size, Kind::Color, own)?,
                self.side(size, Kind::Distance, own)?,
                self.side(size, Kind::Distance, game)?,
                self.side(size, Kind::Color, own)?,
            ];
            if let Some(pair) = &mut self.pair {
                pair.flat = Some(flat);
            }
        }
        let Some([color, depth, ..]) = self.pair.as_ref().and_then(|p| p.flat.as_ref()) else {
            return Ok(());
        };
        let part = self.clock.part();
        self.gl.hand_over(&[], self.names()[0]);
        self.turn(|| draw([&color.view, &depth.view]))?;
        self.clock.turn(part);
        self.gl
            .lay(&color.gl, Some(&depth.gl), Some(self.names()[1]), part)
    }
    /// Draw what is clear in it over everything the game has drawn by now. `draw`
    /// gets how deep that is and the picture to fill.
    pub fn water(
        &mut self,
        draw: impl FnOnce(&wgpu::TextureView, &wgpu::TextureView),
    ) -> Result<(), String> {
        let Some([_, _, there, water]) = self.pair.as_ref().and_then(|p| p.flat.as_ref()) else {
            return Err("The water came before the blocks.".into());
        };
        self.gl.measure(&there.gl, [0.; 2])?;
        let part = self.clock.part();
        self.gl.hand_over(&[&there.gl], self.names()[0]);
        self.turn(|| draw(&there.view, &water.view))?;
        self.clock.turn(part);
        self.gl.lay(&water.gl, None, Some(self.names()[1]), part)
    }

    /// Whether `layer` has one of this size to show again.
    pub fn has_layer(&self, size: [u32; 2]) -> bool {
        let pair = self.pair.as_ref().filter(|p| p.size == size);
        pair.is_some_and(|p| p.layer.is_some())
    }
    /// Lay a picture that is clear where nothing is over what the game has drawn. Without
    /// `draw` that is the last one again, and the two devices don't have to take turns.
    pub fn layer(
        &mut self,
        size: [u32; 2],
        draw: Option<impl FnOnce(&wgpu::TextureView)>,
    ) -> Result<(), String> {
        self.fit(size)?;
        if draw.is_some() && !self.has_layer(size) {
            self.gl.forget_errors();
            let made = self.side(size, Kind::Color, wgpu::TextureUses::UNINITIALIZED)?;
            if let Some(pair) = &mut self.pair {
                pair.layer = Some(made);
            }
        }
        let Some(layer) = self.pair.as_ref().and_then(|p| p.layer.as_ref()) else {
            return Ok(());
        };
        let part = self.clock.part();
        let mut done = None;
        if let Some(draw) = draw {
            self.gl.hand_over(&[], self.names()[0]);
            self.turn(|| {
                self.clock.alone(Some(part));
                draw(&layer.view);
                self.clock.alone(None);
            })?;
            done = Some(self.names()[1]);
        }
        self.gl.lay(&layer.gl, None, done, part)
    }

    /// The last picture of `layer` once more.
    pub fn again(&self) -> Result<(), String> {
        match self.pair.as_ref().and_then(|p| p.layer.as_ref()) {
            Some(layer) => self.gl.lay(&layer.gl, None, None, self.clock.part()),
            None => Ok(()),
        }
    }

    /// What OpenGL calls the signals, if there are any.
    fn names(&self) -> [Option<u32>; 2] {
        { self.signals.as_ref() }.map_or([None; 2], |s| s.names().map(Some))
    }
    /// Run Kestrel's drawing between the game's and the game's next.
    fn turn(&self, draw: impl FnOnce()) -> Result<(), String> {
        if let Some(signals) = &self.signals {
            signals.before(&self.queue)?;
        }
        draw();
        if let Some(signals) = &self.signals {
            signals.after(&self.queue)?;
        }
        let mut sent = self.sent.borrow_mut();
        sent.push_back(self.queue.submit([]));
        #[cfg(target_os = "macos")]
        {
            let part = self.clock.turn(Part::Card);
            let settled = device::settle(&self.queue);
            self.clock.turn(part);
            settled?;
        }
        // Nothing else slows the game down when its window isn't on the screen.
        let last = self.signals.is_none().then(|| sent.pop_back()).flatten();
        if last.is_some() || sent.len() > WAITING {
            let wait = wgpu::PollType::Wait {
                submission_index: last.or_else(|| sent.pop_front()),
                timeout: Some(Duration::from_secs(1)),
            };
            let part = self.clock.turn(Part::Card);
            let waited = self.device.poll(wait);
            self.clock.turn(part);
            match waited {
                Ok(_) | Err(wgpu::PollError::Timeout) => {}
                Err(e) => return Err(text(e)),
            }
        }
        Ok(())
    }

    /// Draw over the game's current picture. `draw` gets a copy of it and the
    /// picture to fill, which replaces the game's.
    pub fn over(
        &mut self,
        size: [u32; 2],
        draw: impl FnOnce(&wgpu::TextureView, &wgpu::TextureView),
    ) -> Result<(), String> {
        self.fit(size)?;
        let Some(pair) = &self.pair else {
            return Ok(());
        };
        self.gl.keep(&pair.game.gl);
        self.gl.hand_over(&[&pair.game.gl], self.names()[0]);
        let part = self.clock.part();
        self.turn(|| {
            self.clock.alone(Some(part));
            draw(&pair.game.view, &pair.done.view);
            self.clock.alone(None);
        })?;
        self.gl.take_back(&pair.done.gl, self.names()[1], part);
        Ok(())
    }
}
