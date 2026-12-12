/* COCAINE: the pages the redesign adds (Dashboard, Performance, Hardware Monitor,
 * Stability Center, Updates) and the hardware-profile panel of Graphics. The
 * existing pages (Launch, Graphics/Settings tabs, PC Setup, Runtimes, Logs) keep
 * their own renderers in main.ts; these sit beside them.
 *
 * Rules: every figure comes from the system, the runtime's telemetry or a
 * benchmark capture. A figure that is not available shows as "—" with the reason,
 * never as a placeholder number. */
import { api, type CaptureEntry, type Preset, type Profile, type StabilityReport } from './api'
import { renderChart, type ChartOptions } from './charts'
import { cx } from './icons'
import { latest, series, state, type SeriesId } from './live'

export interface Ctx {
  cacheDir: string
  dataDir: string
  larpExe: string
  appVersion: string
  gameRunning: boolean
  processKind: string | null
  ready: boolean
  hardwareGpu: string | null
  hardwareVram: number | null
  cores: number | null
  os: string | null
  values: Record<string, string>
  launch: { console: string; resolution: string; useMfgUnlocker: boolean; lazyPipelines: boolean; cocaineCapture: boolean; cocaineTelemetry: boolean }
  update: {
    checking: boolean
    installing: boolean
    info: { latestVersion: string; updateAvailable: boolean; releaseName: string; releaseUrl: string; notes: string; source?: string } | null
    error: string | null
  }
  esc: (v: unknown) => string
}

/* ---------------------------------------------------------------- data cache */

export const data: {
  profile: Profile | null
  stability: StabilityReport | null
  stabilityLoading: boolean
  captures: CaptureEntry[]
  report: { capture: string; text: string } | null
  reportBusy: string | null
  baseline: string | null
  error: string | null
} = {
  profile: null,
  stability: null,
  stabilityLoading: false,
  captures: [],
  report: null,
  reportBusy: null,
  baseline: null,
  error: null,
}

export async function loadProfile(): Promise<void> {
  if (!data.profile) data.profile = await api.profile()
}

export async function loadStability(ctx: Ctx): Promise<void> {
  data.stabilityLoading = true
  try {
    data.stability = await api.stabilityReport(ctx.dataDir, ctx.cacheDir)
  } finally {
    data.stabilityLoading = false
  }
}

export async function loadCaptures(ctx: Ctx): Promise<void> {
  data.captures = ctx.cacheDir ? await api.listCaptures(ctx.cacheDir) : []
}

/* ---------------------------------------------------------------- helpers */

const DASH = '—'

function num(v: number | null | undefined, decimals = 0): string {
  return v == null || !Number.isFinite(v) ? DASH : v.toFixed(decimals)
}

function bytes(v: number | null | undefined): string {
  if (v == null) return DASH
  const gib = v / 2 ** 30
  if (gib >= 1) return `${gib.toFixed(gib >= 10 ? 0 : 1)} GB`
  return `${(v / 2 ** 20).toFixed(0)} MB`
}

function when(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleString()
}

/** The preset whose every value is the current one, if any. */
export function activePreset(ctx: Ctx, profile: Profile | null): Preset | null {
  if (!profile) return null
  return (
    profile.presets.find(
      p =>
        p.settings.every(([k, v]) => (ctx.values[k] ?? '').toLowerCase() === v.toLowerCase()) &&
        p.launch.console === ctx.launch.console &&
        p.launch.resolution === ctx.launch.resolution &&
        p.launch.useMfgUnlocker === ctx.launch.useMfgUnlocker,
    ) ?? null
  )
}

function tile(id: string, label: string, unit: string, hint: string, accent = false): string {
  return `
    <div class="cx-tile${accent ? ' is-accent' : ''}">
      <span class="cx-tile-label">${label}</span>
      <span class="cx-tile-value"><b data-live="${id}">${DASH}</b><small>${unit}</small></span>
      <span class="cx-tile-hint" data-live-hint="${id}">${hint}</span>
    </div>`
}

function chartCard(seriesId: SeriesId, title: string, caption: string): string {
  return `
    <section class="cx-card cx-chart-card">
      <header class="cx-card-head">
        <h3>${title}</h3>
        <span class="cx-chart-now"><b data-live="chart-${seriesId}">${DASH}</b></span>
      </header>
      <div class="cx-chart-host" data-chart="${seriesId}"></div>
      <p class="cx-card-foot">${caption}</p>
    </section>`
}

/* ---------------------------------------------------------------- live updates */

const CHARTS: Record<SeriesId, ChartOptions> = {
  fps: { label: 'Frames per second (title frames)', unit: 'FPS', decimals: 0 },
  frameMs: { label: 'Frame time, median of the last second', unit: 'ms', decimals: 1 },
  low1: { label: '1% low over the last minute', unit: 'FPS', decimals: 0 },
  gameVram: { label: 'Video memory the game uses', unit: 'GB', decimals: 2 },
  gpuUtil: { label: 'GPU utilization', unit: '%', min: 0, max: 100 },
  gpuTemp: { label: 'GPU temperature', unit: '°C', min: 30, max: 95 },
  gpuVram: { label: 'Video memory in use (all processes)', unit: 'GB', decimals: 2 },
  gpuPower: { label: 'GPU board power', unit: 'W', decimals: 0 },
  cpu: { label: 'CPU utilization (whole PC)', unit: '%', min: 0, max: 100 },
  ram: { label: 'RAM in use (whole PC)', unit: 'GB', decimals: 1 },
}

function chartOptions(id: SeriesId): ChartOptions {
  const opts = { ...CHARTS[id] }
  const game = state.gameLive ? state.game : null
  const gpu = state.hardware?.gpu
  if (id === 'gameVram' && game?.vramBudgetMb) {
    opts.reference = { value: game.vramBudgetMb / 1024, label: `budget ${(game.vramBudgetMb / 1024).toFixed(1)} GB` }
  }
  if (id === 'gpuVram' && gpu?.vramTotalBytes) {
    opts.max = gpu.vramTotalBytes / 2 ** 30
    opts.reference = null
  }
  if (id === 'gpuPower' && gpu?.powerLimitW) {
    opts.reference = { value: gpu.powerLimitW, label: `limit ${gpu.powerLimitW.toFixed(0)} W` }
  }
  if (id === 'ram' && state.hardware?.ramTotalBytes) opts.max = state.hardware.ramTotalBytes / 2 ** 30
  if (id === 'fps') opts.reference = { value: 60, label: '60 (title cap)' }
  return opts
}

function setLive(id: string, text: string, hint?: string): void {
  for (const node of document.querySelectorAll<HTMLElement>(`[data-live="${id}"]`)) node.textContent = text
  if (hint !== undefined) {
    for (const node of document.querySelectorAll<HTMLElement>(`[data-live-hint="${id}"]`)) node.textContent = hint
  }
}

/** Updates every live figure and chart on the page from the store. */
export function refreshLive(ctx: Ctx): void {
  const game = state.gameLive ? state.game : null
  const hw = state.hardware
  const gpu = hw?.gpu ?? null
  const noGame = ctx.gameRunning ? 'Waiting for frames…' : 'Game not running'
  const noGpu = gpu ? '' : hw?.gpuSource || 'Reading…'

  setLive('fps', num(game?.fps), game ? (game.generatedFps ? `+${num(game.generatedFps)} generated` : 'title frames') : noGame)
  setLive('frameMs', num(game?.frameMs, 1), game ? 'median, last second' : noGame)
  setLive('low1', num(game?.low1Fps), game ? `0.1%: ${num(game.low01Fps)} FPS` : noGame)
  setLive(
    'gameVram',
    game?.vramUsedMb != null ? (game.vramUsedMb / 1024).toFixed(2) : DASH,
    game?.vramBudgetMb ? `of ${(game.vramBudgetMb / 1024).toFixed(1)} GB budget` : noGame,
  )
  setLive('stutters', game ? String(game.stutters) : DASH, game ? '> 2× median, last minute' : noGame)
  setLive('pipelines', game ? String(game.pipelinesMaking) : DASH, game ? 'being compiled now' : noGame)
  setLive('resident', game?.residentMb != null ? (game.residentMb / 1024).toFixed(1) : DASH, game ? 'game process, resident' : noGame)
  setLive('gpuUtil', num(gpu?.utilPercent), gpu ? `memory controller ${num(gpu.memUtilPercent)}%` : noGpu)
  setLive('gpuTemp', num(gpu?.tempC), gpu ? `fan ${num(gpu.fanPercent)}%` : noGpu)
  setLive(
    'gpuVram',
    gpu?.vramUsedBytes != null ? (gpu.vramUsedBytes / 2 ** 30).toFixed(2) : DASH,
    gpu?.vramTotalBytes ? `of ${bytes(gpu.vramTotalBytes)}, all apps` : noGpu,
  )
  setLive('gpuPower', num(gpu?.powerW), gpu?.powerLimitW ? `limit ${num(gpu.powerLimitW)} W` : noGpu)
  setLive('gpuClock', num(gpu?.clockMhz), gpu ? `memory ${num(gpu.memClockMhz)} MHz` : noGpu)
  setLive('cpu', num(hw?.cpuPercent), hw ? `${ctx.cores ?? '?'} threads` : 'Reading…')
  setLive(
    'ram',
    hw?.ramUsedBytes != null ? (hw.ramUsedBytes / 2 ** 30).toFixed(1) : DASH,
    hw?.ramTotalBytes ? `of ${bytes(hw.ramTotalBytes)}` : 'Reading…',
  )
  setLive(
    'commit',
    hw?.commitUsedBytes != null ? (hw.commitUsedBytes / 2 ** 30).toFixed(1) : DASH,
    hw?.commitLimitBytes ? `of ${bytes(hw.commitLimitBytes)} commit limit` : 'Reading…',
  )
  setLive('gpuName', gpu?.name ?? ctx.hardwareGpu ?? DASH)
  setLive('gpuSource', gpu ? 'Source: NVIDIA NVML' : `GPU figures unavailable: ${noGpu}`)

  for (const host of document.querySelectorAll<HTMLElement>('[data-chart]')) {
    const id = host.dataset.chart as SeriesId
    const opts = chartOptions(id)
    renderChart(host, series[id], opts)
    const v = latest(id)
    setLive(`chart-${id}`, v == null ? DASH : `${v.toFixed(opts.decimals ?? 0)} ${opts.unit}`)
  }
}

/* ---------------------------------------------------------------- Dashboard */

export function renderDashboard(ctx: Ctx): string {
  const e = ctx.esc
  const preset = activePreset(ctx, data.profile)
  const crashes = data.stability?.crashes
  const weekAgo = Date.now() / 1000 - 7 * 86400
  const recent = crashes ? crashes.records.filter(r => r.unixTime >= weekAgo).length : null
  const issues = data.stability?.settings?.issues.filter(i => i.severity === 'warning').length ?? null
  const status = ctx.gameRunning ? (ctx.processKind === 'play' ? 'Running' : 'Busy') : ctx.ready ? 'Ready' : 'Setup needed'
  return `
    <div class="cx-page">
      <section class="cx-hero">
        <div class="cx-hero-copy">
          <span class="cx-eyebrow">${e(data.profile?.name ?? 'COCAINE')}</span>
          <h2 class="cx-hero-title">${ctx.gameRunning ? 'In session' : 'Ready when you are.'}</h2>
          <p class="cx-hero-sub">
            Preset: <b>${preset ? e(preset.name) : 'Custom'}</b> · ${e(ctx.launch.resolution === 'default' ? 'Auto resolution' : ctx.launch.resolution)}
            · ${e(ctx.launch.console === 'series-x' ? 'Series X' : 'Series S')} profile
          </p>
          <div class="cx-hero-actions">
            <button type="button" class="btn primary cx-btn-launch" data-action="topbar-launch" ${!ctx.ready && !ctx.gameRunning ? 'disabled' : ''}>
              ${ctx.gameRunning ? cx.stop : cx.play}<span>${ctx.gameRunning ? 'Stop game' : 'Launch game'}</span>
            </button>
            <button type="button" class="btn" data-tab="Graphics">${cx.graphics}<span>Presets</span></button>
          </div>
        </div>
        <div class="cx-hero-status">
          <span class="cx-status-pill ${ctx.gameRunning ? 'is-live' : ctx.ready ? 'is-ok' : 'is-warn'}"><span class="dot"></span>${status}</span>
        </div>
      </section>

      <div class="cx-tiles">
        ${tile('fps', 'FPS', 'fps', 'Game not running', true)}
        ${tile('frameMs', 'Frame time', 'ms', 'Game not running')}
        ${tile('low1', '1% low', 'fps', 'Game not running')}
        ${tile('gameVram', 'Game VRAM', 'GB', 'Game not running')}
        ${tile('gpuUtil', 'GPU', '%', 'Reading…')}
        ${tile('gpuTemp', 'GPU temp', '°C', 'Reading…')}
        ${tile('cpu', 'CPU', '%', 'Reading…')}
        ${tile('ram', 'RAM', 'GB', 'Reading…')}
      </div>

      <div class="cx-grid-2">
        ${chartCard('fps', 'Frame rate', 'Title frames only; frames added by frame generation are counted apart.')}
        ${chartCard('gpuUtil', 'GPU utilization', 'From NVIDIA NVML, all processes.')}
      </div>

      <div class="cx-grid-3">
        <section class="cx-card">
          <header class="cx-card-head"><h3>System</h3></header>
          <dl class="cx-facts">
            <div><dt>GPU</dt><dd data-live="gpuName">${e(ctx.hardwareGpu ?? DASH)}</dd></div>
            <div><dt>VRAM</dt><dd>${bytes(ctx.hardwareVram)}</dd></div>
            <div><dt>CPU threads</dt><dd>${ctx.cores ?? DASH}</dd></div>
            <div><dt>OS</dt><dd>${e(ctx.os ?? DASH)}</dd></div>
          </dl>
        </section>
        <section class="cx-card">
          <header class="cx-card-head"><h3>Stability</h3><button type="button" class="link-btn" data-tab="Setup">Open</button></header>
          <dl class="cx-facts">
            <div><dt>Crashes, last 7 days</dt><dd>${recent ?? DASH}</dd></div>
            <div><dt>Crashes recorded</dt><dd>${crashes?.total ?? DASH}</dd></div>
            <div><dt>settings.ini warnings</dt><dd>${issues ?? DASH}</dd></div>
            <div><dt>Last crash</dt><dd>${crashes?.records[0] ? e(crashes.records[0].reason ?? crashes.records[0].code ?? crashes.records[0].kind) : 'None recorded'}</dd></div>
          </dl>
        </section>
        <section class="cx-card">
          <header class="cx-card-head"><h3>Benchmarks</h3><button type="button" class="link-btn" data-tab="Performance">Open</button></header>
          ${
            data.captures[0]?.summary
              ? `<dl class="cx-facts">
                  <div><dt>Latest run</dt><dd>${new Date(data.captures[0].modifiedMs).toLocaleDateString()}</dd></div>
                  <div><dt>Average</dt><dd>${num(data.captures[0].summary.avgFps, 1)} FPS</dd></div>
                  <div><dt>1% low</dt><dd>${num(data.captures[0].summary.low1Fps, 1)} FPS</dd></div>
                  <div><dt>VRAM peak</dt><dd>${data.captures[0].summary.vramPeakMb != null ? `${num(data.captures[0].summary.vramPeakMb)} MB` : DASH}</dd></div>
                </dl>`
              : `<p class="cx-empty">No analyzed benchmark yet. Record one from Performance to measure your presets.</p>`
          }
        </section>
      </div>
    </div>`
}

/* ---------------------------------------------------------------- Performance */

export function renderPerformance(ctx: Ctx): string {
  const e = ctx.esc
  const rows = data.captures
  return `
    <div class="cx-page">
      <div class="cx-tiles">
        ${tile('fps', 'FPS', 'fps', 'Game not running', true)}
        ${tile('frameMs', 'Frame time', 'ms', 'Game not running')}
        ${tile('low1', '1% low (1 min)', 'fps', 'Game not running')}
        ${tile('stutters', 'Stutters', '', 'Game not running')}
        ${tile('gameVram', 'Game VRAM', 'GB', 'Game not running')}
        ${tile('resident', 'Game RAM', 'GB', 'Game not running')}
        ${tile('pipelines', 'Pipelines', '', 'Game not running')}
      </div>
      <div class="cx-grid-2">
        ${chartCard('fps', 'Frame rate', 'Average over the last second, title frames only. The dashed line is the title\'s 60 FPS cap.')}
        ${chartCard('frameMs', 'Frame time', 'Median of the last second. Spikes are stutters; the 1% low catches them.')}
        ${chartCard('low1', '1% low', 'FPS at the 99th percentile frame time over the last minute.')}
        ${chartCard('gameVram', 'Game video memory', 'As Windows accounts it to the game; the dashed line is its budget. Past the budget, memory spills to system RAM.')}
      </div>

      <section class="cx-card">
        <header class="cx-card-head">
          <h3>Benchmarks</h3>
          <div class="cx-head-actions">
            <button type="button" class="btn sm" data-action="cx-refresh-captures">${cx.refresh}<span>Refresh</span></button>
            <button type="button" class="btn sm primary" data-action="cx-record" ${ctx.gameRunning || !ctx.ready ? 'disabled' : ''}>
              ${cx.record}<span>Launch &amp; record</span>
            </button>
          </div>
        </header>
        <p class="cx-card-note">
          <b>Launch &amp; record</b> starts the game with a per-frame capture. Play the same route each time
          (see <code>docs/cocaine/BENCHMARKING.md</code>), quit, then <b>Analyze</b>. Compare runs against a baseline:
          one run is not a result. Use the median of three or more.
        </p>
        ${
          rows.length === 0
            ? `<p class="cx-empty">No captures yet.</p>`
            : `<div class="cx-table-wrap"><table class="cx-table">
                <thead><tr>
                  <th>Capture</th><th class="num">Frames</th><th class="num">Avg FPS</th><th class="num">1% low</th>
                  <th class="num">0.1% low</th><th class="num">Stutters</th><th class="num">VRAM peak</th><th></th>
                </tr></thead>
                <tbody>
                ${rows
                  .map(r => {
                    const s = r.summary
                    const isBase = data.baseline === r.path
                    return `<tr class="${isBase ? 'is-baseline' : ''}">
                      <td><span class="cx-mono">${e(r.name)}</span><small>${new Date(r.modifiedMs).toLocaleString()}${isBase ? ' · baseline' : ''}</small></td>
                      <td class="num">${s ? s.frames : DASH}</td>
                      <td class="num">${s ? num(s.avgFps, 1) : DASH}</td>
                      <td class="num">${s ? num(s.low1Fps, 1) : DASH}</td>
                      <td class="num">${s ? num(s.low01Fps, 1) : DASH}</td>
                      <td class="num">${s ? s.stutters : DASH}</td>
                      <td class="num">${s?.vramPeakMb != null ? `${num(s.vramPeakMb)} MB` : DASH}</td>
                      <td class="cx-row-actions">
                        <button type="button" class="btn sm" data-cx-analyze="${e(r.path)}" ${data.reportBusy ? 'disabled' : ''}>${data.reportBusy === r.path ? 'Analyzing…' : 'Analyze'}</button>
                        <button type="button" class="btn sm ghost" data-cx-baseline="${e(r.path)}">${isBase ? 'Unset baseline' : 'Set baseline'}</button>
                        <button type="button" class="btn sm ghost danger" data-cx-delete-capture="${e(r.path)}" title="Delete this capture">${cx.trash}</button>
                      </td>
                    </tr>`
                  })
                  .join('')}
                </tbody></table></div>`
        }
        ${
          data.report
            ? `<div class="cx-report"><header><h4>Report</h4><span class="cx-mono">${e(data.report.capture.split(/[\\/]/).pop())}</span></header><pre>${e(data.report.text)}</pre></div>`
            : ''
        }
      </section>
    </div>`
}

/* ---------------------------------------------------------------- Hardware */

export function renderHardware(_ctx: Ctx): string {
  return `
    <div class="cx-page">
      <section class="cx-card cx-gpu-head">
        <div>
          <span class="cx-eyebrow">Graphics card</span>
          <h2 class="cx-gpu-name" data-live="gpuName">${DASH}</h2>
          <span class="cx-card-note" data-live="gpuSource">Reading…</span>
        </div>
      </section>
      <div class="cx-tiles">
        ${tile('gpuUtil', 'GPU load', '%', 'Reading…', true)}
        ${tile('gpuTemp', 'GPU temp', '°C', 'Reading…')}
        ${tile('gpuVram', 'VRAM used', 'GB', 'Reading…')}
        ${tile('gpuPower', 'Board power', 'W', 'Reading…')}
        ${tile('gpuClock', 'Core clock', 'MHz', 'Reading…')}
        ${tile('cpu', 'CPU load', '%', 'Reading…')}
        ${tile('ram', 'RAM used', 'GB', 'Reading…')}
        ${tile('commit', 'Commit used', 'GB', 'Reading…')}
      </div>
      <div class="cx-grid-2">
        ${chartCard('gpuUtil', 'GPU utilization', 'Share of time the GPU was busy, from NVML.')}
        ${chartCard('gpuTemp', 'GPU temperature', 'Core temperature. Sustained readings above about 83 °C usually mean the card is clocking down.')}
        ${chartCard('gpuVram', 'Video memory in use', 'Every process on the card, not only the game. On 8 GB, keep headroom for the browser and overlays.')}
        ${chartCard('gpuPower', 'Board power', 'The dashed line is the enforced power limit.')}
        ${chartCard('cpu', 'CPU utilization', 'Whole PC, all threads.')}
        ${chartCard('ram', 'RAM in use', 'Whole PC. The scale tops out at installed RAM.')}
      </div>
    </div>`
}

/* ---------------------------------------------------------------- Stability */

export function renderStability(ctx: Ctx, pcSetupHtml: string): string {
  const e = ctx.esc
  const s = data.stability
  const crashes = s?.crashes
  const issues = s?.settings?.issues ?? []
  const kinds = crashes ? Object.entries(crashes.byKind) : []
  const kindLabel: Record<string, string> = { gpu: 'GPU / driver', exception: 'Crash', panic: 'Internal error', other: 'Other' }
  return `
    <div class="cx-page">
      ${data.error ? `<div class="cx-alert">${e(data.error)}</div>` : ''}
      <div class="cx-grid-3">
        <section class="cx-card">
          <header class="cx-card-head"><h3>Crash history</h3>
            <button type="button" class="btn sm" data-action="cx-refresh-stability" ${data.stabilityLoading ? 'disabled' : ''}>${cx.refresh}<span>${data.stabilityLoading ? 'Checking…' : 'Recheck'}</span></button>
          </header>
          <div class="cx-big-number"><b>${crashes ? crashes.total : DASH}</b><span>recorded crashes</span></div>
          <ul class="cx-chips">${kinds.map(([k, n]) => `<li>${e(kindLabel[k] ?? k)} <b>${n}</b></li>`).join('') || '<li>None</li>'}</ul>
          ${crashes?.unreadableLines ? `<p class="cx-card-note">${crashes.unreadableLines} line(s) of crashes.jsonl could not be read.</p>` : ''}
          ${s?.crashesError ? `<p class="cx-card-note is-warn">${e(s.crashesError)}</p>` : ''}
        </section>
        <section class="cx-card">
          <header class="cx-card-head"><h3>settings.ini</h3></header>
          <div class="cx-big-number"><b>${s?.settings ? issues.filter(i => i.severity === 'warning').length : DASH}</b><span>warnings</span></div>
          <p class="cx-card-note">${s?.settings ? (s.settings.exists ? e(s.settings.path) : 'Not created yet: the game writes it on first launch.') : e(s?.settingsError ?? 'Not checked yet.')}</p>
        </section>
        <section class="cx-card">
          <header class="cx-card-head"><h3>Caches</h3></header>
          <dl class="cx-facts">
            ${(s?.caches.caches ?? []).map(c => `<div><dt>${e(c.label)}</dt><dd>${c.exists ? `${bytes(c.bytes)} · ${c.files.toLocaleString()} files` : 'Empty'}</dd></div>`).join('') || `<div><dt>Status</dt><dd>${DASH}</dd></div>`}
          </dl>
        </section>
      </div>

      <section class="cx-card">
        <header class="cx-card-head"><h3>Recent crashes</h3></header>
        ${
          crashes && crashes.records.length
            ? `<div class="cx-crash-list">${crashes.records
                .slice(0, 12)
                .map(
                  r => `<details class="cx-crash">
                    <summary>
                      <span class="cx-crash-kind is-${e(r.kind)}">${e(kindLabel[r.kind] ?? r.kind)}</span>
                      <span class="cx-mono">${e(r.reason ?? r.code ?? '')}</span>
                      <span class="cx-crash-summary">${e(r.summary)}</span>
                      <time>${when(r.unixTime)}</time>
                    </summary>
                    <pre>${e(r.text)}</pre>
                  </details>`,
                )
                .join('')}</div>`
            : `<p class="cx-empty">${crashes ? 'No crashes recorded. Crashes from COCAINE builds are recorded here with their cause.' : 'Set the data folder to read crash records.'}</p>`
        }
      </section>

      <section class="cx-card">
        <header class="cx-card-head"><h3>Configuration check</h3></header>
        ${
          issues.length
            ? `<ul class="cx-issues">${issues
                .map(
                  i => `<li class="is-${i.severity}"><span class="cx-issue-line">line ${i.line}</span><span>${e(i.message)}</span></li>`,
                )
                .join('')}</ul>`
            : `<p class="cx-empty">${s?.settings ? 'settings.ini is valid: every line is read by the game.' : 'Not checked yet.'}</p>`
        }
      </section>

      <section class="cx-card">
        <header class="cx-card-head"><h3>Cache recovery</h3></header>
        <p class="cx-card-note">A corrupted or stale cache can cause crashes at startup or visual errors. <b>Reset</b> moves
          the cache into <span class="cx-mono">${e(s?.caches.backupDir ?? 'cocaine-backup')}</span> (nothing is deleted), and the next
          launch rebuilds it. The first launch after a reset takes longer. Damaged single entries are already rebuilt automatically.</p>
        <div class="cx-cache-rows">
          ${(s?.caches.caches ?? [])
            .map(
              c => `<div class="cx-cache-row">
                <div><b>${e(c.label)}</b><small class="cx-mono">${e(c.path)}</small></div>
                <span>${c.exists ? bytes(c.bytes) : 'Empty'}</span>
                <button type="button" class="btn sm" data-cx-reset-cache="${e(c.id)}" ${!c.exists || ctx.gameRunning ? 'disabled' : ''}>Reset</button>
              </div>`,
            )
            .join('')}
          ${(s?.caches.backups ?? [])
            .map(
              b => `<div class="cx-cache-row is-backup">
                <div><b>Backup ${e(b.id)}</b><small class="cx-mono">${e(b.path)}</small></div>
                <span>${bytes(b.bytes)}</span>
                <span class="cx-row-actions">
                  <button type="button" class="btn sm" data-cx-restore-cache="${e(b.id)}" ${ctx.gameRunning ? 'disabled' : ''}>Restore</button>
                  <button type="button" class="btn sm ghost danger" data-cx-delete-backup="${e(b.id)}" ${ctx.gameRunning ? 'disabled' : ''}>Delete</button>
                </span>
              </div>`,
            )
            .join('')}
        </div>
      </section>

      <section class="cx-section-title"><h3>PC Setup checks</h3><p>The usual causes of crashes and low frame rates on Windows.</p></section>
      ${pcSetupHtml}
    </div>`
}

/* ---------------------------------------------------------------- Graphics */

export function renderProfilePanel(ctx: Ctx): string {
  const e = ctx.esc
  const profile = data.profile
  if (!profile) return `<section class="cx-card"><p class="cx-empty">Loading hardware profile…</p></section>`
  const active = activePreset(ctx, profile)
  const matches = /3070\s*ti/i.test(ctx.hardwareGpu ?? '')
  return `
    <section class="cx-card cx-profile">
      <header class="cx-card-head">
        <div>
          <span class="cx-eyebrow">Hardware profile</span>
          <h3>${e(profile.name)}</h3>
          <p class="cx-card-note">${e(profile.target)}${ctx.hardwareGpu && !matches ? ` · this PC has ${e(ctx.hardwareGpu)}, so treat these as a starting point` : ''}</p>
        </div>
      </header>
      <div class="cx-presets">
        ${profile.presets
          .map(
            p => `<article class="cx-preset${active?.id === p.id ? ' is-active' : ''}">
              <header><h4>${e(p.name)}</h4>${active?.id === p.id ? '<span class="cx-badge">Active</span>' : ''}</header>
              <p class="cx-preset-summary">${e(p.summary)}</p>
              <p class="cx-preset-why">${e(p.rationale)}</p>
              <button type="button" class="btn sm ${active?.id === p.id ? '' : 'primary'}" data-cx-preset="${e(p.id)}" ${ctx.gameRunning ? 'disabled title="Stop the game to change preset"' : ''}>
                ${active?.id === p.id ? 'Re-apply' : 'Apply'}
              </button>
            </article>`,
          )
          .join('')}
      </div>
      <p class="cx-card-note">${e(profile.note)}</p>
    </section>`
}

/* ---------------------------------------------------------------- Updates */

export function renderUpdates(ctx: Ctx, runtimesHtml: string): string {
  const e = ctx.esc
  const u = ctx.update
  const info = u.info
  const status = u.installing
    ? 'Installing…'
    : u.checking
      ? 'Checking…'
      : info
        ? info.updateAvailable
          ? `COCAINE v${e(info.latestVersion)} is available`
          : `You're on the latest COCAINE release (v${e(info.latestVersion)})`
        : u.error
          ? 'Could not check for updates'
          : 'Not checked yet'
  return `
    <div class="cx-page">
      <section class="cx-card cx-update-card" id="cx-updates">
        <header class="cx-card-head">
          <div>
            <span class="cx-eyebrow">COCAINE v${e(ctx.appVersion)} · based on VODKA by skuza</span>
            <h3>${status}</h3>
          </div>
          <div class="cx-head-actions">
            <button type="button" class="btn sm" data-action="check-update" ${u.checking || u.installing ? 'disabled' : ''}>${cx.refresh}<span>Check now</span></button>
            ${info?.updateAvailable ? `<button type="button" class="btn sm primary" data-action="install-update" ${u.installing || ctx.gameRunning ? 'disabled' : ''}>Install update</button>` : ''}
          </div>
        </header>
        ${u.error && !info ? `<p class="cx-card-note is-warn">${e(u.error)}</p>` : ''}
        ${info?.notes ? `<pre class="cx-notes">${e(info.notes)}</pre>` : ''}
        <p class="cx-card-note">Updates come only from COCAINE's own releases (github.com/morpheus-rx/Cocaine), each verified
          against its published SHA-256 checksums. Upstream VODKA releases are not installed here: they would replace COCAINE.</p>
      </section>
      <section class="cx-section-title"><h3>Components</h3><p>Graphics runtimes and libraries the game uses, verified by SHA-256.</p></section>
      ${runtimesHtml}
    </div>`
}
