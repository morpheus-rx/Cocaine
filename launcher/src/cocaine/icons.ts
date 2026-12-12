/* COCAINE: icons for the pages the redesign adds, drawn to match controls.ts
 * (16px grid, 1.4px stroke, currentColor). */
import { icons } from '../controls'

const s = (body: string) =>
  `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`

export const cx = {
  play: icons.play,
  stop: icons.stop,
  refresh: icons.refresh,
  dashboard: s('<rect x="2.2" y="2.2" width="5" height="6" rx="1"/><rect x="8.8" y="2.2" width="5" height="3.6" rx="1"/><rect x="2.2" y="10" width="5" height="3.8" rx="1"/><rect x="8.8" y="7.4" width="5" height="6.4" rx="1"/>'),
  performance: s('<path d="M2.5 12.5a5.5 5.5 0 1 1 11 0"/><path d="m8 12.5 2.6-3.8"/><path d="M4.2 8.6h.01M8 5.6h.01M11.8 8.6h.01"/>'),
  graphics: s('<rect x="2" y="3" width="12" height="8.4" rx="1.4"/><path d="M5.6 13.6h4.8"/><path d="m4.6 9.2 2.2-2.6 1.8 1.8 1.4-1.6 1.6 2.4"/>'),
  hardware: s('<rect x="4.2" y="4.2" width="7.6" height="7.6" rx="1.2"/><rect x="6.4" y="6.4" width="3.2" height="3.2" rx=".4"/><path d="M6 2v2.2M10 2v2.2M6 11.8V14M10 11.8V14M2 6h2.2M2 10h2.2M11.8 6H14M11.8 10H14"/>'),
  stability: icons.shieldCheck,
  updates: s('<path d="M8 2.5v6.8M5.2 6.6 8 9.4l2.8-2.8"/><path d="M2.6 10.4v1.6a1.4 1.4 0 0 0 1.4 1.4h8a1.4 1.4 0 0 0 1.4-1.4v-1.6"/>'),
  logs: icons.console,
  settings: icons.settings,
  record: `<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="4.2" fill="currentColor"/></svg>`,
  trash: s('<path d="M3 4.4h10M6.4 4.4V3a.8.8 0 0 1 .8-.8h1.6a.8.8 0 0 1 .8.8v1.4"/><path d="M4.4 4.4l.6 8.4a1.2 1.2 0 0 0 1.2 1.1h3.6a1.2 1.2 0 0 0 1.2-1.1l.6-8.4"/>'),
  mark: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2" y="2" width="20" height="20" rx="5" fill="var(--accent)"/><path d="M15.6 8.2a5 5 0 1 0 0 7.6" fill="none" stroke="var(--accent-fg)" stroke-width="2.4" stroke-linecap="round"/></svg>`,
}
