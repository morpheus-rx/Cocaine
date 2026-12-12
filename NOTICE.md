# NOTICE

**COCAINE** is a modified version of **VODKA** by skuza
(<https://github.com/skuza-oss/vodka>), which is itself a fork of `larp`, an
Xbox Series compatibility layer. All credit for the compatibility layer, the
graphics translation, the shader translator and the original launcher belongs
to their authors.

COCAINE is distributed under the same license as VODKA, the **GNU General
Public License, version 3 or (at your option) any later version**. See
`LICENSE`. There is no warranty, to the extent permitted by law.

## Modifications (GPL-3.0 §5a)

Modified by the COCAINE fork, starting December 2026, from VODKA commit
`f6e2b6c`. The changes:

- Frame telemetry and per-frame benchmark capture in the GPU layer
  (`crates/larp-gpu/src/cocaine/`), frame statistics
  (`crates/larp-core/src/framestats.rs`) and the `bench-report` command
  (`apps/larp/src/bench.rs`).
- Device-removal diagnostics: the removal reason and the video-memory state
  are written to the log and returned as the exit code
  (`crates/larp-gpu/src/cocaine/removal.rs`).
- Structured crash records (`crashes.jsonl`,
  `crates/larp-loader/src/cocaine_record.rs`).
- The COCAINE launcher: new pages (Dashboard, Performance, Graphics presets,
  Hardware Monitor, Stability Center, Updates), live hardware readings, the
  RTX 3070 Ti 8 GB profile, settings validation, cache recovery, and an
  updater that installs COCAINE releases only (`launcher/`).
- Documentation in `docs/cocaine/`.

Lines changed inside upstream files are marked `// COCAINE:` so they can be
found when merging upstream.

## What this repository does not contain

No game executables, game code, game assets, saves or caches, and no
proprietary SDK binaries. Supply your own copy of the game. Third-party
runtimes are downloaded from their publishers and verified by SHA-256, under
their own licenses (`third-party/`).

COCAINE is independent of the game's developer and publisher, and is not
endorsed by the VODKA project.
