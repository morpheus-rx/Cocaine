//! COCAINE: live frame telemetry for the launcher and benchmark captures.
//!
//! Off unless the launcher (or the user) names a folder in
//! `COCAINE_TELEMETRY_DIR`: then each title frame at the host's present
//! records its interval ([`frame`]), and a thread of its own, twice a
//! second, writes `live.json` there (replaced atomically, so a reader never
//! sees half a file) with the last second's frame rate, the last minute's
//! lows, the card's memory as the system accounts it and the process's
//! resident memory. With `COCAINE_CAPTURE=1` as well, every frame is also
//! appended to `capture-<unix ms>.csv` (`larp_core::framestats` format),
//! which `vodka.exe bench-report` summarizes.
//!
//! Off, a present costs one load of an initialized `OnceLock`. On, a
//! present takes an uncontended lock to push 16 bytes; the files are
//! written by the telemetry thread only, at below-normal priority, never
//! on a frame thread.
//!
//! Frames inserted by frame generation are counted apart ([`generated`])
//! and never enter the frame rate or the lows.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use larp_core::framestats::{self, CAPTURE_HEADER, Row};

/// How often the thread writes.
const PERIOD: Duration = Duration::from_millis(500);
/// The span the lows of `live.json` are taken over.
const LOWS_SPAN_MS: f64 = 60_000.0;

struct State {
    dir: PathBuf,
    capture: bool,
    start: Instant,
}

/// A title frame: when it reached the present (µs since the start) and the
/// interval since the previous one.
#[derive(Clone, Copy)]
struct Sample {
    t_us: u64,
    dt_us: u64,
}

static STATE: OnceLock<Option<State>> = OnceLock::new();
static SAMPLES: Mutex<Vec<Sample>> = Mutex::new(Vec::new());
/// The last frame's time in µs since the start, `u64::MAX` before the first.
static LAST_US: AtomicU64 = AtomicU64::new(u64::MAX);
/// Frames frame generation presented since the thread last looked.
static GENERATED: AtomicU64 = AtomicU64::new(0);

fn state() -> Option<&'static State> {
    STATE
        .get_or_init(|| {
            let dir = std::env::var_os("COCAINE_TELEMETRY_DIR")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from)?;
            if let Err(e) = std::fs::create_dir_all(&dir) {
                tracing::warn!(
                    "COCAINE telemetry: cannot create {}: {e}; telemetry is off",
                    dir.display()
                );
                return None;
            }
            let capture = larp_core::switch::on("COCAINE_CAPTURE");
            tracing::info!(
                "COCAINE telemetry: writing live.json{} to {}",
                if capture {
                    " and a per-frame capture"
                } else {
                    ""
                },
                dir.display()
            );
            Some(State {
                dir,
                capture,
                start: Instant::now(),
            })
        })
        .as_ref()
}

/// One of the title's frames reached the host's present.
pub(crate) fn frame() {
    let Some(state) = state() else { return };
    let t_us = state.start.elapsed().as_micros() as u64;
    let last = LAST_US.swap(t_us, Relaxed);
    if last == u64::MAX {
        start_thread(state);
        return;
    }
    let sample = Sample {
        t_us,
        dt_us: t_us.saturating_sub(last),
    };
    SAMPLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(sample);
}

/// Frame generation presented `n` frames beyond the title's.
pub(crate) fn generated(n: u64) {
    if state().is_some() {
        GENERATED.fetch_add(n, Relaxed);
    }
}

fn start_thread(state: &'static State) {
    let spawned = std::thread::Builder::new()
        .name("cocaine-telemetry".into())
        .spawn(move || {
            lower_priority();
            run(state)
        });
    if let Err(e) = spawned {
        tracing::warn!("COCAINE telemetry: thread not started: {e}");
    }
}

fn lower_priority() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: our own thread's priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// What the card's memory and the process's memory were at a look, MiB.
#[derive(Clone, Copy, Default)]
struct Memory {
    budget: Option<f64>,
    used: Option<f64>,
    shared: Option<f64>,
    resident: Option<f64>,
}

fn memory() -> Memory {
    const MIB: f64 = (1u64 << 20) as f64;
    let groups = crate::host::host().and_then(|h| h.video_memory_groups());
    Memory {
        budget: groups.map(|[own, _]| own[0] as f64 / MIB),
        used: groups.map(|[own, _]| own[1] as f64 / MIB),
        shared: groups.map(|[_, shared]| shared[1] as f64 / MIB),
        resident: Some(crate::host::private_resident() as f64 / MIB),
    }
}

fn run(state: &'static State) {
    let mut window: std::collections::VecDeque<f64> = std::collections::VecDeque::new();
    let mut window_ms = 0.0;
    let mut total_frames: u64 = 0;
    let mut capture = state.capture.then(|| open_capture(state)).flatten();
    loop {
        std::thread::sleep(PERIOD);
        let batch = std::mem::take(&mut *SAMPLES.lock().unwrap_or_else(|e| e.into_inner()));
        let generated = GENERATED.swap(0, Relaxed);
        let mem = memory();
        total_frames += batch.len() as u64;

        if let Some((path, file)) = capture.as_mut()
            && let Err(e) = write_rows(file, &batch, generated, mem)
        {
            tracing::warn!("COCAINE telemetry: capture {} stopped: {e}", path.display());
            capture = None;
        }

        for s in &batch {
            let ms = s.dt_us as f64 / 1000.0;
            window.push_back(ms);
            window_ms += ms;
        }
        while window_ms > LOWS_SPAN_MS && window.len() > 1 {
            window_ms -= window.pop_front().unwrap_or(0.0);
        }
        // The last second's figures: the newest frames that fit in 1000 ms.
        let mut second = Vec::new();
        let mut second_ms = 0.0;
        for ms in window.iter().rev() {
            if second_ms >= 1000.0 {
                break;
            }
            second.push(*ms);
            second_ms += ms;
        }
        let recent = framestats::summarize(&second);
        let lows = framestats::summarize(window.make_contiguous());
        let json = live_json(
            state,
            total_frames,
            recent.as_ref(),
            lows.as_ref(),
            generated,
            mem,
            capture.as_ref().map(|c| &c.0),
        );
        write_atomically(&state.dir.join("live.json"), json.as_bytes());
    }
}

fn open_capture(state: &State) -> Option<(PathBuf, std::io::BufWriter<std::fs::File>)> {
    let path = state.dir.join(format!("capture-{}.csv", unix_ms()));
    let opened = std::fs::File::create(&path).and_then(|f| {
        let mut w = std::io::BufWriter::new(f);
        writeln!(w, "{CAPTURE_HEADER}")?;
        writeln!(w, "# COCAINE capture, process {}", std::process::id())?;
        w.flush()?;
        Ok(w)
    });
    match opened {
        Ok(w) => {
            tracing::info!("COCAINE telemetry: capturing frames to {}", path.display());
            Some((path, w))
        }
        Err(e) => {
            tracing::warn!("COCAINE telemetry: cannot create {}: {e}", path.display());
            None
        }
    }
}

/// Appends `batch`, the memory figures on its first row and the generated
/// frames on its last, then flushes, so a process that is killed loses at
/// most the last half second.
fn write_rows(
    file: &mut impl std::io::Write,
    batch: &[Sample],
    generated: u64,
    mem: Memory,
) -> std::io::Result<()> {
    for (i, s) in batch.iter().enumerate() {
        let first = i == 0;
        let row = Row {
            t_ms: s.t_us as f64 / 1000.0,
            frame_ms: s.dt_us as f64 / 1000.0,
            generated: if i + 1 == batch.len() {
                generated.min(u64::from(u32::MAX)) as u32
            } else {
                0
            },
            vram_budget_mb: mem.budget.filter(|_| first),
            vram_used_mb: mem.used.filter(|_| first),
            shared_used_mb: mem.shared.filter(|_| first),
            working_set_mb: mem.resident.filter(|_| first),
        };
        writeln!(file, "{}", row.to_line())?;
    }
    file.flush()
}

fn live_json(
    state: &State,
    frames: u64,
    recent: Option<&framestats::Summary>,
    lows: Option<&framestats::Summary>,
    generated: u64,
    mem: Memory,
    capture: Option<&PathBuf>,
) -> String {
    let num = |v: Option<f64>| {
        v.filter(|v| v.is_finite())
            .map_or("null".to_owned(), |v| format!("{v:.2}"))
    };
    let gen_fps = generated as f64 / PERIOD.as_secs_f64();
    format!(
        concat!(
            "{{\"version\":1,\"pid\":{},\"unixMs\":{},\"uptimeMs\":{},\"frames\":{},",
            "\"fps\":{},\"frameMs\":{},\"low1Fps\":{},\"low01Fps\":{},\"maxMs\":{},\"stutters\":{},",
            "\"generatedFps\":{},\"vramBudgetMb\":{},\"vramUsedMb\":{},\"sharedUsedMb\":{},",
            "\"residentMb\":{},\"pipelinesMaking\":{},\"capture\":{}}}"
        ),
        std::process::id(),
        unix_ms(),
        state.start.elapsed().as_millis(),
        frames,
        num(recent.map(|s| s.avg_fps)),
        num(recent.map(|s| s.median_ms)),
        num(lows.map(|s| s.low1_fps)),
        num(lows.map(|s| s.low01_fps)),
        num(lows.map(|s| s.max_ms)),
        lows.map_or(0, |s| s.stutters),
        num(Some(gen_fps)),
        num(mem.budget),
        num(mem.used),
        num(mem.shared),
        num(mem.resident),
        crate::pipeline::making(),
        capture.map_or("null".to_owned(), |p| framestats::json_string(
            &p.display().to_string()
        )),
    )
}

fn write_atomically(path: &std::path::Path, bytes: &[u8]) {
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}
