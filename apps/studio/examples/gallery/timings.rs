//! Deliberately serialized offline diagnostics. No timestamp resources in normal previews.
use super::{Camera, Canvas, Path, Renderer, Result, SIZE, Stats, capture::Offscreen, fs};
use kestrel_scene::shader::graph::Effect;
use serde_json::{Value, json};
use std::{sync::mpsc, time::Duration};
use wgpu as g;

const WARMUP: usize = 12;
const FRAMES: usize = 60;

pub(super) struct Reference<'a> {
    pub id: &'a str,
    pub camera: Camera,
    pub effects: &'a [Effect],
    pub pixels: &'a [u8],
    pub stats: &'a Stats,
}

pub(super) struct Report {
    period: Option<f64>,
    presets: Vec<Value>,
}

impl Report {
    pub fn new(gpu: &Offscreen) -> Result<Self> {
        let period = if gpu
            .device()
            .features()
            .contains(g::Features::TIMESTAMP_QUERY)
        {
            let period = f64::from(gpu.queue().get_timestamp_period());
            if !period.is_finite() || period <= 0. {
                return Err("Invalid GPU timestamp period".into());
            }
            Some(period)
        } else {
            eprintln!("GPU timestamps unavailable. Saving previews and counters only.");
            None
        };
        Ok(Self {
            period,
            presets: Vec::new(),
        })
    }

    pub fn record(
        &mut self,
        gpu: &mut Offscreen,
        renderer: &mut Renderer,
        canvas: &Canvas,
        reference: Reference<'_>,
    ) -> Result<()> {
        let mut passes = vec!["scene"];
        passes.extend(reference.effects.iter().map(|effect| match effect {
            Effect::Grade => "grade",
            Effect::Sharpen => "sharpen",
            Effect::Vignette => "vignette",
        }));
        let stats = reference.stats;
        let mut rows = Vec::new();
        let mut summary = Vec::new();
        if let Some(period) = self.period {
            let timer = Timer::new(gpu.device(), passes.len());
            for index in 0..WARMUP + FRAMES {
                let row = timer.measure(gpu, renderer, canvas, &reference, period)?;
                if index >= WARMUP {
                    rows.push(row);
                }
            }
            for (i, name) in passes.iter().enumerate() {
                let [median, p95, p99] = percentiles(&rows, i);
                eprintln!(
                    "{} / {name} · GPU median {median} ns, p95 {p95} ns, p99 {p99} ns",
                    reference.id
                );
                summary.push(json!({"p50_ns":median,"p95_ns":p95,"p99_ns":p99}));
            }
        }
        self.presets.push(json!({
            "id":reference.id,"draws":stats.draws,"triangles":stats.triangles,
            "scratch_bytes":stats.post_bytes,"resident_bytes":stats.resident_bytes,
            "passes":passes,"samples_ns":rows,"summary":summary,
        }));
        Ok(())
    }

    pub fn save(self, dir: &Path) -> Result<()> {
        let data = json!({
            "schema":1,"workload":"offscreen-gallery-overview-v1",
            "width":SIZE[0],"height":SIZE[1],"warmup":WARMUP,"frames":FRAMES,
            "period_ns":self.period,"presets":self.presets,
        });
        serde_json::to_writer(fs::File::create_new(dir.join("timings.json"))?, &data)?;
        Ok(())
    }
}

struct Timer {
    queries: g::QuerySet,
    resolve: g::Buffer,
    staging: g::Buffer,
}

impl Timer {
    fn new(device: &g::Device, passes: usize) -> Self {
        let count = 2 * passes as u32;
        let queries = device.create_query_set(&g::QuerySetDescriptor {
            label: Some("Scene and effect boundaries"),
            ty: g::QueryType::Timestamp,
            count,
        });
        let buffer = |usage| {
            device.create_buffer(&g::BufferDescriptor {
                label: Some("Pass timestamps"),
                size: u64::from(count) * 8,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries,
            resolve: buffer(g::BufferUsages::QUERY_RESOLVE | g::BufferUsages::COPY_SRC),
            staging: buffer(g::BufferUsages::COPY_DST | g::BufferUsages::MAP_READ),
        }
    }

    fn measure(
        &self,
        gpu: &mut Offscreen,
        renderer: &mut Renderer,
        canvas: &Canvas,
        reference: &Reference<'_>,
        period: f64,
    ) -> Result<Vec<u64>> {
        let (pixels, _) = gpu.readback_with(canvas, |q, e, t, size| {
            let stats = renderer
                .render_timed(q, e, t, size, reference.camera, &self.queries)
                .map_err(|err| format!("Profiling failed: {err:?}"))?;
            let expected = reference.stats;
            if stats.post_bypassed
                || stats.post_passes != reference.effects.len()
                || stats.draws != expected.draws
                || stats.triangles != expected.triangles
                || stats.post_bytes != expected.post_bytes
                || stats.post_samples != expected.post_samples
            {
                return Err("GPU workload changed during capture".into());
            }
            e.resolve_query_set(&self.queries, 0..self.queries.count(), &self.resolve, 0);
            e.copy_buffer_to_buffer(&self.resolve, 0, &self.staging, 0, self.staging.size());
            Ok(true)
        })?;
        if pixels != reference.pixels {
            return Err(format!("{} changed during GPU timing", reference.id).into());
        }
        // readback_with has already waited for this submission. Map only the
        // small result buffer and release the mapping before the next frame.
        let slice = self.staging.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(g::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        gpu.device().poll(g::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(10)),
        })?;
        rx.recv_timeout(Duration::from_secs(1))??;
        let result = durations(&slice.get_mapped_range()?, period);
        self.staging.unmap();
        result
    }
}

fn durations(bytes: &[u8], period: f64) -> Result<Vec<u64>> {
    let (pairs, tail) = bytes.as_chunks::<16>();
    if pairs.is_empty() || !tail.is_empty() {
        return Err("Incomplete GPU timestamp pair".into());
    }
    pairs
        .iter()
        .map(|pair| {
            let start = u64::from_ne_bytes(*pair.first_chunk().unwrap());
            let end = u64::from_ne_bytes(*pair.last_chunk().unwrap());
            let ticks = end
                .checked_sub(start)
                .ok_or("GPU timestamp moved backwards")?;
            let ns = (ticks as f64 * period).round();
            if !ns.is_finite() || ns >= u64::MAX as f64 {
                return Err("Invalid GPU duration".into());
            }
            Ok(ns as u64)
        })
        .collect()
}

fn percentiles(rows: &[Vec<u64>], pass: usize) -> [u64; 3] {
    let mut sorted: Vec<_> = rows.iter().map(|row| row[pass]).collect();
    sorted.sort_unstable();
    [50, 95, 99].map(|p| sorted[(p * sorted.len()).div_ceil(100) - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a wgpu adapter"]
    fn gpu_unavailable_preserves_an_untimed_frame() -> Result<()> {
        // Deliberately request a real device without the optional feature.
        let mut gpu = Offscreen::new()?;
        let mut report = Report::new(&gpu)?;
        assert!(report.period.is_none());
        let mut renderer = Renderer::new(gpu.device(), super::super::capture::FORMAT);
        let mut canvas = Canvas::new();
        canvas.reset(SIZE[0], SIZE[1]);
        let camera = super::super::overview();
        let mut stats = Stats::default();
        let (pixels, _) = gpu.readback_with(&canvas, |q, e, t, size| {
            stats = renderer.render(q, e, t, size, camera).unwrap();
            Ok(true)
        })?;
        assert_eq!(pixels.len(), SIZE[0] as usize * SIZE[1] as usize * 4);
        report.record(
            &mut gpu,
            &mut renderer,
            &canvas,
            Reference {
                id: "direct",
                camera,
                effects: &[],
                pixels: &pixels,
                stats: &stats,
            },
        )?;
        let tmp = tempfile::tempdir()?;
        report.save(tmp.path())?;
        let data: Value = serde_json::from_slice(&fs::read(tmp.path().join("timings.json"))?)?;
        assert_eq!(data.get("period_ns"), Some(&Value::Null));
        let preset = &data["presets"][0];
        assert_eq!(preset["passes"], json!(["scene"]));
        assert_eq!(preset["summary"], json!([]));
        assert_eq!(preset["samples_ns"], json!([]));
        Ok(())
    }

    #[test]
    #[ignore = "requires a wgpu adapter with timestamps"]
    fn gpu_short_query_set_rejected_before_drawing() -> Result<()> {
        use kestrel_scene::{gpu::Error, shader::Pack};
        let mut gpu = Offscreen::profiling()?;
        let mut renderer = Renderer::new(gpu.device(), super::super::capture::FORMAT);
        let mut canvas = Canvas::new();
        canvas.reset(SIZE[0], SIZE[1]);
        let camera = super::super::overview();
        let p = Pack::builtin()?.prepare(
            "cinematic",
            &Default::default(),
            SIZE,
            super::super::SCRATCH_BUDGET,
        )?;
        renderer.set_shader(p)?;
        let short = Timer::new(gpu.device(), 3);
        gpu.readback_with(&canvas, |q, e, t, size| {
            assert_eq!(
                renderer.render_timed(q, e, t, size, camera, &short.queries),
                Err(Error::Target)
            );
            assert_eq!(
                renderer.render(q, e, t, size, camera).unwrap().post_passes,
                3
            );
            Ok(true)
        })?;
        Ok(())
    }

    #[test]
    fn tick_precision_and_discontinuities() {
        let ticks = [u64::MAX - 5, u64::MAX, 7, 7];
        assert_eq!(
            durations(bytemuck::cast_slice(&ticks), 0.5).unwrap(),
            [3, 0]
        );
        assert!(durations(bytemuck::cast_slice(&[7u64, 6]), 1.).is_err());
        assert!(durations(&[0; 24], 1.).is_err());
        assert!(durations(&[], 1.).is_err());
    }

    #[test]
    fn nearest_rank_by_pass() {
        let rows: Vec<_> = (1..=60).map(|i| vec![61 - i, i * 2]).collect();
        assert_eq!(percentiles(&rows, 0), [30, 57, 60]);
        assert_eq!(percentiles(&rows, 1), [60, 114, 120]);
    }
}
