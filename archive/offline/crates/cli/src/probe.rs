// SPDX-License-Identifier: GPL-3.0-only
//! Headless diagnostic only. There is no provider, desktop input or presented surface.
use super::Result;
use crate::pump::Pump;
use kestrel_core::{
    activation::{Epoch, Scope},
    kss::{self, Style},
    policy::{self, Destination},
    profile::{DisplaySet, ProfileStore},
    session::{Change, Session},
    signals::{Action, Delivery, FrameRate},
};
use kestrel_render::{Quad, Renderer, glyphs};
#[cfg(test)]
use kestrel_runtime::Guest;
use kestrel_runtime::Kind;
use std::{
    fs::File,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

pub(crate) const FPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fps.wasm"));
pub(crate) const KEYS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/keys.wasm"));
const WIDTH: u32 = 640;
const HEIGHT: u32 = 180;

const SAMPLE_LIMIT: Duration = Duration::from_secs(2);

fn check_sample_time(elapsed: Duration) -> Result<()> {
    if elapsed >= SAMPLE_LIMIT {
        return Err("display sample unavailable".into());
    }
    Ok(())
}

// The diagnostic reports one cumulative count and must use that same window
// for its rate. Never silently restart on a value the guest ABI cannot encode.
fn sample_rate(meter: &mut FrameRate, elapsed: Duration, completed: u64) -> Result<Option<u16>> {
    let rate = meter.observe(elapsed, completed);
    if rate.is_none() && elapsed >= FrameRate::WINDOW {
        return Err("offscreen rate exceeds the display limit of 65535 draws per second".into());
    }
    Ok(rate)
}

// Staging format is linear RGBA8. Convert to display sRGB only for the exported BMP.
fn linear(mut color: [u8; 4], opacity: f32) -> [u8; 4] {
    for c in &mut color[..3] {
        let x = f32::from(*c) / 255.;
        let value = if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        };
        *c = (255. * value).round() as u8;
    }
    color[3] = (f32::from(color[3]) * opacity).round() as u8;
    color
}

fn label(quads: &mut Vec<Quad>, s: Style, text: &str, active: bool) -> Result<()> {
    let size = s.font_size;
    let w = (6. * text.len() as f32 - 1.) * size / 7. + 2. * s.padding;
    let h = size + 2. * s.padding;
    let r = s.border_radius.min(w * 0.5).min(h * 0.5);
    let fill = if active {
        [242, 124, 54, 255]
    } else {
        s.background
    };
    let rgba = linear(fill, s.opacity);
    // At most HEIGHT spans per background, even for a clipped oversized box.
    for y in 0..HEIGHT {
        let dy = y as f32 + 0.5 - s.y;
        if !(0.0..h).contains(&dy) {
            continue;
        }
        let d = (r - dy.min(h - dy)).max(0.);
        let cut = r - (r * r - d * d).max(0.).sqrt();
        quads.push(Quad {
            rect: [s.x + cut, y as f32, (w - 2. * cut).max(0.), 1.],
            rgba,
        });
    }
    let ink = if active { [18, 21, 26, 255] } else { s.color };
    glyphs::text(
        quads,
        text,
        s.x + s.padding,
        s.y + s.padding,
        size,
        linear(ink, s.opacity),
    )?;
    Ok(())
}

fn scene(
    sheet: &kss::Sheet,
    set: DisplaySet,
    rate: Option<u16>,
    actions: u16,
) -> Result<Vec<Quad>> {
    let mut quads = vec![Quad {
        rect: [0., 0., WIDTH as f32, HEIGHT as f32],
        rgba: linear([19, 22, 28, 255], 1.),
    }];
    if set.fps {
        let text = rate.map_or_else(|| "-- FPS".to_owned(), |n| format!("{n} FPS"));
        label(&mut quads, sheet.style("fps"), &text, false)?;
    }
    if !set.keys {
        return Ok(quads);
    }
    let mut key = sheet.style("keys");
    for (bit, name) in ["W", "A", "S", "D", "J", "L", "R"].iter().enumerate() {
        label(&mut quads, key, name, actions & (1 << bit) != 0)?;
        key.x += key.font_size + key.padding * 2. + 4.;
    }
    Ok(quads)
}

fn bmp(pixels: &[u8]) -> Vec<u8> {
    // 24-bit BMP. This fixed width has no row padding.
    let bytes = WIDTH * HEIGHT * 3;
    let mut out = Vec::with_capacity((54 + bytes) as usize);
    out.extend_from_slice(b"BM");
    for n in [
        54 + bytes,
        0,
        54,
        40,
        WIDTH,
        HEIGHT,
        0x0018_0001,
        0,
        bytes,
        0,
        0,
        0,
        0,
    ] {
        out.extend(n.to_le_bytes());
    }
    let lut: [u8; 256] = std::array::from_fn(|c| {
        let v = c as f32 / 255.;
        let srgb = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        };
        (srgb * 255.).round() as u8
    });
    for row in pixels.as_chunks::<{ WIDTH as usize * 4 }>().0.iter().rev() {
        for p in row.as_chunks::<4>().0 {
            out.extend([lut[p[2] as usize], lut[p[1] as usize], lut[p[0] as usize]]);
        }
    }
    out
}

// Exercise lifecycle boundaries through the real asynchronous channel.
// These revisions are synthetic and never identify users or game servers.
fn key_fixture(pump: &mut Pump) -> Result<u16> {
    let mut stream = Session::default();
    let mut scope = Scope {
        identity: 1,
        profile: 1,
        destination: 1,
        policy: 1,
    };
    let press = |stream: &mut Session, scope| -> Result<Epoch> {
        let epoch = stream.begin(scope).ok_or("invalid activation")?;
        if !stream.transition(epoch, Action::Forward, true)
            || !stream.transition(epoch, Action::Right, true)
        {
            return Err("stale action transition".into());
        }
        Ok(epoch)
    };
    let mut epoch = press(&mut stream, scope)?;
    for (frame, boundary) in [
        (1, Some(Change::FocusLost)),
        (2, Some(Change::Transfer)),
        (3, Some(Change::Revoked)),
        (4, None),
    ] {
        let (mask, dispatch) = stream
            .sample_guarded(epoch, frame)
            .ok_or("missing action request")?;
        pump.actions_guarded(frame, mask, dispatch)?;
        let expected = if let Some(change) = boundary {
            stream.invalidate(change);
            match change {
                Change::Transfer => scope.destination += 1,
                Change::Revoked => scope.policy += 1,
                _ => {}
            }
            epoch = press(&mut stream, scope)?;
            Delivery::Cancelled
        } else {
            Delivery::Applied
        };
        let mut delivered = false;
        while !delivered {
            pump.poll_guarded(|reply, mask, skipped| {
                let outcome = if skipped {
                    stream.skipped(reply, mask)
                } else {
                    stream.deliver(reply, mask)
                };
                delivered = outcome == expected;
                delivered
            })?;
            if !delivered {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    let visible = stream.visible();
    stream.invalidate(Change::Disconnect);
    if visible != 9 || stream.visible() != 0 {
        return Err("invalid action lifecycle".into());
    }
    Ok(visible)
}

fn fps_fixture(pump: &mut Pump, rate: u16) -> Result<u16> {
    pump.fps(rate)?;
    loop {
        let sample = pump.poll(|_, _| false)?;
        if let Some(rate) = sample {
            return Ok(rate);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

// Each selected role owns its transport, deadline loop and outstanding sample.
// Do not restart a failed worker or move its request to the other role.
enum Role {
    Disabled,
    FailedStart,
    Running(Pump),
}

impl Role {
    fn start(set: DisplaySet, kind: Kind) -> Self {
        let only = DisplaySet {
            fps: set.fps && kind == Kind::Fps,
            keys: set.keys && kind == Kind::Actions,
        };
        if !only.fps && !only.keys {
            return Self::Disabled;
        }
        match Pump::start_selected(only) {
            Ok(pump) => Self::Running(pump),
            Err(_) => Self::FailedStart,
        }
    }

    fn sample(&mut self, read: impl FnOnce(&mut Pump) -> Result<u16>) -> Option<u16> {
        match self {
            Self::Running(pump) => read(pump).ok(),
            _ => None,
        }
    }

    fn close(self) -> bool {
        match self {
            Self::Running(pump) => pump.finish().is_ok(),
            Self::Disabled => true,
            Self::FailedStart => false,
        }
    }
}

fn interruption_message(error: &dyn std::error::Error) -> String {
    let reason = error.to_string();
    format!(
        "{}. Display worker interrupted. Run recover-display ROOT",
        reason.trim_end_matches('.')
    )
}

struct Capture {
    sheet: kss::Sheet,
    rate: u16,
    reply: Option<u16>,
    actions: Option<u16>,
    completed: u64,
    uploaded: u64,
    history: kestrel_core::timing::FrameHistory,
}

pub(super) fn run(root: &Path, dest: &Path, destination: Option<Destination>) -> Result<()> {
    // Server labels are untrusted. No remote context may enable a probe,
    // even if a later policy permits individual displays during real play.
    if let Some(destination) = destination {
        return Err(policy::warning(destination).into());
    }
    if dest.extension().and_then(|e| e.to_str()) != Some("bmp") {
        return Err("choose a new .bmp output file".into());
    }
    if dest.try_exists()? {
        return Err("choose a fresh output name".into());
    }
    let lease = ProfileStore::begin_display(root)?;
    let set = lease.displays();
    if !set.keys && !set.fps {
        lease.finish()?;
        return Err("all displays are disabled. Select a display with displays ROOT first".into());
    }
    let mut renderer = match Renderer::new(WIDTH, HEIGHT) {
        Ok(renderer) => renderer,
        Err(error) => {
            lease.finish()?;
            return Err(error.into());
        }
    };
    let mut fps = Role::start(set, Kind::Fps);
    let mut keys = Role::start(set, Kind::Actions);
    let sampled = (|| -> Result<_> {
        let mut active = DisplaySet {
            fps: matches!(fps, Role::Running(_)),
            keys: matches!(keys, Role::Running(_)),
        };
        if !active.fps && !active.keys {
            return Err("no display worker started".into());
        }
        let sheet = kss::resolve(["", "", "", "", lease.kss()])?;
        let warmup = scene(&sheet, active, None, 0)?;
        renderer.draw_until(&warmup, Instant::now() + Duration::from_secs(5))?;
        // Consume the fixed fixture before measuring. A slow first draw must
        // neither delay delivery nor change the workload halfway through.
        let actions = keys.sample(key_fixture);
        active.keys = actions.is_some();
        if !active.fps && !active.keys {
            return Err("no display sample available".into());
        }
        let workload = scene(&sheet, active, None, actions.unwrap_or_default())?;
        let mut meter = FrameRate::default();
        let mut history = kestrel_core::timing::FrameHistory::default();
        history.observe(Duration::ZERO);
        meter.observe(Duration::ZERO, 0);
        let start = Instant::now();
        let mut completed = 0;
        let mut uploaded = 0_u64;
        loop {
            check_sample_time(start.elapsed())?;
            renderer.draw_until(&workload, start + SAMPLE_LIMIT)?;
            uploaded += renderer.last_upload_bytes() as u64;
            completed += 1;
            let elapsed = start.elapsed();
            check_sample_time(elapsed)?;
            history.observe(elapsed);
            if let Some(rate) = sample_rate(&mut meter, elapsed, completed)? {
                // Keep the host measurement separate. It never substitutes
                // for a missing or invalid guest reply on the FPS panel.
                check_sample_time(start.elapsed())?;
                let reply = fps.sample(|pump| fps_fixture(pump, rate));
                // The host's overall sampling cutoff still applies if a
                // single guest times out or rejects its sample.
                check_sample_time(start.elapsed())?;
                return Ok(Capture {
                    sheet,
                    rate,
                    reply,
                    actions,
                    completed,
                    uploaded,
                    history,
                });
            }
        }
    })();
    // Even a renderer error must drain the trusted processes. A failed shutdown
    // leaves the durable marker in place until explicit recovery.
    let clean = DisplaySet {
        fps: fps.close(),
        keys: keys.close(),
    };
    let interrupted = !clean.fps || !clean.keys;
    if interrupted {
        drop(lease);
    } else {
        lease.finish()?;
    }
    let result = sampled.and_then(|capture| export(&mut renderer, dest, set, clean, capture));
    match result {
        Err(error) if interrupted => Err(interruption_message(&*error).into()),
        other => other,
    }
}

fn export(
    renderer: &mut Renderer,
    dest: &Path,
    set: DisplaySet,
    clean: DisplaySet,
    capture: Capture,
) -> Result<()> {
    let Capture {
        sheet,
        rate: sample,
        reply,
        actions,
        completed,
        uploaded,
        history,
    } = capture;
    // A bad exit invalidates even a reply accepted earlier in the frame.
    let surviving = DisplaySet {
        fps: clean.fps && reply.is_some(),
        keys: clean.keys && actions.is_some(),
    };
    if !surviving.fps && !surviving.keys {
        return Err("no display sample available".into());
    }
    let summary = history.summary().ok_or("no frame completion samples")?;
    let mut output = scene(&sheet, surviving, reply, actions.unwrap_or_default())?;
    // This strip visualizes intervals between completed offscreen draws.
    output.extend(kestrel_render::graph::bars(
        &history.samples_us(),
        [16., 134., 608., 30.],
        summary.p99_us.max(1),
        linear([99, 191, 166, 255], 1.),
        linear([242, 124, 54, 255], 1.),
    ));
    let pixels = renderer.render(&output)?;
    let mut file = File::create_new(dest)?;
    file.write_all(&bmp(&pixels))?;
    file.sync_all()?;
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "Offscreen diagnostic · {} · {WIDTH}x{HEIGHT}",
        renderer.adapter_name()
    )?;
    let fixture = if surviving.keys {
        " · W+D fixture"
    } else {
        ""
    };
    writeln!(
        out,
        "{completed} completed GPU draws · {sample} per second{fixture}"
    )?;
    writeln!(
        out,
        "{} recent intervals in us · median {} · p95 {} · p99 {} · max {}",
        summary.samples, summary.p50_us, summary.p95_us, summary.p99_us, summary.max_us
    )?;
    writeln!(
        out,
        "{uploaded} bytes uploaded for quad changes during sampling"
    )?;
    let guests = match (surviving.fps, surviving.keys) {
        (true, true) => "Two embedded Rust/Wasm guests in separate workers",
        (true, false) => "FPS guest only",
        (false, true) => "Keys guest only",
        (false, false) => unreachable!(),
    };
    writeln!(out, "{guests}. No display, live input or gameplay.")?;
    if surviving != set {
        return Err(if surviving.fps {
            "Partial diagnostic saved. Keystrokes display failed."
        } else {
            "Partial diagnostic saved. FPS display failed."
        }
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_recovery_instruction_after_export_or_sample_failure() {
        for reason in [
            "no display sample available",
            "Partial diagnostic saved. FPS display failed.",
        ] {
            let error = std::io::Error::other(reason);
            let notice = interruption_message(&error);
            assert!(notice.starts_with(reason));
            assert!(!notice.contains(".."));
            assert!(notice.ends_with(". Display worker interrupted. Run recover-display ROOT"));
            assert_eq!(notice.matches("recover-display").count(), 1);
        }
    }

    #[test]
    fn first_window_overflow_cannot_be_reported_as_a_later_rate() {
        let mut meter = FrameRate::default();
        assert_eq!(sample_rate(&mut meter, Duration::ZERO, 0).unwrap(), None);
        assert_eq!(
            sample_rate(&mut meter, Duration::from_millis(249), 16383).unwrap(),
            None
        );
        assert!(sample_rate(&mut meter, FrameRate::WINDOW, 16384).is_err());
        meter.reset();
        meter.observe(Duration::ZERO, 0);
        assert_eq!(
            sample_rate(&mut meter, Duration::from_secs(1), 65535).unwrap(),
            Some(u16::MAX)
        );
    }

    #[test]
    fn accepted_subpixel_text_and_full_rate_fit_diagnostic_geometry() {
        let sheet = kss::parse("#fps { font-size: .5px; } #keys { font-size: .125px; }").unwrap();
        let quads = scene(&sheet, DisplaySet::default(), Some(u16::MAX), 127).unwrap();
        assert!(quads.len() > 1);
        assert!(quads.iter().all(|q| q.rect.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn reject_late_gpu_and_worker_samples_at_the_same_cutoff() {
        assert!(check_sample_time(Duration::from_millis(1999)).is_ok());
        assert!(check_sample_time(Duration::from_secs(2)).is_err());
        assert!(check_sample_time(Duration::from_secs(5)).is_err());
    }

    #[test]
    fn rust_guests_bind_the_exact_values_and_reject_swapped_roles() {
        let mut fps = Guest::new(Kind::Fps, FPS).unwrap();
        let mut keys = Guest::new(Kind::Actions, KEYS).unwrap();
        for n in [0, 1, 240, 1024, u16::MAX] {
            assert_eq!(fps.call(n).unwrap(), n)
        }
        for n in 0..=127 {
            assert_eq!(keys.call(n).unwrap(), n)
        }
        assert!(Guest::new(Kind::Actions, FPS).unwrap().call(7).is_err());
        assert!(Guest::new(Kind::Fps, KEYS).unwrap().call(7).is_err());
    }

    #[test]
    fn typed_edit_changes_actual_gpu_pixels_and_bmp_preserves_row_order() {
        let a = kss::parse("#fps { background: #f00; padding: 8px; } #keys { y: 65px; }").unwrap();
        let b = kss::parse(&a.edit("fps", "background", "#0f0").unwrap()).unwrap();
        let mut renderer = Renderer::new(WIDTH, HEIGHT).unwrap();
        let before = renderer
            .render(&scene(&a, DisplaySet::default(), Some(60), 0).unwrap())
            .unwrap();
        let after = renderer
            .render(&scene(&b, DisplaySet::default(), Some(60), 1).unwrap())
            .unwrap();
        assert_eq!(&before[..4], &[255, 0, 0, 255]);
        assert_eq!(&after[..4], &[0, 255, 0, 255]);
        let key = 65 * WIDTH as usize * 4;
        assert_ne!(before[key], after[key]);
        let image = bmp(&before);
        assert_eq!(image.len(), (54 + WIDTH * HEIGHT * 3) as usize);
        let first = image.len() - WIDTH as usize * 3;
        assert_eq!(&image[first..first + 3], &[0, 0, 255]);
    }
}
