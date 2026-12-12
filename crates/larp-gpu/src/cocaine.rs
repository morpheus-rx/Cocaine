//! COCAINE additions to the GPU layer, kept in their own folder so upstream
//! VODKA merges touch only the marked hook lines (`// COCAINE:`).
//!
//! - [`telemetry`]: live frame and memory figures for the launcher, and
//!   per-frame benchmark captures (opt-in, `COCAINE_TELEMETRY_DIR`).
//! - [`removal`]: host GPU failures named by their removal reason, with the
//!   card's memory at the moment.

pub mod removal;
pub(crate) mod telemetry;
