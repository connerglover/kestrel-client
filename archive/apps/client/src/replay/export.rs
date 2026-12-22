use std::{io, path::Path};

/// Save tightly packed RGBA8 readback in a stable, operator-selected local directory.
pub(super) fn save(path: &Path, width: u32, height: u32, rgba: &[u8]) -> io::Result<()> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    if rgba.is_empty() || expected != Some(rgba.len()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a complete RGBA8 frame.",
        ));
    }

    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(io::Error::other)?;
    writer.write_image_data(rgba).map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)?;

    kestrel_store::write_new_file(path, &bytes).map_err(|error| match error {
        kestrel_store::Error::Io(error) => error,
        kestrel_store::Error::Invalid(reason) => {
            io::Error::new(io::ErrorKind::InvalidInput, reason)
        }
        kestrel_store::Error::TooLarge => io::ErrorKind::FileTooLarge.into(),
        other => io::Error::other(other),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Cursor};

    #[test]
    fn exported_png_preserves_rgba_rows_and_cannot_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        let rgba = [1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 0, 10, 11, 12, 64];
        save(&path, 2, 2, &rgba).unwrap();
        let bytes = fs::read(&path).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(&bytes)).read_info().unwrap();
        let mut pixels = [0; 16];
        let frame = reader.next_frame(&mut pixels).unwrap();
        reader.finish().unwrap();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        assert_eq!(frame.bit_depth, png::BitDepth::Eight);
        assert_eq!(pixels, rgba);

        assert!(save(&path, 1, 1, &[0; 4]).is_err());
        assert_eq!(fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn invalid_frame_does_not_publish_a_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        for (width, height, len) in [(0, 1, 0), (1, 1, 3), (1, 1, 5), (u32::MAX, u32::MAX, 4)] {
            let error = save(&path, width, height, &[0; 5][..len]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn export_rejects_alternate_streams_and_device_names() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["frame.png:extra", "NUL.png", "COM1.png", "frame.png."] {
            let error = save(&dir.path().join(name), 1, 1, &[0; 4]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn export_rejects_symlinked_directories() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("redirect");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        assert!(save(&link.join("frame.png"), 1, 1, &[0; 4]).is_err());
        assert!(!dir.path().join("frame.png").exists());
    }
}
