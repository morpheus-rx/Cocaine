/* COCAINE: the live data store. Samples the PC once a second while the launcher
 * is visible, and the game's telemetry while it runs. Nothing here is estimated:
 * a figure the system does not give stays null and the UI shows it as missing. */
import { api, type GameTelemetry, type HardwareLive } from './api'

/** Two minutes at one sample a second. */
export const HISTORY = 120
/** Telemetry older than this is not live (loading screen, a stall, or the game ended). */
export const STALE_MS = 3000

export type SeriesId =
  | 'fps'
  | 'frameMs'
  | 'low1'
  | 'gameVram'
  | 'gpuUtil'
  | 'gpuTemp'
  | 'gpuVram'
  | 'gpuPower'
  | 'cpu'
  | 'ram'

export const series: Record<SeriesId, (number | null)[]> = {
  fps: [],
  frameMs: [],
  low1: [],
  gameVram: [],
  gpuUtil: [],
  gpuTemp: [],
  gpuVram: [],
  gpuPower: [],
  cpu: [],
  ram: [],
}

export const state: {
  hardware: HardwareLive | null
  game: GameTelemetry | null
  /** Whether `game` is fresh. */
  gameLive: boolean
  hardwareError: string | null
} = { hardware: null, game: null, gameLive: false, hardwareError: null }

type Source = {
  cacheDir: () => string
  preferGpu: () => string | null
  gameRunning: () => boolean
}

let source: Source | undefined
let timer: number | undefined
let busy = false
const listeners = new Set<() => void>()

export function onSample(listener: () => void): void {
  listeners.add(listener)
}

function push(id: SeriesId, value: number | null | undefined): void {
  const list = series[id]
  list.push(value == null || !Number.isFinite(value) ? null : value)
  if (list.length > HISTORY) list.splice(0, list.length - HISTORY)
}

const GIB = 2 ** 30

async function tick(): Promise<void> {
  if (!source || busy || document.hidden) return
  busy = true
  try {
    const running = source.gameRunning()
    const cacheDir = source.cacheDir()
    const [hardware, game] = await Promise.all([
      api.hardwareLive(source.preferGpu()).catch(error => {
        state.hardwareError = String(error)
        return null
      }),
      running && cacheDir ? api.gameTelemetry(cacheDir).catch(() => null) : Promise.resolve(null),
    ])
    state.hardware = hardware
    state.game = game
    state.gameLive = !!game && game.ageMs <= STALE_MS
    const g = state.gameLive ? game : null
    push('fps', g?.fps)
    push('frameMs', g?.frameMs)
    push('low1', g?.low1Fps)
    push('gameVram', g?.vramUsedMb != null ? g.vramUsedMb / 1024 : null)
    const gpu = hardware?.gpu
    push('gpuUtil', gpu?.utilPercent)
    push('gpuTemp', gpu?.tempC)
    push('gpuVram', gpu?.vramUsedBytes != null ? gpu.vramUsedBytes / GIB : null)
    push('gpuPower', gpu?.powerW)
    push('cpu', hardware?.cpuPercent)
    push('ram', hardware?.ramUsedBytes != null ? hardware.ramUsedBytes / GIB : null)
    for (const listener of listeners) listener()
  } finally {
    busy = false
  }
}

export function start(from: Source): void {
  source = from
  if (timer !== undefined) return
  void tick()
  timer = window.setInterval(() => void tick(), 1000)
}

/** The newest value of a series, or null. */
export function latest(id: SeriesId): number | null {
  const list = series[id]
  return list.length ? list[list.length - 1] : null
}
