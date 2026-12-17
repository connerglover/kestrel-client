//! Share only resolved HUD styles. Imported selectors and variables are never
//! appended directly to a profile. PNG previews have no rendering authority.
use kestrel_store::pack::ThemeFiles;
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
}

pub struct Theme {
    manifest: Manifest,
    sheet: Sheet,
    preview: Option<Vec<u8>>,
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
        let ids = elements(list.split(','))?;
        let sheet = Sheet::parse(kss)?;
        let snapshot = sheet.snapshot(&ids)?;
        let preview = image.map(sanitize_png).transpose()?;
        let manifest = Manifest {
            format: 1,
            elements: ids.into_iter().map(String::from).collect(),
            preview: preview.is_some(),
        };
        ThemeFiles {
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
        if manifest.format != 1 {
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
        let mut hash = Sha256::new();
        hash.update(b"kestrel/hud-theme/v1");
        for file in [&files.manifest, &files.kss]
            .into_iter()
            .chain(files.preview.iter())
        {
            hash.update((file.len() as u64).to_le_bytes());
            hash.update(file);
        }
        let preview = files.preview.as_deref().map(sanitize_png).transpose()?;
        Ok(Self {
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

// Decode a single bounded image, then encode pixels alone. Never forward
// source metadata or echo arbitrary PNG decoder strings to the terminal.
fn sanitize_png(bytes: &[u8]) -> Result<Vec<u8>> {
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
    if w.max(h) > 2048 || w.min(h) == 0 || w * h > 2_097_152 {
        return Err("Theme preview exceeds 2048 pixels per side or 2,097,152 pixels total.".into());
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
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, w, h);
    encoder.set_color(info.color_type);
    encoder.set_depth(info.bit_depth);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels[..info.buffer_size()])?;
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
