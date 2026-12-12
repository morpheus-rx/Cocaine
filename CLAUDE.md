# CLAUDE.md — COCAINE project instructions

These instructions are permanent. Every session reads them first.

## Start of every session

1. Read `COCAINE_HANDOFF.md` (current state, exact next task), then
   `ROADMAP.md`. `docs/cocaine/AUDIT.md` explains the upstream architecture;
   `docs/cocaine/BENCHMARKING.md` is the measurement method.
2. Check the branch and sync state: `git status -sb`, `git log --oneline -5`,
   `git ls-remote origin refs/heads/<branch>`.
3. Continue from the "Exact next task" in the handoff. Do not start a new
   direction without the user.
4. Before adding anything, search for it: `git grep -n "COCAINE:"` lists every
   hook in upstream files, and `launcher/src/cocaine/`, `launcher/src-tauri/src/{monitor,presets,stability,telemetry}.rs`,
   `crates/larp-gpu/src/cocaine/`, `crates/larp-core/src/framestats.rs`,
   `crates/larp-loader/src/cocaine_record.rs` and `apps/larp/src/bench.rs` hold
   COCAINE's own code. **Do not reimplement what exists. Do not rewrite
   working code** (upstream or COCAINE) without a measured or demonstrated reason.

## Identity

COCAINE is a personal, independently maintained fork of VODKA by skuza
(https://github.com/skuza-oss/vodka), a Windows x64 Xbox Series compatibility
layer. License GPL-3.0-or-later. Target PC: Ryzen 7 5800X, RTX 3070 Ti 8 GB,
32 GB RAM, 2560×1440 @ 180 Hz, Windows 11. The user is Hamoudi (Mohammed).

Objectives, in priority order: (1) stability and clear crash diagnostics,
(2) measured performance on the target PC, (3) a premium COCAINE launcher.

## Non-negotiable rules

- **Never claim an improvement without measurements.** Every performance change
  needs before/after average FPS, 1% and 0.1% lows, frame-time analysis, VRAM,
  RAM, crash frequency and a visual-correctness check, per `BENCHMARKING.md`.
- **Never sacrifice rendering correctness for benchmark numbers.**
- **No fake data.** UI figures come only from the OS, NVML, the runtime's
  `live.json` or captures. Missing values show "—" with the reason. Mock data
  is allowed only in throwaway test scripts outside the repo, and must never be
  described as a measurement.
- **Do not report untested features as complete.** Use the words Implemented /
  Unit-tested / Verified (on real Windows with the game) precisely.
- UI work is never described as graphics runtime optimization.
- Never silently hide crashes or suppress critical errors.
- Never commit game executables, game assets, saves, caches, proprietary SDK
  binaries or leaked files. Keep `LICENSE`, `NOTICE.md`, upstream credit and
  upstream support links. Update `NOTICE.md` when modifying new upstream areas.

## Architecture rules

- Two Cargo workspaces: the runtime (root) and the launcher
  (`launcher/src-tauri`, own `Cargo.lock`). The frontend is vanilla TypeScript
  + Vite in `launcher/src`.
- **Merge-friendly**: put new code in new files (`cocaine/` modules,
  `cocaine_*.rs`). Inside upstream files keep edits to a few lines and mark
  each with `// COCAINE:` so upstream merges stay easy.
- **Opt-in and reversible**: new runtime behaviour is off by default or behind
  an env var / setting, and does not change rendering unless that is the
  measured purpose of the change.
- Launcher: keep upstream tab ids (`Play`, `Setup`, `Runtimes`, `Console`,
  `Settings`); COCAINE pages render through `launcher/src/cocaine/pages.ts`
  with a `Ctx` from `cocaineCtx()` in `main.ts`. New backend calls get a typed
  wrapper in `launcher/src/cocaine/api.ts`.
- The updater must only ever install COCAINE releases (`updater.rs`:
  `REPO = "morpheus-rx/Cocaine"`, `MIRROR_ENABLED = false`).
- The settings table is shared between runtime and launcher via `#[path]`
  (`crates/larp-game`); change it in one place.

## Coding conventions

- Rust 2024 edition, toolchain from `rust-toolchain.toml` (1.98.1). Format only
  files you touch: `rustfmt --edition 2024 --config-path rustfmt.toml <file>`
  (upstream is not rustfmt-clean as a whole; never run `cargo fmt` over it).
- Clippy clean for new code. Prefer `let`-chains, no `unwrap()` on I/O in
  runtime paths, errors with context (`anyhow`), explicit unsafe blocks with a
  comment on why they are sound.
- Hot paths (per frame, per draw): no allocation, no locks held across GPU
  calls, no logging in the steady state.
- TypeScript: strict, no frameworks, render via template strings and
  delegated `data-*` events like the existing code. Escape all interpolated
  text with `esc()`.
- Comments explain *why*. Doc comments on public items.

## Development workflow

1. Assess the task's complexity first. D3D12, memory and concurrency work need
   careful reasoning; simple UI does not. If a task needs more reasoning effort
   than available, tell the user instead of guessing.
2. Read the code you change and its callers before editing.
3. Make the smallest change that does the job; keep it modular and reversible.
4. Compile and test after each major modification (below).
5. Commit in logical units; update `CHANGELOG.md` (COCAINE section) and the
   handoff when state changes.

## Testing and validation

- Windows (authoritative): `.\scripts\check.ps1`; CI "Windows checks"
  (`.github/workflows/check.yml`, runs on PRs and `workflow_dispatch`).
- Linux cloud container (no DXC/MSVC/GPU): cross type-check with
  `cargo check --workspace --target x86_64-pc-windows-gnu` (MinGW +
  `directx-headers-dev`, CXXFLAGS and a stub `DXC`, see the handoff §5);
  `cargo test -p larp-core`; standalone `rustc --edition 2024 --test <file>` for
  pure modules; launcher `pnpm install --frozen-lockfile && pnpm run build` and
  `cargo test` in `launcher/src-tauri` (temporary icon, never committed).
- A stub DXC output must never be packaged or shipped.
- Say exactly which checks ran and which did not.

## Performance engineering principles

- Measure first, on the target PC, with warm caches, fixed routes, ≥3 runs,
  medians (`BENCHMARKING.md`). Telemetry overhead itself must be measured.
- Do not assume maximum settings are optimal; the title is often CPU-bound
  (City ~30 FPS upstream) and capped at 60 FPS by `frame_rate`.
- 8 GB VRAM is the main constraint: respect `cardmem.rs` budgets, avoid
  spilling to shared memory, prefer fewer large heaps over churn.
- One change at a time, each with its own before/after report.

## Stability priorities

- Diagnose before working around: device-removal reason + VRAM state,
  `crashes.jsonl`, `crashes.log`, exit codes.
- Caches recover by moving aside (never deleting user data silently).
- Validate configuration and show clear messages; never crash on bad config.
- A change that raises FPS but increases crash frequency is a regression.

## UI/UX principles

- COCAINE look: charcoal black surfaces, one crimson accent (`#e11d48`),
  status colours reserved for status, elegant typography, subtle motion that
  respects `prefers-reduced-motion`.
- Charts: one measure per chart (no dual axes), 2 px lines, recessive grid,
  gaps for missing data, labelled reference lines, hover tooltip.
- Every action that moves or deletes data asks for confirmation.

## Git workflow and backups

- Develop on the COCAINE branch named in the handoff
  (currently `claude/fervent-goodall-96ti82`). Push with
  `git push -u origin <branch>`; retry network errors up to 4 times with backoff.
- Never reset, amend, rebase, force-push, delete or overwrite existing commits;
  never run `git clean` on the user's work. Do not open pull requests unless
  the user asks.
- Verify pushes against the remote (`git ls-remote`), never assume.
- If a push fails, keep commits local and create a verified bundle backup
  (`git bundle create` + a restore test) before continuing; tell the user plainly.
- Commit messages end with the attribution lines the session provides; no
  model identifiers in commits or code.

## Technical restrictions

- Windows x64 only at runtime; NVIDIA only (upstream policy). MFG-Unlocker
  frame generation on RTX 30 is a known crash risk.
- The cloud container cannot download DXC and has no GPU: anything needing
  real shaders, rendering or the game must be verified on Windows (CI or the
  user's PC).
- The local clone in cloud sessions may be shallow.
- Treat the user's personal information as private.
