//! COCAINE: live hardware figures for the Dashboard and Hardware Monitor.
//!
//! Every figure is read from the system, never estimated:
//! - CPU use of the whole PC from `GetSystemTimes` deltas between two calls;
//! - RAM and commit from `GlobalMemoryStatusEx`;
//! - the NVIDIA GPU's use, temperature, memory, power, clocks and fan from
//!   NVML (`nvml.dll`, installed with the NVIDIA driver in System32; loaded
//!   from there only). A PC without it (another vendor, or a driver without
//!   NVML) gets `gpu: null` and the UI says the figures are unavailable.

use serde::Serialize;

#[derive(Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GpuLive {
    pub name: String,
    pub util_percent: Option<u32>,
    pub mem_util_percent: Option<u32>,
    pub temp_c: Option<u32>,
    pub vram_used_bytes: Option<u64>,
    pub vram_total_bytes: Option<u64>,
    pub power_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub fan_percent: Option<u32>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    /// The whole PC's processor use since the previous call (`None` on the first).
    pub cpu_percent: Option<f32>,
    pub ram_used_bytes: Option<u64>,
    pub ram_total_bytes: Option<u64>,
    pub commit_used_bytes: Option<u64>,
    pub commit_limit_bytes: Option<u64>,
    pub gpu: Option<GpuLive>,
    /// Where the GPU figures come from (`"nvml"`), or why there are none.
    pub gpu_source: String,
}

/// Processor times as `GetSystemTimes` gives them, in 100 ns units: idle,
/// kernel (which includes idle) and user.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// The busy share in percent between two samples, `None` when no time passed.
pub fn cpu_percent(before: CpuTimes, after: CpuTimes) -> Option<f32> {
    let idle = after.idle.checked_sub(before.idle)?;
    let total = after.kernel.checked_sub(before.kernel)? + after.user.checked_sub(before.user)?;
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle);
    Some((busy as f64 / total as f64 * 100.0).clamp(0.0, 100.0) as f32)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::{c_char, c_void};
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{FILETIME, HMODULE};
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;
    use windows::core::{PCSTR, w};

    static LAST: Mutex<Option<CpuTimes>> = Mutex::new(None);

    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    pub fn cpu() -> Option<f32> {
        let (mut idle, mut kernel, mut user) = Default::default();
        // SAFETY: three out pointers to our own structures.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let now = CpuTimes {
            idle: ticks(idle),
            kernel: ticks(kernel),
            user: ticks(user),
        };
        let before = LAST.lock().ok()?.replace(now)?;
        cpu_percent(before, now)
    }

    pub fn memory(live: &mut Live) {
        let mut m = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: a sized structure of ours.
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            live.ram_total_bytes = Some(m.ullTotalPhys);
            live.ram_used_bytes = Some(m.ullTotalPhys.saturating_sub(m.ullAvailPhys));
            live.commit_limit_bytes = Some(m.ullTotalPageFile);
            live.commit_used_bytes = Some(m.ullTotalPageFile.saturating_sub(m.ullAvailPageFile));
        }
    }

    #[repr(C)]
    #[derive(Default)]
    struct Utilization {
        gpu: u32,
        memory: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Memory {
        total: u64,
        free: u64,
        used: u64,
    }

    type Device = *mut c_void;
    const NVML_SUCCESS: i32 = 0;
    const NVML_TEMPERATURE_GPU: u32 = 0;
    const NVML_CLOCK_GRAPHICS: u32 = 0;
    const NVML_CLOCK_MEM: u32 = 2;

    /// NVML's entry points this module calls (the `extern "C"` ABI is the
    /// system one on x64).
    struct Nvml {
        _lib: HMODULE,
        device: usize,
        name: String,
        utilization: unsafe extern "C" fn(Device, *mut Utilization) -> i32,
        temperature: unsafe extern "C" fn(Device, u32, *mut u32) -> i32,
        memory: unsafe extern "C" fn(Device, *mut Memory) -> i32,
        power: unsafe extern "C" fn(Device, *mut u32) -> i32,
        power_limit: unsafe extern "C" fn(Device, *mut u32) -> i32,
        clock: unsafe extern "C" fn(Device, u32, *mut u32) -> i32,
        fan: unsafe extern "C" fn(Device, *mut u32) -> i32,
    }

    // SAFETY: NVML is thread-safe; the handles are plain values.
    unsafe impl Send for Nvml {}
    unsafe impl Sync for Nvml {}

    static NVML: OnceLock<Result<Nvml, String>> = OnceLock::new();

    /// Looks up `name` in `lib` as a function of type `F`.
    ///
    /// # Safety
    /// `F` must be the function's true signature.
    unsafe fn symbol<F: Copy>(lib: HMODULE, name: &[u8]) -> Result<F, String> {
        debug_assert_eq!(name.last(), Some(&0));
        // SAFETY: a NUL-terminated name and a loaded module.
        let found = unsafe { GetProcAddress(lib, PCSTR(name.as_ptr())) };
        let label = String::from_utf8_lossy(&name[..name.len() - 1]).into_owned();
        let f = found.ok_or_else(|| format!("nvml.dll has no {label}"))?;
        // SAFETY: the caller names the signature; function pointers share a size.
        Ok(unsafe { std::mem::transmute_copy::<_, F>(&f) })
    }

    fn load(prefer: Option<&str>) -> Result<Nvml, String> {
        // SAFETY: loads NVIDIA's library from System32 only (no search of the
        // current folder), else from the driver's NVSMI folder.
        let lib = unsafe { LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .or_else(|_| unsafe {
                LoadLibraryExW(
                    w!("C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll"),
                    None,
                    Default::default(),
                )
            })
            .map_err(|_| "NVML not found (NVIDIA driver not installed?)".to_owned())?;
        // SAFETY: each signature as NVML's `nvml.h` declares it.
        unsafe {
            let init: unsafe extern "C" fn() -> i32 = symbol(lib, b"nvmlInit_v2\0")?;
            let count: unsafe extern "C" fn(*mut u32) -> i32 =
                symbol(lib, b"nvmlDeviceGetCount_v2\0")?;
            let handle: unsafe extern "C" fn(u32, *mut Device) -> i32 =
                symbol(lib, b"nvmlDeviceGetHandleByIndex_v2\0")?;
            let name_of: unsafe extern "C" fn(Device, *mut c_char, u32) -> i32 =
                symbol(lib, b"nvmlDeviceGetName\0")?;
            if init() != NVML_SUCCESS {
                return Err("NVML did not initialize".into());
            }
            let mut n = 0;
            if count(&mut n) != NVML_SUCCESS || n == 0 {
                return Err("NVML reports no NVIDIA GPU".into());
            }
            // The GPU the game runs on: the one whose name matches the
            // high-performance adapter's, else the first.
            let mut chosen = None;
            for i in 0..n {
                let mut device: Device = std::ptr::null_mut();
                if handle(i, &mut device) != NVML_SUCCESS {
                    continue;
                }
                let mut buf = [0 as c_char; 96];
                let name = if name_of(device, buf.as_mut_ptr(), buf.len() as u32) == NVML_SUCCESS {
                    std::ffi::CStr::from_ptr(buf.as_ptr())
                        .to_string_lossy()
                        .into_owned()
                } else {
                    format!("NVIDIA GPU {i}")
                };
                let wanted = prefer.is_some_and(|p| p.contains(&name) || name.contains(p));
                if chosen.is_none() || wanted {
                    chosen = Some((device, name));
                }
                if wanted {
                    break;
                }
            }
            let (device, name) = chosen.ok_or("NVML could not open the GPU")?;
            Ok(Nvml {
                _lib: lib,
                device: device as usize,
                name,
                utilization: symbol(lib, b"nvmlDeviceGetUtilizationRates\0")?,
                temperature: symbol(lib, b"nvmlDeviceGetTemperature\0")?,
                memory: symbol(lib, b"nvmlDeviceGetMemoryInfo\0")?,
                power: symbol(lib, b"nvmlDeviceGetPowerUsage\0")?,
                power_limit: symbol(lib, b"nvmlDeviceGetEnforcedPowerLimit\0")?,
                clock: symbol(lib, b"nvmlDeviceGetClockInfo\0")?,
                fan: symbol(lib, b"nvmlDeviceGetFanSpeed\0")?,
            })
        }
    }

    pub fn gpu(live: &mut Live, prefer: Option<&str>) {
        let nvml = match NVML.get_or_init(|| load(prefer)) {
            Ok(nvml) => nvml,
            Err(why) => {
                live.gpu_source = why.clone();
                return;
            }
        };
        let d = nvml.device as Device;
        let read = |f: unsafe extern "C" fn(Device, *mut u32) -> i32| {
            let mut v = 0;
            // SAFETY: an open device and an out pointer.
            (unsafe { f(d, &mut v) } == NVML_SUCCESS).then_some(v)
        };
        let read2 = |f: unsafe extern "C" fn(Device, u32, *mut u32) -> i32, which: u32| {
            let mut v = 0;
            // SAFETY: as above.
            (unsafe { f(d, which, &mut v) } == NVML_SUCCESS).then_some(v)
        };
        let mut util = Utilization::default();
        // SAFETY: as above.
        let util_ok = unsafe { (nvml.utilization)(d, &mut util) } == NVML_SUCCESS;
        let mut mem = Memory::default();
        // SAFETY: as above.
        let mem_ok = unsafe { (nvml.memory)(d, &mut mem) } == NVML_SUCCESS;
        live.gpu = Some(GpuLive {
            name: nvml.name.clone(),
            util_percent: util_ok.then_some(util.gpu),
            mem_util_percent: util_ok.then_some(util.memory),
            temp_c: read2(nvml.temperature, NVML_TEMPERATURE_GPU),
            vram_used_bytes: mem_ok.then_some(mem.used),
            vram_total_bytes: mem_ok.then_some(mem.total),
            power_w: read(nvml.power).map(|mw| mw as f32 / 1000.0),
            power_limit_w: read(nvml.power_limit).map(|mw| mw as f32 / 1000.0),
            clock_mhz: read2(nvml.clock, NVML_CLOCK_GRAPHICS),
            mem_clock_mhz: read2(nvml.clock, NVML_CLOCK_MEM),
            fan_percent: read(nvml.fan),
        });
        live.gpu_source = "nvml".into();
    }
}

/// One look at the PC's figures. `prefer_gpu` names the adapter the game
/// runs on (from the DXGI probe), to pick the same GPU in NVML.
#[cfg(windows)]
pub fn sample(prefer_gpu: Option<&str>) -> Live {
    let mut live = Live {
        cpu_percent: imp::cpu(),
        ..Default::default()
    };
    imp::memory(&mut live);
    imp::gpu(&mut live, prefer_gpu);
    live
}

#[cfg(not(windows))]
pub fn sample(_prefer_gpu: Option<&str>) -> Live {
    Live {
        gpu_source: "not available on this platform".into(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_share_is_kernel_and_user_less_idle() {
        let a = CpuTimes {
            idle: 100,
            kernel: 200,
            user: 100,
        };
        // 100 more ticks of kernel (of which 50 idle) and 100 of user: 150 of 200 busy.
        let b = CpuTimes {
            idle: 150,
            kernel: 300,
            user: 200,
        };
        assert_eq!(cpu_percent(a, b), Some(75.0));
    }

    #[test]
    fn no_time_or_a_counter_going_back_gives_nothing() {
        let a = CpuTimes {
            idle: 1,
            kernel: 2,
            user: 3,
        };
        assert_eq!(cpu_percent(a, a), None);
        assert_eq!(
            cpu_percent(
                a,
                CpuTimes {
                    idle: 0,
                    kernel: 2,
                    user: 3
                }
            ),
            None
        );
    }
}
