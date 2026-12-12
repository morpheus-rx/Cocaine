# COCAINE — Project Handoff

Written 2026-12-12 at the end of the first development session, from the
repository as it stands (not from memory). Read this, then `CLAUDE.md`,
before changing anything.

Status words used throughout:

- **Implemented**: code exists and compiles in the checks named.
- **Unit-tested**: automated tests exist and passed in this environment.
- **Verified**: shown to work end to end on real Windows with the game. Nothing
  in COCAINE has reached this level yet.

---

## 1. Identity and goal

COCAINE is a personal, independently maintained fork of
[VODKA](https://github.com/skuza-oss/vodka) by skuza, a Windows x64 Xbox Series
compatibility layer (itself a fork of `larp`). License: GPL-3.0-or-later,
upstream attribution kept (`NOTICE.md`, README header).

Target PC: Ryzen 7 5800X, RTX 3070 Ti 8 GB (ASUS TUF), 32 GB DDR4-3200,
2560×1440 @ 180 Hz, Windows 11.

Goals, in order: stability first, measured performance second, a premium
launcher third. No improvement is claimed without before/after measurement
(`docs/cocaine/BENCHMARKING.md`).

## 2. Git and synchronization state

| Item | Value |
|---|---|
| Working branch | `claude/fervent-goodall-96ti82` (the COCAINE branch) |
| Remote | `origin` = `https://github.com/morpheus-rx/Cocaine` |
| Upstream base commit | `f6e2b6c` "Speed up DXC builds and check Windows builds, packaging and issue log links" |
| COCAINE commits | `7bfdd35`, `11bf3a1`, `42174c3` (code), plus the documentation commit that adds this file |
| Remote state at writing | `42174c3` and both earlier commits confirmed on GitHub (`git ls-remote` and the GitHub API). See the final report for the documentation commit. |
| Local clone | Shallow (history before `81effbd` not downloaded). Harmless for work; matters for bundles. |
| Backups | `cocaine-backup/` and `cocaine-backup-42174c3.tar.gz` in the repo root, excluded via `.git/info/exclude` (not committed). They exist only in the session container. Restore steps: `cocaine-backup/RESTORE.md`. |

The first two push attempts failed with HTTP 403 (Claude GitHub App access);
access was later granted and the push succeeded.

## 3. Repository architecture

Two independent Cargo workspaces plus a web frontend.

### 3.1 Runtime workspace (root `Cargo.toml`, `members = ["crates/*", "apps/*"]`)

Rust 1.98.1 (`rust-toolchain.toml`), target `x86_64-pc-windows-msvc`,
release profile `lto = "fat"`. Approximate sizes (lines of Rust):

| Crate | Lines | Role |
|---|---|---|
| `apps/larp` | 13.9k | `vodka.exe` CLI: inspect, census, convert, `run`, and COCAINE's `bench-report` |
| `crates/larp-gpu` | 153k | D3D12.X command streams and GPU memory → host D3D12. Contains `cardmem.rs` (layer-wide VRAM budget), pipeline caching, frame pacing (`frame.rs`), overlay, Reflex, DLSS/FG integration |
| `crates/larp-shader` | 65k | Xbox shader containers (DXBC/DXIL + GFX10) → DXIL; needs DXC at build time for replacement shaders |
| `crates/larp-hle` | 36.6k | Xbox system API (HLE) the title imports; `modules/d3d12x.rs` bridges to larp-gpu |
| `crates/larp-game` | 8.7k | Title-specific code, including the settings table shared with the launcher via `#[path]` |
| `crates/larp-formats` | 8.3k | Texture layouts, compressed textures, audio |
| `crates/larp-loader` | 6.4k | Runs the title's x86-64 image natively; crash handling (`crash.rs`) |
| `crates/larp-ultrawide` | 2.4k | Ultrawide / any-resolution support |
| `crates/larp-core` | 1.1k | Shared plumbing: config, paths, logging, `switch`, COCAINE `framestats` |
| others | small | `larp-pe`, `larp-pipeline` (content-addressed cache), `larp-tracy`, `larp-deflate`, `larp-opus` |

Runtime flow: `vodka.exe run` → loader maps the title image → HLE modules
service imports → `d3d12x` calls into `larp-gpu`, which records host D3D12 →
shaders translated on demand and cached (`<cache>/shaders`, `<cache>/pipelines`).
Full detail: `docs/cocaine/AUDIT.md`.

### 3.2 Launcher (`launcher/`)

Tauri 2 + WebView2. Its own Cargo workspace (`launcher/src-tauri`, own
`Cargo.lock`) and a vanilla TypeScript frontend (Vite, no framework).

- `launcher/src/main.ts` (≈4.8k lines): upstream's app. Renders pages as HTML
  strings into `#pane`; clicks are delegated through `data-*` attributes
  (`data-action` → `runAction()` switch, `data-tab` → `selectTab()`).
- `launcher/src/cocaine/`: COCAINE's frontend modules (see §4.3).
- `launcher/src-tauri/src/`: Tauri commands. `main.rs` registers them;
  COCAINE added `monitor.rs`, `presets.rs`, `stability.rs`, `telemetry.rs`.

## 4. What COCAINE has implemented

### 4.1 Runtime (commit `7bfdd35`)

| Feature | Files | Status |
|---|---|---|
| Frame statistics: average FPS (frames ÷ wall time), median, p99/p99.9, 1%/0.1% lows (both definitions), σ, stutters (>2× median), capture CSV format and parser, JSON report, change % | `crates/larp-core/src/framestats.rs` (new), `lib.rs` (+1 line) | Implemented, unit-tested (9 tests, Linux native) |
| Frame telemetry: per-title-frame timestamps at present, generated frames counted apart, `live.json` every 500 ms, optional per-frame `capture-<unix ms>.csv`. Off unless `COCAINE_TELEMETRY_DIR` is set; capture needs `COCAINE_CAPTURE=1`. Below-normal-priority writer thread. | `crates/larp-gpu/src/cocaine/telemetry.rs` (new), hooks in `host.rs` (after `overlay::perf::frame()`) and `overlay/perf.rs` (`presented_more`) | Implemented, cross-type-checked only. **Never run.** |
| Device-removal diagnostics: classifies DXGI removal reasons (HUNG, RESET, DRIVER_INTERNAL_ERROR, INVALID_CALL, E_OUTOFMEMORY), writes the reason plus VRAM state ("N MB OVER the budget") into the failure message, and exits with the reason as the exit code | `crates/larp-gpu/src/cocaine/removal.rs` (new), `host.rs` `fail()`, `crates/larp-hle/src/modules/d3d12x.rs` (`TerminateProcess` with `removal::exit_code()`) | Implemented, logic unit-tested (3 tests, standalone `rustc --test`). Hook never exercised. |
| Structured crash records: every crash report also appended as one JSON line to `crashes.jsonl` beside `crashes.log` (`unixTime, pid, kind, code, reason, summary, text≤8 KB`) | `crates/larp-loader/src/cocaine_record.rs` (new), `crash.rs` (+1 call), `lib.rs` | Implemented, unit-tested (6 tests, standalone) |
| `vodka.exe bench-report <capture.csv> [--baseline <csv>] [--no-json]`: prints the metrics table with change % and writes `<capture>.summary.json` | `apps/larp/src/bench.rs` (new), `apps/larp/src/main.rs` (`Command::BenchReport`) | Implemented, cross-type-checked. Never run on a real capture. |
| Audit and architecture report | `docs/cocaine/AUDIT.md` | Done |

`crates/larp-gpu/Cargo.toml` gained `larp-core.workspace = true` (Cargo.lock +1 line).

### 4.2 Launcher backend (commit `11bf3a1`)

| Feature | Files | Status |
|---|---|---|
| Live hardware: CPU % (GetSystemTimes delta), RAM and commit (GlobalMemoryStatusEx), NVIDIA GPU via NVML loaded at runtime (`nvml.dll` from System32 only, fallback NVSMI path): utilization, memory-controller %, temperature, VRAM used/total, power and enforced limit, core/memory clock, fan; picks the NVML device matching the DXGI name. Non-NVIDIA: `gpu = null` with a reason. | `launcher/src-tauri/src/monitor.rs` (new) | Implemented; CPU % math unit-tested. Windows code cross-type-checked only. **NVML path never run.** |
| Hardware profile "COCAINE \| RTX 3070 Ti 8GB" with presets Quality / Balanced / Performance / Stability (settings.ini values + launch options) | `launcher/src-tauri/src/presets.rs` (new) | Implemented, 4 tests. **Values are reasoned, not measured.** |
| Stability backend: crash history from `<data>/7952987A/crashes.jsonl`; `settings.ini` validation mirroring the runtime's parser (BOM, stray lines, duplicates, unknown keys, launch-only keys, invalid values); cache report; cache reset (move to `<cache>/cocaine-backup/<id>-<unix>`), restore, delete backup — all refused while the game runs | `launcher/src-tauri/src/stability.rs` (new) | Implemented, 6 tests |
| Telemetry wiring: sets `COCAINE_TELEMETRY_DIR=<cache>/cocaine/telemetry` and `COCAINE_CAPTURE` on the child process; reads `live.json` (adds `ageMs`); lists, analyzes (spawns `vodka.exe bench-report`) and deletes captures, restricted to `capture-*.csv` in that folder | `launcher/src-tauri/src/telemetry.rs` (new), `process.rs` (calls `telemetry::configure` before `run`) | Implemented, 3 tests |
| Exit-code diagnosis split per removal reason (0x887A0005/6/7/20, 0x8007000E), with a VRAM-over-budget hint | `launcher/src-tauri/src/process.rs` | Implemented, 1 test |
| Updater points at the fork only: `REPO = "morpheus-rx/Cocaine"`, upstream mirror disabled (`MIRROR_ENABLED = false`), user agent `COCAINE-Launcher` | `launcher/src-tauri/src/updater.rs` | Implemented, 1 test. **No COCAINE release exists yet**, so "check for updates" will report an error or no release. |
| Config: `cocaine_telemetry` (default true), `cocaine_capture` (default false) | `launcher/src-tauri/src/config.rs` | Implemented |
| Tauri commands: `hardware_live`, `cocaine_profile`, `game_telemetry`, `list_captures`, `bench_report`, `delete_capture`, `stability_report`, `reset_cache`, `restore_cache`, `delete_cache_backup` | `launcher/src-tauri/src/main.rs` | Implemented |
| Branding: product name/window title COCAINE, identifier `app.cocaine.launcher`, window 1280×800 (min 1040×680), background `#0b0b0d` | `launcher/src-tauri/tauri.conf.json` | Implemented. Note: the new identifier means a fresh WebView2 profile/app-data location versus upstream. |
| `Cargo.toml` windows features `Win32_System_LibraryLoader`, `Win32_System_Threading` | `launcher/src-tauri/Cargo.toml` | — |

### 4.3 Launcher frontend (commit `42174c3`)

| Feature | Files | Status |
|---|---|---|
| Nine pages: Dashboard, Launch Game (`Play`), Performance, Graphics, Hardware Monitor, Stability Center (`Setup`), Logs (`Console`), Updates (`Runtimes`), Settings. Upstream tab ids kept. Graphics shows the profile panel + settings categories graphics/upscaling/advanced; Settings shows keybinds/game. | `launcher/src/main.ts` (TABS, `isSettingsTab()`, `openSettingsGroup()`, `selectTab`, `renderPane`, titles), `launcher/src/types.ts` (`Tab`) | Implemented, `tsc` clean, rendered in headless Chromium with mock data |
| Typed command bindings | `launcher/src/cocaine/api.ts` | Implemented |
| Live store: samples hardware every 1 s while visible, game telemetry while the game runs; 120-sample history; telemetry older than 3 s is "not live" | `launcher/src/cocaine/live.ts` | Implemented |
| Canvas charts (no library): one measure per chart, 2 px line, gaps for missing samples, labelled dashed reference line (title cap, VRAM budget, power limit), hover crosshair + tooltip, DPR-aware, ResizeObserver with release of detached charts | `launcher/src/cocaine/charts.ts` | Implemented, hover verified in headless Chromium |
| Page renderers and live tile updates; missing values shown as "—" with a reason | `launcher/src/cocaine/pages.ts` | Implemented |
| Preset apply (writes settings.ini values + launch options through upstream's save queues), Active badge by exact match | `main.ts` `applyCocainePreset` | Implemented, not run against a real backend |
| Benchmark flow: Launch & record (capture flag for that launch only, never saved), Analyze, baseline, compare, delete | `main.ts` `recordBenchmark`, `analyzeCapture`, `deleteCapture` | Implemented, not run against a real backend |
| Cache actions with confirmations | `main.ts` `cacheAction` | Implemented |
| "Cocaine" palette (charcoal + crimson `#e11d48`, contrast validated on `#121215`), token-carrying presets generalized from upstream's "ink"; one-time switch from upstream default theme | `launcher/src/palette.ts`, `types.ts` (`PresetId`), `main.ts` `applyCocaineThemeOnce` | Implemented |
| Styles (all `cx-` prefixed, token-based) and icons | `launcher/src/cocaine/cocaine.css`, `icons.ts` | Implemented |
| Docs: `NOTICE.md` (GPL §5a), `docs/cocaine/BENCHMARKING.md`, README header | — | Done |

### 4.4 Tests that exist and passed

**Windows CI (MSVC, real DXC)** — "Windows checks" run
https://github.com/morpheus-rx/Cocaine/actions/runs/48948357393 on commit
`54c5643`, `windows-2025`, 2026-12-12, conclusion **success**, no fixes needed:

- Packaging check (`scripts/tests/build-release.ps1`, fixtures): passed.
- `cargo test --locked --lib -p larp-gpu -p larp-shader -p larp-hle -p larp-game`
  (MSVC, Rust 1.98.1, test profile): larp-game 70 passed; larp-gpu 375 passed,
  14 ignored (hardware/benchmark), including COCAINE `cocaine::removal` (3);
  larp-hle 108 passed, 2 ignored; larp-shader 146 passed, 7 ignored.
- `cargo test --locked -p larp`: 18 passed, 1 ignored, including COCAINE
  `bench::tests` (1). Its build script compiled the 108 replacement shaders in
  `shaders/replace/` with the Windows SDK's `dxc.exe` (no `DXC` override; any
  failure fails the build).
- Launcher `pnpm install --frozen-lockfile` and `pnpm run build` (tsc + vite): clean.
- Launcher `cargo test --locked`: 55 passed, 1 ignored, including COCAINE
  `monitor`, `presets`, `stability`, `telemetry`, `process`, `updater` tests.
- No compiler warnings in the log. The only warnings are GitHub's
  Node.js 20 deprecation notice for `actions/checkout@v4` / `actions/setup-node@v4`
  and a Node deprecation message during pnpm; neither comes from the project.

**Not covered by CI** (still only checked in the Linux container, or not at all):
`larp-core` tests (framestats, 9) and `larp-loader` tests (`cocaine_record`, 6)
are not part of `scripts/check.ps1`; no release (`lto = "fat"`) build; no
`pnpm tauri build`; no clippy or rustfmt; no run of the game, NVML, telemetry or
`bench-report` on a real capture.

**Linux cloud container (earlier session):**

- `cargo test -p larp-core` (Linux native): 21 passed, including 9 framestats.
- `rustc --edition 2024 --test` on `removal.rs` (3) and `cocaine_record.rs` (6).
- Launcher `cargo test` in `launcher/src-tauri` (Linux native, WebKitGTK dev libs, temporary `icons/icon.png`): 55 passed, 1 ignored.
- Launcher `pnpm install --frozen-lockfile && pnpm run build` (tsc + vite): clean.
- Cross type-check of both workspaces for `x86_64-pc-windows-gnu`: clean.

## 5. Build and test

### On Windows (the real target; what CI runs)

```powershell
.\scripts\check.ps1          # fmt/clippy/tests/launcher build, as CI does
cargo build --release -p larp
cd launcher; pnpm install --frozen-lockfile; pnpm run build; pnpm tauri build
.\scripts\build-release.ps1  # packaging
```

`scripts/check.ps1` runs `cargo test --locked --lib -p larp-gpu -p larp-shader -p larp-hle -p larp-game`,
`cargo test --locked -p larp`, the launcher's pnpm build and `cargo test --locked` in the launcher.
CI workflow `.github/workflows/check.yml` ("Windows checks", `windows-2025`) runs on
pull requests and on manual dispatch (`workflow_dispatch`).

### In a Linux cloud container (what this session used)

No DXC, no MSVC, no GPU. What works:

```bash
# one-time: apt install mingw-w64 directx-headers-dev libwebkit2gtk-4.1-dev; rustup target add x86_64-pc-windows-gnu
export CXXFLAGS_x86_64_pc_windows_gnu="-I/usr/include/directx -I/usr/include/dxguids -D__REQUIRED_RPCNDR_H_VERSION__=475"
export DXC=/path/to/dxc-stub   # writes an empty -Fo file; TYPE-CHECK ONLY, never package
cargo check --workspace --target x86_64-pc-windows-gnu
cargo test -p larp-core
rustc --edition 2024 --test crates/larp-gpu/src/cocaine/removal.rs -o /tmp/t && /tmp/t
cd launcher && pnpm install --frozen-lockfile && pnpm run build
cd launcher/src-tauri && cargo check --target x86_64-pc-windows-gnu
# launcher tests need a temporary icon (do not commit it):
python3 -c "import struct,zlib;c=lambda t,d:struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d));open('launcher/src-tauri/icons/icon.png','wb').write(b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',32,32,8,6,0,0,0))+c(b'IDAT',zlib.compress(b''.join(b'\0'+b'\xe1\x1d\x48\xff'*32 for _ in range(32))))+c(b'IEND',b''))"
cd launcher/src-tauri && cargo test && rm icons/icon.png
```

The dxc stub and env file are in `cocaine-backup/dev-helpers.tar.gz`.

### Known build issues

- DXC cannot be downloaded in the cloud container (GitHub release assets and
  anaconda are blocked), so shader-dependent builds cannot be produced there.
- `larp-gpu` test binaries do not link under MinGW (`__mingw_uuidof<ID3D12Device12>`).
  Test pure modules with standalone `rustc --test` instead.
- Upstream is not rustfmt-clean as a whole: run `rustfmt --edition 2024 --config-path rustfmt.toml <file>`
  on files you touch, not `cargo fmt` over the workspace.
- Remaining launcher clippy warnings are upstream's (pcsetup.rs, process.rs, updater.rs).
- The MSVC debug/test build passes in CI (§4.4). No release build has been made yet.

## 6. Decisions and constraints

- **Merge-friendly fork**: new code lives in new files (`cocaine/` modules,
  `cocaine_*.rs`); edits inside upstream files are short and marked `// COCAINE:`.
  `git grep -n "COCAINE:"` lists every hook.
- **Opt-in runtime behaviour**: telemetry is off unless the env var is set;
  it changes no rendering. Device-removal changes only add diagnostics and the exit code.
- **No blind GPU changes**: hot-path rendering, barriers, residency and pacing
  were deliberately left untouched because nothing could be measured. The
  infrastructure to measure them came first.
- **No fake data**: every figure in the launcher comes from the OS, NVML,
  the runtime's `live.json` or a capture. Missing → "—" with the reason.
- **Updater** must never install upstream VODKA over COCAINE.
- **Upstream ids kept** (`Setup`, `Runtimes`, `Console`, `Play`) so upstream
  launcher code merges cleanly.
- **Presets** keep `frame_rate = 60` (title cap; the runtime clamps higher),
  borderless, Reflex on, Ray Reconstruction off, Series S console profile (less
  VRAM). Frame generation on RTX 30 needs MFG-Unlocker, which upstream notes as
  a crash risk; the Stability preset turns FG and MFG-Unlocker off.
- **GPL**: keep `LICENSE`, `NOTICE.md`, upstream credit and support links.
  Never commit game executables, game assets, saves, caches or proprietary SDK binaries.

## 7. Task status

### Completed
Phase 1 audit; stability engine (crash records, removal diagnostics, settings
validation, cache recovery, clear exit-code messages); 3070 Ti profile and
presets (unmeasured); launcher redesign (nine pages, live monitoring, charts,
presets, benchmarks, stability center, updates); benchmark tooling and method;
NOTICE/README; backups; push.

### Partially completed
- **Verification**: MSVC build and Windows tests pass in CI (§4.4); no runtime run with the game.
- **Presets**: exist; need measurement on the target PC before being called tuned.
- **Updates page**: works against GitHub, but there is no COCAINE release to find.
- **Translations**: the two retitled Settings descriptions and all new COCAINE
  strings are English only (`t()` falls back to English).
- **Release packaging**: `scripts/build-release.ps1` and `scripts/vodka-setup.nsi` still
  produce `vodka.exe` / `vodka-launcher.exe` and VODKA-named packages. That is
  intentional for now (binary names are part of the runtime contract); rename
  only with a deliberate packaging change.

### Not started (performance engineering, Phase 2)
GPU resource lifetime, VRAM budget tuning for 8 GB, texture streaming,
shader/pipeline cache changes, CPU/GPU sync, barrier reduction, frame pacing,
DLSS/FG tuning, resolution scaling. **No graphics runtime optimization has been
done.** The UI is not a performance improvement.

## 8. Mock data, unconnected features, limitations

- **Mock data**: none in committed code. The only mock data was in a
  scratch Playwright script (`dev-helpers.tar.gz/shot.cjs`) used to screenshot
  the pages; it is not part of the repo and its numbers are not measurements.
- **Connected to real APIs but never run**: NVML, GetSystemTimes,
  GlobalMemoryStatusEx (`monitor.rs`); QueryVideoMemoryInfo via larp-gpu in
  telemetry; `bench-report` spawn; cache moves; crash-record reading.
- **Non-NVIDIA GPUs**: no GPU figures (NVML only). Upstream supports NVIDIA only anyway.
- **Crash history** reads only `<data dir>/7952987A/crashes.jsonl`; upstream's
  log finder also checks a default data dir fallback (`process.rs` ~line 895).
- Records exist only for crashes from COCAINE builds (older crashes have only `crashes.log`).
- `live.json` freshness relies on the file's `unixMs`; clock changes could mark it stale.

## 9. Risks and open concerns

1. ~~First MSVC build may fail~~ — resolved: the MSVC test build passes in CI
   (§4.4). A release build (`lto = "fat"`) has not been made yet.
2. Telemetry hook runs on the present path: cost is one `Mutex<Vec>` push per
   frame. Must be measured with telemetry on vs off before being trusted.
3. `TerminateProcess` exit code change in `d3d12x.rs`: confirm the launcher
   still detects GPU failure for every reason code.
4. App identifier change (`app.cocaine.launcher`) separates COCAINE's WebView2
   storage from VODKA's: users lose upstream launcher localStorage (theme flag, setup-seen flag).
5. Preset FG + MFG-Unlocker on RTX 30: crash risk per upstream; measure crash
   frequency before recommending Quality/Balanced/Performance over Stability.
6. The repo is shallow in the session container; bundles from it need the
   shallow marker to restore (see `RESTORE.md`).

## 10. Exact next task — verify COCAINE on Windows through CI

Goal: the first real MSVC build and Windows test run, without touching features.

**Status (2026-12-12): steps 1–5 done.** Actions were enabled on the fork by the
user; run 48948357393 passed with no fixes (§4.4). Next is step 6, plus the
gaps CI does not cover (§4.4 "Not covered by CI"): `cargo test -p larp-core -p larp-loader`
and a release build on the user's PC.

1. Confirm the branch is pushed: `git ls-remote origin refs/heads/claude/fervent-goodall-96ti82`.
2. Ask the user before dispatching (it is an outward action), then start the
   "Windows checks" workflow on the branch:
   `gh api -X POST repos/morpheus-rx/Cocaine/actions/workflows/check.yml/dispatches -f ref=claude/fervent-goodall-96ti82`
   If that is refused (permissions), ask the user to run it from the Actions tab
   or to open a pull request, which also triggers it.
3. Watch it: `gh api "repos/morpheus-rx/Cocaine/actions/runs?branch=claude/fervent-goodall-96ti82&per_page=5"`;
   read logs of failed jobs via `gh api repos/morpheus-rx/Cocaine/actions/runs/<id>/jobs`.
4. Fix only what fails (compile errors, clippy `-D warnings`, rustfmt on COCAINE
   files, tests). Keep fixes minimal and inside COCAINE files where possible.
   Commit each fix separately, push, re-run.
5. When green, record in `COCAINE_HANDOFF.md` §4.4 and `CHANGELOG.md` that the
   MSVC build and Windows tests pass, with the run URL.
6. Then hand the user the first measurement checklist (BENCHMARKING.md):
   telemetry off vs on (overhead), and a baseline capture per preset on the
   Prologue/City/Aim routes. Only after real captures exist, start Phase 2
   performance work, one change at a time, each with before/after reports.

If CI cannot run at all, the fallback is a build on the user's own PC with
`scripts/check.ps1`, guided step by step.
