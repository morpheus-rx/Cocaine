# COCAINE — Phase 1 Source Audit and Architecture Report

Audit of the VODKA source tree this fork starts from (upstream `skuza-oss/vodka`, commit
`f6e2b6c`, "Unreleased" after 0.6.1), written before COCAINE changed any code.

Everything below comes from reading the code and its documentation. Nothing in this report
was measured on hardware: the audit ran in a Linux container with no GPU, no Windows and no
game files. Numbers quoted from upstream are labelled as upstream's.

## 1. What the project is

VODKA runs the x86-64 code of an Xbox Series title natively on Windows. It loads the title's
PE image into its own process, implements the console's system API surface (HLE), and
translates the title's D3D12.X command streams and shaders into host D3D12. There is no CPU
emulation: the console CPU (Zen 2) and the PC CPU run the same instruction set, apart from a
few AMD-only instructions that are emulated in the exception handler
(`crates/larp-loader/src/crash.rs`, `emulate_amd_only`).

| Component | Path | Rust lines | Role |
| --- | --- | ---: | --- |
| CLI / front end | `apps/larp` | 13.7k | `vodka.exe`: `run`, `prepare-shaders`, `inspect`, title hooks, process setup |
| GPU translation | `crates/larp-gpu` | 152.9k | D3D12.X → host D3D12: lists, queues, fences, memory, pipelines, upscalers, frame generation, overlay |
| Shader translator | `crates/larp-shader` | 65.1k | Xbox DXBC/DXIL + GFX10 → host DXIL (own bitcode emitter and optimizer) |
| HLE | `crates/larp-hle` | 36.6k | Kernel, memory, threads, audio, input (GameInput, DualSense), settings |
| Title specifics | `crates/larp-game` | 8.7k | Build identities, patches, settings table (`settings.rs`, shared with the launcher) |
| Formats | `crates/larp-formats` | 8.3k | Texture tiling, BC packing, XMA/Opus audio |
| Loader | `crates/larp-loader` | 6.2k | PE mapping, relocation, TLS, crash reporting |
| Ultrawide | `crates/larp-ultrawide` | 2.4k | VI-Ultrawide (any aspect ratio) |
| Core | `crates/larp-core` | 0.6k | Paths (`LARP_CACHE_DIR`, `LARP_DATA_DIR`), logging, the source-tree guard |
| Small crates | `larp-pe`, `larp-pipeline`, `larp-tracy`, `larp-deflate`, `larp-opus` | 1.5k | PE reading, content-addressed cache, Tracy, C libraries |
| Launcher | `launcher/` | 4.5k TS + 4.7k Rust | Tauri 2 + WebView2, vanilla TypeScript UI, no framework |
| Replacement shaders | `shaders/replace` | 184 files | Hand-written HLSL that replaces specific translated shaders, compiled with DXC by `apps/larp/build.rs` |

Total: about 302k lines of Rust. The runtime targets `x86_64-pc-windows-msvc` only
(`rust-toolchain.toml`, Rust 1.98.1). The release profile uses fat LTO. Release builds
use `-C target-cpu=x86-64-v3` (AVX2).

## 2. Runtime architecture

### 2.1 Process flow (`apps/larp/src/run.rs`)

1. Resolve paths (`larp-core::Config`), map the title image and its DLLs (`larp-loader`), bind imports to HLE exports (`larp-hle`).
2. Load `settings.ini` (`larp-hle::settings`), then install crash reporting: a vectored exception handler, an unhandled-exception filter and a panic hook. All of them append to `<data>/7952987A/crashes.log`.
3. Place about 40 detours on title code (`apps/larp/src/hooks.rs`): stream pager, mip streaming, Reflex markers, render phases, input, settings, screen effects.
4. Start the title's main thread. The title creates its D3D12.X device through `d3d12_xs.dll` (HLE), which builds `larp-gpu`'s host device.

### 2.2 Graphics pipeline (`crates/larp-gpu`)

- **Command translation.** Title lists call into the layer for every command (the inline put pointer limits are kept at zero). Lists are recorded on host command lists by subrender workers (`subrender.rs`, default 8) and submitted in batches (`host.rs`, `submitahead.rs`, `host/sendprep.rs`). Upstream reports going from 152 to 78 command-list submissions a frame.
- **Memory.** Console memory is unified and title GPU addresses are CPU addresses. The layer keeps host copies of title buffers (`shadow`), uses write-watching to find CPU writes (`watch.rs`, 4 KiB dirty tracking), and copies shader-written ranges back (`copyback`).
- **Barriers.** Title barrier groups map onto host enhanced barriers (`barriers.rs`). Buffer barriers become global barriers, because title buffers have no single host resource.
- **Textures.** Placed in D3D12MA pools (`texheap.rs`, `d3d12ma/`). Tiled textures are detiled on the GPU, with 16 MiB of scratch space and a CPU fallback (`detile_gpu.rs`). Mip streaming is replaced by the layer (`mips.rs`, `pager.rs`). Read-only textures page asynchronously (`residency.rs`).
- **Frame pacing.** A virtual vblank clock that the title's interval drives (`frame.rs`), plus Reflex markers around the title's tick (`reflex.rs`), a hybrid spin-sleep, and long-frame (hitch) reports with per-phase timings (`host.rs`, `LARP_HITCH_MS`).
- **Upscaling and frame generation.** DLSS SR/RR (`dlss.rs`, `rr/`), DLSS FG through Streamline (`dlssfg.rs`, `streamline.rs`), FSR 3.1/4 SR and FG, XeSS SR and FG, and Reflex 2 Frame Warp (`framewarp.rs`, experimental).

### 2.3 VRAM management (`cardmem.rs`, `hostmem.rs`)

This is already the most developed part of the codebase for 8 GB cards:

- One budget for the whole layer. Each frame it reads `QueryVideoMemoryInfo`'s budget and usage, then aims for the budget minus a margin.
- Pools are ranked by class: Cache (dropped first), then Placeable (moved to system memory), then TitleDemand (bounded by the title's own stream budget), then Required.
- `texture_detail` drops streamed mips one or two levels, which saves about 3/4 of the nearest textures' memory per level. `--card-budget` emulates a smaller card. `kept_mips_mb` limits how many mips are kept.
- Upstream peak VRAM figures (RTX 3070 8 GB, Series S preset, 1080p): about 6.1–6.4 GB.

The source documents the failure mode for an 8 GB card: memory past the budget is demoted to system RAM, frames then take seconds, and the device is removed (`cardmem.rs` module comment: "11.8 and 13.6 GB in use at the removal").

### 2.4 Shader and pipeline caching

- **Translated shaders** (`shader_cache.rs` over `larp-pipeline::Cache`): content-addressed. The key covers the translator's normalized sources, the settings and the rules that apply to each shader. Entries are written atomically, and **an entry that fails to decode is deleted and translated again** (`cached()`).
- **Pipeline blobs** (`pipeline/blobs.rs`): one file per pipeline with a header holding a tag, the length and a hash. A file that is short or has a bad hash counts as damaged and is treated as absent. Blobs the driver refuses (`D3D12_ERROR_DRIVER_VERSION_MISMATCH`, `ADAPTER_NOT_FOUND`) are rebuilt and replaced. Writes go through a temporary name and a rename.
- **Warm manifest** (`pipeline/manifest.rs`, `warm-manifest-v1.bin`): magic number plus an identity header. A mismatch makes the run ignore the manifest.
- **Offline warming**: `vodka.exe prepare-shaders <game> --pipelines`.
- **Stutter sources still present by design:** first-time pipeline creation for a new view (the title's own PSO keys only become known when they are drawn); `LARP_LAZY_PIPELINES=1` trades startup time for first-visit hitches; pipeline retention stops below 4 GiB of RAM/commit headroom.

### 2.5 Stability facilities that already exist

| Facility | Where | State |
| --- | --- | --- |
| Crash log with symbolized frames and the title's last output | `larp-loader/src/crash.rs` | Present, text only |
| Host GPU failure path | `larp-gpu/src/host.rs` `fail()` → `larp-hle` `host_gpu_failed` | Present. **Always exits with `0x887A0005`, whatever the real removal reason** |
| DRED breadcrumbs and page faults | `host.rs`, `LARP_D3D12_DRED` | Opt-in |
| Aftermath | `aftermath.rs` | Only built with the `aftermath` feature |
| Device-removal context (submission phase, trail) | `host.rs` `removal_context()` | Present. **Does not include the VRAM figures at the removal** |
| Settings validation | `larp-hle/src/settings.rs` | Unknown keys and values are logged as warnings. The launcher **drops them silently** (`launcher/src-tauri/src/settings.rs::parse`) |
| Shader cache self-repair | see 2.4 | Present |
| Exit-code diagnosis | `launcher/src-tauri/src/process.rs` `diagnose_exit_code` | Present. It maps `0x887A0006` (HUNG) to the same text as REMOVED |

## 3. Launcher architecture (`launcher/`)

- **Backend** (`src-tauri`, separate Cargo workspace, Tauri 2): config (`config.rs`), `settings.ini` read/write sharing `larp-game/src/settings.rs` through `#[path]` (`settings.rs`), process spawn and stdout/stderr streaming as `process-log` events (`process.rs`), runtime downloads with pinned SHA-256 (`runtimes.rs`), self-updater (`updater.rs`), PC checks and fixes (`pcsetup.rs`), keybinds (`bindings.rs`), a static hardware probe through DXGI (`hardware.rs`).
- **Frontend** (`src/main.ts`, one 4,546-line module): string-template rendering, five tabs (Play, PC Setup, Settings, Runtimes, Console), theme presets (`palette.ts`). The live FPS chip comes from a regex over the runtime's once-a-second info line.
- **Live data available today:** an averaged FPS and frame time from the log line. There is no GPU utilization, temperature, CPU load or RAM in the launcher. Per-frame times exist only inside the game, while the F9 overlay is visible.

## 4. Findings

### 4.1 Fork-specific risks (must fix)

1. **The updater targets upstream.** `updater.rs` `REPO = "skuza-oss/vodka"` and the `git.gtahub.st/skuza/vodka` mirror. A COCAINE launcher would offer to install upstream VODKA over the fork, and the installer would replace COCAINE's files. **Fix:** point the update source at the fork's own releases and drop the upstream mirror.
2. **Attribution and modification notices.** GPL-3.0 §5(a) requires prominent notices that the work was modified, with a date. Upstream credits (README "License and credits") must be kept.

### 4.2 Stability gaps

1. The device-removal reason is lost at exit: every GPU failure ends with `0x887A0005`. `DEVICE_HUNG` (a TDR, usually a long dispatch or an overloaded GPU), `DEVICE_RESET`, `DRIVER_INTERNAL_ERROR` and `E_OUTOFMEMORY` call for different fixes.
2. There is no VRAM snapshot in the removal report. Over-budget demotion is the documented path to removal on 8 GB cards, so budget and usage at failure time are the most useful single datum.
3. Crash reports are free text only. The launcher scrapes the last 24 lines of `crashes.log`, and only if the file is less than 120 s old. There is no crash history and no machine-readable record.
4. Invalid `settings.ini` lines are invisible to the user.
5. Exit-code diagnosis maps `0xC0000409` to "Out of VRAM / Pagefile". In general `0xC0000409` is `STATUS_STACK_BUFFER_OVERRUN` / fail-fast. Panics are already filtered out before this point, but the advice can still mislead.

### 4.3 Performance observations (not measured: these are hypotheses to test, not claims)

- Upstream's own data (RTX 3070, 1080p, DLSS Quality, RT on) shows City at about 30 fps median and 1% lows of about 23 fps. That makes the title CPU/translation-bound in the open world: upstream reports 3.9 ms of CPU frame prep, and the draw-count bands correlate with frame time. At 1440p the GPU share grows, and DLSS Balanced or Performance becomes the main lever.
- `frame_rate` tops out at 60 (the title's game clock). On a 180 Hz display, presented rates above 60 come only from frame generation. DLSS FG on RTX 30 needs the third-party MFG-Unlocker, which the launcher's crash diagnosis already lists as a common crash source. **This is a stability/performance trade-off that the presets must make explicitly.**
- On 8 GB, the levers that matter most are `texture_detail`, Series S vs X, Ray Reconstruction (extra VRAM; `LARP_DLSS_KEEP_SR=0` releases SR while RR runs) and frame generation (extra VRAM for its resources).
- The hot paths in `larp-gpu` are already lock-free and profiled (Tracy and PGO in upstream releases). Rewriting them blind would go against "don't rewrite working code". COCAINE changes to the hot path need a Tracy capture and a before/after benchmark on the target machine first.

## 5. Dependencies and licensing

| Item | License | Distribution |
| --- | --- | --- |
| VODKA / larp source | GPL-3.0-or-later | Source; every binary release must offer the full corresponding source (README, GPLv3 §6) |
| D3D12 Memory Allocator | MIT (`crates/larp-gpu/d3d12ma/LICENSE.txt`) | Compiled in |
| libopus 1.5.2 | BSD-3-Clause | Compiled in |
| libdeflate 1.27 | MIT | Compiled in |
| Archivo font | OFL (`launcher/src/fonts/OFL.txt`) | Bundled |
| Rust crates | Mostly MIT/Apache-2.0 (`Cargo.lock`) | Compiled in |
| Agility SDK, DLSS, Streamline, FSR, XeSS, SDL3 | Vendor licenses | **Not redistributed**; downloaded by the user with pinned hashes (`scripts/get-runtimes.ps1`, `runtimes.rs`) |
| MFG-Unlocker | Third party | Downloaded on demand, not bundled |
| Game executable, assets, caches | Proprietary | **Never in the repo or the release.** `.larp-root` plus `larp-core::policy` refuse to write game-derived data under the source tree |

Licensing notes for COCAINE:

- Keep the `LICENSE`, the upstream credits, and every third-party notice.
- Mark the work as modified (`NOTICE.md`).
- Publish source for every binary.
- `shaders/replace` holds HLSL "written by hand or adapted from the layer's own translation output" (`shaders/replace/README.md`). COCAINE adds no shader that comes from game output.
- `crates/larp-game/src/early_pipelines/*.txt` holds pipeline keys (hashes), not game code. It stays as upstream ships it.

## 6. Upstream relationship and merge strategy

- `origin` (`morpheus-rx/Cocaine`) holds VODKA's full history; upstream is `skuza-oss/vodka`.
- To keep merges cheap, COCAINE changes are:
  - **New files where possible**: `crates/larp-gpu/src/cocaine/`, `crates/larp-core/src/framestats.rs`, `launcher/src-tauri/src/{monitor,stability,presets,telemetry}.rs`, `launcher/src/cocaine/`, `docs/cocaine/`.
  - **One-line hooks** in upstream files (`host.rs`, `lib.rs`, `run.rs`), each marked `// COCAINE:`.
  - **Opt-in or launcher-driven**: telemetry only runs when `COCAINE_TELEMETRY_DIR` is set, so an upstream-style command line behaves exactly like VODKA.
- Upstream merge: `git remote add upstream https://github.com/skuza-oss/vodka && git fetch upstream && git merge upstream/main`. Conflicts should stay limited to the marked hook lines and the launcher shell.

## 7. Baseline benchmark methodology

Phase 6 requires before/after measurements. The method:

1. **Fixed conditions.** Same driver, same Windows power plan, nothing else running, GPU at stock clocks, the same save, and the same `settings.ini` apart from the variable under test. Record the driver version and `COCAINE | RTX 3070 Ti 8GB` preset name in the run notes.
2. **Warm caches.** Launch once and play past world entry, so the pipeline and shader caches are warm. Only measure the second and later launches. Separately, measure cold-cache stutter as its own scenario (first launch after clearing only the pipeline cache).
3. **Scenarios.**
   - (A) Prologue cutscene: deterministic, 120 s from the first frame of the cutscene.
   - (B) City: drive a fixed route for 120 s after 15 s of warm-up.
   - (C) Aim/combat: 60 s, for texture-streaming stalls.
4. **Capture.** Set `COCAINE_CAPTURE=1` (or use the launcher's *Record benchmark*). The runtime writes one CSV row per presented title frame: present interval, VRAM budget/usage sampled at 2 Hz, and process working set. Frame-generated frames are counted separately and **not** included in FPS figures.
5. **Repeat.** At least 3 runs per configuration. Report the median of the runs.
6. **Metrics** (`vodka.exe bench-report`): average FPS (frames ÷ wall time), median frame time, 1% and 0.1% low (FPS at the 99th / 99.9th percentile frame time), frame-time standard deviation, the count of frames over 2× the median (stutter), peak and mean VRAM, peak working set.
7. **Correctness.** For each change, capture screenshots at the same scene points (scenario A is deterministic) and compare them visually. Any rendering difference fails the change, whatever the FPS.
8. **Crash frequency.** The structured crash record (`crashes.jsonl`) counts crashes per hour played, per configuration.

No COCAINE change is reported as a performance improvement until this procedure has run on the target machine (Ryzen 7 5800X, RTX 3070 Ti 8 GB, 2560×1440 at 180 Hz, Windows 11).

## 8. Verification constraints of the development environment

This audit and the first implementation round were done in a Linux container:

- **Possible here:** type-checking the entire workspace for Windows (`x86_64-pc-windows-gnu` with MinGW-w64 and Microsoft's DirectX-Headers); unit tests of platform-independent crates; building the launcher frontend (`tsc`, Vite) and type-checking its Tauri backend for Windows.
- **Not possible here:** running the D3D12 runtime, the game, DXC shader compilation (DXC is not obtainable in this container) or any benchmark. The real MSVC build and the runtime tests must run on Windows (`scripts/check.ps1`; the GitHub Actions workflow `check.yml` runs on pull requests).
