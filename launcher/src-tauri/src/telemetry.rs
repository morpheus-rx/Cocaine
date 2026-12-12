//! COCAINE: the launcher's side of the runtime telemetry
//! (`crates/larp-gpu/src/cocaine/telemetry.rs`).
//!
//! The launcher names the folder (`<cache>/cocaine/telemetry`) in
//! `COCAINE_TELEMETRY_DIR` when it starts the game, and asks for a per-frame
//! capture with `COCAINE_CAPTURE=1` when the user records a benchmark. It
//! then reads `live.json` for the Dashboard and Performance pages, lists the
//! captures, and runs `vodka.exe bench-report` on them, so the figures the
//! launcher shows are computed by the same code as the command line's.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::config::Config;

pub fn dir(cache_dir: &Path) -> PathBuf {
    cache_dir.join("cocaine").join("telemetry")
}

/// Sets the telemetry variables on the game's command (`Kind::Play` only),
/// after clearing what the launcher's own environment may hold, and removes
/// the last run's `live.json` so it is never shown as this run's.
pub fn configure(child: &mut Command, config: &Config) {
    child
        .env_remove("COCAINE_TELEMETRY_DIR")
        .env_remove("COCAINE_CAPTURE");
    if !config.launch.cocaine_telemetry || config.paths.cache_dir.as_os_str().is_empty() {
        return;
    }
    let dir = dir(&config.paths.cache_dir);
    let _ = fs::create_dir_all(&dir);
    let _ = fs::remove_file(dir.join("live.json"));
    child.env("COCAINE_TELEMETRY_DIR", &dir).env(
        "COCAINE_CAPTURE",
        if config.launch.cocaine_capture {
            "1"
        } else {
            "0"
        },
    );
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

/// `live.json` with `ageMs` added (how old its figures are), or `None`
/// when there is none.
pub fn read_live(cache_dir: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(dir(cache_dir).join("live.json")).ok()?;
    let mut value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let at = value.get("unixMs")?.as_u64()? as u128;
    value["ageMs"] = serde_json::json!(now_ms().saturating_sub(at) as u64);
    Some(value)
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CaptureEntry {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub modified_ms: u64,
    pub summary: Option<serde_json::Value>,
}

/// The captures in the telemetry folder, newest first, each with its
/// summary when `bench-report` has written one.
pub fn list_captures(cache_dir: &Path) -> Vec<CaptureEntry> {
    let dir = dir(cache_dir);
    let mut list: Vec<CaptureEntry> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_string_lossy().into_owned();
            if !(name.starts_with("capture-") && name.ends_with(".csv")) {
                return None;
            }
            let meta = e.metadata().ok()?;
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as u64);
            let summary = fs::read_to_string(summary_path(&path))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok());
            Some(CaptureEntry {
                name,
                path: path.display().to_string(),
                bytes: meta.len(),
                modified_ms,
                summary,
            })
        })
        .collect();
    list.sort_by_key(|e| std::cmp::Reverse(e.modified_ms));
    list
}

/// `<capture>.summary.json`, as `vodka.exe bench-report` writes it.
pub fn summary_path(capture: &Path) -> PathBuf {
    let mut name = capture.file_stem().unwrap_or_default().to_os_string();
    name.push(".summary.json");
    capture.with_file_name(name)
}

/// A capture path the user may act on: a `capture-*.csv` in the
/// telemetry folder, nothing else.
fn checked_capture(cache_dir: &Path, path: &Path) -> Result<PathBuf> {
    let dir = dir(cache_dir);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    ensure!(
        name.starts_with("capture-")
            && name.ends_with(".csv")
            && path.parent() == Some(dir.as_path()),
        "{} is not a capture of the telemetry folder",
        path.display()
    );
    Ok(path.to_owned())
}

/// Runs `vodka.exe bench-report` on `capture` (against `baseline`) and
/// returns its report text.
pub fn bench_report(
    larp_exe: &Path,
    cache_dir: &Path,
    capture: &Path,
    baseline: Option<&Path>,
) -> Result<String> {
    ensure!(larp_exe.is_file(), "Set the vodka.exe path first.");
    let capture = checked_capture(cache_dir, capture)?;
    let mut cmd = crate::process::command(larp_exe);
    cmd.arg("bench-report")
        .arg(&capture)
        .env("LARP_LOG", "warn")
        .env("NO_COLOR", "1");
    if let Some(b) = baseline {
        cmd.arg("--baseline").arg(checked_capture(cache_dir, b)?);
    }
    let out = cmd.output().context("Running vodka.exe bench-report")?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    ensure!(
        out.status.success(),
        "bench-report failed: {}{}",
        String::from_utf8_lossy(&out.stderr).trim(),
        if text.trim().is_empty() {
            String::new()
        } else {
            format!("\n{text}")
        }
    );
    Ok(text)
}

/// Deletes a capture and its summary.
pub fn delete_capture(cache_dir: &Path, capture: &Path) -> Result<()> {
    let capture = checked_capture(cache_dir, capture)?;
    fs::remove_file(&capture).with_context(|| format!("Deleting {}", capture.display()))?;
    let _ = fs::remove_file(summary_path(&capture));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_are_listed_with_their_summary_and_others_are_not() {
        let cache = tempfile::tempdir().unwrap();
        let d = dir(cache.path());
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("capture-1.csv"), "x").unwrap();
        fs::write(d.join("capture-1.summary.json"), r#"{"avgFps":60.0}"#).unwrap();
        fs::write(d.join("live.json"), "{}").unwrap();
        fs::write(d.join("notes.csv"), "x").unwrap();
        let list = list_captures(cache.path());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].summary.as_ref().unwrap()["avgFps"], 60.0);
    }

    #[test]
    fn only_captures_of_the_folder_are_accepted() {
        let cache = tempfile::tempdir().unwrap();
        let d = dir(cache.path());
        assert!(checked_capture(cache.path(), &d.join("capture-1.csv")).is_ok());
        assert!(checked_capture(cache.path(), &d.join("live.json")).is_err());
        assert!(checked_capture(cache.path(), &cache.path().join("capture-1.csv")).is_err());
        assert!(delete_capture(cache.path(), &d.join("..").join("capture-1.csv")).is_err());
    }

    #[test]
    fn live_figures_carry_their_age() {
        let cache = tempfile::tempdir().unwrap();
        let d = dir(cache.path());
        fs::create_dir_all(&d).unwrap();
        let at = now_ms() as u64 - 1500;
        fs::write(
            d.join("live.json"),
            format!(r#"{{"unixMs":{at},"fps":59.9}}"#),
        )
        .unwrap();
        let live = read_live(cache.path()).unwrap();
        assert!(live["ageMs"].as_u64().unwrap() >= 1500);
        assert_eq!(live["fps"], 59.9);
        fs::write(d.join("live.json"), "{half").unwrap();
        assert!(read_live(cache.path()).is_none());
    }
}
