# COCAINE roadmap

Priorities follow the project order: stability, then measured performance,
then launcher polish. Status words: Done / Partial / Next / Planned.
Keep this file consistent with `COCAINE_HANDOFF.md` and `CHANGELOG.md`.

## Phase 0 — Fork foundations · Done

- Audit and architecture report (`docs/cocaine/AUDIT.md`).
- GPL notice, upstream attribution, README header (`NOTICE.md`).
- Updater points at COCAINE releases only.

## Phase 1 — Verification on Windows · **Next (top priority)**

Nothing has been built with MSVC or run with the game yet.

1. Run the "Windows checks" CI workflow on the COCAINE branch
   (`workflow_dispatch`, or a pull request if the user wants one). Fix only what
   fails. *(Exact steps: handoff §10.)*
2. Build on the user's PC (`scripts\check.ps1`, `cargo build --release -p larp`,
   launcher `pnpm tauri build` or `scripts\build-release.ps1`).
3. Smoke test on the target PC: launcher opens, Hardware Monitor shows NVML
   figures, game launches, `live.json` appears, Performance page goes live,
   a capture records and `bench-report` analyzes it, Stability Center reads
   `crashes.jsonl` (an empty history is a valid result; do not force crashes).
4. Measure telemetry overhead: telemetry off vs on, same route.

## Phase 2 — Baselines · Planned (after Phase 1)

- Baseline captures for each preset (Quality, Balanced, Performance,
  Stability) on the Prologue, City and Aim routes, ≥3 runs each, warm caches.
- Crash frequency per preset over a fixed play time (FG + MFG-Unlocker risk).
- Revise preset values from the data; mark each preset "measured" with its
  report, or change it.

## Phase 3 — Performance engineering · Planned (needs Phase 2 data)

One change at a time, each with a before/after report. Candidates from the audit:

- VRAM behaviour on 8 GB: budget headroom, spill to shared memory, texture
  residency and streaming priorities (`cardmem.rs`, streaming).
- Shader/pipeline cache warmup and compile stutter (pipeline cache, warm manifest).
- CPU-side submission cost in CPU-bound scenes (City): profiling with Tracy
  (`larp-tracy`) before any change.
- Barrier and synchronization overhead (redundant barriers, fence waits).
- Frame pacing at the 60 FPS cap with Reflex and frame generation.
- DLSS mode and render-scale choices at 1440p.

No item here is started. UI work does not count toward this phase.

## Phase 4 — Stability engine, second pass · Planned

- Optional DRED capture on device removal (upstream has `LARP_D3D12_DRED`),
  surfaced in the Stability Center.
- Shader compile error reporting surfaced in the launcher.
- Crash history fallback to the default data dir, matching upstream's log finder.
- Memory-allocation failure diagnostics with the VRAM/commit state.

## Phase 5 — Launcher polish · Partial

Done: nine pages, live charts, presets, benchmarks, stability center, theme.
Remaining:
- Translations for COCAINE strings.
- Benchmark comparison view (side-by-side charts of two captures).
- First COCAINE release on GitHub (so the Updates page has something to find),
  with SHA256SUMS like upstream.
- Optional: rename release packaging (`vodka*.exe`, installer) — a deliberate
  packaging change, not a cosmetic one.

## Ongoing

- Merge upstream VODKA changes periodically; resolve conflicts at `// COCAINE:` hooks.
- Keep the handoff, roadmap and changelog current.
