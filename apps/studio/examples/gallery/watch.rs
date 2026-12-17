//! One explicitly selected source. Poll bounded bytes, never scan a directory.
use super::{
    MAX_PACK_BYTES, Pack, Preview, Result, SCRATCH_BUDGET, SIZE, cost, overview, render, write_png,
};
use kestrel_store::{Error as StoreError, PreviewFile, read_selected_file};
use std::{
    io::{self, Read, Write},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};

const POLL: Duration = Duration::from_millis(150);
type Snapshot = std::result::Result<Vec<u8>, &'static str>;

fn snapshot(path: &Path) -> Snapshot {
    read_selected_file(path, MAX_PACK_BYTES).map_err(|e| match e {
        StoreError::TooLarge => "Shader pack exceeds 128 KiB",
        StoreError::Io(e) if e.kind() == io::ErrorKind::NotFound => "Waiting for the selected file",
        _ => "Cannot read the selected local pack",
    })
}

/// A change is eligible only after two identical reads. This also coalesces
/// save storms, suppresses repeated errors and ignores timestamp-only edits.
#[derive(Default)]
struct Stable {
    last: Option<Snapshot>,
    handled: bool,
}
impl Stable {
    fn observe(&mut self, next: Snapshot) -> Option<&Snapshot> {
        if self.last.as_ref() != Some(&next) {
            self.last = Some(next);
            self.handled = false;
            return None;
        }
        if std::mem::replace(&mut self.handled, true) {
            None
        } else {
            self.last.as_ref()
        }
    }
}

fn apply(
    active: &mut Option<Preview>,
    input: &Snapshot,
    preset: &str,
    mut check: impl FnMut() -> Result<()>,
    output: &mut PreviewFile,
) -> Result<()> {
    let bytes = input.as_ref().map_err(|error| *error)?;
    let prepared =
        Pack::parse(bytes)?.prepare(preset, &Default::default(), SIZE, SCRATCH_BUDGET)?;
    let expected = cost(&prepared);
    if active.is_none() {
        *active = Some(Preview::new()?);
    }
    // Building the landscape on first use can span several saves.
    check()?;
    let Preview {
        gpu,
        renderer,
        canvas,
    } = active.as_mut().expect("initialized above");
    renderer.try_shader(prepared, |candidate| -> Result<()> {
        let (pixels, _) = render(gpu, candidate, canvas, overview(), Some(expected))?;
        check()?;
        let mut bytes = Vec::new();
        write_png(&mut bytes, &pixels)?;
        check()?;
        output.publish(&bytes).map_err(|err| match err {
            StoreError::Conflict => {
                "Preview changed or busy. Keep external edits and restart in a new directory."
            }
            _ => "Cannot publish preview.png. Check the output directory and available space.",
        })?;
        Ok(())
    })?;
    eprintln!(
        "{} passes, {} scratch bytes, {} planned samples",
        expected.0, expected.1, expected.2
    );
    Ok(())
}

pub(super) fn run(dir: &Path, file: &Path, preset: &str) -> Result<()> {
    // The new directory must itself be under a trusted local parent.
    kestrel_store::check_new_file(dir)?;
    std::fs::create_dir(dir)?;
    let mut output = PreviewFile::new(dir)?;
    let (stop, stopped) = mpsc::channel();
    thread::Builder::new()
        .name("stop-shader-preview".into())
        .spawn(move || {
            let _ = io::stdin().read(&mut [0u8]);
            let _ = stop.send(());
        })?;
    eprintln!(
        "Watching the selected pack. Press Enter to stop. Reopen preview.png if your viewer does not refresh."
    );
    let mut revision = 0u64;
    let mut stable = Stable::default();
    let mut active = None;
    loop {
        if let Some(input) = stable.observe(snapshot(file)) {
            let mut canceled = false;
            let mut superseded = false;
            let result = apply(
                &mut active,
                input,
                preset,
                || {
                    canceled = !matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty));
                    superseded = &snapshot(file) != input;
                    if canceled || superseded {
                        Err("Preview superseded".into())
                    } else {
                        Ok(())
                    }
                },
                &mut output,
            );
            if canceled {
                break;
            }
            if superseded {
                stable = Stable::default();
                eprintln!("Discarded a superseded frame.");
            } else {
                let mut stdout = io::stdout().lock();
                match result {
                    Ok(()) => {
                        revision += 1;
                        writeln!(stdout, "Applied {revision}")?;
                    }
                    Err(error) => {
                        eprintln!(
                            "{} · Preview unchanged",
                            error.to_string().trim_end_matches('.')
                        );
                        writeln!(stdout, "Rejected")?;
                    }
                }
                stdout.flush()?;
            }
        }
        if !matches!(
            stopped.recv_timeout(POLL),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_bursts_and_identical_saves_only_emit_the_latest_stable_bytes() {
        let mut stable = Stable::default();
        for bytes in [1, 2, 3, 4, 1] {
            assert!(stable.observe(Ok(vec![bytes])).is_none());
        }
        assert_eq!(stable.observe(Ok(vec![1])), Some(&Ok(vec![1])));
        assert_eq!(stable.observe(Ok(vec![1])), None);
        assert_eq!(stable.observe(Err("missing")), None);
        assert_eq!(stable.observe(Err("missing")), Some(&Err("missing")));
        assert_eq!(stable.observe(Err("missing")), None);
        assert_eq!(stable.observe(Ok(vec![1])), None);
        assert_eq!(stable.observe(Ok(vec![1])), Some(&Ok(vec![1])));
    }
}
