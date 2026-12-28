//! What the world looked like before the player changed the graphics, beside
//! what it looks like now.

/// The copy stays on the graphics card and goes with the page.
#[derive(Default)]
pub struct Compare {
    held: Option<wgpu::Texture>,
    /// The next frame is the one to compare with.
    pub take: bool,
}

/// How many columns of the older picture show on the left.
fn columns(at: f64, width: u32) -> u32 {
    (at.clamp(0., 1.) * f64::from(width)).round() as u32
}

impl Compare {
    /// `at` is where the theme splits the window: nothing away from the page
    /// about graphics, and below 0 without a comparison. `changed` says that
    /// the player changed something, which this frame doesn't show yet.
    pub fn plan(&mut self, at: Option<f64>, changed: bool, again: bool) {
        match at {
            None => *self = Self::default(),
            Some(at) => {
                self.take = again || self.held.is_none() && (changed || at >= 0.);
            }
        }
    }
    /// Work on the game's finished picture before the menu covers it.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        now: &wgpu::Texture,
        at: Option<f64>,
    ) {
        let size = now.size();
        if self.held.as_ref().is_some_and(|h| h.size() != size) {
            // The window has another size, so the old picture doesn't fit.
            self.held = None;
        }
        let split = at.filter(|at| *at >= 0.);
        self.take |= self.held.is_none() && split.is_some();
        if !self.take && split.is_none() {
            return;
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        if std::mem::take(&mut self.take) {
            let held = self.held.get_or_insert_with(|| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("before"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: now.format(),
                    usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                    texture_binding_view_dimension: None,
                    view_formats: &[],
                })
            });
            encoder.copy_texture_to_texture(now.as_image_copy(), held.as_image_copy(), size);
        }
        let width = split.map_or(0, |at| columns(at, size.width));
        if let Some(held) = self.held.as_ref().filter(|_| width > 0) {
            let part = wgpu::Extent3d { width, ..size };
            encoder.copy_texture_to_texture(held.as_image_copy(), now.as_image_copy(), part);
        }
        queue.submit([encoder.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_older_picture_is_from_before_the_first_change() {
        let mut c = Compare::default();
        c.plan(Some(-1.), false, false);
        assert!(!c.take, "Nothing changed");
        c.plan(Some(-1.), true, false);
        assert!(c.take);
        c.plan(None, true, true);
        assert!(!c.take, "The page is closed");
        assert_eq!(
            [columns(-1., 100), columns(0.5, 101), columns(2., 100)],
            [0, 51, 100]
        );
    }
}
