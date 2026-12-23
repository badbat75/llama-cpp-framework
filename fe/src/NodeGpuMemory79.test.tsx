// LM6 (fe/briefs/79-node-gpu-memory.md): the node page's live memory rows move
// into each GPU's block as a "Memory" row (NM.1 to NM.5, NM.9), every other
// memory row reads "used of total" (NM.6), the probe's two read-failed
// sentences become one keyed sentence (NM.7), the new keys exist (NM.8), and
// the copy writes the block's Memory row before the Vendor (NM.11). NM.10's
// geometry is the UX check's (NM.12); jsdom pins the class hook only.
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  en,
  fakeBff,
  GPUS,
  METRICS,
  NODE,
  navigate,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { labelOf, textOf, tilesUnder } from './test/metrics.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  startAt('')
})

const R9700 = 'AMD Radeon AI PRO R9700'
const IGPU = 'AMD Radeon Graphics'
const PCI = ['0000:03:00.0', '0000:07:00.0', '0000:80:00.0']
const PROBED_AT = '2026-11-20T09:14:03Z'

/** The host: the three cards of the metrics fixture, by PCI address. */
const HOST = {
  ...NODE,
  gpus: [
    { ...GPUS[0]!, pci: PCI[0]!, name: R9700 },
    { ...GPUS[0]!, pci: PCI[1]!, name: R9700 },
    { ...GPUS[0]!, pci: PCI[2]!, name: IGPU },
  ],
}

const PROBE = {
  probedAt: PROBED_AT,
  devices: [
    {
      id: 'ROCm0',
      name: R9700,
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 32420,
    },
    {
      id: 'ROCm1',
      name: R9700,
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 30100,
    },
  ],
}

/** A sample: the live fixture with `over` laid on it. */
function sample(over: Record<string, unknown> = {}): Record<string, unknown> {
  return { ...METRICS, ...over }
}

/** Cards of a sample, none with a reading: probe mode (MT.7). */
const NO_READING = PCI.map((pci) => ({ pci, reason: 'memory-no-source' }))

/** One answer per read, in turn; the last one again after. */
function seq(...answers: Array<Record<string, unknown> | (() => unknown)>) {
  let i = 0
  return () => {
    const a = answers[Math.min(i, answers.length - 1)]!
    i += 1
    const v = typeof a === 'function' ? a() : a
    return v instanceof Response || v instanceof Promise ? v : reply(200, v)
  }
}

/** The clock the page's timers and Date run on (NodeUsage70's pattern). */
function exactClock() {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
}

/** Lets the pending answers settle on the real queue. */
async function settle(times = 1) {
  for (let i = 0; i < times; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}

/** Advances the fake clock by `ms`, settling as it goes. */
async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(500, left))
    })
    await settle()
  }
}

async function open(options: BffOptions = {}) {
  const bff = fakeBff({ node: HOST, devices: PROBE, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  exactClock()
  navigate('#/node')
  await settle(10)
  const main = screen.getByRole('main')
  return { bff, main }
}

/** The time as the page shows it: local time to the minute. */
function shown(iso: string): string {
  return new Date(iso).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

/** The GPU blocks: the `dl.assets` under the GPUs h2, up to the next h2. */
function blocks(main: HTMLElement): HTMLDListElement[] {
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-gpus'),
  })
  const out: HTMLDListElement[] = []
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    if (el.matches('dl.assets')) out.push(el as HTMLDListElement)
  }
  return out
}

/** The Memory row of a block: the `dd` after the `node-gpu-memory-label` term,
 * or undefined when the block holds no Memory row. */
function memoryDD(dl: HTMLDListElement): HTMLElement | undefined {
  const dt = [...dl.querySelectorAll('dt')].find(
    (d) => (d.textContent ?? '').trim() === en('node-gpu-memory-label'),
  )
  return dt?.nextElementSibling as HTMLElement | undefined
}

/** The rows of the Usage section, up to the next h2 (70's rowsOf pattern: a
 * row nested in a wrapper counts too). */
function usageRows(main: HTMLElement): HTMLElement[] {
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  const section: HTMLElement[] = []
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    section.push(el as HTMLElement)
  }
  return section.flatMap((el) =>
    el.matches('div.memory-row, div.metric')
      ? [el]
      : [...el.querySelectorAll<HTMLElement>('div.memory-row, div.metric')],
  )
}

const meterOf = (row: HTMLElement) =>
  row.querySelector<HTMLElement>('[role="meter"]')

/** The cards' Memory tiles, in page order (130 NC130.16). */
const memoryTiles = () =>
  [
    ...screen.getByRole('main').querySelectorAll<HTMLElement>('div.metric'),
  ].filter((t) => labelOf(t) === en('node-gpu-memory-label'))

// ── NM.3: a card with a reason, in its block (the failure paths first) ───────

test('NM.3: a card whose driver reports no memory: its block opens with the Memory term and one muted dd holding the no-source sentence, and no meter', async () => {
  const { main } = await open({
    metrics: sample({
      gpus: [
        { pci: PCI[0], totalMib: 32624, usedMib: 2210, reason: null },
        { pci: PCI[1], reason: 'memory-no-source' },
        { pci: PCI[2], totalMib: 2048, usedMib: 391, reason: null },
      ],
    }),
  })
  const dd = memoryDD(blocks(main)[1]!)
  expect(dd, 'the no-source card holds a Memory row').toBeTruthy()
  expect(dd!.classList.contains('muted'), 'muted').toBe(true)
  expect(dd!.textContent).toBe(en('node-gpu-memory-no-source'))
  expect(dd!.querySelector('[role="meter"]'), 'no meter').toBeNull()
})

test('NM.3 (130 NC130.19): any other or a missing memory reason reads the read-failed sentence on the Memory tile, with no used figure', async () => {
  await open({
    metrics: sample({
      gpus: [
        { pci: PCI[0], totalMib: 32624, usedMib: 2210, reason: null },
        { pci: PCI[1], reason: 'memory-whatever' },
        { pci: PCI[2] },
      ],
    }),
  })
  expect(memoryTiles().map(textOf)).toEqual([
    en('node-memory-used', '2210', '32624'),
    en('node-gpu-memory-read-failed'),
    en('node-gpu-memory-read-failed'),
  ])
})

// ── NM.7: one sentence for a failed live read ────────────────────────────────

test('NM.7: a failed live read with a probe moment: one sentence saying both, with the moment, before the rows, and neither old sentence', async () => {
  const { main } = await open({
    metrics: sample({
      gpus: PCI.map((pci) => ({ pci, reason: 'memory-read-failed' })),
    }),
  })
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  const section: HTMLElement[] = []
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    section.push(el as HTMLElement)
  }
  const probedWords = en('node-gpu-memory-probed').split('{0}')[0]!
  const sentence = section.find((el) =>
    (el.textContent ?? '').startsWith(
      en('node-gpu-memory-probed-read-failed').split('{0}')[0]!,
    ),
  )
  expect(sentence, 'the one sentence').toBeTruthy()
  expect(sentence!.tagName, 'a paragraph').toBe('P')
  expect(sentence!.textContent).toBe(
    en('node-gpu-memory-probed-read-failed', shown(PROBED_AT)),
  )
  expect(
    sentence!.querySelector('time')?.getAttribute('datetime'),
    'the moment as sent',
  ).toBe(PROBED_AT)
  expect(
    section
      .flatMap((el) => [...el.querySelectorAll('time')])
      .filter((t) => t.getAttribute('datetime') === PROBED_AT),
    'one time element holds the moment',
  ).toHaveLength(1)
  const texts = section.map((el) => el.textContent ?? '')
  expect(texts, 'the two old sentences are gone').not.toContain(
    en('node-gpu-memory-live-failed'),
  )
  expect(
    texts.some((t) => t.startsWith(probedWords)),
    'and no probe line beside it',
  ).toBe(false)
  const row = usageRows(main).find((r) => labelOf(r).startsWith('ROCm0'))
  expect(
    sentence!.compareDocumentPosition(row!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the sentence stands before the rows',
  ).toBeTruthy()
})

test('NM.7: with no probe moment (null or unparseable) the live-failed sentence stands alone', async () => {
  for (const probedAt of [null, 'soon']) {
    const { main } = await open({
      metrics: sample({
        gpus: PCI.map((pci) => ({ pci, reason: 'memory-read-failed' })),
      }),
      devices: { ...PROBE, probedAt },
    })
    const h2 = within(main).getByRole('heading', {
      level: 2,
      name: en('node-usage-title'),
    })
    const texts: string[] = []
    for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
      if (el.tagName === 'H2') break
      texts.push(el.textContent ?? '')
    }
    expect(texts, `the live-failed sentence for ${String(probedAt)}`).toContain(
      en('node-gpu-memory-live-failed'),
    )
    expect(
      texts.some((t) =>
        t.startsWith(en('node-gpu-memory-probed-read-failed').split('{0}')[0]!),
      ),
      `no combined sentence for ${String(probedAt)}`,
    ).toBe(false)
    cleanup()
    vi.useRealTimers()
    startAt('#/')
  }
})

test('NM.7: with no card failed, the plain probe sentence stands as today', async () => {
  const { main } = await open({ metrics: sample({ gpus: NO_READING }) })
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  const all: string[] = []
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    all.push(el.textContent ?? '')
  }
  const probedWords = en('node-gpu-memory-probed').split('{0}')[0]!
  expect(
    all.some((t) => t.startsWith(probedWords)),
    'the probe sentence',
  ).toBe(true)
  expect(all, 'no combined sentence').not.toContain(
    en('node-gpu-memory-probed-read-failed', shown(PROBED_AT)),
  )
  expect(all, 'no live-failed sentence').not.toContain(
    en('node-gpu-memory-live-failed'),
  )
})

// ── NM.5: not live ───────────────────────────────────────────────────────────

test('NM.5: in probe mode no block holds a Memory row and the probe rows stay in Usage', async () => {
  const { main } = await open({ metrics: sample({ gpus: NO_READING }) })
  for (const dl of blocks(main))
    expect(memoryDD(dl), 'no Memory row in a block').toBeUndefined()
  expect(
    usageRows(main).map(labelOf),
    'the probe rows stay in Usage after the CPU and RAM rows',
  ).toEqual([
    en('node-usage-cpu'),
    en('node-usage-ram'),
    `ROCm0: ${R9700}`,
    `ROCm1: ${R9700}`,
  ])
})

test('NM.5: a poll that turns the section live adds the Memory rows and drops the probe rows; nothing is announced', async () => {
  const { main } = await open({
    metrics: seq(sample({ gpus: NO_READING }), sample()),
  })
  const regionsOf = () => [
    ...main.querySelectorAll<HTMLElement>('[role="status"],[role="alert"]'),
  ]
  const before = regionsOf()
  expect(
    before.map((s) => s.textContent),
    'the regions before the poll announce nothing',
  ).toEqual(expect.not.arrayContaining([expect.stringMatching(/\S/)]))
  await step(5000)
  expect(regionsOf(), 'a poll adds no live region').toHaveLength(before.length)
  expect(
    regionsOf().map((s) => s.textContent),
    'and announces nothing',
  ).toEqual(expect.not.arrayContaining([expect.stringMatching(/\S/)]))
  expect(memoryTiles(), 'the Memory tiles are there').toHaveLength(3)
  expect(
    usageRows(main).map(labelOf),
    'the probe rows are gone, the CPU and RAM rows stay',
  ).toEqual([en('node-usage-cpu'), en('node-usage-ram')])
})

test('NM.5: a poll that turns the section back to the probe removes the Memory tiles', async () => {
  const { main } = await open({
    metrics: seq(sample(), sample({ gpus: NO_READING })),
  })
  expect(memoryTiles(), 'live at arrival').toHaveLength(3)
  await step(5000)
  expect(memoryTiles(), 'the Memory tiles are gone').toEqual([])
  expect(usageRows(main).map(labelOf)).toEqual([
    en('node-usage-cpu'),
    en('node-usage-ram'),
    `ROCm0: ${R9700}`,
    `ROCm1: ${R9700}`,
  ])
})

test('NM.5: a failed poll keeps the last Memory figures', async () => {
  await open({
    metrics: seq(sample(), () => reply(500, { key: 'client-other', args: [] })),
  })
  const figure = () => textOf(memoryTiles()[0]!)
  expect(figure(), 'the last reading at arrival').toBe(
    en('node-memory-used', '2210', '32624'),
  )
  await step(5000)
  expect(figure(), 'the failed poll keeps it').toBe(
    en('node-memory-used', '2210', '32624'),
  )
})

test('NM.4 (130 NC130.16): a node row with no card in the sample gets no tile', async () => {
  await open({
    metrics: sample({
      gpus: [{ pci: PCI[1], totalMib: 32624, usedMib: 30100, reason: null }],
    }),
  })
  const under = (heading: string) =>
    tilesUnder(screen.getByRole('main'), heading).length
  expect([
    under(en('node-gpu-title', '1', R9700)),
    under(en('node-gpu-title', '2', R9700)),
    under(en('node-gpu-title', '3', IGPU)),
  ]).toEqual([0, 2, 0])
})

// ── NM.6: used of total on every memory bar ──────────────────────────────────

test('NM.6: the probe rows read used of total, the used the total minus the free clamped, with the same text as the value text', async () => {
  const { main } = await open({ metrics: sample({ gpus: NO_READING }) })
  const rows = usageRows(main).filter((r) => labelOf(r).startsWith('ROCm'))
  expect(rows).toHaveLength(2)
  // ROCm0: 32420 free of 32624 reads 204 used.
  expect(textOf(rows[0]!)).toBe('204 MiB used of 32624 MiB')
  expect(meterOf(rows[0]!)!.getAttribute('aria-valuetext')).toBe(
    '204 MiB used of 32624 MiB',
  )
  // ROCm1: 30100 free of 32624 reads 2524 used.
  expect(textOf(rows[1]!)).toBe('2524 MiB used of 32624 MiB')
  expect(meterOf(rows[1]!)!.getAttribute('aria-valuetext')).toBe(
    '2524 MiB used of 32624 MiB',
  )
})

// ── NM.1: the order ──────────────────────────────────────────────────────────

// ── NM.9: keyboard and screen reader ─────────────────────────────────────────

// ── NM.11: the copy ──────────────────────────────────────────────────────────

// ── NM.8: the strings ────────────────────────────────────────────────────────

test('NM.8: en_US.json holds the three keys of brief 79 with that English and no em-dash, and node-gpu-memory is gone from it and from every source file', () => {
  const table = strings as Record<string, string>
  const brief: Record<string, string> = {
    'node-memory-used': '{0} MiB used of {1} MiB',
    'node-gpu-memory-label': 'Memory',
    'node-gpu-memory-probed-read-failed':
      "The cards' memory could not be read live, so these are the engine's probe figures from {0}.",
  }
  for (const [key, text] of Object.entries(brief)) {
    expect(table[key], `en_US.json holds ${key}`).toBe(text)
    expect(table[key] ?? '', `no em-dash in ${key}`).not.toContain('\u2014')
  }
  expect(
    table['node-gpu-memory'],
    'the retired key is gone from en_US.json',
  ).toBeUndefined()
  const dir = join(import.meta.dirname, '.')
  for (const f of readdirSync(dir, { recursive: true, encoding: 'utf8' })) {
    if (!/\.tsx?$/.test(f) || /\.test\.tsx?$/.test(f)) continue
    const text = readFileSync(join(dir, f), 'utf8')
    expect(
      text.includes("'node-gpu-memory'"),
      `${f}: the retired key is gone from the sources`,
    ).toBe(false)
  }
})
