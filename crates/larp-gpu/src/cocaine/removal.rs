//! COCAINE: what a host GPU failure was, in words, with the card's memory at
//! the moment, and the exit code that keeps the removal's reason.
//!
//! Upstream ends every host GPU failure with `DXGI_ERROR_DEVICE_REMOVED`
//! (`larp_hle`'s `host_gpu_failed`), so a hang, a reset, a driver fault and a
//! failed allocation look the same to the launcher. They call for different
//! fixes, so the reason is kept here ([`exit_code`]) and said in the crash
//! log ([`describe`]).

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub const DXGI_ERROR_INVALID_CALL: u32 = 0x887A_0001;
pub const DXGI_ERROR_DEVICE_REMOVED: u32 = 0x887A_0005;
pub const DXGI_ERROR_DEVICE_HUNG: u32 = 0x887A_0006;
pub const DXGI_ERROR_DEVICE_RESET: u32 = 0x887A_0007;
pub const DXGI_ERROR_DRIVER_INTERNAL_ERROR: u32 = 0x887A_0020;
pub const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// The reason of the first removal seen, 0 before any.
static REASON: AtomicU32 = AtomicU32::new(0);

/// A removal reason's name and what usually causes it.
pub fn classify(reason: u32) -> (&'static str, &'static str) {
    match reason {
        DXGI_ERROR_DEVICE_HUNG => (
            "DEVICE_HUNG",
            "the GPU did not finish a command in time and Windows reset it (TDR): an overloaded or \
             unstable GPU (overclock, undervolt, heat), a very long shader, or memory past the card's \
             budget paged over PCIe",
        ),
        DXGI_ERROR_DEVICE_RESET => (
            "DEVICE_RESET",
            "the GPU was reset because of a malformed command; please report it with this log",
        ),
        DXGI_ERROR_DRIVER_INTERNAL_ERROR => (
            "DRIVER_INTERNAL_ERROR",
            "the graphics driver failed internally: a clean driver install or another driver version \
             is the usual fix",
        ),
        DXGI_ERROR_DEVICE_REMOVED => (
            "DEVICE_REMOVED",
            "the driver removed the device: a driver crash or update, an overlay or frame generation \
             hook, or a hardware fault",
        ),
        DXGI_ERROR_INVALID_CALL => (
            "INVALID_CALL",
            "the layer made an invalid D3D12 call; please report it with this log",
        ),
        E_OUTOFMEMORY => (
            "E_OUTOFMEMORY",
            "an allocation failed: video memory or Windows commit (pagefile) ran out",
        ),
        _ => ("UNKNOWN", "an unlisted removal reason"),
    }
}

/// Notes the removal's reason (the first one seen wins).
pub fn note_reason(reason: u32) {
    let _ = REASON.compare_exchange(0, reason, Relaxed, Relaxed);
}

/// The process exit code for a host GPU failure: the removal's reason when
/// it is one of the known ones, else `DXGI_ERROR_DEVICE_REMOVED` as
/// upstream.
pub fn exit_code() -> u32 {
    match REASON.load(Relaxed) {
        r @ (DXGI_ERROR_DEVICE_HUNG
        | DXGI_ERROR_DEVICE_RESET
        | DXGI_ERROR_DRIVER_INTERNAL_ERROR
        | DXGI_ERROR_INVALID_CALL
        | E_OUTOFMEMORY
        | DXGI_ERROR_DEVICE_REMOVED) => r,
        _ => DXGI_ERROR_DEVICE_REMOVED,
    }
}

/// The card's memory in words, from [budget, use, …] of the card's own and of
/// the PC's memory shared with it (bytes).
pub fn memory_words(groups: Option<[[u64; 4]; 2]>) -> String {
    let Some([own, shared]) = groups else {
        return "; video memory: not available".into();
    };
    let mb = |b: u64| b >> 20;
    let over = if own[0] > 0 && own[1] > own[0] {
        format!(", {} MB OVER the budget", mb(own[1] - own[0]))
    } else {
        String::new()
    };
    format!(
        "; video memory at the failure: {} MB of a {} MB budget in use{over}, {} MB of the PC's shared memory in use",
        mb(own[1]),
        mb(own[0]),
        mb(shared[1]),
    )
}

/// The text added to a failure's report: the removal's name and usual
/// causes, if the device was removed with `reason`, and the memory figures.
pub fn describe(reason: Option<u32>, groups: Option<[[u64; 4]; 2]>) -> String {
    let mut text = String::new();
    if let Some(reason) = reason {
        note_reason(reason);
        let (name, why) = classify(reason);
        text.push_str(&format!("; removal reason {name} ({reason:#010x}): {why}"));
    }
    text.push_str(&memory_words(groups));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reason_has_its_own_name() {
        let names: Vec<_> = [
            DXGI_ERROR_DEVICE_HUNG,
            DXGI_ERROR_DEVICE_RESET,
            DXGI_ERROR_DRIVER_INTERNAL_ERROR,
            DXGI_ERROR_DEVICE_REMOVED,
            DXGI_ERROR_INVALID_CALL,
            E_OUTOFMEMORY,
        ]
        .map(|r| classify(r).0)
        .into();
        let mut unique = names.clone();
        unique.dedup();
        assert_eq!(names, unique);
        assert_eq!(classify(0x1234).0, "UNKNOWN");
    }

    #[test]
    fn memory_over_budget_is_said() {
        let gb = 1u64 << 30;
        let text = memory_words(Some([[7 * gb, 8 * gb, 0, 0], [16 * gb, gb, 0, 0]]));
        assert!(text.contains("8192 MB of a 7168 MB budget"), "{text}");
        assert!(text.contains("1024 MB OVER"), "{text}");
        let under = memory_words(Some([[7 * gb, 6 * gb, 0, 0], [16 * gb, 0, 0, 0]]));
        assert!(!under.contains("OVER"));
        assert_eq!(memory_words(None), "; video memory: not available");
    }

    #[test]
    fn describe_names_the_reason_and_unknown_codes_exit_as_removed() {
        let text = describe(Some(DXGI_ERROR_DEVICE_HUNG), None);
        assert!(text.contains("DEVICE_HUNG (0x887a0006)"), "{text}");
        // The first reason noted is kept (this test's process noted HUNG).
        assert_eq!(exit_code(), DXGI_ERROR_DEVICE_HUNG);
        note_reason(DXGI_ERROR_DEVICE_RESET);
        assert_eq!(exit_code(), DXGI_ERROR_DEVICE_HUNG);
    }
}
