// The live speeds of brief 138 (`GET /api/gateway/speeds?range=5m`, section 5)
// and what a test reads in the Speeds section of the node and instance pages.
// Test code only.
import { act, within } from '@testing-library/react'
import { expect } from 'vitest'
import { en, reply } from './bff.ts'
import { all, main, text, type Obj } from './traffic.tsx'

export const C1 = 'aaaaaaa1'
export const C2 = 'aaaaaaa2'
export const C3 = 'aaaaaaa3'
export const I1 = '0f902a3d'
export const I2 = '5b1e09aa'
export const SWIFT = 'Swift'

/** A row of GET /api/instances. */
export const instance = (id: string, over: Obj = {}): Obj => ({
  id,
  label: 'Left',
  engine: 'strata',
  serverProfile: 'p',
  state: 'active',
  port: 23622,
  tags: [],
  instanceTags: [],
  boot: false,
  removable: false,
  instanceProfile: null,
  hostname: null,
  converged: true,
  reason: null,
  pendingRestart: false,
  bind: 'all',
  dynamicPort: false,
  urls: [],
  ...over,
})

/** A line of 60 places: `set` maps a place to its rate. */
export const line = (set: Record<number, number> = {}) =>
  Array.from({ length: 60 }, (_, i) =>
    i in set ? { t: 1000 + i * 5, rate: set[i]!, context: null } : null,
  )
/** One configuration, silent and running on I1 unless said. */
export const speeds = (over: Obj = {}): Obj => ({
  config: C1,
  name: SWIFT,
  engine: 'strata',
  instances: [I1],
  current: [I1],
  use: 'text',
  untimed: 0,
  average: null,
  marks: [],
  prefill: line(),
  generation: line(),
  ...over,
})
export const answer = (
  configurations: Obj[] = [],
  // null: a bff from before the field.
  unread: string[] | null = [],
) =>
  reply(200, {
    range: '5m',
    step: 5,
    start: 1000,
    configurations,
    ...(unread === null ? {} : { unread }),
  })

export const refusal = (status: number, key: string) => () =>
  reply(status, { key, args: [] })

export const section = () => {
  const h2 = all('h2').find((h) => text(h) === en('speeds-title'))
  expect(h2, 'the Speeds h2').toBeDefined()
  const found = h2!.closest('section')
  expect(found, 'the Speeds section').not.toBeNull()
  return found!
}
export const hasSection = () =>
  all('h2').some((h) => text(h) === en('speeds-title'))
export const rows = () => all('li.speed', section())
/** The words an eye sees: no visually hidden, no drawing. */
export function visible(el: Element) {
  const copy = el.cloneNode(true) as Element
  copy
    .querySelectorAll('.visually-hidden, [aria-hidden="true"], svg')
    .forEach((n) => n.remove())
  return text(copy)
}
export const names = () =>
  rows().map((r) => visible(r.querySelector('p.speed-name')!))
export const row = (name = SWIFT) => {
  const found = rows().find(
    (r) => visible(r.querySelector('p.speed-name')!) === name,
  )
  expect(found, `the row of ${name}`).toBeDefined()
  return found!
}
export const tiles = (li = row()) => all('.speed-charts > .speed-tile', li)
export const tile = (kind: 'prefill' | 'generation', li = row()) =>
  tiles(li)[kind === 'prefill' ? 0 : 1]!
export const svg = (t: Element) =>
  t.querySelector<SVGElement>('svg.metric-plot')!
export const paths = (t: Element) =>
  Array.from(svg(t).querySelectorAll('path.node-history-avg'))
/** A tile's figure: its words less its label. */
export const figure = (kind: 'prefill' | 'generation', li = row()) =>
  visible(tile(kind, li))
    .replace(en(`speeds-${kind}`), '')
    .trim()
export const scale = (t: Element) =>
  Array.from(t.querySelectorAll('[aria-hidden="true"]'))
    .filter((e) => e.tagName.toLowerCase() !== 'svg')
    .map(text)
    .join('')
/** The section's note: its first muted paragraph. */
export const note = () => text(section().querySelector(':scope > p.muted'))
export const historyLinks = () =>
  Array.from(main().querySelectorAll<HTMLAnchorElement>('a[href="#/speeds"]'))
export const liveSwitch = () =>
  within(main()).getByRole('switch', {
    name: en('node-usage-live'),
  }) as HTMLInputElement

export function show(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}
