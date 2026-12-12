//! COCAINE: crash reports as structured records.
//!
//! Every report the crash log gets ([`crate::crash`]) is also appended to
//! `crashes.jsonl` beside it: one JSON object per line, for the launcher's
//! Stability Center and for counting crashes per configuration. The text log
//! is unchanged, so upstream tools keep reading it.
//!
//! A record: `unixTime`, `pid`, `kind` (`exception`, `panic`, `gpu` for a
//! host GPU failure, `other`), `code` (the exception code or the device
//! removal reason, `0x...`, when the report names one), `reason` (the
//! removal reason's name for `gpu`), `summary` (the report's first line) and
//! `text` (the report, at most [`TEXT_LIMIT`] bytes).
//!
//! No dependencies: it runs inside the crash handler and is tested on its
//! own (`rustc --test`).

use std::fmt::Write as _;

/// The most of a report a record keeps.
pub const TEXT_LIMIT: usize = 8 * 1024;
const SUMMARY_LIMIT: usize = 400;

/// What kind of report `text` is, by its first line.
pub fn kind(text: &str) -> &'static str {
    let first = text.lines().next().unwrap_or("");
    if first.contains("host GPU failure") {
        "gpu"
    } else if first.contains(": panic") {
        "panic"
    } else if first.contains("unhandled exception") || first.contains("first-chance exception") {
        "exception"
    } else {
        "other"
    }
}

/// The first `0x` and eight hex digits in `text`, lowercase.
fn first_code(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    (0..bytes.len().saturating_sub(9)).find_map(|i| {
        let digits = bytes.get(i + 2..i + 10)?;
        let after = bytes.get(i + 10).copied();
        (bytes[i] == b'0'
            && bytes[i + 1].eq_ignore_ascii_case(&b'x')
            && digits.iter().all(u8::is_ascii_hexdigit)
            && !after.is_some_and(|b| b.is_ascii_hexdigit()))
        .then(|| text[i..i + 10].to_ascii_lowercase())
    })
}

/// The code a report names: for a GPU failure the removal reason's
/// (`removal reason NAME (0x...)`), else the first code of its first line.
fn code_and_reason(kind: &str, text: &str) -> (Option<String>, Option<String>) {
    if kind == "gpu" {
        if let Some(at) = text.find("removal reason ") {
            let rest = &text[at + "removal reason ".len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_uppercase() || *c == '_')
                .collect();
            return (first_code(rest), (!name.is_empty()).then_some(name));
        }
        return (None, None);
    }
    (first_code(text.lines().next().unwrap_or("")), None)
}

fn cut(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn json_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The record of report `text`, one line of JSON without its line ending.
pub fn record(unix_time: u64, pid: u32, text: &str) -> String {
    let kind = kind(text);
    let (code, reason) = code_and_reason(kind, text);
    let mut out = String::with_capacity(text.len().min(TEXT_LIMIT) + 256);
    let _ = write!(
        out,
        "{{\"unixTime\":{unix_time},\"pid\":{pid},\"kind\":\"{kind}\",\"code\":"
    );
    match code {
        Some(code) => json_string(&mut out, &code),
        None => out.push_str("null"),
    }
    out.push_str(",\"reason\":");
    match reason {
        Some(reason) => json_string(&mut out, &reason),
        None => out.push_str("null"),
    }
    out.push_str(",\"summary\":");
    json_string(
        &mut out,
        cut(text.lines().next().unwrap_or("").trim(), SUMMARY_LIMIT),
    );
    out.push_str(",\"text\":");
    json_string(&mut out, cut(text.trim_end(), TEXT_LIMIT));
    out.push('}');
    out
}

/// Appends the record of `text` to `crashes.jsonl` beside `log`.
pub fn append(log: &std::path::Path, unix_time: u64, text: &str) {
    use std::io::Write as _;
    let path = log.with_extension("jsonl");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{}", record(unix_time, std::process::id(), text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exception_keeps_its_code() {
        let text =
            "larp: unhandled exception 0xc0000005 at game+0x2215c35 (reading 0x0)\n  rax 0x1\n";
        let r = record(10, 7, text);
        assert!(
            r.starts_with(
                "{\"unixTime\":10,\"pid\":7,\"kind\":\"exception\",\"code\":\"0xc0000005\","
            ),
            "{r}"
        );
        assert!(r.contains("\"reason\":null"));
        assert!(r.contains("\\n  rax 0x1\""), "{r}");
    }

    #[test]
    fn a_gpu_failure_keeps_its_removal_reason() {
        let text = "larp: host GPU failure: present; device removed: 0x887A0006; removal reason DEVICE_HUNG (0x887a0006): the GPU...";
        let r = record(1, 2, text);
        assert!(r.contains("\"kind\":\"gpu\""), "{r}");
        assert!(r.contains("\"code\":\"0x887a0006\""), "{r}");
        assert!(r.contains("\"reason\":\"DEVICE_HUNG\""), "{r}");
    }

    #[test]
    fn a_panic_and_other_reports_are_told_apart() {
        assert_eq!(kind("larp: panic on thread \"main\": boom"), "panic");
        assert_eq!(kind("something else"), "other");
        assert_eq!(kind(""), "other");
    }

    #[test]
    fn codes_must_be_whole() {
        assert_eq!(first_code("at 0x12345678 then"), Some("0x12345678".into()));
        assert_eq!(first_code("at 0x123456789"), None);
        assert_eq!(first_code("at 0x1234567"), None);
        assert_eq!(first_code("0XABCDEF01"), Some("0xabcdef01".into()));
    }

    #[test]
    fn long_reports_are_cut_on_a_character_boundary() {
        let text = "é".repeat(TEXT_LIMIT);
        let r = record(0, 0, &text);
        assert!(r.len() < TEXT_LIMIT + SUMMARY_LIMIT + 200);
        assert!(r.ends_with("\"}"));
    }

    #[test]
    fn control_characters_are_escaped() {
        let r = record(0, 0, "larp: panic \"quoted\" \\ tab\t bell\u{7}");
        assert!(r.contains("\\\"quoted\\\" \\\\ tab\\t bell\\u0007"), "{r}");
    }
}
