// LM6 (fe/briefs/79-node-gpu-memory.md): the node page's live memory rows move
// into each GPU's block as a "Memory" row (NM.1 to NM.5, NM.9), every other
// memory row reads "used of total" (NM.6), the probe's two read-failed
// sentences become one keyed sentence (NM.7), the new keys exist (NM.8), and
// the copy writes the block's Memory row before the Vendor (NM.11). NM.10's
// geometry is the UX check's (NM.12); jsdom pins the class hook only.
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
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
    el.matches('div.memory-row')
      ? [el]
      : [...el.querySelectorAll<HTMLElement>('div.memory-row')],
  )
}

const labelOf = (row: HTMLElement) => row.querySelector('p')?.textContent ?? ''
const textOf = (row: HTMLElement) =>
  row.querySelectorAll('p')[1]?.textContent ?? ''
const meterOf = (row: HTMLElement) =>
  row.querySelector<HTMLElement>('[role="meter"]')

/** A meter's accessible name, resolved the way NodeLive52 resolves it: the
 * aria-labelledby chain through the document. */
function nameOf(el: HTMLElement): string {
  const labelled = el.getAttribute('aria-labelledby')
  if (labelled)
    return labelled
      .split(/\s+/)
      .map((id) => document.getElementById(id)?.textContent ?? '')
      .join(' ')
      .replace(/\s+/g, ' ')
      .trim()
  return (el.getAttribute('aria-label') ?? '').trim()
}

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

test('NM.3: any other or a missing reason reads the read-failed sentence in the block, no meter and no used figure', async () => {
  const { main } = await open({
    metrics: sample({
      gpus: [
        { pci: PCI[0], totalMib: 32624, usedMib: 2210, reason: null },
        { pci: PCI[1], reason: 'memory-whatever' },
        { pci: PCI[2] },
      ],
    }),
  })
  for (const i of [1, 2]) {
    const dd = memoryDD(blocks(main)[i]!)
    expect(dd, `card ${i + 1}: a Memory row`).toBeTruthy()
    expect(dd!.classList.contains('muted'), `card ${i + 1}: muted`).toBe(true)
    expect(dd!.textContent, `card ${i + 1}: the failed sentence`).toBe(
      en('node-gpu-memory-read-failed'),
    )
    expect(
      dd!.querySelector('[role="meter"]'),
      `card ${i + 1}: no meter`,
    ).toBeNull()
  }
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
  expect(
    blocks(main).filter((dl) => memoryDD(dl) !== undefined),
    'the Memory rows are in the blocks',
  ).toHaveLength(3)
  expect(
    usageRows(main).map(labelOf),
    'the probe rows are gone, the CPU and RAM rows stay',
  ).toEqual([en('node-usage-cpu'), en('node-usage-ram')])
})

test('NM.5: a poll that turns the section back to the probe removes the Memory rows', async () => {
  const { main } = await open({
    metrics: seq(sample(), sample({ gpus: NO_READING })),
  })
  expect(
    blocks(main).filter((dl) => memoryDD(dl) !== undefined),
    'live at arrival',
  ).toHaveLength(3)
  await step(5000)
  for (const dl of blocks(main))
    expect(memoryDD(dl), 'the Memory rows are gone').toBeUndefined()
  expect(usageRows(main).map(labelOf)).toEqual([
    en('node-usage-cpu'),
    en('node-usage-ram'),
    `ROCm0: ${R9700}`,
    `ROCm1: ${R9700}`,
  ])
})

test('NM.5: a failed poll keeps the last Memory rows', async () => {
  const { main } = await open({
    metrics: seq(sample(), () => reply(500, { key: 'client-other', args: [] })),
  })
  const first = memoryDD(blocks(main)[0]!)
  expect(first, 'the last reading at arrival').toBeTruthy()
  expect(first!.textContent).toContain('2210 MiB used of 32624 MiB')
  await step(5000)
  expect(
    memoryDD(blocks(main)[0]!)?.textContent,
    'the failed poll keeps it',
  ).toContain('2210 MiB used of 32624 MiB')
})

// ── NM.2: a card with a reading, in its block ────────────────────────────────

test('NM.2: a card with a reading: its block opens with the Memory term and one dd.memory-value holding the used text and a meter of the used share, named by the heading and the term', async () => {
  const { main } = await open()
  const dl = blocks(main)[1]!
  expect(
    dl.firstElementChild?.tagName,
    'the Memory row is the first of the list',
  ).toBe('DT')
  expect((dl.firstElementChild?.textContent ?? '').trim(), 'the term').toBe(
    en('node-gpu-memory-label'),
  )
  const dd = memoryDD(dl)
  expect(dd, 'its value').toBeTruthy()
  expect(dd!.classList.contains('memory-value'), 'the dd class').toBe(true)
  expect(
    [...dd!.querySelectorAll('p')].map((p) => p.textContent),
    'one p with the used text',
  ).toEqual(['30100 MiB used of 32624 MiB'])
  const meter = dd!.querySelector('[role="meter"]')
  expect(meter, 'then a meter').toBeTruthy()
  expect(
    dd!.querySelector('p')!.compareDocumentPosition(meter!) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'the meter follows the text',
  ).toBeTruthy()
  const h3 = dl.previousElementSibling as HTMLElement
  expect(h3.id, 'the heading has an id').toBeTruthy()
  expect(
    meter!.getAttribute('aria-labelledby'),
    'the heading and the term name it',
  ).toBe(`${h3.id} ${dd!.previousElementSibling!.id}`)
  expect(meter!.getAttribute('aria-valuemin')).toBe('0')
  expect(meter!.getAttribute('aria-valuemax')).toBe('32624')
  expect(meter!.getAttribute('aria-valuenow')).toBe('30100')
  expect(meter!.getAttribute('aria-valuetext')).toBe(
    '30100 MiB used of 32624 MiB',
  )
  expect(
    parseFloat((meter!.firstElementChild as HTMLElement).style.width),
    'the fill is the used share, 92.3 %',
  ).toBeCloseTo((30100 / 32624) * 100, 1)
})

test('NM.2: used above the total reads the total at a full meter, and a total of 0 reads 0 with an empty fill', async () => {
  const { main } = await open({
    metrics: sample({
      gpus: [
        { pci: PCI[0], totalMib: 32624, usedMib: 2210, reason: null },
        { pci: PCI[1], totalMib: 32624, usedMib: 40000, reason: null },
        { pci: PCI[2], totalMib: 0, usedMib: 0, reason: null },
      ],
    }),
  })
  const over = memoryDD(blocks(main)[1]!)
  expect(over, 'the over-usage card holds a Memory row').toBeTruthy()
  expect(over!.textContent).toContain('32624 MiB used of 32624 MiB')
  expect(
    over!.querySelector('[role="meter"]')?.getAttribute('aria-valuenow'),
    'held at the total',
  ).toBe('32624')
  const empty = memoryDD(blocks(main)[2]!)
  expect(empty, 'the zero-total card holds a Memory row').toBeTruthy()
  expect(empty!.textContent).toContain('0 MiB used of 0 MiB')
  expect(
    empty!.querySelector('[role="meter"]')?.getAttribute('aria-valuenow'),
  ).toBe('0')
  expect(
    empty
      ?.querySelector('[role="meter"]')
      ?.firstElementChild?.getAttribute('style') ?? '',
    'no NaN in the fill',
  ).not.toContain('NaN')
})

test('NM.2: Vendor, PCI address, Driver and Vulkan driver follow the Memory row as today', async () => {
  const { main } = await open()
  const dl = blocks(main)[0]!
  const terms = [...dl.querySelectorAll('dt')].map((dt) =>
    (dt.textContent ?? '').trim(),
  )
  expect(terms).toEqual([
    en('node-gpu-memory-label'),
    en('node-gpu-vendor'),
    en('node-gpu-pci'),
    en('node-gpu-driver'),
    en('node-gpu-vulkan'),
  ])
})

// ── NM.4: what stays in Usage in live mode ───────────────────────────────────

test('NM.4: a card whose PCI matches no node row stays a Usage row labelled "GPU at {pci}", with the used text and a meter', async () => {
  const { main } = await open({
    metrics: sample({
      gpus: [
        { pci: PCI[0], totalMib: 32624, usedMib: 2210, reason: null },
        { pci: '0000:ff:00.0', totalMib: 10, usedMib: 1, reason: null },
      ],
    }),
  })
  const rows = usageRows(main).filter((r) => labelOf(r).startsWith('GPU at '))
  expect(rows, 'one unmatched row').toHaveLength(1)
  expect(labelOf(rows[0]!)).toBe(en('node-usage-gpu-pci', '0000:ff:00.0'))
  expect(textOf(rows[0]!)).toBe('1 MiB used of 10 MiB')
  const meter = meterOf(rows[0]!)
  expect(meter, 'its meter').toBeTruthy()
  expect(meter!.getAttribute('aria-valuetext')).toBe('1 MiB used of 10 MiB')
  expect(
    blocks(main).filter((dl) => memoryDD(dl) !== undefined),
    'the matched card is in its block alone',
  ).toHaveLength(1)
})

test('NM.4: every card stays a Usage row when the node reply has no gpus', async () => {
  const { main } = await open({
    node: {
      ...HOST,
      gpus: null,
      nodeInfo: { key: 'client-unavailable', args: [] },
    },
  })
  expect(usageRows(main).map(labelOf)).toEqual([
    en('node-usage-cpu'),
    en('node-usage-ram'),
    ...PCI.map((pci) => en('node-usage-gpu-pci', pci)),
  ])
  for (const row of usageRows(main).slice(2)) {
    expect(textOf(row)).toContain('MiB used of')
    expect(meterOf(row), 'each keeps its meter').toBeTruthy()
  }
})

test('NM.4: a node row with no card in the sample gets no Memory row', async () => {
  const { main } = await open({
    metrics: sample({
      gpus: [{ pci: PCI[1], totalMib: 32624, usedMib: 30100, reason: null }],
    }),
  })
  const on = blocks(main)
  expect(on).toHaveLength(3)
  expect(memoryDD(on[0]!), 'no card, no Memory row').toBeUndefined()
  expect(memoryDD(on[1]!), 'the one card').toBeTruthy()
  expect(memoryDD(on[2]!), 'no card, no Memory row').toBeUndefined()
})

// ── NM.6: used of total on every memory bar ──────────────────────────────────

test('NM.6: the RAM row reads used of total, and its meter carries the same text as its value text', async () => {
  const { main } = await open()
  const row = usageRows(main).find((r) =>
    labelOf(r).includes(en('node-usage-ram')),
  )
  expect(row, 'the RAM row').toBeTruthy()
  expect(textOf(row!)).toBe('21000 MiB used of 65536 MiB')
  expect(meterOf(row!)!.getAttribute('aria-valuetext')).toBe(
    '21000 MiB used of 65536 MiB',
  )
})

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

test('NM.6: the CPU row is unchanged', async () => {
  const { main } = await open()
  const row = usageRows(main).find((r) =>
    labelOf(r).includes(en('node-usage-cpu')),
  )
  expect(textOf(row!)).toBe('25 % busy')
  expect(meterOf(row!)!.getAttribute('aria-valuetext')).toBe('25 % busy')
})

// ── NM.1: the order ──────────────────────────────────────────────────────────

test('NM.1: the h2s come in the order Usage, GPUs, history, Hugging Face, Engines', async () => {
  const { main } = await open()
  const heads = [...main.querySelectorAll('h2')].map((h) =>
    (h.textContent ?? '').trim(),
  )
  expect(heads).toEqual([
    en('node-usage-title'),
    en('node-gpus'),
    en('node-history-title'),
    en('hf-title'),
    en('node-engines'),
  ])
})

// ── NM.9: keyboard and screen reader ─────────────────────────────────────────

test('NM.9: each block meter is named "GPU n: name Memory" and carries the visible text as its value', async () => {
  const { main } = await open()
  const names = [
    `${en('node-gpu-title', '1', R9700)} ${en('node-gpu-memory-label')}`,
    `${en('node-gpu-title', '2', R9700)} ${en('node-gpu-memory-label')}`,
    `${en('node-gpu-title', '3', IGPU)} ${en('node-gpu-memory-label')}`,
  ]
  const meters = blocks(main).flatMap((dl) => [
    ...dl.querySelectorAll<HTMLElement>('[role="meter"]'),
  ])
  expect(meters.map(nameOf), 'the block meters, in order').toEqual(names)
  for (const meter of meters) {
    const dd = meter.closest('dd')!
    expect(
      meter.getAttribute('aria-valuetext'),
      'the value text is the visible text',
    ).toBe(dd.querySelector('p')!.textContent)
  }
})

test('NM.9: the Memory rows add no focusable element to the blocks', async () => {
  const { main } = await open()
  for (const dl of blocks(main))
    expect(
      dl.querySelectorAll(
        'a, button, input, select, textarea, summary, [tabindex]:not([tabindex="-1"])',
      ),
      'no focusable in a block',
    ).toHaveLength(0)
})

// ── NM.11: the copy ──────────────────────────────────────────────────────────

test("NM.11: the copy writes each block's Memory row before its Vendor row, in the used words, and no free figure anywhere", async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
  const { main } = await open()
  fireEvent.click(within(main).getByRole('button', { name: en('page-copy') }))
  await settle(3)
  expect(writeText).toHaveBeenCalledTimes(1)
  const lines = writeText.mock.calls[0]![0].split('\n')
  const rows = [
    ['2210 MiB used of 32624 MiB', 'AMD'],
    ['30100 MiB used of 32624 MiB', 'AMD'],
    ['391 MiB used of 2048 MiB', 'AMD'],
  ] as const
  for (const [text, vendor] of rows) {
    const at = lines.indexOf(`${en('node-gpu-memory-label')}: ${text}`)
    expect(at, `the Memory line of ${text}`).toBeGreaterThanOrEqual(0)
    expect(lines[at + 1], 'right before its Vendor').toBe(
      `${en('node-gpu-vendor')}: ${vendor}`,
    )
  }
  expect(lines.join('\n'), 'no free figure').not.toContain('free of')
})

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
