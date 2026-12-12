//! COCAINE: `bench-report`, the summary of a frame capture
//! (`COCAINE_CAPTURE=1`, `larp_gpu::cocaine::telemetry`) and its comparison
//! with a baseline capture.
//!
//! Prints average FPS, median frame time, the 1% and 0.1% lows, stutters and
//! the memory figures, and with `--baseline` the change of each. Writes
//! `<capture>.summary.json` beside the capture for the launcher. Only the
//! title's own frames count; frame generation's are reported apart.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use larp_core::framestats::{self, Capture, Summary};

fn load(path: &Path) -> Result<(Capture, Summary)> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let capture =
        framestats::parse_capture(&text).with_context(|| format!("{}", path.display()))?;
    let Some(summary) = framestats::summarize(&capture.frame_ms) else {
        bail!("{}: no frames in the capture", path.display());
    };
    Ok((capture, summary))
}

/// The rows of the report: label, value, and whether a higher value is
/// better (for the sign of a change).
fn rows(s: &Summary, c: &Capture) -> Vec<(&'static str, Option<f64>, bool)> {
    vec![
        ("Frames (title)", Some(s.frames as f64), true),
        ("Captured span (s)", Some(s.wall_ms / 1000.0), true),
        ("Average FPS", Some(s.avg_fps), true),
        ("Median frame time (ms)", Some(s.median_ms), false),
        ("1% low FPS (p99)", Some(s.low1_fps), true),
        ("0.1% low FPS (p99.9)", Some(s.low01_fps), true),
        ("1% low FPS (avg of worst 1%)", Some(s.low1_avg_fps), true),
        ("Frame time std dev (ms)", Some(s.stddev_ms), false),
        ("Longest frame (ms)", Some(s.max_ms), false),
        ("Stutters (> 2x median)", Some(s.stutters as f64), false),
        ("Generated frames (FG)", Some(c.generated as f64), true),
        ("VRAM budget (MB)", c.vram_budget_mb, true),
        ("VRAM peak (MB)", c.vram_peak_mb, false),
        ("VRAM mean (MB)", c.vram_mean_mb, false),
        ("Shared memory peak (MB)", c.shared_peak_mb, false),
        ("Process RAM peak (MB)", c.working_set_peak_mb, false),
    ]
}

fn fmt(v: Option<f64>) -> String {
    v.map_or_else(|| "n/a".to_owned(), |v| format!("{v:.1}"))
}

pub fn report(capture: &Path, baseline: Option<&Path>, write_json: bool) -> Result<()> {
    let (c, s) = load(capture)?;
    let base = baseline.map(load).transpose()?;
    println!("COCAINE bench report: {}", capture.display());
    if let Some(b) = baseline {
        println!("baseline:             {}", b.display());
    }
    println!();
    let now = rows(&s, &c);
    match &base {
        None => {
            for (label, v, _) in &now {
                println!("{label:<30} {:>10}", fmt(*v));
            }
        }
        Some((bc, bs)) => {
            println!(
                "{:<30} {:>10} {:>10} {:>9}",
                "", "baseline", "this run", "change"
            );
            for ((label, v, higher_better), (_, b, _)) in now.iter().zip(rows(bs, bc)) {
                let change = match (b, v) {
                    (Some(b), Some(v)) => framestats::change_percent(b, *v).map_or_else(
                        || "n/a".to_owned(),
                        |p| {
                            let better = if p == 0.0 {
                                ""
                            } else if (p > 0.0) == *higher_better {
                                " +"
                            } else {
                                " -"
                            };
                            format!("{p:+.1}%{better}")
                        },
                    ),
                    _ => "n/a".to_owned(),
                };
                println!("{label:<30} {:>10} {:>10} {change:>9}", fmt(b), fmt(*v));
            }
            println!();
            println!(
                "'+' marks a change for the better, '-' for the worse. One run is not a result:"
            );
            println!(
                "compare the median of 3 or more runs per configuration (docs/cocaine/BENCHMARKING.md)."
            );
        }
    }
    if write_json {
        let out = summary_path(capture);
        larp_core::ensure_outside_repo(&out)?;
        let label = capture
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        std::fs::write(&out, framestats::report_json(&label, &s, &c))
            .with_context(|| format!("writing {}", out.display()))?;
        println!();
        println!("summary written to {}", out.display());
    }
    Ok(())
}

/// `<capture>.summary.json`.
pub fn summary_path(capture: &Path) -> PathBuf {
    let mut name = capture.file_stem().unwrap_or_default().to_os_string();
    name.push(".summary.json");
    capture.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_sits_beside_the_capture() {
        assert_eq!(
            summary_path(Path::new("C:/t/capture-17.csv")),
            PathBuf::from("C:/t/capture-17.summary.json")
        );
    }
}
