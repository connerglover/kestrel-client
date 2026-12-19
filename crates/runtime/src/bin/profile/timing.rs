use serde::{Deserialize, Deserializer};
use std::{fmt::Write as _, path::Path};

const INVALID: &str = "Malformed or unsupported CPU timing log.";
const LIMIT: usize = 2_000;
const LABELS: [&str; 7] = [
    "Acquire surface",
    "Draw UI",
    "Encode and submit",
    "Present and notify",
    "Input handlers (sum per frame)",
    "First input to submit return",
    "Last input to submit return",
];

#[derive(Deserialize)]
struct Log {
    schema: String,
    clean_exit: bool,
    total_presents: u64,
    evicted_frames: u64,
    discarded_inputs: u64,
    invalid_frames: u64,
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
struct Frame {
    present: u64,
    acquire_ns: u128,
    draw_ns: u128,
    submit_ns: u128,
    present_ns: u128,
    inputs: u64,
    handlers_ns: u128,
    #[serde(deserialize_with = "nullable_duration")]
    first_input_to_submit_ns: Option<u128>,
    #[serde(deserialize_with = "nullable_duration")]
    last_input_to_submit_ns: Option<u128>,
}

fn nullable_duration<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u128>, D::Error> {
    Option::deserialize(deserializer)
}

pub(super) fn run(path: &Path) -> Result<(), &'static str> {
    let bytes = kestrel_store::read_selected_file(path, 2 * 1024 * 1024)
        .map_err(|_| "Cannot read the selected timing log.")?;
    print!("{}", report(&bytes).ok_or(INVALID)?);
    Ok(())
}

fn report(bytes: &[u8]) -> Option<String> {
    kestrel_metrics::report(bytes).or_else(|| studio_report(bytes))
}

fn studio_report(bytes: &[u8]) -> Option<String> {
    let log: Log = serde_json::from_slice(bytes).ok()?;
    let retained = log.frames.len();
    let missing = log.total_presents.checked_sub(retained as u64)?;
    if log.schema != "kestrel.studio.cpu.v1"
        || retained > LIMIT
        || log.evicted_frames.checked_add(log.invalid_frames)? != missing
        || (log.evicted_frames > 0 && retained != LIMIT)
    {
        return None;
    }

    let mut samples: [Vec<u128>; LABELS.len()] = std::array::from_fn(|_| Vec::new());
    let (mut previous, mut gaps, mut inputs, mut input_frames) = (0, 0, 0u64, 0);
    for frame in &log.frames {
        if frame.present <= previous
            || frame.present <= log.evicted_frames
            || frame.present > log.total_presents
        {
            return None;
        }
        if previous > 0 {
            gaps += frame.present - previous - 1;
        }
        previous = frame.present;
        let stages = [
            frame.acquire_ns,
            frame.draw_ns,
            frame.submit_ns,
            frame.present_ns,
        ];
        let to_submit = frame
            .acquire_ns
            .checked_add(frame.draw_ns)?
            .checked_add(frame.submit_ns)?;
        to_submit.checked_add(frame.present_ns)?;
        for (bucket, duration) in samples.iter_mut().zip(stages) {
            bucket.push(duration);
        }
        match (
            frame.inputs,
            frame.first_input_to_submit_ns,
            frame.last_input_to_submit_ns,
        ) {
            (0, None, None) if frame.handlers_ns == 0 => {}
            (n, Some(first), Some(last))
                if n > 0
                    && last >= to_submit
                    && first >= last
                    && (n != 1 || first == last)
                    && first >= to_submit.checked_add(frame.handlers_ns)? =>
            {
                inputs = inputs.checked_add(n)?;
                input_frames += 1;
                for (bucket, duration) in
                    samples[4..]
                        .iter_mut()
                        .zip([frame.handlers_ns, first, last])
                {
                    bucket.push(duration);
                }
            }
            _ => return None,
        }
    }

    let exit = if log.clean_exit {
        "clean"
    } else {
        "incomplete"
    };
    let mut out = format!(
        "Kestrel Studio CPU timings\nExit {exit}. Retained frames {retained} of {}.\n",
        log.total_presents
    );
    if let Some(first) = log.frames.first() {
        writeln!(
            out,
            "Retained present numbers {} through {previous}.",
            first.present
        )
        .ok()?;
    }
    writeln!(
        out,
        "Missing within retained range {gaps} (across all presents {missing}).\n\
         Evicted frames {}. Invalid frames {}. Discarded inputs {}.\n\
         Retained input callbacks {inputs} across {input_frames} frames. \
         Coalesced callbacks beyond the first per frame {}.\n\n\
         Segment | samples | p50 / p95 / p99 (ms, nearest rank)",
        log.evicted_frames,
        log.invalid_frames,
        log.discarded_inputs,
        inputs - input_frames
    )
    .ok()?;
    for (label, sample) in LABELS.into_iter().zip(&mut samples) {
        write!(out, "{label} | {} samples | ", sample.len()).ok()?;
        if sample.is_empty() {
            writeln!(out, "unavailable").ok()?;
        } else {
            sample.sort_unstable();
            let [p50, p95, p99] =
                [50, 95, 99].map(|p| millis(sample[(p * sample.len()).div_ceil(100) - 1]));
            writeln!(out, "{p50} / {p95} / {p99}").ok()?;
        }
    }
    out.push_str("\nPercentiles use retained samples only.");
    if !log.clean_exit || missing > 0 || log.discarded_inputs > 0 {
        out.push_str(" The report has incomplete coverage.");
    }
    out.push_str(
        "\nThese application CPU timings do not measure game performance, GPU execution, \
         display presentation, or input-to-display latency.\n",
    );
    Some(out)
}

fn millis(ns: u128) -> String {
    format!("{}.{:06}", ns / 1_000_000, ns % 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: &str = r#"{"present":2,"acquire_ns":50000,"draw_ns":20000,"submit_ns":10000,
        "present_ns":0,"inputs":2,"handlers_ns":10000,
        "first_input_to_submit_ns":110000,"last_input_to_submit_ns":90000}"#;
    const IDLE: &str = r#"{"present":4,"acquire_ns":10000,"draw_ns":0,"submit_ns":0,
        "present_ns":0,"inputs":0,"handlers_ns":0,
        "first_input_to_submit_ns":null,"last_input_to_submit_ns":null}"#;

    fn fixture(rows: &str) -> String {
        format!(
            r#"{{"schema":"kestrel.studio.cpu.v1","clean_exit":false,"total_presents":5,
            "evicted_frames":0,"discarded_inputs":2,"invalid_frames":{},"frames":[{rows}]}}"#,
            5 - rows.matches("\"present\"").count()
        )
    }

    const HOST: &str = r#"{"schema":"kestrel.host.cpu.v1","source":"window","clean_exit":true,
        "total_frames":1,"invalid_frames":0,"evicted_frames":0,"discarded_inputs":0,"pauses":0,
        "frames":[{"sequence":1,"interval_ns":null,"acquire_ns":1000,"simulate_ns":0,
        "draw_ns":1200,"submit_ns":800,"finish_ns":500,"ticks":0,"immediate":null,"tick":null}]}"#;

    #[test]
    fn retains_each_timing_formats_own_output() {
        for host in [HOST.to_owned(), HOST.replace("window", "offscreen")] {
            let bytes = host.as_bytes();
            let expected = kestrel_metrics::report(bytes).unwrap();
            assert_eq!(report(bytes).unwrap(), expected);
        }
        let studio = fixture(FRAME);
        assert_eq!(
            report(studio.as_bytes()).unwrap(),
            studio_report(studio.as_bytes()).unwrap()
        );
    }

    #[test]
    fn neither_decoder_rescues_inconsistent_or_mislabeled_logs() {
        for invalid in [
            HOST.replace("host.cpu", "studio.cpu"),
            fixture(FRAME).replace("studio.cpu", "host.cpu"),
            HOST.replace("host.cpu.v1", "host.cpu.v2"),
            HOST.replace(r#","tick":null"#, ""),
            HOST.replace(r#""sequence":1"#, r#""sequence":2"#),
            fixture(IDLE).replace(r#""total_presents":5"#, r#""total_presents":3"#),
        ] {
            assert!(report(invalid.as_bytes()).is_none(), "{invalid}");
        }
    }

    #[test]
    fn summarizes_retained_frames_and_input_coalescing() {
        let text = report(fixture(&format!("{FRAME},{IDLE}")).as_bytes()).unwrap();
        assert!(text.contains("Missing within retained range 1 (across all presents 3)."));
        assert!(text.contains("Coalesced callbacks beyond the first per frame 1."));
        assert!(text.contains("Acquire surface | 2 samples | 0.010000 / 0.050000 / 0.050000"));
        assert!(text.contains("Last input to submit return | 1 samples | 0.090000"));
        assert!(text.contains("incomplete coverage"));
        assert!(
            report(fixture("").as_bytes())
                .unwrap()
                .contains("0 samples | unavailable")
        );
    }

    #[test]
    fn rejects_inconsistent_order_counters_and_input_bounds() {
        for invalid in [
            fixture(&format!("{IDLE},{FRAME}")),
            fixture(FRAME).replace("110000", "89000"),
            fixture(FRAME).replace("90000", "79000"),
            fixture(FRAME).replace("10000,\n        \"first", "40000,\n        \"first"),
            fixture(IDLE).replace(",\"last_input_to_submit_ns\":null", ""),
            fixture(IDLE).replace("\"evicted_frames\":0", "\"evicted_frames\":5"),
            fixture(IDLE).replace("\"invalid_frames\":4", "\"invalid_frames\":1"),
            fixture(IDLE).replace("\"present\":4", "\"present\":6"),
        ] {
            assert!(report(invalid.as_bytes()).is_none(), "{invalid}");
        }
    }
}
