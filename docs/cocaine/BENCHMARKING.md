# COCAINE benchmarking

COCAINE does not claim a performance change it has not measured. This page is
the method. Every change to rendering, memory or pacing is judged by it, and
the presets in the launcher stay "starting points" until it has been run on
the target PC.

## What is recorded

With telemetry on (the launcher default), the runtime
(`crates/larp-gpu/src/cocaine/telemetry.rs`) timestamps every **title frame**
at present. Frames added by frame generation are counted apart and never
mixed into frame times.

- `live.json` in the telemetry folder, rewritten every 500 ms, feeds the
  launcher's live charts.
- With capture on, `capture-<unix ms>.csv` gets one row per title frame:

  ```
  t_ms,frame_ms,generated,vram_budget_mb,vram_used_mb,shared_used_mb,working_set_mb
  ```

  Memory columns come from `IDXGIAdapter3::QueryVideoMemoryInfo` and the
  layer's resident private memory (the `working_set_mb` column), sampled once
  per batch and written on its first row; a field not sampled or not given by
  the system is empty, never zero.

The telemetry folder is `<cache folder>\cocaine\telemetry`. Without the
launcher, set it yourself:

```powershell
$env:COCAINE_TELEMETRY_DIR = 'D:\cocaine-telemetry'
$env:COCAINE_CAPTURE = '1'      # per-frame CSV; omit for live.json only
.\vodka.exe run ...
```

Neither variable changes rendering. Telemetry runs on a below-normal-priority
thread and the per-frame cost is one timestamp pushed into a buffer.

## Metrics

`vodka.exe bench-report <capture.csv> [--baseline <other.csv>]` prints, and
writes beside the capture as `<capture>.summary.json`:

| Metric | Definition |
|---|---|
| Average FPS | title frames ÷ wall time of the capture (not the mean of per-frame FPS) |
| Median frame time | 50th percentile of frame times |
| p99 / p99.9 frame time | nearest-rank percentiles |
| 1% low / 0.1% low | 1000 ÷ p99 and 1000 ÷ p99.9 frame time |
| 1% low (average) | FPS over the slowest 1% of frames, the other common definition |
| Frame-time σ | standard deviation of frame times |
| Stutters | frames longer than twice the median |
| VRAM peak / mean, budget | from the capture's memory columns |
| Shared (system) memory peak | memory spilled out of VRAM |
| Working-set peak | the layer's resident private memory |

The two 1% low definitions differ; reports name which one they quote.

## Procedure

1. **Same build, same driver, same settings except the one change.** Record
   the build hash, driver version and the exact `settings.ini` with each run.
2. **Warm caches.** Launch once and play the route before measuring, so
   shader translation and pipeline compiles are not in the numbers. The live
   "Pipelines" figure on Performance should read 0 during the route. Measure
   a cold-cache run separately if the change is about compile stutter.
3. **Fixed route, fixed length.** Use one of these and keep it identical:
   - **Prologue**: the first drive after the intro, GPU-heavy.
   - **City**: a fixed drive through the densest district, CPU-heavy (upstream
     reports about 30 FPS here; the title is often CPU-bound).
   - **Aim**: stand still and aim at a crowded street for 60 s, the most
     repeatable scene.
   Same time of day and weather where the game allows it.
4. **Quiet PC.** Close browsers and overlays; Hardware Monitor shows what else
   holds VRAM.
5. **At least three runs per configuration.** Compare medians, not best runs.
6. **Record:** in the launcher, Performance → **Launch & record**, play the
   route, quit. Then **Analyze** each capture, mark the "before" run as
   **baseline**, and analyze the "after" run against it.
7. **Visual correctness.** Take screenshots at the same spots before and
   after. A change that alters the image is not a performance improvement,
   whatever the numbers say.
8. **Crash frequency.** The Stability Center counts crashes from
   `crashes.jsonl`. A change that raises frame rate but adds a crash per
   hour is a regression.

## Reporting a change

Every performance change in COCAINE is reported with:

```
Change:        <what, commit>
PC:            Ryzen 7 5800X · RTX 3070 Ti 8 GB · 32 GB · 2560x1440 · driver <ver>
Route:         <Prologue | City | Aim>, warm caches, 3 runs each
                     before (median)   after (median)   change
Average FPS
1% low (p99)
0.1% low
Median frame time
p99 frame time
Stutters
VRAM peak / budget
Shared memory peak
Working-set peak
Crashes (n hours)
Visual check:  identical | differs (screenshots)
```

If a change cannot be measured this way, it is not reported as an
improvement.

## Status

The capture, report and comparison tools are implemented and unit-tested
(`crates/larp-core/src/framestats.rs`). No benchmark has been run yet: the
development environment has no Windows GPU or game. The first real runs on
the target PC establish the baseline for each preset.
