// fe/src/GatewayCounts134b.test.tsx
// Brief 134 (fe/briefs/134-traffic-window.md) section 7, slice LT6b: the
// engine's own token counts on a row of the live traffic window. "134 LT134.n"
// is the brief's criterion n. Geometry (LT134.25's one line) is the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { cleanup, fireEvent } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { en, startAt } from './test/bff.ts'
import { declOf, rulesOf } from './test/css.ts'
import {
  all,
  block,
  frame,
  main,
  openTraffic,
  RESPONSES,
  row,
  S,
  settle,
  speeds,
  text,
  type Obj,
} from './test/traffic.tsx'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  startAt('')
})

const chatRow = () =>
  block('/chat/completions').querySelector<HTMLElement>('li.gateway-leaf')!
const speed = () => chatRow().querySelector<HTMLElement>('.gateway-leaf-speed')!
/** The items of the speed's line, each one wrapping whole (LT134.25). */
const items = () => Array.from(speed().children).map(text)
const n = (v: number) => v.toLocaleString()

const readingOf = (a: number, b: number) =>
  en('gateway-traffic-count-reading-of', n(a), n(b))
const readingShort = (a: number, b: number) =>
  en('gateway-traffic-count-reading-of-short', n(a), n(b))
const readSoFar = (a: number) => en('gateway-traffic-count-reading', n(a))
const written = (a: number) => en('gateway-traffic-count-answering', n(a))
const alone = (rate: string) => en('gateway-traffic-speed-alone', rate)
const readingSpeed = (rate: string) => en('gateway-traffic-speed-reading', rate)
const answeringSpeed = (rate: string) =>
  en('gateway-traffic-speed-answering', rate)

const BOTH = { reading: 1, answering: 1 }

async function show(phases: Obj, engine: Obj) {
  const page = await openTraffic()
  await page.send(frame([row(phases)], [speeds(engine)]))
  return page
}

// ── LT134.23: what the row says ─────────────────────────────────────────

test.each<[string, Obj, Obj, () => string[]]>([
  [
    'reading, read and total: the count of the total, then the speed with no verb',
    { reading: 1 },
    { promptRead: 12400, promptTotal: 43000, readingRate: 1240 },
    () => [readingOf(12400, 43000), alone(n(1240))],
  ],
  [
    'reading, read alone: the count so far, then the speed',
    { reading: 1 },
    { promptRead: 12400, readingRate: 1240 },
    () => [readSoFar(12400), alone(n(1240))],
  ],
  [
    'answering, written: the count, then the speed with no verb',
    { answering: 1 },
    { written: 1204, answeringRate: 41.8 },
    () => [written(1204), alone('41.8')],
  ],
  [
    'reading and answering, read and total: the count with no reading speed, then the answering speed',
    BOTH,
    {
      promptRead: 163840,
      promptTotal: 163840,
      written: 9,
      readingRate: 1240,
      answeringRate: 41.8,
    },
    () => [readingShort(163840, 163840), answeringSpeed('41.8')],
  ],
  [
    'working (both phases), read and total and no answering speed: the count alone',
    { working: 1 },
    { promptRead: 5, promptTotal: 90, readingRate: 1240 },
    () => [readingShort(5, 90)],
  ],
  [
    'reading and answering, read with no total: the two speeds, no count',
    BOTH,
    { promptRead: 12400, written: 9, readingRate: 1240, answeringRate: 41.8 },
    () => [readingSpeed(n(1240)), answeringSpeed('41.8')],
  ],
  [
    'no count: the speed with its verb, as before',
    { answering: 1 },
    { promptRead: null, promptTotal: null, written: null, answeringRate: 41.8 },
    () => [answeringSpeed('41.8')],
  ],
  [
    'a count before there is a speed, in place of the last answer',
    { reading: 1 },
    { promptRead: 12400, lastReadingRate: 812, lastAnsweringRate: 44 },
    () => [readSoFar(12400)],
  ],
  [
    'read 0 with a total is shown',
    { reading: 1 },
    { promptRead: 0, promptTotal: 43000 },
    () => [readingOf(0, 43000)],
  ],
  [
    'read above the total: the count with no total',
    { reading: 1 },
    { promptRead: 50000, promptTotal: 43000 },
    () => [readSoFar(50000)],
  ],
])('134 LT134.23: %s', async (_, phases, engine, want) => {
  await show(phases, engine)
  expect(items()).toEqual(want())
})

test.each<[string, Obj, Obj]>([
  ['read 0 with no total', { reading: 1 }, { promptRead: 0 }],
  ['written 0', { answering: 1 }, { written: 0 }],
  ['a written count on a reading row', { reading: 1 }, { written: 1204 }],
  [
    'a read count on an answering row',
    { answering: 1 },
    { promptRead: 12400, promptTotal: 43000 },
  ],
  ['a total with nothing read', { reading: 1 }, { promptTotal: 43000 }],
])(
  '134 LT134.23: %s is not shown: the row says its last answer',
  async (_, phases, engine) => {
    await show(phases, { ...engine, lastReadingRate: 812 })
    expect(text(speed())).toBe(en('gateway-traffic-speed-last-read', n(812)))
  },
)

test('134 LT134.23: the count is on the row of its engine, instance and model, under each path, no other row’s', async () => {
  const page = await openTraffic()
  await page.send(
    frame(
      [row({ answering: 1 }), row({ path: RESPONSES, answering: 1 })],
      [speeds({ written: 7 }), speeds({ model: 'other', id: S, written: 999 })],
    ),
  )
  for (const heading of ['/chat/completions', '/responses'])
    expect(text(block(heading).querySelector('.gateway-leaf-speed'))).toBe(
      written(7),
    )
  expect(text(main())).not.toContain('999')
})

// ── LT134.21, .22: the data ─────────────────────────────────────────────

test.each<[string, unknown]>([
  ['missing', undefined],
  ['null', null],
  ['a fraction', 12.5],
  ['negative', -4],
  ['a text', '1204'],
  ['an object', { n: 1 }],
])(
  '134 LT134.21: a written count that is %s is not known: nothing of it is shown',
  async (_, value) => {
    const page = await openTraffic()
    await page.send(frame([row({ answering: 1 })], [speeds({ written: 7 })]))
    expect(items(), 'the control: a whole number is shown').toEqual([
      written(7),
    ])
    await page.send(
      frame(
        [row({ answering: 1 })],
        [speeds({ written: value, answeringRate: 41.8 })],
      ),
    )
    expect(items()).toEqual([answeringSpeed('41.8')])
  },
)

test.each<[string, unknown]>([
  ['a fraction', 43000.5],
  ['negative', -1],
  ['a text', '43000'],
])(
  '134 LT134.21: a total that is %s is not known: the read count alone',
  async (_, total) => {
    await show({ reading: 1 }, { promptRead: 12400, promptTotal: total })
    expect(items()).toEqual([readSoFar(12400)])
  },
)

test('134 LT134.22: the gateway judges "exactly one": two answering with a written count show it, one with null shows none', async () => {
  const page = await openTraffic()
  await page.send(frame([row({ answering: 2 })], [speeds({ written: 33 })]))
  expect(items()).toEqual([written(33)])
  await page.send(
    frame(
      [row({ answering: 1 })],
      [speeds({ written: null, answeringRate: 41.8 })],
    ),
  )
  expect(items()).toEqual([answeringSpeed('41.8')])
})

test('134 LT134.24: a count goes with its request and with the frame: none is kept as a last answer’s, none with Live updates Off', async () => {
  const page = await openTraffic()
  await page.send(frame([row({ answering: 1 })], [speeds({ written: 1204 })]))
  expect(text(speed())).toBe(written(1204))
  await page.send(frame([row()], [speeds({ lastAnsweringRate: 44 })]))
  expect(text(speed())).toBe(en('gateway-traffic-speed-last-answered', '44.0'))
  await page.send(frame([row({ answering: 1 })], [speeds({ written: 1204 })]))
  fireEvent.click(main().querySelector('#gateway-routes-live')!)
  await settle()
  expect(all('.gateway-leaf-speed').map(text).join('')).toBe('')
})

// ── LT134.25, .26: the line and its words ───────────────────────────────

test('134 LT134.25: the number stands in a strong with tabular figures, grouped in the browser’s locale; nothing is announced', async () => {
  await show(
    { reading: 1 },
    { promptRead: 12400, promptTotal: 163840, readingRate: 1240 },
  )
  expect(all('strong', speed()).map(text)).toEqual(
    expect.arrayContaining([n(12400), n(1240)]),
  )
  const css = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  )
  const tabular = (el: Element) =>
    css.some(
      (r) =>
        !r.inAt &&
        declOf(r.body, 'font-variant-numeric') === 'tabular-nums' &&
        el.matches(r.selector),
    )
  for (const one of all('strong', speed())) expect(tabular(one)).toBe(true)
  expect(speed().closest('[role="status"], [aria-live]')).toBeNull()
})

test('134 LT134.26 strings: the count keys and the speed note with the brief’s words', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  for (const key of [
    'gateway-traffic-count-reading-of',
    'gateway-traffic-count-reading-of-short',
    'gateway-traffic-count-reading',
    'gateway-traffic-count-answering',
    'gateway-traffic-speed-alone',
    'gateway-traffic-note-speed',
  ])
    expect(file[key], key).toBe(en(key))
})

// ── Design review: the sheet ────────────────────────────────────────────

const sheet = () =>
  rulesOf(readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'))

/** The last declaration of `prop` under exactly this selector. */
const declared = (selector: string, prop: string) =>
  sheet()
    .filter((r) =>
      r.selector
        .split(',')
        .some((s) => s.replace(/\s+/g, ' ').trim() === selector),
    )
    .map((r) => declOf(r.body, prop))
    .filter((v) => v !== undefined)
    .at(-1)

test('134 LT134.25 (design review): a count never moves the row: no :has() margin beside the who and no left reach of the speed’s line', () => {
  const rules = sheet()
  expect(
    rules
      .map((r) => r.selector.replace(/\s+/g, ' '))
      .filter((s) => /:has\([^)]*gateway-leaf-speed[^)]*nth-child/.test(s)),
  ).toEqual([])
  for (const r of rules.filter((r) => /gateway-leaf-speed/.test(r.selector)))
    for (const prop of ['justify-self', 'max-width', 'margin-left'])
      expect(declOf(r.body, prop), `${r.selector} ${prop}`).toBeUndefined()
})

test.each<[string, string, string]>([
  ['.traffic-bar', 'padding-block', '6px'],
  ['.traffic-content > p a', 'display', 'inline-flex'],
  ['.traffic-content > p a', 'align-items', 'center'],
  ['.traffic-content > p a', 'gap', 'var(--space-1)'],
  ['.traffic-content > p a', 'vertical-align', 'bottom'],
  ['.gateway-path button:focus-visible', 'outline-offset', '1px'],
])('design review: %s has %s: %s', (selector, prop, value) => {
  expect(declared(selector, prop)).toBe(value)
})
