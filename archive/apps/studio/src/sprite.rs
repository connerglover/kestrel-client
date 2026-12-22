//! Static HUD artwork. Trusted callers supply the mapping, never the PNG.
//! Rectangles use [left, top, width, height] in top-left coordinates.
use png::{BitDepth, ColorType, DecodeOptions, Decoder, Limits, Transformations};
use std::{
    io::{self, Cursor, Error, ErrorKind::InvalidData},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_FILE: usize = 4 << 20;
const MAX_SIDE: u32 = 2048;
static NEXT_ATLAS: AtomicU64 = AtomicU64::new(1);

pub struct SpriteAtlas {
    id: u64,
    size: [u32; 2],
    rgba: Vec<u8>,
}

/// A trusted registration. Change the ID whenever slot identities, order or
/// positions change, even if the logical dimensions stay the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelLayout {
    pub id: u64,
    pub size: [u32; 2],
}

/// Keep the placement used for drawing alongside the presented frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    atlas_id: u64,
    rect: [f32; 4],
    uv: [f32; 4],
    layout: Option<PanelLayout>,
}

impl SpriteAtlas {
    /// Decode one static PNG on the loading thread. The resource resolver
    /// must exclude animated sidecars before calling this method.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() > MAX_FILE {
            return Err(Error::new(InvalidData, "HUD artwork exceeds 4 MiB"));
        }
        let mut input = Cursor::new(bytes);
        let mut options = DecodeOptions::default();
        options.set_ignore_text_chunk(true);
        options.set_ignore_iccp_chunk(true);
        options.set_ignore_checksums(false);
        options.set_skip_ancillary_crc_failures(false);
        let mut decoder = Decoder::new_with_options(&mut input, options);
        decoder.set_limits(Limits { bytes: 8 << 20 });
        decoder.set_transformations(Transformations::ALPHA | Transformations::STRIP_16);
        let (w, h) = decoder.read_header_info()?.size();
        if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
            return Err(Error::new(
                InvalidData,
                "Expected 1–2048 px per HUD atlas axis",
            ));
        }
        let mut reader = decoder.read_info()?;
        if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
            return Err(Error::new(InvalidData, "Animated HUD PNGs are unsupported"));
        }
        let channels = match reader.output_color_type() {
            (ColorType::Rgba, BitDepth::Eight) => 4,
            (ColorType::GrayscaleAlpha, BitDepth::Eight) => 2,
            _ => return Err(Error::new(InvalidData, "Unexpected HUD pixel format")),
        };
        // The side limits bound our own output allocation to 16 MiB, separate
        // from the decoder's budget. Expand grayscale in place from the end.
        let pixels = (w * h) as usize;
        if reader.output_buffer_size() != Some(pixels * channels) {
            return Err(Error::new(InvalidData, "Unexpected HUD buffer size"));
        }
        let mut rgba = vec![0; pixels * 4];
        let frame = reader.next_frame(&mut rgba)?;
        if (frame.width, frame.height) != (w, h) || frame.buffer_size() != pixels * channels {
            return Err(Error::new(InvalidData, "Unexpected HUD frame size"));
        }
        reader.finish()?;
        if input.position() != bytes.len() as u64 {
            return Err(Error::new(InvalidData, "Trailing data after HUD PNG"));
        }
        if channels == 2 {
            for i in (0..pixels).rev() {
                let gray = rgba[i * 2];
                let alpha = rgba[i * 2 + 1];
                rgba[i * 4..][..4].copy_from_slice(&[gray, gray, gray, alpha]);
            }
        }
        let id = NEXT_ATLAS
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| Error::other("HUD atlas identities exhausted"))?;
        Ok(Self {
            id,
            size: [w, h],
            rgba,
        })
    }

    /// Process-local identity survives moves and device recreation. A reload
    /// always gets a new ID, even if its dimensions are unchanged.
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Tightly packed rows, straight alpha, RGBA8.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Explicit texel crop of a known decorative sprite. No hit registration.
    pub fn crop(&self, [x, y, w, h]: [u32; 4], rect: [f32; 4]) -> Option<Placement> {
        let [width, height] = self.size;
        if w == 0
            || h == 0
            || x.checked_add(w)? > width
            || y.checked_add(h)? > height
            || !valid(rect)
        {
            return None;
        }
        let [width, height] = self.size.map(|n| n as f32);
        Some(Placement {
            atlas_id: self.id,
            rect,
            uv: [
                x as f32 / width,
                y as f32 / height,
                w as f32 / width,
                h as f32 / height,
            ],
            layout: None,
        })
    }

    /// Draw the entire image over the existing host panel. Fall back to the
    /// theme on any mismatch instead of stretching, splitting or moving slots.
    pub fn panel(
        &self,
        registered: PanelLayout,
        current: PanelLayout,
        rect: [f32; 4],
    ) -> Option<Placement> {
        let [w, h] = current.size;
        let [width, height] = self.size;
        if registered != current
            || w == 0
            || h == 0
            || !valid(rect)
            || u64::from(width) * u64::from(h) != u64::from(height) * u64::from(w)
        {
            return None;
        }
        // Permit rounding of the two independently computed display extents.
        let sx = rect[2] / w as f32;
        let sy = rect[3] / h as f32;
        if !sx.is_normal() || !sy.is_normal() || (sx - sy).abs() > sx.max(sy) * f32::EPSILON {
            return None;
        }
        Some(Placement {
            atlas_id: self.id,
            rect,
            uv: [0., 0., 1., 1.],
            layout: Some(current),
        })
    }
}

pub(crate) fn valid([x, y, w, h]: [f32; 4]) -> bool {
    [x, y, w, h, x + w, y + h].into_iter().all(f32::is_finite) && x + w > x && y + h > y
}

pub(crate) fn contains([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> bool {
    px >= x && py >= y && px < x + w && py < y + h
}

impl Placement {
    pub fn atlas_id(self) -> u64 {
        self.atlas_id
    }

    pub fn rect(self) -> [f32; 4] {
        self.rect
    }

    /// Normalized texture origin and extent.
    pub fn uv(self) -> [f32; 4] {
        self.uv
    }

    pub fn layout(self) -> Option<PanelLayout> {
        self.layout
    }

    /// Convert to panel-local coordinates only. The host must verify the
    /// presented frame, session and layout are current before hit testing its
    /// own slots. Pass the effective visible clip in the same space as rect.
    pub fn logical_pointer(
        self,
        point: [f32; 2],
        clip: [f32; 4],
        focused: bool,
    ) -> Option<[f32; 2]> {
        let layout = self.layout?;
        if !focused || !valid(clip) || !contains(clip, point) || !contains(self.rect, point) {
            return None;
        }
        let [x, y, w, h] = self.rect;
        let [width, height] = layout.size.map(|n| n as f32);
        let local = [(point[0] - x) / w * width, (point[1] - y) / h * height];
        contains([0., 0., width, height], local).then_some(local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png([width, height]: [u32; 2], color: ColorType, pixels: &[u8], animated: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        if animated {
            encoder.set_animated(1, 0).unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        bytes
    }

    fn sample_atlas() -> SpriteAtlas {
        SpriteAtlas::decode(&png([8, 4], ColorType::Rgba, &[0; 8 * 4 * 4], false)).unwrap()
    }

    const LAYOUT: PanelLayout = PanelLayout {
        id: 13,
        size: [20, 10],
    };
    const RECT: [f32; 4] = [-5., 10., 40., 20.];

    #[test]
    fn static_png_preserves_straight_alpha_and_assigns_a_new_identity_on_reload() {
        let input = [1, 29, 255, 40, 100, 70, 0, 0];
        let bytes = png([2, 1], ColorType::Rgba, &input, false);
        let atlas = SpriteAtlas::decode(&bytes).unwrap();
        assert_eq!(atlas.size(), [2, 1]);
        assert_eq!(atlas.rgba(), input);
        assert_ne!(atlas.id(), SpriteAtlas::decode(&bytes).unwrap().id());

        let gray_alpha = [20, 40, 200, 0];
        let atlas =
            SpriteAtlas::decode(&png([1, 2], ColorType::GrayscaleAlpha, &gray_alpha, false))
                .unwrap();
        assert_eq!(atlas.size(), [1, 2]);
        assert_eq!(atlas.rgba(), [20, 20, 20, 40, 200, 200, 200, 0]);

        let rgb = [153, 176, 88];
        let atlas = SpriteAtlas::decode(&png([1, 1], ColorType::Rgb, &rgb, false)).unwrap();
        assert_eq!(atlas.rgba(), [153, 176, 88, 255]);
    }

    #[test]
    fn rejects_malformed_trailing_and_animated_pngs() {
        let pixel = [50, 100, 70, 255];
        let bytes = png([1, 1], ColorType::Rgba, &pixel, false);
        assert!(SpriteAtlas::decode(b"invalid png").is_err());
        assert!(SpriteAtlas::decode(&bytes[..bytes.len() - 1]).is_err());

        let mut bad_crc = bytes.clone();
        *bad_crc.last_mut().unwrap() ^= 1;
        assert!(SpriteAtlas::decode(&bad_crc).is_err());

        let mut trailing = bytes;
        trailing.push(0);
        assert!(SpriteAtlas::decode(&trailing).is_err());

        let animated = png([1, 1], ColorType::Rgba, &pixel, true);
        assert!(SpriteAtlas::decode(&animated).is_err());
    }

    #[test]
    fn enforces_file_size_and_both_axis_limits() {
        let row = vec![0; (MAX_SIDE as usize + 1) * 4];
        let bytes = png([MAX_SIDE, 1], ColorType::Rgba, &row[4..], false);
        assert_eq!(SpriteAtlas::decode(&bytes).unwrap().size(), [MAX_SIDE, 1]);

        for size in [[MAX_SIDE + 1, 1], [1, MAX_SIDE + 1]] {
            let bytes = png(size, ColorType::Rgba, &row, false);
            let error = SpriteAtlas::decode(&bytes).err().unwrap();
            assert!(error.to_string().contains("1–2048 px"));
        }

        let mut oversized = bytes;
        oversized.resize(MAX_FILE + 1, 0);
        let error = SpriteAtlas::decode(&oversized).err().unwrap();
        assert_eq!(error.to_string(), "HUD artwork exceeds 4 MiB");
    }

    #[test]
    fn explicit_crop_normalizes_texel_bounds_and_disables_hits() {
        let atlas = sample_atlas();
        let placement = atlas.crop([2, 1, 6, 3], RECT).unwrap();
        assert_eq!(placement.uv(), [0.25, 0.25, 0.75, 0.75]);
        assert_eq!(placement.atlas_id(), atlas.id());
        assert_eq!(placement.rect(), RECT);
        assert_eq!(placement.layout(), None);
        assert_eq!(placement.logical_pointer([0., 12.], RECT, true), None);

        for crop in [
            [0, 0, 0, 1],
            [0, 0, 1, 0],
            [7, 0, 2, 1],
            [0, 3, 1, 2],
            [u32::MAX, 0, 1, 1],
            [0, u32::MAX, 1, 1],
        ] {
            assert!(atlas.crop(crop, RECT).is_none(), "{crop:?}");
        }
    }

    #[test]
    fn whole_panel_requires_current_registration_and_uniform_scaling() {
        let atlas = sample_atlas();
        let placement = atlas.panel(LAYOUT, LAYOUT, RECT).unwrap();
        assert_eq!(placement.layout(), Some(LAYOUT));
        assert_eq!(placement.rect(), RECT);
        assert_eq!(placement.uv(), [0., 0., 1., 1.]);

        let newer = PanelLayout { id: 14, ..LAYOUT };
        assert!(atlas.panel(LAYOUT, newer, RECT).is_none());
        for size in [[0, 10], [20, 0], [20, 11], [40, 20]] {
            let changed = PanelLayout { size, ..LAYOUT };
            assert!(atlas.panel(LAYOUT, changed, RECT).is_none());
        }
        let wrong_aspect = PanelLayout {
            size: [20, 11],
            ..LAYOUT
        };
        assert!(
            atlas
                .panel(wrong_aspect, wrong_aspect, [0., 0., 40., 22.])
                .is_none()
        );
        assert!(atlas.panel(LAYOUT, LAYOUT, [-5., 10., 40., 19.]).is_none());
    }

    #[test]
    fn maps_only_focused_points_inside_the_panel_and_clip() {
        let placement = sample_atlas().panel(LAYOUT, LAYOUT, RECT).unwrap();
        let clip = [0., 12., 40., 15.];
        assert_eq!(
            placement.logical_pointer([-5., 10.], RECT, true),
            Some([0., 0.])
        );
        assert_eq!(
            placement.logical_pointer([0., 12.], clip, true),
            Some([2.5, 1.])
        );
        assert_eq!(
            placement.logical_pointer([15., 20.], clip, true),
            Some([10., 5.])
        );
        assert_eq!(placement.logical_pointer([15., 20.], clip, false), None);
        for point in [[-1., 20.], [0., 11.], [34., 27.], [35., 20.]] {
            assert_eq!(placement.logical_pointer(point, clip, true), None);
        }
        for point in [[35., 20.], [15., 30.]] {
            assert_eq!(placement.logical_pointer(point, RECT, true), None);
        }
    }

    #[test]
    fn rejects_nonfinite_degenerate_and_unrepresentable_rectangles() {
        let atlas = sample_atlas();
        let placement = atlas.panel(LAYOUT, LAYOUT, RECT).unwrap();
        for rect in [
            [f32::NAN, 0., 40., 20.],
            [0., 0., 40., f32::INFINITY],
            [f32::MAX, 0., f32::MAX, 20.],
            [f32::MAX, 0., 40., 20.],
            [0., 0., -40., 20.],
            [0., 0., 40., 0.],
        ] {
            assert!(atlas.crop([0, 0, 1, 1], rect).is_none(), "{rect:?}");
            assert!(atlas.panel(LAYOUT, LAYOUT, rect).is_none(), "{rect:?}");
            assert_eq!(placement.logical_pointer([15., 20.], rect, true), None);
        }
        for point in [[f32::NAN, 20.], [15., f32::NEG_INFINITY]] {
            assert_eq!(placement.logical_pointer(point, RECT, true), None);
        }
    }
}
