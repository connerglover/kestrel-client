//! CPU-side material preparation. Call outside the frame loop with host-supplied data.
use crate::animation::Timeline;
use png::{BitDepth, ColorType, DecodeOptions, Decoder, Limits, Transformations};
use std::io::{self, Cursor, Error, ErrorKind::InvalidData};
use std::sync::Arc;

const MAX_FILE: usize = 4 << 20;
const MAX_INPUT: usize = 32 << 20;
const MAX_LAYERS_BYTES: usize = 64 << 20;

/// Only the host decides which IDs may expose adjacent surfaces. A resource
/// pack cannot punch holes in an opaque wall by changing a texture.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Coverage {
    open: [u64; 4],
    blend: [u64; 4],
}

impl Coverage {
    #[cfg(test)]
    pub fn new(ids: &[u8]) -> io::Result<Self> {
        Self::from_lists(ids, &[])
    }

    pub fn from_lists(cutouts: &[u8], blended: &[u8]) -> io::Result<Self> {
        let mut mask = Self::default();
        for &id in cutouts.iter().chain(blended) {
            if id == 0 || mask.contains(id) {
                return Err(Error::new(InvalidData, "zero or duplicate coverage ID"));
            }
            mask.open[usize::from(id / 64)] |= 1 << (id % 64);
        }
        for &id in blended {
            mask.blend[usize::from(id / 64)] |= 1 << (id % 64);
        }
        Ok(mask)
    }

    pub fn contains(self, id: u8) -> bool {
        self.open[usize::from(id / 64)] & (1 << (id % 64)) != 0
    }

    pub fn blended(self, id: u8) -> bool {
        self.blend[usize::from(id / 64)] & (1 << (id % 64)) != 0
    }
    pub fn has_blend(self) -> bool {
        self.blend != [0; 4]
    }
    pub fn has_cutout(self) -> bool {
        self.open != self.blend
    }
}

pub(crate) struct Track {
    pub id: usize,
    first: u32,
    timeline: Timeline,
}
impl Track {
    pub fn sample(&self, tick: u64) -> [u32; 4] {
        let [current, next, elapsed, duration] = self.timeline.sample(tick);
        [self.first + current, self.first + next, elapsed, duration]
    }
}

/// Tightly packed, top-to-bottom sRGB RGBA8 layers. Layer zero is white so
/// that an unassigned cell keeps its palette color when sampled.
pub struct Materials {
    pub(crate) coverage: Coverage,
    pub(crate) side: u32,
    pub(crate) layers: Vec<u8>,
    pub(crate) lookup: [u32; 256],
    pub(crate) tracks: Arc<[Track]>,
    // Top ID, bottom ID, optional packed sRGB tint, uniform padding.
    pub(crate) faces: Box<[[u32; 4]; 256]>,
}

impl Default for Materials {
    fn default() -> Self {
        Self {
            coverage: Coverage::default(),
            side: 1,
            layers: vec![255; 4],
            lookup: [0; 256],
            tracks: Arc::default(),
            faces: Box::new(std::array::from_fn(|id| [id as u32, id as u32, 0, 0])),
        }
    }
}

impl Materials {
    /// Select opaque materials for +Y and -Y. Sides retain the cell ID.
    /// A missing tile samples white. Selection is one hop and cannot change
    /// mesh coverage. Zero and the diagnostic slot (255) are reserved.
    pub fn set_faces(&mut self, cell: u8, top: u8, bottom: u8) -> io::Result<()> {
        if [cell, top, bottom]
            .into_iter()
            .any(|id| matches!(id, 0 | 255) || self.coverage.contains(id))
        {
            return Err(Error::new(
                InvalidData,
                "reserved or non-opaque face material",
            ));
        }
        self.faces[cell as usize][..2].copy_from_slice(&[top.into(), bottom.into()]);
        Ok(())
    }

    /// Replace palette RGB wherever this material is selected, including for
    /// untextured faces. Zero is empty. Texture alpha and cell light are separate.
    pub fn set_tint(&mut self, id: u8, [r, g, b]: [u8; 3]) {
        if id != 0 {
            self.faces[id as usize][2] = u32::from_le_bytes([r, g, b, 255]);
        }
    }

    /// Decode one static, opaque PNG per supplied cell ID (1–255), in input order.
    /// Supply square sRGB images in power-of-two sizes up to 512. Smaller tiles
    /// repeat each texel to match the largest. Input is limited to 4 MiB
    /// per PNG and 32 MiB total. The array including white is limited to 64 MiB.
    pub fn decode<'a>(entries: impl IntoIterator<Item = (u8, &'a [u8])>) -> io::Result<Self> {
        Self::decode_pack(entries.into_iter().map(|(id, data)| (id, data, None)))
    }

    /// Prepare static squares and vertical strips with local .png.mcmeta.
    /// The complete array including fallback is limited to 256 physical layers.
    pub fn decode_pack<'a>(
        entries: impl IntoIterator<Item = (u8, &'a [u8], Option<&'a [u8]>)>,
    ) -> io::Result<Self> {
        Self::decode_with_cutouts(entries, &[])
    }

    /// Host-approved IDs use alpha testing at 50% coverage, including on
    /// interpolated animation frames. Every other pixel must be fully opaque.
    pub fn decode_with_cutouts<'a>(
        entries: impl IntoIterator<Item = (u8, &'a [u8], Option<&'a [u8]>)>,
        cutouts: &[u8],
    ) -> io::Result<Self> {
        Self::decode_with_alpha(entries, cutouts, &[])
    }

    /// Disjoint host-owned lists. Blended cells transmit light through the
    /// front face, with no internal surface between cells of the same ID.
    pub fn decode_with_alpha<'a>(
        entries: impl IntoIterator<Item = (u8, &'a [u8], Option<&'a [u8]>)>,
        cutouts: &[u8],
        blended: &[u8],
    ) -> io::Result<Self> {
        Self::decode_with_masks(entries, cutouts, blended, &[])
    }

    /// Supply original 8×8 alpha masks for untextured open cells. Identical
    /// masks share an array layer, with the host tint supplying RGB. Coverage
    /// remains stable when an override is installed or removed.
    pub fn decode_with_masks<'a>(
        entries: impl IntoIterator<Item = (u8, &'a [u8], Option<&'a [u8]>)>,
        cutouts: &[u8],
        blended: &[u8],
        masks: &[(u8, [u8; 64])],
    ) -> io::Result<Self> {
        let mut materials = Self {
            coverage: Coverage::from_lists(cutouts, blended)?,
            ..Self::default()
        };
        let mut images = Vec::new();
        let mut total = 0;
        for (id, bytes, metadata) in entries {
            let layer = &mut materials.lookup[id as usize];
            if id == 0 || *layer != 0 {
                return Err(Error::new(InvalidData, "zero or duplicate material ID"));
            }
            let extra = metadata.map_or(0, |meta| meta.len());
            if bytes.len() > MAX_FILE || extra > 65536 || total + bytes.len() + extra > MAX_INPUT {
                return Err(Error::new(InvalidData, "material input exceeds byte limit"));
            }
            total += bytes.len() + extra;
            images.push((id, bytes, metadata));
            *layer = images.len() as u32;
        }

        let mut unique = Vec::new();
        for (id, mask) in masks {
            let slot = &mut materials.lookup[usize::from(*id)];
            if !materials.coverage.contains(*id) || *slot != 0 {
                return Err(Error::new(InvalidData, "invalid or duplicate alpha mask"));
            }
            let layer = unique.iter().position(|m| m == mask).unwrap_or_else(|| {
                unique.push(*mask);
                unique.len() - 1
            });
            *slot = (layer + 1) as u32;
            materials.side = 8;
        }
        if cutouts
            .iter()
            .chain(blended)
            .any(|&id| materials.lookup[id as usize] == 0)
        {
            return Err(Error::new(InvalidData, "missing alpha material"));
        }
        let mut count = 1 + unique.len();
        let mut tracks = Vec::new();
        // Size every layer before allocating. One high-res override can raise
        // the storage requirement for all the lower-resolution fallbacks.
        for &(id, bytes, metadata) in &images {
            let mut header =
                Decoder::new_with_limits(Cursor::new(bytes), Limits { bytes: MAX_FILE });
            let (side, height) = header.read_header_info()?.size();
            if side > 512 || !side.is_power_of_two() || height == 0 || !height.is_multiple_of(side)
            {
                return Err(Error::new(InvalidData, "invalid material dimensions"));
            }
            let frames = height / side;
            if frames > 255 || count + frames as usize > 256 {
                return Err(Error::new(InvalidData, "too many texture layers"));
            }
            materials.lookup[id as usize] = count as u32;
            if let Some(meta) = metadata {
                let timeline = Timeline::parse(meta, frames)?;
                if frames > 1 {
                    tracks.push(Track {
                        id: id as usize,
                        first: count as u32,
                        timeline,
                    });
                }
            } else if frames != 1 {
                return Err(Error::new(
                    InvalidData,
                    "vertical strip requires animation metadata",
                ));
            }
            count += frames as usize;
            materials.side = materials.side.max(side);
        }
        materials.tracks = tracks.into();
        let stride = (materials.side * materials.side * 4) as usize;
        if count * stride > MAX_LAYERS_BYTES {
            return Err(Error::new(InvalidData, "material array exceeds byte limit"));
        }
        materials.layers = vec![255; count * stride];
        let side = materials.side as usize;
        for (mask, layer) in unique
            .iter()
            .zip(materials.layers[stride..].chunks_exact_mut(stride))
        {
            for (i, pixel) in layer.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (i % side) * 8 / side;
                let y = (i / side) * 8 / side;
                pixel[3] = mask[y * 8 + x];
            }
        }
        let mut scratch = Vec::new();
        let mut small = Vec::new();
        let mut options = DecodeOptions::default();
        options.set_ignore_text_chunk(true);
        options.set_ignore_iccp_chunk(true);
        options.set_ignore_checksums(false);
        options.set_skip_ancillary_crc_failures(false);
        for (id, bytes, _) in images {
            let mut input = Cursor::new(bytes);
            let mut decoder = Decoder::new_with_options(&mut input, options.clone());
            decoder.set_limits(Limits { bytes: MAX_FILE });
            decoder.set_transformations(Transformations::ALPHA);
            let start = materials.lookup[id as usize] as usize * stride;
            let mut reader = decoder.read_info()?;
            if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
                return Err(Error::new(
                    InvalidData,
                    "APNG is unsupported, supply a vertical texture strip",
                ));
            }
            let size = reader.output_buffer_size().ok_or(InvalidData)?;
            if size > 16 << 20 {
                return Err(Error::new(
                    InvalidData,
                    "texture decode scratch limit exceeded",
                ));
            }
            scratch.resize(size, 0);
            let frame = reader.next_frame(&mut scratch)?;
            reader.finish()?;
            if input.position() != bytes.len() as u64 {
                return Err(Error::new(InvalidData, "trailing data after material"));
            }
            let len = stride * (frame.height / frame.width) as usize;
            let target = &mut materials.layers[start..start + len];
            let cutout = materials.coverage.contains(id);
            if frame.width == materials.side {
                copy_pixels(&frame, &scratch, target, cutout)?;
            } else {
                let width = frame.width as usize;
                small.resize(width * frame.height as usize * 4, 0);
                copy_pixels(&frame, &scratch, &mut small, cutout)?;
                let side = materials.side as usize;
                let factor = side / width;
                for (y, row) in target.chunks_exact_mut(side * 4).enumerate() {
                    let start = (y / factor) * width * 4;
                    for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let from = start + (x / factor) * 4;
                        pixel.copy_from_slice(&small[from..from + 4]);
                    }
                }
            }
        }
        Ok(materials)
    }
}

fn copy_pixels(
    frame: &png::OutputInfo,
    pixels: &[u8],
    target: &mut [u8],
    cutout: bool,
) -> io::Result<()> {
    // ALPHA expands palette and transparency. Keep both bytes of 16-bit alpha
    // through validation. Stripping to 8 bits first would accept 0xfffe.
    let step = match frame.bit_depth {
        BitDepth::Eight => 1,
        BitDepth::Sixteen => 2,
        _ => return Err(Error::new(InvalidData, "unsupported material depth")),
    };
    let channels = match frame.color_type {
        ColorType::Rgba => 4,
        ColorType::GrayscaleAlpha => 2,
        _ => return Err(Error::new(InvalidData, "unsupported material format")),
    };
    let (output, _) = target.as_chunks_mut::<4>();
    if pixels.len() != output.len() * channels * step {
        return Err(Error::new(InvalidData, "unexpected material pixel count"));
    }
    for (src, dst) in pixels.chunks_exact(channels * step).zip(output) {
        let alpha = &src[(channels - 1) * step..];
        if !cutout && alpha.iter().any(|&a| a != 255) {
            return Err(Error::new(InvalidData, "materials must be opaque"));
        }
        let rgb = if channels == 2 {
            [src[0]; 3]
        } else {
            [src[0], src[step], src[step * 2]]
        };
        dst[..3].copy_from_slice(&rgb);
        dst[3] = alpha[0];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(
        width: u32,
        height: u32,
        pixels: &[u8],
        configure: impl FnOnce(&mut png::Encoder<&mut Vec<u8>>),
    ) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        configure(&mut encoder);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        file
    }

    fn gray(width: u32, height: u32) -> Vec<u8> {
        encode(width, height, &vec![123; (width * height) as usize], |_| {})
    }

    #[test]
    fn fallback_masks_share_storage_without_changing_other_layers() {
        let png = gray(16, 16);
        let tile = [(4, png.as_slice(), None)];
        let mask = std::array::from_fn(|i| (3 * i) as u8);
        let masks = [(1, mask), (2, mask), (3, [22; 64])];
        let m = Materials::decode_with_masks(tile, &[1], &[2, 3], &masks).unwrap();
        assert_eq!(m.lookup[..5], [0, 1, 1, 2, 3]);
        let stride = 16 * 16 * 4;
        assert_eq!(m.layers.len(), 4 * stride);
        for (i, pixel) in m.layers[stride..2 * stride]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            assert_eq!(*pixel, [255, 255, 255, mask[(i / 32) * 8 + (i % 16) / 2]]);
        }
        assert_eq!(&m.layers[2 * stride..2 * stride + 4], &[255, 255, 255, 22]);
        assert_eq!(&m.layers[3 * stride..3 * stride + 4], &[123, 123, 123, 255]);
        assert!(Materials::decode_with_masks(tile, &[1], &[], &masks).is_err());
        assert!(Materials::decode_with_masks(tile, &[4], &[], &[(4, mask)]).is_err());
        assert!(Materials::decode_with_masks([], &[1], &[], &[(1, mask); 2]).is_err());
        assert!(Materials::decode_with_masks([], &[], &[1], &[]).is_err());
    }

    #[test]
    fn empty_and_unmapped_cells_use_white() {
        for m in [Materials::default(), Materials::decode([]).unwrap()] {
            assert_eq!(m.side, 1);
            assert_eq!(m.lookup, [0; 256]);
            assert_eq!(m.layers, [255; 4]);
        }
        let rgb = encode(2, 2, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], |e| {
            e.set_color(ColorType::Rgb)
        });
        let gray = gray(2, 2);
        let m = Materials::decode([(255, rgb.as_slice()), (1, &gray)]).unwrap();
        assert_eq!(m.side, 2);
        assert_eq!(
            (m.lookup[0], m.lookup[1], m.lookup[2], m.lookup[255]),
            (0, 2, 0, 1)
        );
        assert_eq!(&m.layers[..16], &[255; 16]);
        assert_eq!(
            &m.layers[16..32],
            &[1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]
        );
        assert_eq!(&m.layers[32..], &[123, 123, 123, 255].repeat(4));
    }

    #[test]
    fn face_selection_preserves_tints_and_rejects_coverage_changes_atomically() {
        let tile = gray(1, 1);
        let entries = [(2, tile.as_slice(), None), (3, tile.as_slice(), None)];
        let mut m = Materials::decode_with_alpha(entries, &[2], &[3]).unwrap();
        for (id, row) in m.faces.iter().enumerate() {
            assert_eq!(*row, [id as u32, id as u32, 0, 0]);
        }
        m.set_tint(1, [0; 3]);
        m.set_faces(1, 254, 4).unwrap();
        m.set_tint(254, [10, 20, 30]);
        m.set_tint(255, [255, 0, 255]);
        m.set_tint(0, [1; 3]);
        assert_eq!(m.faces[0], [0; 4]);
        assert_eq!(m.faces[1], [254, 4, 0xff000000, 0]);
        assert_eq!(m.faces[254], [254, 254, 0xff1e140a, 0]);
        assert_eq!(m.faces[255], [255, 255, 0xffff00ff, 0]);
        let before = m.faces.clone();
        for bad in [0, 2, 3, 255] {
            assert!(m.set_faces(bad, 1, 4).is_err());
            assert!(m.set_faces(1, bad, 4).is_err());
            assert!(m.set_faces(1, 4, bad).is_err());
        }
        assert_eq!(m.faces, before);
    }

    #[test]
    fn all_nonzero_ids_are_available_once() {
        let file = gray(1, 1);
        let m = Materials::decode((1..=255).map(|id| (id, file.as_slice()))).unwrap();
        assert_eq!(m.lookup, std::array::from_fn(|id| id as u32));
        assert_eq!(m.layers.len(), 256 * 4);
        assert!(Materials::decode([(0, file.as_slice())]).is_err());
        assert!(Materials::decode([(5, file.as_slice()); 2]).is_err());
    }

    #[test]
    fn vertical_strip_reserves_physical_layers_before_static_neighbors() {
        let strip = encode(1, 3, &[10, 20, 30], |_| {});
        let still = gray(2, 2);
        let meta = br#"{"animation":{"frames":[2,0,1]}}"#;
        let set = Materials::decode_pack([
            (254, strip.as_slice(), Some(meta.as_slice())),
            (255, &still, None),
        ])
        .unwrap();
        assert_eq!((set.lookup[254], set.lookup[255]), (1, 4));
        let track = &set.tracks[0];
        assert_eq!(track.sample(0), [3, 3, 0, 1]);
        assert_eq!(track.sample(1), [1, 1, 0, 1]);
        assert_eq!(track.sample(2), [2, 2, 0, 1]);
        for (layer, code) in [255, 10, 20, 30, 123].into_iter().enumerate() {
            assert_eq!(
                set.layers[layer * 16..layer * 16 + 16],
                [code, code, code, 255].repeat(4)
            );
        }
    }

    #[test]
    fn invalid_strips_and_physical_overflow_are_rejected() {
        let meta = br#"{"animation":{}}"#;
        let strip = gray(1, 255);
        assert!(Materials::decode([(1, strip.as_slice())]).is_err());
        assert!(Materials::decode_pack([(1, strip.as_slice(), Some(meta.as_slice()))]).is_ok());
        assert!(
            Materials::decode_pack([
                (1, strip.as_slice(), Some(meta.as_slice())),
                (2, &gray(1, 1), None)
            ])
            .is_err()
        );
        for bytes in [gray(1, 256), gray(2, 3)] {
            assert!(
                Materials::decode_pack([(1, bytes.as_slice(), Some(meta.as_slice()))]).is_err()
            );
        }
    }

    #[test]
    fn rejects_invalid_dimensions() {
        for file in [gray(2, 1), gray(3, 3), gray(1024, 1024)] {
            assert!(Materials::decode([(1, file.as_slice())]).is_err());
        }
    }

    #[test]
    fn mixed_size_nearest_preserves_texels_in_both_orders() {
        let tile = encode(2, 2, &[11, 22, 33, 44], |_| {});
        let large = gray(4, 4);
        let mut entries = [(1, tile.as_slice()), (2, large.as_slice())];
        for _ in 0..2 {
            let m = Materials::decode(entries).unwrap();
            let i = m.lookup[1] as usize * 64;
            assert_eq!(m.side, 4);
            assert_eq!(
                m.layers[i..i + 64]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[0])
                    .collect::<Vec<_>>(),
                [
                    11, 11, 22, 22, 11, 11, 22, 22, 33, 33, 44, 44, 33, 33, 44, 44
                ]
            );
            entries.reverse();
        }
        let mut items = vec![(1, large.as_slice()); 64];
        for (i, item) in items.iter_mut().enumerate() {
            item.0 = (i + 1) as u8;
        }
        let high = gray(512, 512);
        items[63].1 = &high;
        assert!(Materials::decode(items).is_err());
    }

    #[test]
    fn checks_compressed_and_expanded_limits_before_decoding_pixels() {
        let input = vec![0; MAX_FILE + 1];
        for result in [
            Materials::decode([(1, input.as_slice())]),
            Materials::decode((1..=9).map(|id| (id, &input[..MAX_FILE]))),
        ] {
            assert_eq!(
                result.err().unwrap().to_string(),
                "material input exceeds byte limit"
            );
        }
        let file = gray(512, 512);
        assert!(Materials::decode([(1, file.as_slice())]).is_ok());
        // 64 supplied layers plus white would retain 65 MiB.
        assert!(Materials::decode((1..=64).map(|id| (id, file.as_slice()))).is_err());
    }

    #[test]
    fn only_explicit_cutouts_retain_alpha_across_resolutions() {
        let tile = encode(1, 1, &[12, 127], |e| e.set_color(ColorType::GrayscaleAlpha));
        let large = gray(2, 2);
        let entries = [(255, tile.as_slice(), None), (1, large.as_slice(), None)];
        for ids in [&[][..], &[0], &[255, 255], &[1], &[255, 3]] {
            assert!(Materials::decode_with_cutouts(entries, ids).is_err());
        }
        let set = Materials::decode_with_cutouts(entries, &[255]).unwrap();
        assert_eq!(set.layers[16..32], [12, 12, 12, 127].repeat(4));
        assert_eq!(set.layers[32..], [123, 123, 123, 255].repeat(4));
    }

    #[test]
    fn validates_transparency_before_downsampling() {
        let rgba16 = |alpha| {
            encode(1, 1, &[12, 1, 34, 2, 56, 3, 255, alpha], |e| {
                e.set_color(ColorType::Rgba);
                e.set_depth(BitDepth::Sixteen);
            })
        };
        let valid = rgba16(255);
        let m = Materials::decode([(1, valid.as_slice())]).unwrap();
        assert_eq!(&m.layers[4..], &[12, 34, 56, 255]);
        let indexed = encode(1, 1, &[0], |e| {
            e.set_color(ColorType::Indexed);
            e.set_palette(vec![9, 8, 7]);
            e.set_trns(vec![0]);
        });
        let rgba = encode(1, 1, &[9, 8, 7, 254], |e| e.set_color(ColorType::Rgba));
        for file in [rgba16(254), indexed, rgba] {
            assert!(Materials::decode([(1, valid.as_slice()), (2, &file)]).is_err());
        }
    }

    #[test]
    fn rejects_animation_truncation_corruption_and_trailing_data() {
        let animated = encode(1, 1, &[7], |e| e.set_animated(1, 0).unwrap());
        assert!(Materials::decode([(1, animated.as_slice())]).is_err());
        let mut file = gray(1, 1);
        let length = file.len();
        for n in 0..length {
            assert!(Materials::decode([(1, &file[..n])]).is_err());
        }
        file.push(0);
        assert!(Materials::decode([(1, file.as_slice())]).is_err());
        file.pop();
        file[length - 1] ^= 1;
        assert!(Materials::decode([(1, file.as_slice())]).is_err());
    }
}
