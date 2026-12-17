//! Share only resolved HUD styles. Imported selectors and variables are never
//! appended directly to a profile. PNG previews have no rendering authority.
use kestrel_store::{BACKGROUND_LIMIT, Backgrounds, pack::ThemeFiles};
use kestrel_styles::Sheet;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{error::Error, io::Cursor, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const IDS: [&str; 2] = ["fps", "keystrokes"];
const PNG_LIMIT: usize = 4 << 20;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u8,
    elements: Vec<String>,
    preview: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    backgrounds: Vec<String>,
}

pub struct Theme {
    manifest: Manifest,
    sheet: Sheet,
    preview: Option<Vec<u8>>,
    backgrounds: Backgrounds,
    digest: [u8; 32],
}

fn elements<'a>(items: impl IntoIterator<Item = &'a str>) -> Result<Vec<&'a str>> {
    let mut ids = Vec::new();
    for id in items {
        if !IDS.contains(&id) || ids.contains(&id) {
            return Err("Choose fps, keystrokes or both once each.".into());
        }
        ids.push(id);
    }
    if ids.is_empty() {
        return Err("Select at least one HUD element.".into());
    }
    ids.sort_unstable();
    Ok(ids)
}

impl Theme {
    /// Build an inert ZIP. Do not include the local profile name, private
    /// comments, hidden rules, references, options or permission state.
    pub fn export(path: &Path, kss: &str, list: &str, image: Option<&[u8]>) -> Result<()> {
        Self::export_with_images(
            path,
            kss,
            list,
            image,
            &Backgrounds::default(),
            [None, None],
        )
    }

    /// Each optional replacement is chosen by the user, never by a KSS path.
    pub fn export_with_images(
        path: &Path,
        kss: &str,
        list: &str,
        image: Option<&[u8]>,
        saved: &Backgrounds,
        replacements: [Option<&[u8]>; 2],
    ) -> Result<()> {
        let ids = elements(list.split(','))?;
        let mut source = kss.to_owned();
        for (id, new) in IDS.into_iter().zip(replacements) {
            if new.is_some() {
                if !ids.contains(&id) {
                    return Err("Select the display before attaching its image.".into());
                }
                source.push_str(&format!("\n#{id} {{ background-image: asset(self); &:pressed {{ background-image: asset(self); }} }}\n"));
            }
        }
        let sheet = Sheet::parse(&source)?;
        let mut assets = [None, None];
        let mut backgrounds = Vec::new();
        for (i, id) in IDS.into_iter().enumerate() {
            if ids.contains(&id) && needs_image(&sheet, id) {
                let raw = match replacements[i] {
                    Some(bytes) => bytes.to_vec(),
                    None => unpack(
                        slot(saved, i)
                            .as_deref()
                            .ok_or("Missing local image for selected display.")?,
                    )?,
                };
                assets[i] = Some(clean_image(&raw)?);
                backgrounds.push(id.to_owned());
            }
        }
        let [fps, keystrokes] = assets;
        let snapshot = sheet.snapshot(&ids)?;
        let preview = image.map(sanitize_png).transpose()?;
        let manifest = Manifest {
            format: if backgrounds.is_empty() { 1 } else { 2 },
            backgrounds,
            elements: ids.into_iter().map(String::from).collect(),
            preview: preview.is_some(),
        };
        ThemeFiles {
            fps,
            keystrokes,
            manifest: serde_json::to_vec_pretty(&manifest)?,
            kss: snapshot.into_bytes(),
            preview,
        }
        .write(path)?;
        Ok(())
    }

    pub fn read(path: &Path) -> Result<Self> {
        let files = ThemeFiles::read(path)?;
        if files.manifest.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
            return Err("Expected a theme.json object.".into());
        }
        let manifest: Manifest =
            serde_json::from_slice(&files.manifest).map_err(|_| "Invalid theme.json fields.")?;
        if !matches!(
            (manifest.format, manifest.backgrounds.is_empty()),
            (1, true) | (2, false)
        ) {
            return Err("Unsupported theme format.".into());
        }
        if manifest.preview != files.preview.is_some() {
            return Err("Missing or undeclared preview.png.".into());
        }
        let ids = elements(manifest.elements.iter().map(String::as_str))?;
        let sheet = Sheet::parse(std::str::from_utf8(&files.kss)?)?;
        if ids.iter().any(|id| !sheet.has_style(id)) {
            return Err("style.kss contains no rules for a declared element.".into());
        }
        let declared = if manifest.backgrounds.is_empty() {
            Vec::new()
        } else {
            elements(manifest.backgrounds.iter().map(String::as_str))?
        };
        let mut backgrounds = Backgrounds::default();
        for (i, raw) in [files.fps.as_ref(), files.keystrokes.as_ref()]
            .into_iter()
            .enumerate()
        {
            let id = IDS[i];
            let needed = ids.contains(&id) && needs_image(&sheet, id);
            if needed != declared.contains(&id) || needed != raw.is_some() {
                return Err(
                    format!("Missing or unexpected {id}.png. Check the manifest and KSS.").into(),
                );
            }
            if let Some(raw) = raw {
                *slot_mut(&mut backgrounds, i) = Some(encode_hex(&clean_image(raw)?));
            }
        }
        let mut hash = Sha256::new();
        hash.update(b"kestrel/hud-theme/v1");
        for file in [&files.manifest, &files.kss]
            .into_iter()
            .chain(files.preview.iter())
            .chain(files.fps.iter())
            .chain(files.keystrokes.iter())
        {
            hash.update((file.len() as u64).to_le_bytes());
            hash.update(file);
        }
        let preview = files.preview.as_deref().map(sanitize_png).transpose()?;
        Ok(Self {
            backgrounds,
            manifest,
            sheet,
            preview,
            digest: hash.finalize().into(),
        })
    }

    pub fn ids(&self) -> &[String] {
        &self.manifest.elements
    }

    pub fn digest(&self) -> &[u8; 32] {
        &self.digest
    }

    pub fn preview(&self) -> Option<&[u8]> {
        self.preview.as_deref()
    }

    pub fn background_ids(&self) -> &[String] {
        &self.manifest.backgrounds
    }

    pub fn overlay_images(&self, base: &Backgrounds, list: &str) -> Result<Backgrounds> {
        let mut merged = base.clone();
        for id in elements(list.split(','))? {
            if !self.ids().iter().any(|item| item == id) {
                return Err("Theme does not contain that display.".into());
            }
            let i = usize::from(id == "keystrokes");
            slot_mut(&mut merged, i).clone_from(slot(&self.backgrounds, i));
        }
        Ok(merged)
    }

    /// Preview and import use the same isolated, typed rules. Even a wildcard
    /// in an imported sheet only affects the explicitly selected IDs.
    pub fn selected(&self, list: &str) -> Result<String> {
        let ids = elements(list.split(','))?;
        if ids
            .iter()
            .any(|&id| !self.ids().iter().any(|item| item == id))
        {
            return Err("This theme does not include the requested element.".into());
        }
        Ok(self.sheet.snapshot(&ids)?)
    }

    pub fn apply(&self, base: &str, list: &str) -> Result<String> {
        let patch = self.selected(list)?;
        let prior = Sheet::parse(base)?;
        let mut merged = base.to_owned();
        if !merged.ends_with(&patch) {
            merged.push('\n');
            merged.push_str(&patch);
        }
        let next = Sheet::parse(&merged)?;
        for id in IDS {
            let expected = if list.split(',').any(|item| item == id) {
                &self.sheet
            } else {
                &prior
            };
            for pressed in [false, true] {
                if next.resolve(id, pressed) != expected.resolve(id, pressed) {
                    return Err("The selected styles could not be transferred exactly.".into());
                }
            }
        }
        Ok(merged)
    }
}

fn slot(images: &Backgrounds, i: usize) -> &Option<String> {
    if i == 0 {
        &images.fps
    } else {
        &images.keystrokes
    }
}
fn slot_mut(images: &mut Backgrounds, i: usize) -> &mut Option<String> {
    if i == 0 {
        &mut images.fps
    } else {
        &mut images.keystrokes
    }
}
fn needs_image(sheet: &Sheet, id: &str) -> bool {
    [false, true]
        .into_iter()
        .any(|state| sheet.resolve(id, state).background_image)
}
fn unpack(hex: &str) -> Result<Vec<u8>> {
    if hex.len() > 2 * BACKGROUND_LIMIT
        || !hex.len().is_multiple_of(2)
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid stored HUD image.".into());
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&hex[i..i + 2], 16)?))
        .collect()
}
fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut encoded, "{byte:02x}").unwrap();
    }
    encoded
}
fn clean_image(raw: &[u8]) -> Result<Vec<u8>> {
    if raw.len() > BACKGROUND_LIMIT {
        return Err("HUD image exceeds 96 KiB.".into());
    }
    let (w, h, color, pixels) = decode(raw, 512)?;
    let bytes = encode(w, h, color, &pixels)?;
    if bytes.len() > BACKGROUND_LIMIT {
        return Err("Re-encoded HUD image exceeds 96 KiB.".into());
    }
    Ok(bytes)
}

/// Sanitize shared profile styles too. Don't send disabled images or ancillary metadata.
pub fn share_images(kss: &str, images: &Backgrounds) -> Result<Backgrounds> {
    let sheet = Sheet::parse(kss)?;
    let mut result = Backgrounds::default();
    for (i, id) in IDS.into_iter().enumerate() {
        if needs_image(&sheet, id) {
            let data = slot(images, i)
                .as_deref()
                .ok_or("Profile style requires a missing HUD image.")?;
            *slot_mut(&mut result, i) = Some(encode_hex(&clean_image(&unpack(data)?)?));
        }
    }
    Ok(result)
}

/// A validated local texture. Decode once when the profile changes.
pub struct HudImage {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}
impl HudImage {
    pub fn load(encoded: &str) -> Result<Self> {
        let bytes = unpack(encoded)?;
        let (w, h, color, pixels) = decode(&bytes, 512)?;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for p in pixels.chunks_exact(color.samples()) {
            rgba.extend_from_slice(&match *p {
                [y] => [y, y, y, 255],
                [y, a] => [y, y, y, a],
                [r, g, b] => [r, g, b, 255],
                [r, g, b, a] => [r, g, b, a],
                _ => return Err("Unsupported HUD image format.".into()),
            });
        }
        Ok(Self { size: [w, h], rgba })
    }
}

// Decode a single bounded image, then encode pixels alone. Never forward
// source metadata or echo arbitrary PNG decoder strings to the terminal.
fn sanitize_png(bytes: &[u8]) -> Result<Vec<u8>> {
    let (w, h, color, pixels) = decode(bytes, 2048)?;
    encode(w, h, color, &pixels)
}

fn decode(bytes: &[u8], side: u32) -> Result<(u32, u32, png::ColorType, Vec<u8>)> {
    const INVALID: &str = "Expected a complete static preview PNG.";
    if bytes.len() > PNG_LIMIT || !static_png_chunks(bytes) {
        return Err(INVALID.into());
    }
    let mut options = png::DecodeOptions::default();
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    options.set_skip_ancillary_crc_failures(false);
    let mut decoder = png::Decoder::new_with_options(Cursor::new(bytes), options);
    decoder.set_limits(png::Limits { bytes: 16 << 20 });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(|_| INVALID)?;
    let (w, h) = (header.width, header.height);
    if w.max(h) > side || w.min(h) == 0 || w * h > 2_097_152 {
        return Err(
            format!("Theme PNG exceeds {side} pixels per side or 2,097,152 pixels total.").into(),
        );
    }
    let mut reader = decoder.read_info().map_err(|_| INVALID)?;
    if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
        return Err(INVALID.into());
    }
    let n = reader
        .output_buffer_size()
        .filter(|&n| n <= 8 << 20)
        .ok_or(INVALID)?;
    let mut pixels = vec![0; n];
    let info = reader.next_frame(&mut pixels).map_err(|_| INVALID)?;
    reader.finish().map_err(|_| INVALID)?;
    pixels.truncate(info.buffer_size());
    Ok((w, h, info.color_type, pixels))
}
fn encode(w: u32, h: u32, color: png::ColorType, pixels: &[u8]) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, w, h);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    if output.len() > PNG_LIMIT {
        return Err("Re-encoded preview exceeds 4 MiB.".into());
    }
    Ok(output)
}

// Check framing beyond the first IEND, which a decoder can stop at. The
// decoder still validates CRCs and interprets the actual image data.
fn static_png_chunks(bytes: &[u8]) -> bool {
    let Some(mut remaining) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
        return false;
    };
    while let Some((header, _)) = remaining.split_first_chunk::<8>() {
        let [a, b, c, d, kind @ ..] = *header;
        let size = u32::from_be_bytes([a, b, c, d]) as usize;
        let Some(tail) = size.checked_add(12).and_then(|end| remaining.get(end..)) else {
            return false;
        };
        match &kind {
            b"acTL" | b"fcTL" | b"fdAT" => return false,
            b"IEND" => return size == 0 && tail.is_empty(),
            _ => remaining = tail,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: &str = "/* Private workspace note */ #fps { x: 24px; } #keystrokes { x: 32px; }";
    const PIXEL: [u8; 4] = [40, 60, 80, 120];

    fn sample_png(w: u32, h: u32, animated: bool, metadata: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, w, h);
        encoder.set_color(png::ColorType::Rgba);
        if animated {
            encoder.set_animated(2, 0).unwrap();
        }
        if metadata {
            encoder
                .add_text_chunk("Comment".into(), "Private photographer note".into())
                .unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        let pixels = PIXEL.repeat((w * h) as usize);
        writer.write_image_data(&pixels).unwrap();
        if animated {
            writer.write_image_data(&pixels).unwrap();
        }
        writer.finish().unwrap();
        bytes
    }

    fn assert_clean_pixels(bytes: &[u8]) {
        assert!(!bytes.windows(4).any(|w| w == b"tEXt"));
        let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
        let mut pixel = [0; 4];
        let info = reader.next_frame(&mut pixel).unwrap();
        assert_eq!((info.width, info.height), (1, 1));
        assert_eq!(pixel, PIXEL);
        reader.finish().unwrap();
    }

    #[test]
    fn export_and_read_strip_private_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let image = sample_png(1, 1, false, true);
        let exported = tmp.path().join("exported.ktheme");
        Theme::export(&exported, STYLE, "fps", Some(&image)).unwrap();
        let files = ThemeFiles::read(&exported).unwrap();
        assert_clean_pixels(files.preview.as_deref().unwrap());
        let kss = std::str::from_utf8(&files.kss).unwrap();
        assert!(!kss.contains("Private workspace note"));
        assert!(!kss.contains("keystrokes"));

        let incoming = tmp.path().join("incoming.ktheme");
        ThemeFiles {
            preview: Some(image),
            ..files
        }
        .write(&incoming)
        .unwrap();
        let theme = Theme::read(&incoming).unwrap();
        assert_eq!(theme.ids(), ["fps"]);
        assert_clean_pixels(theme.preview().unwrap());
        assert_ne!(Theme::read(&exported).unwrap().digest(), theme.digest());
    }

    #[test]
    fn rejects_invalid_manifests_and_preview_mismatches() {
        let tmp = tempfile::tempdir().unwrap();
        for (i, (manifest, with_preview)) in [
            (r#"[1, ["fps"], false]"#, false),
            (
                r#"{"format":1,"elements":["fps"],"preview":false,"token":"private"}"#,
                false,
            ),
            (
                r#"{"format":1,"elements":["fps"],"preview":false,"preview":false}"#,
                false,
            ),
            (r#"{"format":2,"elements":["fps"],"preview":false}"#, false),
            (r#"{"format":1,"elements":[],"preview":false}"#, false),
            (
                r#"{"format":1,"elements":["fps","fps"],"preview":false}"#,
                false,
            ),
            (r#"{"format":1,"elements":["chat"],"preview":false}"#, false),
            (r#"{"format":1,"elements":["fps"]}"#, false),
            (r#"{"format":1,"elements":["fps"],"preview":true}"#, false),
            (r#"{"format":1,"elements":["fps"],"preview":false}"#, true),
        ]
        .into_iter()
        .enumerate()
        {
            let path = tmp.path().join(format!("{i}.ktheme"));
            ThemeFiles {
                fps: None,
                keystrokes: None,
                manifest: manifest.as_bytes().to_vec(),
                kss: STYLE.as_bytes().to_vec(),
                preview: with_preview.then(|| sample_png(1, 1, false, false)),
            }
            .write(&path)
            .unwrap();
            assert!(Theme::read(&path).is_err(), "{manifest}");
        }
    }

    #[test]
    fn rejects_animated_corrupted_trailing_and_oversized_pngs() {
        let valid = sample_png(1, 1, false, false);
        let mut trailing = valid.clone();
        trailing.extend_from_slice(&valid[valid.len() - 12..]);
        let mut corrupt = sample_png(1, 1, false, true);
        let text = corrupt.windows(4).position(|w| w == b"tEXt").unwrap();
        corrupt[text + 5] ^= 1;
        for image in [
            sample_png(1, 1, true, false),
            sample_png(2049, 1, false, false),
            sample_png(2048, 1025, false, false),
            vec![0; PNG_LIMIT + 1],
            valid[..valid.len() - 1].to_vec(),
            trailing,
            corrupt,
        ] {
            assert!(sanitize_png(&image).is_err());
        }
    }
}
