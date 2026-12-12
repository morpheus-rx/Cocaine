//! COCAINE: frame-time statistics and the benchmark capture format.
//!
//! One implementation for the runtime's live telemetry, `vodka.exe
//! bench-report` and the launcher, so every number COCAINE reports comes
//! from the same arithmetic.
//!
//! Definitions (stated, since tools disagree):
//! - **Average FPS**: frames divided by the summed frame time (wall time of
//!   the captured span), not the mean of per-frame FPS.
//! - **1% / 0.1% low**: the frame rate at the 99th / 99.9th percentile frame
//!   time (nearest rank). `low1_avg_fps` is the other common definition, the
//!   average frame rate of the slowest 1% of frames.
//! - **Stutter**: a frame longer than twice the median frame time.
//!
//! Only frames the title rendered count. Frames inserted by frame generation
//! are recorded apart and never enter these figures.

use std::fmt::Write as _;

/// Statistics of one run's frame times.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub wall_ms: f64,
    pub avg_fps: f64,
    pub mean_ms: f64,
    pub median_ms: f64,
    pub p99_ms: f64,
    pub p999_ms: f64,
    pub max_ms: f64,
    pub low1_fps: f64,
    pub low01_fps: f64,
    pub low1_avg_fps: f64,
    pub stddev_ms: f64,
    pub stutters: usize,
}

/// The value at quantile `q` (0..=1) of `sorted` (ascending), nearest rank.
fn nearest_rank(sorted: &[f64], q: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn fps(ms: f64) -> f64 {
    if ms > 0.0 { 1000.0 / ms } else { 0.0 }
}

/// Summarizes frame times in milliseconds. Non-finite and non-positive
/// samples are ignored; `None` when nothing is left.
pub fn summarize(frame_ms: &[f64]) -> Option<Summary> {
    let mut sorted: Vec<f64> = frame_ms
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let wall_ms: f64 = sorted.iter().sum();
    let mean_ms = wall_ms / n as f64;
    let median_ms = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };
    let variance = sorted.iter().map(|v| (v - mean_ms).powi(2)).sum::<f64>() / n as f64;
    let p99_ms = nearest_rank(&sorted, 0.99);
    let p999_ms = nearest_rank(&sorted, 0.999);
    let worst = n.div_ceil(100);
    let worst_ms: f64 = sorted[n - worst..].iter().sum::<f64>() / worst as f64;
    Some(Summary {
        frames: n,
        wall_ms,
        avg_fps: fps(mean_ms),
        mean_ms,
        median_ms,
        p99_ms,
        p999_ms,
        max_ms: sorted[n - 1],
        low1_fps: fps(p99_ms),
        low01_fps: fps(p999_ms),
        low1_avg_fps: fps(worst_ms),
        stddev_ms: variance.sqrt(),
        stutters: sorted.iter().filter(|v| **v > 2.0 * median_ms).count(),
    })
}

/// The header of a capture file, one row per presented title frame.
///
/// `t_ms` is the time since the capture began, `frame_ms` the interval since
/// the previous title frame, `generated` the frames frame generation
/// presented since then. The memory columns are filled about twice a second
/// and empty otherwise (MiB).
pub const CAPTURE_HEADER: &str =
    "t_ms,frame_ms,generated,vram_budget_mb,vram_used_mb,shared_used_mb,working_set_mb";

/// One row of a capture.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Row {
    pub t_ms: f64,
    pub frame_ms: f64,
    pub generated: u32,
    pub vram_budget_mb: Option<f64>,
    pub vram_used_mb: Option<f64>,
    pub shared_used_mb: Option<f64>,
    pub working_set_mb: Option<f64>,
}

impl Row {
    /// The row as a line of the capture file, without its line ending.
    pub fn to_line(&self) -> String {
        let opt = |v: Option<f64>| v.map(|v| format!("{v:.0}")).unwrap_or_default();
        format!(
            "{:.3},{:.3},{},{},{},{},{}",
            self.t_ms,
            self.frame_ms,
            self.generated,
            opt(self.vram_budget_mb),
            opt(self.vram_used_mb),
            opt(self.shared_used_mb),
            opt(self.working_set_mb)
        )
    }
}

/// A parsed capture: its frames and the memory figures seen in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Capture {
    pub frame_ms: Vec<f64>,
    pub generated: u64,
    pub vram_budget_mb: Option<f64>,
    pub vram_peak_mb: Option<f64>,
    pub vram_mean_mb: Option<f64>,
    pub shared_peak_mb: Option<f64>,
    pub working_set_peak_mb: Option<f64>,
}

/// Why a capture could not be read.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CaptureError {
    #[error("not a COCAINE capture: the first line is not `{CAPTURE_HEADER}`")]
    Header,
    #[error("line {line}: {what}")]
    Row { line: usize, what: String },
}

/// Parses a capture file. Blank lines and lines starting with `#` (notes)
/// are skipped; a malformed row is an error naming its line.
pub fn parse_capture(text: &str) -> Result<Capture, CaptureError> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().enumerate();
    let header = lines
        .by_ref()
        .find(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'));
    if header.map(|(_, l)| l.trim()) != Some(CAPTURE_HEADER) {
        return Err(CaptureError::Header);
    }
    let mut capture = Capture::default();
    let (mut vram_sum, mut vram_n) = (0.0, 0usize);
    let peak = |slot: &mut Option<f64>, v: Option<f64>| {
        if let Some(v) = v {
            *slot = Some(slot.map_or(v, |p: f64| p.max(v)));
        }
    };
    for (i, line) in lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let row = |what: &str| CaptureError::Row {
            line: i + 1,
            what: what.to_owned(),
        };
        let cells: Vec<&str> = line.split(',').collect();
        if cells.len() != 7 {
            return Err(row(&format!("expected 7 fields, found {}", cells.len())));
        }
        let num = |idx: usize| -> Result<Option<f64>, CaptureError> {
            let cell = cells[idx].trim();
            if cell.is_empty() {
                return Ok(None);
            }
            cell.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(Some)
                .ok_or_else(|| row(&format!("field {} is not a number: `{cell}`", idx + 1)))
        };
        let frame = num(1)?.ok_or_else(|| row("frame_ms is empty"))?;
        capture.frame_ms.push(frame);
        capture.generated += num(2)?.unwrap_or(0.0) as u64;
        if let Some(b) = num(3)? {
            capture.vram_budget_mb = Some(b);
        }
        let used = num(4)?;
        if let Some(u) = used {
            vram_sum += u;
            vram_n += 1;
        }
        peak(&mut capture.vram_peak_mb, used);
        peak(&mut capture.shared_peak_mb, num(5)?);
        peak(&mut capture.working_set_peak_mb, num(6)?);
    }
    if vram_n > 0 {
        capture.vram_mean_mb = Some(vram_sum / vram_n as f64);
    }
    Ok(capture)
}

/// A JSON object of `summary` and the memory figures of `capture`, for the
/// launcher and for keeping beside the capture.
pub fn report_json(label: &str, summary: &Summary, capture: &Capture) -> String {
    let mut s = String::from("{");
    let _ = write!(s, "\"label\":{},", json_string(label));
    let num = |s: &mut String, k: &str, v: f64| {
        let _ = write!(
            s,
            "\"{k}\":{},",
            if v.is_finite() {
                format!("{v:.3}")
            } else {
                "null".into()
            }
        );
    };
    let opt = |s: &mut String, k: &str, v: Option<f64>| match v {
        Some(v) => num(s, k, v),
        None => {
            let _ = write!(s, "\"{k}\":null,");
        }
    };
    let _ = write!(s, "\"frames\":{},", summary.frames);
    let _ = write!(s, "\"generatedFrames\":{},", capture.generated);
    num(&mut s, "wallMs", summary.wall_ms);
    num(&mut s, "avgFps", summary.avg_fps);
    num(&mut s, "meanMs", summary.mean_ms);
    num(&mut s, "medianMs", summary.median_ms);
    num(&mut s, "p99Ms", summary.p99_ms);
    num(&mut s, "p999Ms", summary.p999_ms);
    num(&mut s, "maxMs", summary.max_ms);
    num(&mut s, "low1Fps", summary.low1_fps);
    num(&mut s, "low01Fps", summary.low01_fps);
    num(&mut s, "low1AvgFps", summary.low1_avg_fps);
    num(&mut s, "stddevMs", summary.stddev_ms);
    let _ = write!(s, "\"stutters\":{},", summary.stutters);
    opt(&mut s, "vramBudgetMb", capture.vram_budget_mb);
    opt(&mut s, "vramPeakMb", capture.vram_peak_mb);
    opt(&mut s, "vramMeanMb", capture.vram_mean_mb);
    opt(&mut s, "sharedPeakMb", capture.shared_peak_mb);
    opt(&mut s, "workingSetPeakMb", capture.working_set_peak_mb);
    s.pop();
    s.push('}');
    s
}

/// `text` as a JSON string literal.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The relative change from `before` to `after` in percent, `None` when
/// `before` is zero.
pub fn change_percent(before: f64, after: f64) -> Option<f64> {
    (before != 0.0).then(|| (after - before) / before * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn steady_frames_have_equal_average_and_lows() {
        let s = summarize(&[16.0; 100]).unwrap();
        assert_eq!(s.frames, 100);
        assert!(close(s.avg_fps, 62.5));
        assert!(close(s.low1_fps, 62.5));
        assert!(close(s.stddev_ms, 0.0));
        assert_eq!(s.stutters, 0);
    }

    #[test]
    fn one_spike_in_a_hundred_sets_the_one_percent_low() {
        let mut frames = vec![10.0; 99];
        frames.push(50.0);
        let s = summarize(&frames).unwrap();
        // 99th percentile by nearest rank of 100 samples is the 99th: 10 ms.
        assert!(close(s.p99_ms, 10.0));
        // The slowest 1% (one frame) averages 50 ms.
        assert!(close(s.low1_avg_fps, 20.0));
        assert!(close(s.p999_ms, 50.0));
        assert!(close(s.max_ms, 50.0));
        assert_eq!(s.stutters, 1);
        // Average FPS is frames over wall time, not a mean of rates.
        assert!(close(s.avg_fps, 100.0 / (99.0 * 10.0 + 50.0) * 1000.0));
    }

    #[test]
    fn two_spikes_in_a_hundred_reach_the_percentile() {
        let mut frames = vec![10.0; 98];
        frames.extend([40.0, 50.0]);
        let s = summarize(&frames).unwrap();
        assert!(close(s.p99_ms, 40.0));
        assert!(close(s.low1_fps, 25.0));
    }

    #[test]
    fn invalid_samples_are_ignored() {
        assert_eq!(summarize(&[]), None);
        assert_eq!(summarize(&[0.0, -1.0, f64::NAN, f64::INFINITY]), None);
        assert_eq!(summarize(&[f64::NAN, 20.0]).unwrap().frames, 1);
    }

    #[test]
    fn even_count_median_is_the_mean_of_the_middle_pair() {
        assert!(close(
            summarize(&[10.0, 20.0, 30.0, 40.0]).unwrap().median_ms,
            25.0
        ));
    }

    #[test]
    fn capture_round_trips() {
        let rows = [
            Row {
                t_ms: 0.0,
                frame_ms: 16.6,
                generated: 1,
                vram_budget_mb: Some(7300.0),
                vram_used_mb: Some(6000.0),
                shared_used_mb: Some(300.0),
                working_set_mb: Some(9000.0),
            },
            Row {
                t_ms: 16.6,
                frame_ms: 16.7,
                generated: 1,
                ..Row::default()
            },
            Row {
                t_ms: 33.3,
                frame_ms: 33.4,
                generated: 0,
                vram_used_mb: Some(6200.0),
                ..Row::default()
            },
        ];
        let text = std::iter::once(CAPTURE_HEADER.to_owned())
            .chain(std::iter::once("# preset: Balanced".to_owned()))
            .chain(rows.iter().map(Row::to_line))
            .collect::<Vec<_>>()
            .join("\n");
        let c = parse_capture(&text).unwrap();
        assert_eq!(c.frame_ms, vec![16.6, 16.7, 33.4]);
        assert_eq!(c.generated, 2);
        assert_eq!(c.vram_budget_mb, Some(7300.0));
        assert_eq!(c.vram_peak_mb, Some(6200.0));
        assert_eq!(c.vram_mean_mb, Some(6100.0));
        assert_eq!(c.shared_peak_mb, Some(300.0));
        assert_eq!(c.working_set_peak_mb, Some(9000.0));
    }

    #[test]
    fn malformed_captures_are_refused_with_their_line() {
        assert_eq!(parse_capture("a,b\n1,2"), Err(CaptureError::Header));
        let bad = format!("{CAPTURE_HEADER}\n0,16,0,,,,\n1,abc,0,,,,");
        assert!(matches!(
            parse_capture(&bad),
            Err(CaptureError::Row { line: 3, .. })
        ));
        let short = format!("{CAPTURE_HEADER}\n0,16");
        assert!(matches!(
            parse_capture(&short),
            Err(CaptureError::Row { line: 2, .. })
        ));
    }

    #[test]
    fn report_is_json_with_nulls_for_missing_memory() {
        let s = summarize(&[10.0, 20.0]).unwrap();
        let json = report_json("run \"A\"", &s, &Capture::default());
        assert!(json.starts_with("{\"label\":\"run \\\"A\\\"\","));
        assert!(json.contains("\"vramPeakMb\":null"));
        assert!(json.ends_with('}'));
        assert!(!json.contains(",}"));
    }

    #[test]
    fn change_is_relative_to_before() {
        assert_eq!(change_percent(50.0, 55.0), Some(10.0));
        assert_eq!(change_percent(0.0, 5.0), None);
    }
}
