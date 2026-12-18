//! Exercise the portable offline profile store beside an isolated CLI copy.
use std::{fs, io::BufReader, path::Path, process::Command};

fn read_capture(path: &Path) -> Vec<u8> {
    let file = BufReader::new(fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; 1280 * 720 * 4];
    let frame = reader.next_frame(&mut pixels).unwrap();
    reader.finish().unwrap();
    assert_eq!((frame.width, frame.height), (1280, 720));
    assert_eq!(frame.color_type, png::ColorType::Rgba);
    assert_eq!(frame.bit_depth, png::BitDepth::Eight);

    // Read through IEND and check decoded text, including compressed metadata.
    let check = |text: &str| {
        let text = text.to_ascii_lowercase();
        assert!(!text.contains("guest") && !text.contains("birch"));
    };
    let info = reader.info();
    for entry in &info.uncompressed_latin1_text {
        check(&entry.keyword);
        check(&entry.text);
    }
    for entry in &info.compressed_latin1_text {
        check(&entry.keyword);
        check(&entry.get_text().unwrap());
    }
    for entry in &info.utf8_text {
        check(&entry.keyword);
        check(&entry.translated_keyword);
        check(&entry.language_tag);
        check(&entry.get_text().unwrap());
    }
    pixels
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_offline_cli_restores_guest_field_of_view_after_switching_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_BIN_EXE_kestrel-client"));
    let executable = dir.path().join(source.file_name().unwrap());
    fs::copy(source, &executable).unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(&executable)
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?} failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let capture = |name: &str| {
        run(&["--sample", "--capture", name]);
        read_capture(&dir.path().join(name))
    };

    let guest = capture("first.png");
    run(&["accounts", "add", "Birch"]);
    run(&["accounts", "fov", "80"]);
    let wide = capture("second.png");
    run(&["accounts", "use", "Guest"]);
    let restored = capture("third.png");

    // Compare visible RGB changes across the image, independent of PNG encoding.
    let changed = guest
        .as_chunks::<4>()
        .0
        .iter()
        .zip(wide.as_chunks::<4>().0)
        .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) >= 8))
        .count();
    assert!(changed > 1280 * 720 / 100, "only {changed} pixels changed");
    assert!(restored == guest, "Guest's original view was not restored");
}
