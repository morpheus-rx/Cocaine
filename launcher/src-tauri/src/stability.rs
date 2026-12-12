//! COCAINE: the Stability Center's backend.
//!
//! - **Crash history** from the runtime's structured records
//!   (`<data>/7952987A/crashes.jsonl`, written by `larp-loader`'s
//!   `cocaine_record`); a line that does not parse is counted, never hidden.
//! - **`settings.ini` validation** with the runtime's own rules
//!   (`crates/larp-hle/src/settings.rs` and `settings/file.rs`): a line that
//!   is not `key = value`, an unknown key, a launch-only key, a value the
//!   option does not take (all ignored by the game, which then runs with the
//!   default) and a repeated key (the last one wins). The game never fails
//!   on these; the point is that the user sees what was silently ignored.
//! - **Cache health and safe recovery**: the sizes of the shader and
//!   pipeline caches, and a reset that *moves* a cache folder aside into
//!   `<cache>/cocaine-backup/` (never deletes it), so a corrupted cache is
//!   rebuilt by the next run and the old one can still be restored.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::settings::{self, SETTINGS};

const CRASH_RECORDS: &str = "crashes.jsonl";
/// The most crash records returned (the newest).
const CRASH_LIMIT: usize = 50;

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrashRecord {
    pub unix_time: u64,
    pub pid: u32,
    pub kind: String,
    pub code: Option<String>,
    pub reason: Option<String>,
    pub summary: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CrashHistory {
    /// Newest first.
    pub records: Vec<CrashRecord>,
    pub total: usize,
    /// Lines of the file that are not records (a crash mid-write, an edit).
    pub unreadable_lines: usize,
    pub by_kind: HashMap<String, usize>,
    pub path: String,
}

/// Reads crash records from the text of `crashes.jsonl`.
pub fn parse_crashes(text: &str) -> CrashHistory {
    let mut history = CrashHistory::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<CrashRecord>(line) {
            Ok(record) => {
                *history.by_kind.entry(record.kind.clone()).or_default() += 1;
                history.records.push(record);
            }
            Err(_) => history.unreadable_lines += 1,
        }
    }
    history.total = history.records.len();
    history.records.reverse();
    history.records.truncate(CRASH_LIMIT);
    history
}

pub fn crash_history(data_dir: &Path) -> Result<CrashHistory> {
    let path = data_dir.join("7952987A").join(CRASH_RECORDS);
    let mut history = parse_crashes(&settings::read_optional(&path)?);
    history.path = path.display().to_string();
    Ok(history)
}

#[derive(Serialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// The line changes nothing the user meant it to.
    Warning,
    /// Harmless, but worth knowing.
    Info,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub line: usize,
    pub severity: Severity,
    pub key: Option<String>,
    pub message: String,
}

/// A line's key and value as the runtime reads them (`settings/file.rs`
/// `entry`): comments, blank lines and section headers are not entries.
fn entry(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = t.split_once('=')?;
    Some((
        key.trim(),
        value.split([';', '#']).next().unwrap_or("").trim(),
    ))
}

/// Whether the runtime takes `value` for `def` (`settings.rs` `parse`):
/// `default`, a choice's text in any case, or a choice's number.
fn accepted(def: &crate::settings::title::Setting, value: &str) -> bool {
    value.eq_ignore_ascii_case(settings::DEFAULT)
        || def
            .choices
            .iter()
            .any(|c| c.text.eq_ignore_ascii_case(value))
        || value
            .parse::<f64>()
            .is_ok_and(|n| def.choices.iter().any(|c| (c.value - n).abs() < 1e-4))
}

/// The issues of `settings.ini`'s text, in line order.
pub fn validate_settings(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        // A byte order mark on the first line is not part of it for an editor;
        // the runtime reads it as part of the line (see the info below).
        let l = if i == 0 {
            raw.trim_start_matches('\u{feff}')
        } else {
            raw
        };
        if i == 0 && l.len() != raw.len() {
            issues.push(Issue {
                line,
                severity: Severity::Info,
                key: None,
                message: "The file starts with a byte order mark (UTF-8 BOM). Save it as UTF-8 without BOM so \
                          the game reads the first line."
                    .into(),
            });
        }
        let t = l.trim();
        let plain =
            t.is_empty() || t.starts_with([';', '#']) || (t.starts_with('[') && t.ends_with(']'));
        let Some((key, value)) = entry(l) else {
            if !plain {
                issues.push(Issue {
                    line,
                    severity: Severity::Warning,
                    key: None,
                    message: format!("`{t}` is not a `key = value` line; the game ignores it."),
                });
            }
            continue;
        };
        if let Some(first) = seen.insert(key, line) {
            issues.push(Issue {
                line,
                severity: Severity::Info,
                key: Some(key.into()),
                message: format!(
                    "`{key}` is also set on line {first}; the game uses this later line."
                ),
            });
        }
        let Some(def) = SETTINGS.iter().find(|d| d.key == key) else {
            issues.push(Issue {
                line,
                severity: Severity::Warning,
                key: Some(key.into()),
                message: format!("Unknown setting `{key}`; the game ignores it."),
            });
            continue;
        };
        if def.at_launch() {
            if !value.eq_ignore_ascii_case(settings::DEFAULT) {
                issues.push(Issue {
                    line,
                    severity: Severity::Info,
                    key: Some(key.into()),
                    message: format!(
                        "`{key}` is set at launch ({}), not in this file; the line is ignored. Use the \
                         launcher's Resolution setting.",
                        def.env.unwrap_or_default()
                    ),
                });
            }
            continue;
        }
        if !accepted(def, value) {
            let choices: Vec<&str> = def.choices.iter().map(|c| c.text).collect();
            issues.push(Issue {
                line,
                severity: Severity::Warning,
                key: Some(key.into()),
                message: format!(
                    "`{value}` is not a value of `{key}`; the game ignores it and uses the default. \
                     Values: default, {}.",
                    choices.join(", ")
                ),
            });
        }
    }
    issues
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SettingsCheck {
    pub path: String,
    pub exists: bool,
    pub issues: Vec<Issue>,
}

pub fn check_settings(data_dir: &Path) -> Result<SettingsCheck> {
    let path = settings::path(data_dir);
    let exists = path.is_file();
    let text = settings::read_optional(&path)?;
    Ok(SettingsCheck {
        path: path.display().to_string(),
        exists,
        issues: validate_settings(&text),
    })
}

/// The caches the Stability Center can reset: the folder name under the
/// cache root and what it holds.
pub const CACHES: &[(&str, &str)] = &[
    ("shaders", "Translated shaders"),
    (
        "pipelines",
        "Compiled D3D12 pipelines and the warm manifest",
    ),
];

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    pub id: String,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CacheReport {
    pub caches: Vec<CacheInfo>,
    pub backups: Vec<CacheInfo>,
    pub backup_dir: String,
}

fn folder_size(dir: &Path) -> (u64, u64) {
    let mut stack = vec![dir.to_path_buf()];
    let (mut bytes, mut files) = (0, 0);
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                bytes += meta.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

fn backup_root(cache_dir: &Path) -> PathBuf {
    cache_dir.join("cocaine-backup")
}

pub fn cache_report(cache_dir: &Path) -> CacheReport {
    let info = |id: &str, label: &str, path: PathBuf| {
        let exists = path.is_dir();
        let (bytes, files) = if exists { folder_size(&path) } else { (0, 0) };
        CacheInfo {
            id: id.into(),
            label: label.into(),
            path: path.display().to_string(),
            exists,
            bytes,
            files,
        }
    };
    let caches = CACHES
        .iter()
        .map(|(id, label)| info(id, label, cache_dir.join(id)))
        .collect();
    let root = backup_root(cache_dir);
    let mut backups: Vec<CacheInfo> = fs::read_dir(&root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            info(&name, &name, e.path())
        })
        .collect();
    backups.sort_by(|a, b| b.id.cmp(&a.id));
    CacheReport {
        caches,
        backups,
        backup_dir: root.display().to_string(),
    }
}

/// Moves cache `id` into the backup folder as `<id>-<unix seconds>`; the
/// next run rebuilds it. Refused while the game runs (`running`).
pub fn reset_cache(cache_dir: &Path, id: &str, running: bool, now: u64) -> Result<PathBuf> {
    ensure!(!running, "Stop the game before resetting a cache.");
    ensure!(
        CACHES.iter().any(|(c, _)| *c == id),
        "Unknown cache `{id}`."
    );
    ensure!(cache_dir.is_absolute(), "The cache folder is not set.");
    let from = cache_dir.join(id);
    if !from.is_dir() {
        bail!("There is no {id} cache at {} to reset.", from.display());
    }
    let root = backup_root(cache_dir);
    fs::create_dir_all(&root).with_context(|| format!("Creating {}", root.display()))?;
    let to = root.join(format!("{id}-{now}"));
    ensure!(
        !to.exists(),
        "{} already exists; try again in a second.",
        to.display()
    );
    fs::rename(&from, &to)
        .with_context(|| format!("Moving {} to {}", from.display(), to.display()))?;
    Ok(to)
}

/// Puts backup `name` (`<id>-<seconds>`) back in place of cache `<id>`,
/// moving the current cache aside first.
pub fn restore_cache(cache_dir: &Path, name: &str, running: bool, now: u64) -> Result<()> {
    ensure!(!running, "Stop the game before restoring a cache.");
    let id = name.rsplit_once('-').map(|(id, _)| id).unwrap_or_default();
    ensure!(
        CACHES.iter().any(|(c, _)| *c == id),
        "`{name}` is not a cache backup."
    );
    ensure!(
        !name.contains(['/', '\\']) && !name.contains(".."),
        "`{name}` is not a cache backup."
    );
    let from = backup_root(cache_dir).join(name);
    ensure!(from.is_dir(), "No backup at {}.", from.display());
    if cache_dir.join(id).is_dir() {
        reset_cache(cache_dir, id, running, now)?;
    }
    fs::rename(&from, cache_dir.join(id))
        .with_context(|| format!("Restoring {}", from.display()))?;
    Ok(())
}

/// Deletes backup `name` for good (the user asked in the UI).
pub fn delete_backup(cache_dir: &Path, name: &str) -> Result<()> {
    ensure!(
        !name.is_empty() && !name.contains(['/', '\\']) && !name.contains(".."),
        "`{name}` is not a cache backup."
    );
    let path = backup_root(cache_dir).join(name);
    ensure!(path.is_dir(), "No backup at {}.", path.display());
    fs::remove_dir_all(&path).with_context(|| format!("Deleting {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_records_newest_first_and_bad_lines_counted() {
        let text = concat!(
            r#"{"unixTime":1,"pid":10,"kind":"exception","code":"0xc0000005","reason":null,"summary":"a","text":"a"}"#,
            "\n{broken\n",
            r#"{"unixTime":2,"pid":11,"kind":"gpu","code":"0x887a0006","reason":"DEVICE_HUNG","summary":"b"}"#,
            "\n"
        );
        let h = parse_crashes(text);
        assert_eq!(h.total, 2);
        assert_eq!(h.unreadable_lines, 1);
        assert_eq!(h.records[0].unix_time, 2);
        assert_eq!(h.records[0].reason.as_deref(), Some("DEVICE_HUNG"));
        assert_eq!(h.by_kind.get("gpu"), Some(&1));
    }

    #[test]
    fn a_clean_file_has_no_issues() {
        let text = "[picture]\n; comment\nupscaler = dlss\nupscaler_mode = Quality ; inline\nframe_rate = 60\n\
                    texture_detail = default\n";
        assert_eq!(validate_settings(text), vec![]);
    }

    #[test]
    fn numbers_of_choices_are_accepted_as_the_runtime_does() {
        // `upscaler` 1.0 is dlss.
        assert_eq!(validate_settings("upscaler = 1\n"), vec![]);
    }

    #[test]
    fn each_kind_of_problem_is_reported_on_its_line() {
        let text = "\u{feff}[picture]\nupscaler = dlss\nnonsense line\nbogus_key = 1\nupscaler = turbo\n\
                    resolution = 2560x1440\n";
        let issues = validate_settings(text);
        let at = |line: usize| issues.iter().filter(|i| i.line == line).collect::<Vec<_>>();
        assert_eq!(at(1)[0].severity, Severity::Info, "BOM");
        assert!(at(3)[0].message.contains("not a `key = value`"));
        assert!(at(4)[0].message.contains("Unknown setting"));
        let five = at(5);
        assert!(
            five.iter()
                .any(|i| i.message.contains("also set on line 2"))
        );
        assert!(
            five.iter()
                .any(|i| i.severity == Severity::Warning && i.message.contains("`turbo`"))
        );
        assert!(at(6)[0].message.contains("set at launch"));
    }

    fn temp_cache() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("shaders").join("ab")).unwrap();
        fs::write(
            dir.path().join("shaders").join("ab").join("entry"),
            b"12345",
        )
        .unwrap();
        dir
    }

    #[test]
    fn a_reset_moves_the_cache_aside_and_a_restore_brings_it_back() {
        let dir = temp_cache();
        let root = dir.path();
        let report = cache_report(root);
        let shaders = report.caches.iter().find(|c| c.id == "shaders").unwrap();
        assert_eq!((shaders.bytes, shaders.files), (5, 1));

        assert!(
            reset_cache(root, "shaders", true, 1).is_err(),
            "refused while running"
        );
        let moved = reset_cache(root, "shaders", false, 100).unwrap();
        assert!(!root.join("shaders").exists());
        assert!(moved.join("ab").join("entry").is_file(), "nothing deleted");
        assert_eq!(cache_report(root).backups.len(), 1);

        fs::create_dir_all(root.join("shaders")).unwrap();
        restore_cache(root, "shaders-100", false, 200).unwrap();
        assert!(root.join("shaders").join("ab").join("entry").is_file());
        // The empty cache that was in the way is kept as its own backup.
        assert!(root.join("cocaine-backup").join("shaders-200").is_dir());
        delete_backup(root, "shaders-200").unwrap();
        assert!(cache_report(root).backups.is_empty());
    }

    #[test]
    fn unknown_caches_and_paths_are_refused() {
        let dir = temp_cache();
        assert!(reset_cache(dir.path(), "saves", false, 1).is_err());
        assert!(
            reset_cache(dir.path(), "pipelines", false, 1).is_err(),
            "absent"
        );
        assert!(restore_cache(dir.path(), "../shaders-1", false, 1).is_err());
        assert!(delete_backup(dir.path(), "..").is_err());
        assert!(delete_backup(dir.path(), "").is_err());
    }
}
