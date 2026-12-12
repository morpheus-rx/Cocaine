/* COCAINE: real-time line charts on <canvas>, no libraries.
 *
 * One measure per chart (never two y-scales). 2px line, a faint area under it,
 * a recessive grid, an end marker with a surface ring, gaps where a sample is
 * missing (never interpolated), an optional labelled reference line (a budget or
 * a target), and a hover crosshair with a tooltip. Text uses the text tokens;
 * only the mark wears the accent. */

export interface ChartOptions {
  /** Accessible name, e.g. "Frames per second". */
  label: string
  unit: string
  decimals?: number
  /** Fixed scale; otherwise from 0 to a rounded maximum of the data. */
  min?: number
  max?: number
  reference?: { value: number; label: string } | null
  /** Seconds between samples, for the time axis. */
  stepSeconds?: number
}

interface Chart {
  canvas: HTMLCanvasElement
  tip: HTMLDivElement
  opts: ChartOptions
  values: (number | null)[]
  hover: number | null
  observer: ResizeObserver
}

const charts = new WeakMap<HTMLElement, Chart>()

function token(name: string, fallback: string): string {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return v || fallback
}

function niceMax(v: number): number {
  if (v <= 0) return 1
  const p = 10 ** Math.floor(Math.log10(v))
  for (const m of [1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10]) {
    if (m * p >= v) return m * p
  }
  return 10 * p
}

function fmt(v: number, decimals: number): string {
  return v.toFixed(decimals)
}

function geometry(chart: Chart) {
  const rect = chart.canvas.getBoundingClientRect()
  const w = Math.max(10, rect.width)
  const h = Math.max(10, rect.height)
  const left = 36
  const right = 10
  const top = 10
  const bottom = 18
  const { values, opts } = chart
  const finite = values.filter((v): v is number => v != null)
  const lo = opts.min ?? 0
  const dataMax = Math.max(lo + 1e-9, ...finite, opts.reference?.value ?? -Infinity)
  const hi = opts.max ?? niceMax(dataMax * 1.08)
  const capacity = Math.max(values.length, 120)
  const x = (i: number) => left + ((w - left - right) * (i + (capacity - values.length))) / Math.max(1, capacity - 1)
  const y = (v: number) => top + (h - top - bottom) * (1 - (Math.min(Math.max(v, lo), hi) - lo) / (hi - lo || 1))
  return { w, h, left, right, top, bottom, lo, hi, x, y, capacity }
}

function draw(chart: Chart): void {
  const { canvas, values, opts } = chart
  const dpr = window.devicePixelRatio || 1
  const g = geometry(chart)
  if (canvas.width !== Math.round(g.w * dpr) || canvas.height !== Math.round(g.h * dpr)) {
    canvas.width = Math.round(g.w * dpr)
    canvas.height = Math.round(g.h * dpr)
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx.clearRect(0, 0, g.w, g.h)

  const accent = token('--accent', '#e11d48')
  const grid = token('--border', '#26262c')
  const subtle = token('--fg-subtle', '#6b6b76')
  const muted = token('--fg-muted', '#a1a1aa')
  const surface = token('--bg-elevated', '#121215')
  const decimals = opts.decimals ?? 0

  // Grid: three recessive lines with their values.
  ctx.font = '10px Archivo, system-ui, sans-serif'
  ctx.textBaseline = 'middle'
  ctx.textAlign = 'right'
  ctx.lineWidth = 1
  for (let i = 0; i <= 2; i++) {
    const v = g.lo + ((g.hi - g.lo) * i) / 2
    const yy = Math.round(g.y(v)) + 0.5
    ctx.strokeStyle = grid
    ctx.globalAlpha = i === 0 ? 1 : 0.55
    ctx.beginPath()
    ctx.moveTo(g.left, yy)
    ctx.lineTo(g.w - g.right, yy)
    ctx.stroke()
    ctx.globalAlpha = 1
    ctx.fillStyle = subtle
    ctx.fillText(fmt(v, v % 1 === 0 ? 0 : 1), g.left - 6, yy)
  }
  // Time axis: the span shown, ending now.
  ctx.textBaseline = 'alphabetic'
  ctx.textAlign = 'left'
  const span = Math.round((g.capacity - 1) * (opts.stepSeconds ?? 1))
  ctx.fillText(`−${span >= 60 ? `${Math.round(span / 60)} min` : `${span} s`}`, g.left, g.h - 4)
  ctx.textAlign = 'right'
  ctx.fillText('now', g.w - g.right, g.h - 4)

  // Reference line, labelled where it starts.
  if (opts.reference && opts.reference.value >= g.lo && opts.reference.value <= g.hi) {
    const yy = Math.round(g.y(opts.reference.value)) + 0.5
    ctx.strokeStyle = muted
    ctx.setLineDash([4, 4])
    ctx.beginPath()
    ctx.moveTo(g.left, yy)
    ctx.lineTo(g.w - g.right, yy)
    ctx.stroke()
    ctx.setLineDash([])
    ctx.fillStyle = muted
    ctx.textAlign = 'left'
    ctx.textBaseline = 'bottom'
    ctx.fillText(opts.reference.label, g.left + 4, yy - 2)
  }

  // Runs of consecutive samples; a missing one breaks the line.
  const runs: [number, number][] = []
  let start = -1
  values.forEach((v, i) => {
    if (v != null && start < 0) start = i
    if ((v == null || i === values.length - 1) && start >= 0) {
      runs.push([start, v == null ? i - 1 : i])
      start = -1
    }
  })
  const base = g.y(g.lo)
  for (const [a, b] of runs) {
    const gradient = ctx.createLinearGradient(0, g.top, 0, base)
    gradient.addColorStop(0, accent + '33')
    gradient.addColorStop(1, accent + '00')
    ctx.beginPath()
    ctx.moveTo(g.x(a), base)
    for (let i = a; i <= b; i++) ctx.lineTo(g.x(i), g.y(values[i] as number))
    ctx.lineTo(g.x(b), base)
    ctx.closePath()
    ctx.fillStyle = gradient
    ctx.fill()
    ctx.beginPath()
    for (let i = a; i <= b; i++) {
      const px = g.x(i)
      const py = g.y(values[i] as number)
      if (i === a) ctx.moveTo(px, py)
      else ctx.lineTo(px, py)
    }
    ctx.strokeStyle = accent
    ctx.lineWidth = 2
    ctx.lineJoin = 'round'
    ctx.lineCap = 'round'
    ctx.stroke()
  }

  const marker = (i: number) => {
    const v = values[i]
    if (v == null) return
    ctx.beginPath()
    ctx.arc(g.x(i), g.y(v), 4, 0, Math.PI * 2)
    ctx.fillStyle = accent
    ctx.fill()
    ctx.lineWidth = 2
    ctx.strokeStyle = surface
    ctx.stroke()
  }
  if (values.length && values[values.length - 1] != null && chart.hover == null) marker(values.length - 1)

  // Hover: crosshair, marker, tooltip.
  const tip = chart.tip
  if (chart.hover != null && chart.hover >= 0 && chart.hover < values.length) {
    const i = chart.hover
    const xx = Math.round(g.x(i)) + 0.5
    ctx.strokeStyle = muted
    ctx.lineWidth = 1
    ctx.beginPath()
    ctx.moveTo(xx, g.top)
    ctx.lineTo(xx, base)
    ctx.stroke()
    marker(i)
    const v = values[i]
    const ago = Math.round((values.length - 1 - i) * (opts.stepSeconds ?? 1))
    tip.textContent = `${v == null ? 'no data' : `${fmt(v, decimals)} ${opts.unit}`} · ${ago === 0 ? 'now' : `${ago} s ago`}`
    tip.hidden = false
    const tipW = tip.offsetWidth
    tip.style.left = `${Math.min(Math.max(xx - tipW / 2, 0), g.w - tipW)}px`
    tip.style.top = `${Math.max(0, (v == null ? g.top : g.y(v)) - 34)}px`
  } else {
    tip.hidden = true
  }

  const last = values.length ? values[values.length - 1] : null
  canvas.setAttribute(
    'aria-label',
    `${opts.label}: ${last == null ? 'no data' : `${fmt(last, decimals)} ${opts.unit}`} now`,
  )
}

/** Charts still observed; those whose host left the page are released. */
const mounted = new Set<Chart & { host: HTMLElement }>()

function releaseDetached(): void {
  for (const chart of mounted) {
    if (chart.host.isConnected) continue
    chart.observer.disconnect()
    mounted.delete(chart)
  }
}

/** Mounts a chart in `host` (once) and draws `values`. */
export function renderChart(host: HTMLElement, values: (number | null)[], opts: ChartOptions): void {
  releaseDetached()
  let chart = charts.get(host)
  if (!chart) {
    host.classList.add('cx-chart')
    const canvas = document.createElement('canvas')
    canvas.setAttribute('role', 'img')
    const tip = document.createElement('div')
    tip.className = 'cx-chart-tip'
    tip.hidden = true
    host.append(canvas, tip)
    const created: Chart = {
      canvas,
      tip,
      opts,
      values,
      hover: null,
      observer: new ResizeObserver(() => draw(created)),
    }
    created.observer.observe(host)
    canvas.addEventListener('mousemove', event => {
      const g = geometry(created)
      const rect = canvas.getBoundingClientRect()
      const px = event.clientX - rect.left
      const offset = g.capacity - created.values.length
      const i = Math.round(((px - g.left) / Math.max(1, g.w - g.left - g.right)) * (g.capacity - 1)) - offset
      created.hover = i >= 0 && i < created.values.length ? i : null
      draw(created)
    })
    canvas.addEventListener('mouseleave', () => {
      created.hover = null
      draw(created)
    })
    charts.set(host, created)
    mounted.add({ ...created, host })
    chart = created
  }
  chart.opts = opts
  chart.values = values
  draw(chart)
}
