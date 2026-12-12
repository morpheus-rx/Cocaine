/* COCAINE: typed bindings for the launcher's COCAINE commands (src-tauri/src/main.rs). */
import { invoke } from '@tauri-apps/api/core'

export interface GpuLive {
  name: string
  utilPercent: number | null
  memUtilPercent: number | null
  tempC: number | null
  vramUsedBytes: number | null
  vramTotalBytes: number | null
  powerW: number | null
  powerLimitW: number | null
  clockMhz: number | null
  memClockMhz: number | null
  fanPercent: number | null
}

export interface HardwareLive {
  cpuPercent: number | null
  ramUsedBytes: number | null
  ramTotalBytes: number | null
  commitUsedBytes: number | null
  commitLimitBytes: number | null
  gpu: GpuLive | null
  gpuSource: string
}

/** `live.json` from the runtime (crates/larp-gpu/src/cocaine/telemetry.rs), plus `ageMs`. */
export interface GameTelemetry {
  version: number
  pid: number
  unixMs: number
  ageMs: number
  uptimeMs: number
  frames: number
  fps: number | null
  frameMs: number | null
  low1Fps: number | null
  low01Fps: number | null
  maxMs: number | null
  stutters: number
  generatedFps: number | null
  vramBudgetMb: number | null
  vramUsedMb: number | null
  sharedUsedMb: number | null
  residentMb: number | null
  pipelinesMaking: number
  capture: string | null
}

export interface PresetLaunch {
  console: string
  resolution: string
  useMfgUnlocker: boolean
  lazyPipelines: boolean
}

export interface Preset {
  id: string
  name: string
  summary: string
  rationale: string
  settings: [string, string][]
  launch: PresetLaunch
}

export interface Profile {
  name: string
  target: string
  note: string
  presets: Preset[]
}

export interface BenchSummary {
  label: string
  frames: number
  generatedFrames: number
  wallMs: number
  avgFps: number
  medianMs: number
  p99Ms: number
  p999Ms: number
  maxMs: number
  low1Fps: number
  low01Fps: number
  low1AvgFps: number
  stddevMs: number
  stutters: number
  vramBudgetMb: number | null
  vramPeakMb: number | null
  vramMeanMb: number | null
  sharedPeakMb: number | null
  workingSetPeakMb: number | null
}

export interface CaptureEntry {
  name: string
  path: string
  bytes: number
  modifiedMs: number
  summary: BenchSummary | null
}

export interface CrashRecord {
  unixTime: number
  pid: number
  kind: string
  code: string | null
  reason: string | null
  summary: string
  text: string
}

export interface CrashHistory {
  records: CrashRecord[]
  total: number
  unreadableLines: number
  byKind: Record<string, number>
  path: string
}

export interface SettingsIssue {
  line: number
  severity: 'warning' | 'info'
  key: string | null
  message: string
}

export interface CacheInfo {
  id: string
  label: string
  path: string
  exists: boolean
  bytes: number
  files: number
}

export interface StabilityReport {
  crashes: CrashHistory | null
  crashesError: string | null
  settings: { path: string; exists: boolean; issues: SettingsIssue[] } | null
  settingsError: string | null
  caches: { caches: CacheInfo[]; backups: CacheInfo[]; backupDir: string }
}

export const api = {
  hardwareLive: (preferGpu: string | null) => invoke<HardwareLive>('hardware_live', { preferGpu }),
  profile: () => invoke<Profile>('cocaine_profile'),
  gameTelemetry: (cacheDir: string) => invoke<GameTelemetry | null>('game_telemetry', { cacheDir }),
  listCaptures: (cacheDir: string) => invoke<CaptureEntry[]>('list_captures', { cacheDir }),
  benchReport: (larpExe: string, cacheDir: string, capture: string, baseline: string | null) =>
    invoke<string>('bench_report', { larpExe, cacheDir, capture, baseline }),
  deleteCapture: (cacheDir: string, capture: string) => invoke<void>('delete_capture', { cacheDir, capture }),
  stabilityReport: (dataDir: string, cacheDir: string) =>
    invoke<StabilityReport>('stability_report', { dataDir, cacheDir }),
  resetCache: (cacheDir: string, id: string) => invoke<string>('reset_cache', { cacheDir, id }),
  restoreCache: (cacheDir: string, name: string) => invoke<void>('restore_cache', { cacheDir, name }),
  deleteCacheBackup: (cacheDir: string, name: string) => invoke<void>('delete_cache_backup', { cacheDir, name }),
}
