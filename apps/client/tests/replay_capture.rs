//! Authored Play bodies only. No live session.
use kestrel_client::replay;
use std::{fs, io::BufReader, path::Path};

fn append(bytes: &mut Vec<u8>, ms: u32, body: &[u8]) {
    bytes.extend(ms.to_be_bytes());
    bytes.extend((body.len() as u32).to_be_bytes());
    bytes.extend(body);
}

fn recording(readings: &[(u32, i64)]) -> Vec<u8> {
    let mut bytes = b"KSTRPL01".to_vec();
    append(&mut bytes, 0, b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0");
    let mut position = vec![0x08];
    for value in [0.5_f64, 64., 0.5] {
        position.extend(value.to_be_bytes());
    }
    position.extend([0; 9]); // Zero yaw, pitch and relative flags.
    append(&mut bytes, 20, &position);
    for &(ms, day) in readings {
        let mut time = vec![0x03];
        time.extend(42_i64.to_be_bytes());
        time.extend(day.to_be_bytes());
        append(&mut bytes, ms, &time);
    }
    bytes
}

fn clear_color(path: &Path) -> [u8; 4] {
    let pixels = decode(path);
    let rgba = pixels.as_chunks::<4>().0;
    assert!(rgba.iter().all(|pixel| pixel == &rgba[0]));
    assert_eq!(rgba[0][3], 255);
    rgba[0]
}

fn decode(path: &Path) -> Vec<u8> {
    let input = BufReader::new(fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(input).read_info().unwrap();
    let mut pixels = vec![0; 1280 * 720 * 4];
    let frame = reader.next_frame(&mut pixels).unwrap();
    reader.finish().unwrap();
    assert_eq!((frame.width, frame.height), (1280, 720));
    assert_eq!(frame.color_type, png::ColorType::Rgba);
    assert_eq!(frame.bit_depth, png::BitDepth::Eight);
    pixels
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sample_has_a_lit_lantern_at_night_and_holds_the_final_view() {
    let dir = tempfile::tempdir().unwrap();
    let frame = |ms| {
        let path = dir.path().join(format!("coast-{ms}.png"));
        replay::run(None, Some((path.clone(), ms))).unwrap();
        decode(&path)
    };
    let day = frame(0);
    let night = frame(16_000);
    assert!(frame(600_000) == night);
    assert!(day[2] > 220 && night[2] < 60);
    for image in [day, night] {
        let pixel = |x: usize, y: usize| &image[(1280 * y + x) * 4..][..4];
        let mut warm = 0;
        for y in 140..240 {
            for x in 550..730 {
                let rgba = pixel(x, y);
                if rgba[0] > 140 && rgba[1] > 80 && rgba[2] < 70 {
                    warm += 1;
                }
            }
        }
        assert!(warm > 1000, "only {warm} lantern pixels");
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_recording_capture_includes_all_packets_through_the_requested_millisecond() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("sky.kstrpl");
    fs::write(&input, recording(&[(20, -6000), (100, -18000)])).unwrap();
    let capture = |ms, path: &Path| replay::run(Some(input.clone()), Some((path.to_owned(), ms)));
    let early = dir.path().join("early.png");
    assert!(capture(19, &early).is_err());
    assert!(!early.exists());

    // The position and frozen noon arrive together. The initial unlit
    // background would be dark if playback stopped at the position packet.
    let noon = dir.path().join("noon.png");
    capture(20, &noon).unwrap();
    let day = clear_color(&noon);
    let before = dir.path().join("before.png");
    capture(99, &before).unwrap();
    assert_eq!(clear_color(&before), day);
    let midnight = dir.path().join("midnight.png");
    capture(100, &midnight).unwrap();
    let night = clear_color(&midnight);
    // Expected sRGB bytes for the clear noon and midnight palettes.
    for (actual, expected) in [(day, [141, 193, 243, 255]), (night, [18, 29, 53, 255])] {
        for (value, target) in actual.into_iter().zip(expected) {
            assert!(value.abs_diff(target) <= 2, "clear color {actual:?}");
        }
    }

    let original = fs::read(&noon).unwrap();
    assert!(capture(100, &noon).is_err());
    assert_eq!(fs::read(noon).unwrap(), original);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sparse_recording_advances_daylight_from_packet_time_across_idle_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dawn.kstrpl");
    // Delay dawn so using the start of the recording would also shift the sky.
    let dawn = 15_020;
    let mut tape = recording(&[(dawn, 0)]);
    // The next packet arrives exactly at the live transport's idle timeout.
    append(&mut tape, dawn + 30_000, &[0, 47]);
    fs::write(&input, tape).unwrap();

    // Expected sRGB blue at 0, 300 and 600 ticks after the moving time update.
    for (elapsed, blue) in [(0, 182), (15_000, 206), (30_000, 224)] {
        let path = dir.path().join(format!("dawn-{elapsed}.png"));
        replay::run(Some(input.clone()), Some((path.clone(), dawn + elapsed))).unwrap();
        let actual = clear_color(&path)[2];
        assert!(
            actual.abs_diff(blue) <= 2,
            "{elapsed} ms after dawn: blue {actual}"
        );
    }
}
