// Brief 24 (fe/briefs/24-ux-audit.md, "A5 with A10", as the designer's match
// ruling of 2026-11-29 revises 23 A5.1): the probe's memory is a section of its
// own after the GPUs of Node info, `GPU memory`, with the probe's moment under
// its heading and one row per probe row that is not the CPU, in the probe's
// order: the label `{id}: {name}`, the text `{free} MiB free of {total} MiB`
// and a meter named by the label. Identical cards and one card seen by two
// backends are told apart by id, never merged. 23 A5.2's 3:1 meter fill is the
// designer's UX check (`node-gpu-memory` of fe/ux/check.js). 23 A10.1: the
// page's `Read at` line under the h1 with a Read again button that reads both
// routes again and keeps the page.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  METRICS,
  NODE,
  before,
  deferred,
  en,
  fakeBff,
  navigate,
  reply,
  startAt,
  type BffOptions,
  type DeviceProbe,
  type NodeGpu,
} from './test/bff.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

const GPUS: NodeGpu[] = [
  {
    pci: '0000:03:00.0',
    vendor: '1002',
    name: 'AMD Radeon AI PRO R9700',
    driver: 'amdgpu',
    version: '7.1.9',
    vulkan: null,
  },
  {
    pci: '0000:0a:00.0',
    vendor: '10de',
    name: 'NVIDIA GeForce RTX 5090',
    driver: 'nvidia',
    version: '580.95',
    vulkan: null,
  },
  {
    pci: '0000:0f:00.0',
    vendor: '8086',
    name: 'Intel Arc B580',
    driver: 'xe',
    version: null,
    vulkan: null,
  },
]

const R9700 = 'AMD Radeon AI PRO R9700'

const PROBE: DeviceProbe = {
  probedAt: '2026-11-20T09:14:03Z',
  devices: [
    // Two identical cards by their ids, the first seen again by Vulkan with its
    // own free figure; the CPU is left out of the section.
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
    {
      id: 'Vulkan0',
      name: R9700,
      backend: 'Vulkan',
      totalMib: 32624,
      freeMib: 31900,
    },
    {
      id: 'CPU',
      name: 'AMD EPYC',
      backend: 'CPU',
      totalMib: 65536,
      freeMib: 4000,
    },
  ],
}

/** The sample of brief 70 MT.7: CPU and RAM read, no card with a reading, so the
 * GPU part of the Usage section shows the engine's probe. */
const PROBE_MODE = {
  ...METRICS,
  gpus: GPUS.map((g) => ({ pci: g.pci, reason: 'memory-no-source' })),
}

async function open(options: BffOptions = {}) {
  const bff = fakeBff({
    node: { ...NODE, gpus: GPUS },
    metrics: PROBE_MODE,
    devices: PROBE,
    ...options,
  })
  render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 2, name: en('node-gpus') })
  return { bff, main }
}

/** The GPU part of the Usage section (MT.3, MT.7): what follows the RAM row up
 * to the next h2. */
function memorySection(main: HTMLElement): HTMLElement[] {
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  const out: HTMLElement[] = []
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    out.push(el as HTMLElement)
  }
  // The System's tiles stand before the probe's rows (130 NC130.15).
  const ram = out.findLastIndex(
    (el) => el.matches('.metric') || el.querySelector('.metric') !== null,
  )
  return out.slice(ram + 1)
}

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

/** The GPU meters: the Usage section's CPU and RAM meters (MT.4, MT.5) are not
 * among them. */
function meters(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('[role="meter"]')].filter(
    (m) => ![en('node-usage-cpu'), en('node-usage-ram')].includes(nameOf(m)),
  )
}

// ── 23 A5.1 (revised): the GPU memory section ───────────────────────────────

test('52.7 (23 A5.1 revised, MT.3, MT.7): in probe mode, before the GPUs comes an h2 Usage, and its GPU part opens with `Measured by the engine’s probe at {time}: not a live reading.` in local time in a time element carrying the moment as sent, before the first row', async () => {
  const { main } = await open()
  const gpus = within(main).getByRole('heading', {
    level: 2,
    name: en('node-gpus'),
  })
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  expect(before(h2, gpus), 'before the GPUs (MT.3)').toBe(true)
  expect(
    within(main).queryByRole('heading', { name: 'GPU memory' }),
    'the old section is gone (MT.3)',
  ).toBeNull()
  const shown = new Date('2026-11-20T09:14:03Z').toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
  const line = memorySection(main)[0]!
  expect(line.textContent, 'the first thing under the heading').toBe(
    en('node-gpu-memory-probed', shown),
  )
  const time = line.querySelector('time')
  expect(time?.getAttribute('datetime'), 'the moment as sent').toBe(
    '2026-11-20T09:14:03Z',
  )
  expect(time?.textContent, 'in local time').toBe(shown)
  expect(before(line, meters(main)[0]!), 'before the first row').toBe(true)
})

test('23 A5.1 (79 NM.6): one row per probe row that is not the CPU, in the probe’s order: the label `{id}: {name}`, the text `{used} MiB used of {total} MiB`, and a meter named by the label whose value is the used MiB and maximum the total', async () => {
  const { main } = await open()
  const found = meters(main)
  expect(found, 'three rows: the CPU row is left out').toHaveLength(3)
  const want: [string, string, string, string][] = [
    [`ROCm0: ${R9700}`, '204 MiB used of 32624 MiB', '204', '32624'],
    [`ROCm1: ${R9700}`, '2524 MiB used of 32624 MiB', '2524', '32624'],
    [`Vulkan0: ${R9700}`, '724 MiB used of 32624 MiB', '724', '32624'],
  ]
  want.forEach(([label, text, used, total], i) => {
    const meter = found[i]!
    expect(nameOf(meter), `row ${i}: named by its label`).toBe(label)
    expect(meter.getAttribute('aria-valuenow'), `${label}: used`).toBe(used)
    expect(meter.getAttribute('aria-valuemax'), `${label}: total`).toBe(total)
    expect(meter.getAttribute('aria-valuemin'), `${label}: from 0`).toBe('0')
    let row: HTMLElement = meter
    while (row.parentElement && !(row.textContent ?? '').includes(text))
      row = row.parentElement
    expect(
      row.textContent,
      `${label}: the label and the numbers as text`,
    ).toContain(label)
    expect(row.textContent).toContain(text)
  })
  expect(within(main).queryAllByText(/AMD EPYC/), 'no CPU row').toHaveLength(0)
})

test('23 A5.1 (79 NM.5): in probe mode the meters are not in the GPU sections: no GPU block holds a meter or a Memory row', async () => {
  const { main } = await open()
  const gpus = within(main).getByRole('heading', {
    level: 2,
    name: en('node-gpus'),
  })
  for (let el = gpus.nextElementSibling; el; el = el.nextElementSibling) {
    // 79 NM.1: the GPUs section moved up, so the next heading or section ends
    // the GPU blocks.
    if (el.tagName === 'H2' || el.tagName === 'SECTION') break
    expect(
      el.querySelector('[role="meter"]'),
      'no meter in a GPU block',
    ).toBeNull()
    expect(
      [...el.querySelectorAll('dt')].some(
        (dt) => (dt.textContent ?? '').trim() === en('node-gpu-memory-label'),
      ),
      'no Memory row in a GPU block (79 NM.5)',
    ).toBe(false)
  }
})

test('23 A5.1: an empty probe shows node-gpu-memory-none under the heading and no meter', async () => {
  const { main } = await open({
    devices: { probedAt: '2026-11-20T09:14:03Z', devices: [] },
  })
  expect(
    memorySection(main).some(
      (el) => el.textContent === "No GPU was found by the engine's probe.",
    ),
    'the sentence',
  ).toBe(true)
  expect(meters(main)).toHaveLength(0)
})

test('23 A5.1: a failed probe read shows the page’s read failure in the section with a Read again after it, the GPUs still showing and no meter', async () => {
  for (const devices of [
    () => Promise.reject(new TypeError('down')),
    () => reply(503, { key: 'client-unavailable', args: [] }),
  ]) {
    const { main } = await open({ devices })
    expect(meters(main)).toHaveLength(0)
    const section = memorySection(main)
    const failure = section.find((el) => el.textContent === en('node-failed'))
    expect(failure, 'the failure in the section').toBeDefined()
    const again = section
      .flatMap((el) => [...el.querySelectorAll('button'), el])
      .find(
        (el) =>
          el.tagName === 'BUTTON' && el.textContent?.trim() === 'Read again',
      )
    expect(again, 'a Read again in the section').toBeDefined()
    expect(before(failure!, again!), 'after the failure').toBe(true)
    expect(
      within(main).getByRole('heading', { level: 2, name: en('node-gpus') }),
      'the GPUs still show',
    ).not.toBeNull()
    cleanup()
    startAt('#/')
  }
})

// ── 23 A10.1: Read at and Read again ────────────────────────────────────────

test('23 A10.1: under the h1 the page says `Read at {time}` in local time and offers a secondary Read again button', async () => {
  const before0 = Date.now()
  const { main } = await open()
  const h1 = within(main).getByRole('heading', { level: 1 })
  const line = [...main.querySelectorAll('p')].find((p) =>
    /^Read at /.test(p.textContent ?? ''),
  )
  expect(line, 'the Read at line').toBeDefined()
  const time = line!.querySelector('time')!
  const at = Date.parse(time.getAttribute('datetime') ?? '')
  expect(at, 'a moment inside this test').toBeGreaterThanOrEqual(before0)
  expect(at).toBeLessThanOrEqual(Date.now())
  expect(line!.textContent).toBe(`Read at ${time.textContent}`)
  expect(before(h1, line!), 'under the h1').toBe(true)
  const button = within(main).getByRole('button', { name: 'Read again' })
  expect(button.classList.contains('secondary'), 'secondary').toBe(true)
  expect(before(line!, button), 'the button follows the line').toBe(true)
})

test('23 A10.1 (MT.13, probe mode): Read again reads the node and the metrics together, the probe after the metrics answered, keeps the page on screen while it runs, and says `Read again at {time}.` in a status line when it is done', async () => {
  const gate = deferred()
  let reads = 0
  const { bff, main } = await open({
    metrics: () => (++reads === 2 ? gate.promise : reply(200, PROBE_MODE)),
  })
  const nodeReads = () => bff.to('GET', '/api/node').length
  const probeReads = () => bff.to('GET', '/api/node/devices').length
  const [n, p] = [nodeReads(), probeReads()]
  fireEvent.click(within(main).getByRole('button', { name: 'Read again' }))
  await waitFor(() => expect(nodeReads()).toBe(n + 1))
  expect(probeReads(), 'the probe waits for the metrics’ answer').toBe(p)
  expect(
    // The GPUs section's h3s only (outside any section): the history charts
    // (70 MT.17) repeat the labels.
    [...main.querySelectorAll('h3')].filter(
      (h) =>
        h.closest('section') === null && /^GPU \d/.test(h.textContent ?? ''),
    ),
    'the three GPU blocks stay while the read runs',
  ).toHaveLength(3)
  expect(
    within(main).getByRole('heading', { level: 1 }),
    'the h1 stays',
  ).not.toBeNull()
  await act(async () => {
    gate.resolve(reply(200, PROBE_MODE))
  })
  // A probe-mode answer of the metrics is what reads the probe (MT.7, MT.13).
  await waitFor(() =>
    expect(probeReads(), 'the probe is read again too').toBe(p + 1),
  )
  await waitFor(() =>
    expect(
      within(main)
        .getAllByRole('status')
        .some((s) => /^Read again at .+\.$/.test(s.textContent ?? '')),
      'the status line says it',
    ).toBe(true),
  )
})

// ── 24 A5/A10 round 2: the reread and the rows ──────────────────────────────

test('24 A10.1: a second press of Read again while a read runs starts no second read', async () => {
  const gate = deferred()
  let reads = 0
  const { bff, main } = await open({
    node: () =>
      ++reads === 2 ? gate.promise : reply(200, { ...NODE, gpus: GPUS }),
  })
  const n = bff.to('GET', '/api/node').length
  const header = within(main).getAllByRole('button', { name: 'Read again' })[0]!
  fireEvent.click(header)
  fireEvent.click(header)
  await waitFor(() => expect(bff.to('GET', '/api/node').length).toBe(n + 1))
  fireEvent.click(header)
  expect(
    bff.to('GET', '/api/node'),
    'no press while the read runs starts another',
  ).toHaveLength(n + 1)
  await act(async () => {
    gate.resolve(reply(200, { ...NODE, gpus: GPUS }))
  })
  await waitFor(() =>
    expect(
      within(main)
        .getAllByRole('status')
        .filter((s) => /^Read again at /.test(s.textContent ?? '')),
    ).toHaveLength(1),
  )
})

test('24 A10.1: a reread that fails keeps the last good page on screen, GPUs and memory section, and does not say Read again at', async () => {
  let reads = 0
  let probes = 0
  const { main } = await open({
    node: () =>
      ++reads === 1
        ? reply(200, { ...NODE, gpus: GPUS })
        : reply(500, { key: 'client-other', args: [] }),
    devices: () =>
      ++probes === 1
        ? reply(200, PROBE)
        : Promise.reject(new TypeError('down')),
  })
  expect(meters(main), 'the first read shows the meters').toHaveLength(3)
  fireEvent.click(
    within(main).getAllByRole('button', { name: 'Read again' })[0]!,
  )
  await waitFor(() => expect(reads).toBe(2))
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(
    // The GPUs section's h3s only (outside any section): the history charts
    // (70 MT.17) repeat the labels.
    [...main.querySelectorAll('h3')].filter(
      (h) =>
        h.closest('section') === null && /^GPU \d/.test(h.textContent ?? ''),
    ),
    'the GPUs stay',
  ).toHaveLength(3)
  expect(meters(main), 'the memory section stays').toHaveLength(3)
  expect(
    within(main).queryAllByText(en('node-failed')),
    'the page is not replaced by its failure',
  ).toHaveLength(0)
  expect(
    within(main)
      .queryAllByRole('status')
      .filter((s) => /^Read again at /.test(s.textContent ?? '')),
    'a failed reread says no Read again at',
  ).toHaveLength(0)
})

test('24 A10.1: a reread that answers after the page was left touches nothing: a 401 landing then does not sign the app out', async () => {
  const gate = deferred()
  let reads = 0
  const { main } = await open({
    node: () =>
      ++reads === 2 ? gate.promise : reply(200, { ...NODE, gpus: GPUS }),
  })
  fireEvent.click(
    within(main).getAllByRole('button', { name: 'Read again' })[0]!,
  )
  await waitFor(() => expect(reads).toBe(2))
  navigate('#/')
  await within(screen.getByRole('main')).findByRole('heading', { level: 1 })
  await act(async () => {
    gate.resolve(reply(401, { key: 'session-required', args: [] }))
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(
    document.querySelector('input[type="password"]'),
    'the app stays signed in: the dead page raises nothing',
  ).toBeNull()
})

test('23 A5.1 (round 2): a probe row with free above total gives a meter whose value stays within 0 and its maximum', async () => {
  const { main } = await open({
    devices: {
      probedAt: '2026-11-20T09:14:03Z',
      devices: [
        {
          id: 'ROCm0',
          name: R9700,
          backend: 'ROCm',
          totalMib: 1000,
          freeMib: 1500,
        },
      ],
    },
  })
  const [meter] = meters(main)
  expect(meter, 'a meter').toBeDefined()
  const now = Number(meter!.getAttribute('aria-valuenow'))
  const max = Number(meter!.getAttribute('aria-valuemax'))
  expect(max).toBe(1000)
  expect(now, 'never below 0').toBeGreaterThanOrEqual(0)
  expect(now, 'never above the maximum').toBeLessThanOrEqual(max)
})

test('23 A5.1 (round 2): the CPU is told by the row’s id, in any case, as the probe parser does (api-contract: an item whose id is CPU in any case is left out): an id cpu on a ROCm backend is left out, and a CPU backend under another id keeps its row', async () => {
  const { main } = await open({
    devices: {
      probedAt: '2026-11-20T09:14:03Z',
      devices: [
        {
          id: 'cpu',
          name: 'Host',
          backend: 'ROCm',
          totalMib: 2000,
          freeMib: 1000,
        },
        {
          id: 'ROCm9',
          name: 'Odd',
          backend: 'CPU',
          totalMib: 3000,
          freeMib: 2000,
        },
      ],
    },
  })
  expect(
    meters(main).map((m) => nameOf(m)),
    'only the row whose id is not CPU',
  ).toEqual(['ROCm9: Odd'])
})

// ── 24 A5 round 3: spacing (designer) ───────────────────────────────────────

/** Puts index.css in the document, so jsdom's cascade answers the style. */
function installSheet() {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const style = document.createElement('style')
  style.setAttribute('data-test', 'sheet')
  style.textContent = css
  document.head.append(style)
}

afterEach(() => {
  document.head
    .querySelectorAll('style[data-test="sheet"]')
    .forEach((el) => el.remove())
})

/** The block of one device: the closest ancestor of its meter that holds the
 * label and the text with it. */
function deviceBlock(meter: HTMLElement, label: string): HTMLElement {
  let el: HTMLElement = meter
  while (el.parentElement && !(el.textContent ?? '').includes(label))
    el = el.parentElement
  return el
}

test('24 A5 R1: each device is one block, its label bold like the GPU titles, a --space-1 gap inside the block and --space-4 between blocks', async () => {
  const { main } = await open()
  installSheet()
  const found = meters(main)
  const blocksOf = found.map((m) => deviceBlock(m, nameOf(m)))
  expect(
    new Set(blocksOf).size,
    'three devices, three distinct blocks (the section is not one block)',
  ).toBe(3)
  for (const [i, block] of blocksOf.entries()) {
    expect(block.contains(found[i]!), 'the meter is in its block').toBe(true)
    expect(
      block.textContent,
      'the block holds the label and the free text of its device',
    ).toContain(nameOf(found[i]!))
    const label = [...block.querySelectorAll<HTMLElement>('*')].find(
      (el) => el.textContent === nameOf(found[i]!),
    )!
    const title = main.querySelector<HTMLElement>('h3')!
    expect(
      window.getComputedStyle(label).fontWeight,
      'the label is as bold as a GPU section title',
    ).toBe(window.getComputedStyle(title).fontWeight)
    const s = window.getComputedStyle(block)
    expect(
      ['var(--space-1)', 'var(--space-1) var(--space-1)'].includes(s.gap) ||
        s.rowGap === 'var(--space-1)',
      `a --space-1 gap inside the block (${s.gap})`,
    ).toBe(true)
    if (i < blocksOf.length - 1) {
      const next = window.getComputedStyle(blocksOf[i + 1]!)
      const gapBetween =
        s.marginBottom === 'var(--space-4)' ||
        next.marginTop === 'var(--space-4)' ||
        window.getComputedStyle(block.parentElement!).rowGap ===
          'var(--space-4)' ||
        window.getComputedStyle(block.parentElement!).gap === 'var(--space-4)'
      expect(gapBetween, '--space-4 between one device and the next').toBe(true)
    }
  }
})

test('24 A5 R2: the Read at line with Read again keeps --space-3 below it, before the Host name list', async () => {
  const { main } = await open()
  installSheet()
  const dl = main.querySelector<HTMLElement>('dl.assets')!
  const above = dl.previousElementSibling as HTMLElement
  expect(above, 'something stands right above the host list').not.toBeNull()
  const button = within(main).getAllByRole('button', { name: 'Read again' })[0]!
  expect(before(button, dl), 'the Read again row is above the host list').toBe(
    true,
  )
  // The row's own bottom margin: the last element of the line, the button and
  // the status that stands right above the list.
  expect(
    window.getComputedStyle(above).marginBottom,
    '--space-3 below the Read at row, before Host name',
  ).toBe('var(--space-3)')
})
