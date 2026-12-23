// Brief 109 (SG2, fe/briefs/109-strata-gpu-split.md, ARCHITECTURE.md "(11) Brief
// 109 decisions") criteria SG109.1 to SG109.15: in the configuration page of a
// Strata entry the GPUs are checkboxes (the cards of the backend's probe rows,
// Strata's card N the device `ROCm<N>` on HIP, `CUDA<N>` on CUDA), the layer
// split is one slider per boundary and the expert cache a number field with a
// slider, both bounded by the model's facts (L = blockCount - mtpHeads, the
// cache max = L x expertCount). Geometry (320 px, nothing cut) is the UX
// check's (fe/ux/check.js `strata-gpu-split-109`, `-auto-109`, `strata-gpu-
// default-109`); SG109.14 (no memory estimate) is an absence with no control to
// pair it with and is not pinned. Names: `109 SG109.n:`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  before,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type DeviceProbe,
  type ModelInfo,
} from './test/bff.ts'

const PROFILE = 'strata-ip'
const SERVER = 'strata-edge'
const ORIGINAL = 'strata-a'
const ENTRY = 'a1b2c3d4'
const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${ENTRY}`
const NAMES = {
  server: { [SERVER]: 'Edge' },
  instance: { [PROFILE]: 'Strata' },
  model: { [ORIGINAL]: 'strata-a' },
}

/** The probe: three ROCm cards (two R9700 and an integrated GPU), a CUDA card
 * and a Vulkan one. On HIP only the ROCm rows are the Strata cards. */
const PROBE: DeviceProbe = {
  probedAt: '2026-11-20T09:14:03Z',
  devices: [
    {
      id: 'CUDA0',
      name: 'NVIDIA GeForce RTX 5080',
      backend: 'CUDA',
      totalMib: 16304,
      freeMib: 15200,
    },
    {
      id: 'ROCm0',
      name: 'AMD Radeon AI PRO R9700',
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 32420,
    },
    {
      id: 'ROCm1',
      name: 'AMD Radeon AI PRO R9700',
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 30100,
    },
    {
      id: 'ROCm2',
      name: 'AMD Radeon Graphics',
      backend: 'ROCm',
      totalMib: 2048,
      freeMib: 1900,
    },
    {
      id: 'Vulkan0',
      name: 'Intel Arc Graphics',
      backend: 'Vulkan',
      totalMib: 8129,
      freeMib: 7900,
    },
  ],
}

/** The facts of the Strata model's native file: L = blockCount - mtpHeads. */
function facts(
  blockCount: number,
  mtpHeads = 0,
  moe = true,
  expertCount = 256,
): ModelInfo {
  return {
    model: '/var/lib/private-ai/strata/models/qwen.gguf',
    info: { blockCount, moe, expertCount, expertUsed: 8, mtpHeads },
    reason: null,
  }
}
/** 48 layers, 256 experts each: the cache holds up to 12288 experts. */
const FACTS = facts(48)
const MAX_EXPERTS = 48 * 256

/** The Strata server profile of a backend: its `Backend`, and the builds
 * installed (the entry takes the only one when `Backend` is unset). */
function server(backend: string | null, backends: string[] = ['hip']) {
  return { ...serverDoc({ Backend: backend }), backends }
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** A Strata entry as GET .../models/{m} answers it, `values` the keys it has. */
function strataEntry(values: Record<string, string | null> = {}) {
  const none = Object.fromEntries(
    Object.keys(instanceProfileModelEntryDoc().values).map((k) => [k, null]),
  )
  return instanceProfileModelEntryDoc(
    { ...none, ...values },
    {
      profile: PROFILE,
      server: SERVER,
      model: ENTRY,
      name: 'Qwen-fast',
      shadowOf: { id: ORIGINAL, name: 'strata-a' },
      engine: 'strata',
      engineAvailable: true,
      enabled: true,
      revision: 'r-109-1',
    },
  )
}

/** The page on a HIP node with the probe and the facts above, unless a test
 * says otherwise, once its name field is drawn. */
async function page(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
) {
  const bff = fakeBff({
    instanceProfiles: [
      {
        id: PROFILE,
        engine: 'strata',
        engineAvailable: true,
        server: SERVER,
        models: [ORIGINAL],
        usedBy: [],
      },
    ],
    serverProfiles: [
      { id: SERVER, engine: 'strata', engineAvailable: true, tags: [] },
    ],
    modelProfiles: [
      {
        id: ORIGINAL,
        engine: 'strata',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: '',
      },
    ],
    profileNames: NAMES,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [
          {
            id: ENTRY,
            name: 'Qwen-fast',
            keys: 3,
            enabled: true,
            shadowOf: null,
          },
        ],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () => reply(200, strataEntry(values)),
    serverProfile: () => reply(200, server('hip')),
    modelProfile: () =>
      reply(200, {
        id: ORIGINAL,
        name: ORIGINAL,
        engine: 'strata',
        engineAvailable: true,
        values: {
          pack: '/var/lib/private-ai/strata/packs/qwen',
          native: '/var/lib/private-ai/strata/models/qwen.gguf',
        },
        projectUrl: null,
        revision: 'r-strata-m1',
        usedBy: [],
        tags: [],
        shadows: [],
      }),
    devices: PROBE,
    modelInfo: FACTS,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  return { bff, main }
}

/** Opens a folded card by its toggle. */
function openCard(main: HTMLElement, card: string) {
  const toggle = within(main).getByRole('button', { name: en(card) })
  if (toggle.getAttribute('aria-expanded') === 'false') fireEvent.click(toggle)
}

/** The page with both cards that hold the rows open. */
async function opened(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
) {
  const r = await page(values, options)
  openCard(r.main, 'strata-entry-placement')
  openCard(r.main, 'strata-entry-memory')
  return r
}

const gpuGroup = (main: HTMLElement) =>
  within(main).getByRole('group', { name: en('strata-entry-gpu') })
const splitGroup = (main: HTMLElement) =>
  within(main).getByRole('group', { name: en('strata-entry-layer-split') })
const expertGroup = (main: HTMLElement) =>
  within(main).getByRole('group', { name: en('strata-entry-expert-cache') })

/** The text of a GPU row's label, words normalised. */
function label(li: Element): string {
  return (li.querySelector('label')?.textContent ?? '')
    .replace(/\s+/g, ' ')
    .trim()
}

/** The rows of the GPUs fieldset, in order. */
function gpuRows(main: HTMLElement): HTMLElement[] {
  return [...gpuGroup(main).querySelectorAll<HTMLElement>('ul.gpu-rows > li')]
}

/** The row of Card `n`. */
function rowOf(main: HTMLElement, n: number): HTMLElement {
  const word = en('strata-entry-card', `${n}`)
  const li = gpuRows(main).find((r) => {
    const text = label(r)
    return text === word || text.startsWith(`${word} `)
  })
  expect(li, `the row of ${word}`).toBeDefined()
  return li!
}

/** The checkbox of Card `n`. */
function cardBox(main: HTMLElement, n: number): HTMLInputElement {
  return rowOf(main, n).querySelector('input[type="checkbox"]')!
}

/** The Card numbers of the rows, in row order. */
function order(main: HTMLElement): number[] {
  return gpuRows(main).map((r) =>
    Number(/Card (\d+)/.exec(label(r))?.[1] ?? NaN),
  )
}

/** The Card numbers checked, in row order. */
function checkedOrder(main: HTMLElement): number[] {
  return gpuRows(main)
    .filter((r) => r.querySelector<HTMLInputElement>('input')!.checked)
    .map((r) => Number(/Card (\d+)/.exec(label(r))?.[1] ?? NaN))
}

function move(li: HTMLElement, dir: 'up' | 'down'): HTMLElement {
  const word = en(`model-profile-gpu-move-${dir}`)
  return within(li).getByRole('button', {
    name: new RegExp(`^${word}`),
  })
}

/** The sliders of the Layer split group, in boundary order. */
const splitSliders = (main: HTMLElement) =>
  within(splitGroup(main)).queryAllByRole('slider') as HTMLInputElement[]
const splitBox = (main: HTMLElement) =>
  within(splitGroup(main)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
const expertBox = (main: HTMLElement) =>
  within(expertGroup(main)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
const expertField = (main: HTMLElement) =>
  within(expertGroup(main)).getByRole('textbox', {
    name: en('strata-entry-expert-cache'),
  }) as HTMLInputElement
const expertSlider = (main: HTMLElement) =>
  within(expertGroup(main)).getByRole('slider') as HTMLInputElement

function slide(el: HTMLElement, value: number | string) {
  fireEvent.change(el, { target: { value: `${value}` } })
}

function save(main: HTMLElement) {
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
}

/** The `values` of the first PUT the page sent. */
function sent(bff: { to: (m: string, p: string) => { body: unknown }[] }) {
  const puts = bff.to('PUT', ENTRY_PATH)
  expect(puts, 'a PUT was sent').not.toHaveLength(0)
  return (puts[0]!.body as { values: Record<string, unknown> }).values
}

/** Dirties the page without touching the three rows: the KV cache format. */
function dirty(main: HTMLElement) {
  openCard(main, 'strata-entry-memory')
  const kv = within(main).getByRole('combobox', {
    name: en('strata-entry-kv'),
  }) as HTMLSelectElement
  const option = [...kv.options].find((o) => o.textContent === 'q4_0')!
  fireEvent.change(kv, { target: { value: option.value } })
}

// ── GPUs ────────────────────────────────────────────────────────────────

test('109 SG109.1: the GPUs are a fieldset of one checkbox row per card of the backend, no text field', async () => {
  const { main } = await opened({ gpu: '0' })
  const group = gpuGroup(main)
  expect(group.tagName).toBe('FIELDSET')
  expect(within(group).queryByRole('textbox'), 'no number list').toBeNull()
  expect(group.querySelector('ul.check-list.gpu-rows')).not.toBeNull()
  // The HIP cards, not the CUDA or Vulkan rows of the probe.
  expect(order(main).sort()).toEqual([0, 1, 2])
  const first = label(rowOf(main, 0))
  expect(first).toContain('AMD Radeon AI PRO R9700')
  expect(rowOf(main, 1).querySelector('p.muted')?.textContent).toMatch(/GiB/)
})

test('109 SG109.1: the checked rows come first in the file order, the others in probe order, and checking appends', async () => {
  const { main } = await opened({ gpu: '2,0' })
  expect(order(main)).toEqual([2, 0, 1])
  expect(checkedOrder(main)).toEqual([2, 0])
  fireEvent.click(cardBox(main, 1))
  expect(order(main)).toEqual([2, 0, 1])
  expect(checkedOrder(main)).toEqual([2, 0, 1])
})

test('109 SG109.1: a card the file leaves out of the probe order comes after the checked ones', async () => {
  const { main } = await opened({ gpu: '1' })
  expect(order(main)).toEqual([1, 0, 2])
})

test('109 SG109.1: on CUDA the rows are the CUDA cards, and two cards of different names draw "Card N" alone', async () => {
  const { main } = await opened(
    { gpu: '0' },
    {
      serverProfile: () => reply(200, server('cuda', ['cuda'])),
      devices: {
        probedAt: '2026-11-20T09:14:03Z',
        devices: [
          {
            id: 'CUDA0',
            name: 'NVIDIA A',
            backend: 'CUDA',
            totalMib: 16304,
            freeMib: 100,
          },
          {
            id: 'CUDA1',
            name: 'NVIDIA B',
            backend: 'CUDA',
            totalMib: 8192,
            freeMib: 100,
          },
          {
            id: 'ROCm0',
            name: 'AMD C',
            backend: 'ROCm',
            totalMib: 8192,
            freeMib: 100,
          },
        ],
      },
    },
  )
  expect(order(main).sort()).toEqual([0, 1])
  for (const li of gpuRows(main)) {
    expect(label(li), 'no product name').not.toMatch(/NVIDIA|AMD/)
    expect(li.textContent, 'no memory line').not.toMatch(/GiB/)
  }
})

test('109 SG109.1: on CUDA two cards of one name draw the names', async () => {
  const { main } = await opened(
    { gpu: '0' },
    {
      serverProfile: () => reply(200, server('cuda', ['cuda'])),
      devices: {
        probedAt: '2026-11-20T09:14:03Z',
        devices: [
          {
            id: 'CUDA0',
            name: 'NVIDIA A',
            backend: 'CUDA',
            totalMib: 16304,
            freeMib: 100,
          },
          {
            id: 'CUDA1',
            name: 'NVIDIA A',
            backend: 'CUDA',
            totalMib: 16304,
            freeMib: 100,
          },
        ],
      },
    },
  )
  expect(label(rowOf(main, 0))).toContain('NVIDIA A')
  expect(label(rowOf(main, 1))).toContain('NVIDIA A')
})

test('109 SG109.1: the only build installed is the backend when the server profile names none', async () => {
  const { main } = await opened(
    { gpu: '0' },
    { serverProfile: () => reply(200, server(null, ['hip'])) },
  )
  expect(order(main).sort()).toEqual([0, 1, 2])
})

test('109 SG109.1: with no backend chosen, rows that share a card number fall back to the number field, no checkbox', async () => {
  // ROCm0, CUDA0 and Vulkan0 are all card 0: a box would check them together.
  const { main } = await opened(
    { gpu: '0,1' },
    { serverProfile: () => reply(200, server(null, ['hip', 'cuda'])) },
  )
  const field = within(gpuGroup(main)).getByRole('textbox', {
    name: en('strata-entry-gpu'),
  }) as HTMLInputElement
  expect(field.value).toBe('0,1')
  expect(within(gpuGroup(main)).queryAllByRole('checkbox')).toHaveLength(0)
})

test('109 SG109.1: with no backend chosen and unique card numbers the rows are drawn by id, and a tick checks one box', async () => {
  const { main } = await opened(
    {},
    {
      serverProfile: () => reply(200, server(null, ['hip', 'cuda'])),
      devices: {
        probedAt: '2026-11-20T09:14:03Z',
        devices: [
          {
            id: 'ROCm0',
            name: 'AMD A',
            backend: 'ROCm',
            totalMib: 8192,
            freeMib: 100,
          },
          {
            id: 'ROCm1',
            name: 'AMD A',
            backend: 'ROCm',
            totalMib: 8192,
            freeMib: 100,
          },
        ],
      },
    },
  )
  const rows = gpuRows(main)
  expect(
    rows.map((r) => label(r).includes('ROCm0') || label(r).includes('ROCm1')),
  ).toEqual([true, true])
  const second = rows.find((r) => label(r).includes('ROCm1'))!
  fireEvent.click(second.querySelector('input')!)
  const checked = gpuRows(main).filter((r) => r.querySelector('input')!.checked)
  expect(checked).toHaveLength(1)
  expect(label(checked[0]!)).toContain('ROCm1')
})

test('109 SG109.2: with two or more checked each checked row has Move up and Move down, the ends marked', async () => {
  const { main } = await opened({ gpu: '1,0' })
  expect(move(rowOf(main, 1), 'up').getAttribute('aria-disabled')).toBe('true')
  expect(move(rowOf(main, 1), 'down').getAttribute('aria-disabled')).not.toBe(
    'true',
  )
  expect(move(rowOf(main, 0), 'up').getAttribute('aria-disabled')).not.toBe(
    'true',
  )
  expect(move(rowOf(main, 0), 'down').getAttribute('aria-disabled')).toBe(
    'true',
  )
  expect(
    within(rowOf(main, 2)).queryByRole('button'),
    'an unchecked row has none',
  ).toBeNull()
})

test('109 SG109.2: with one checked there is no Move button', async () => {
  const { main } = await opened({ gpu: '1' })
  expect(
    within(gpuGroup(main)).queryAllByRole('button', {
      name: new RegExp(
        `^${en('model-profile-gpu-move-up')}|^${en('model-profile-gpu-move-down')}`,
      ),
    }),
  ).toHaveLength(0)
})

test('109 SG109.2: Move down moves the row and the focus stays on the button used', async () => {
  const { main } = await opened({ gpu: '1,0' })
  const button = move(rowOf(main, 1), 'down')
  button.focus()
  fireEvent.click(button)
  expect(order(main).slice(0, 2)).toEqual([0, 1])
  const active = document.activeElement as HTMLElement
  expect(active.tagName).toBe('BUTTON')
  expect(rowOf(main, 1).contains(active), 'in the moved row').toBe(true)
  expect(active.textContent).toContain(en('model-profile-gpu-move-down'))
})

test('109 SG109.2: the first checked row\'s memory line ends with "first layers", the last\'s with "output and draft layer"', async () => {
  const { main } = await opened({ gpu: '1,0' })
  expect(
    rowOf(main, 1)
      .querySelector('p.muted')
      ?.textContent?.endsWith(en('strata-entry-card-first')),
  ).toBe(true)
  expect(
    rowOf(main, 0)
      .querySelector('p.muted')
      ?.textContent?.endsWith(en('strata-entry-card-last')),
  ).toBe(true)
})

test('109 SG109.3: no card checked: the default line comes first after the legend and no row is checked', async () => {
  const { main } = await opened({})
  const group = gpuGroup(main)
  const legend = group.querySelector('legend')!
  const line = within(group).getByText(en('strata-entry-gpu-default'))
  expect(legend.nextElementSibling, 'first after the legend').toBe(line)
  expect(checkedOrder(main)).toEqual([])
  expect(
    within(main).queryByRole('group', { name: en('strata-entry-layer-split') }),
    'no Layer split group',
  ).toBeNull()
})

test('109 SG109.3: with a card checked the default line is gone', async () => {
  const { main } = await opened({ gpu: '0' })
  expect(within(main).queryByText(en('strata-entry-gpu-default'))).toBeNull()
})

test('109 SG109.4: checking cards sends their numbers in row order, joined by a comma', async () => {
  const { bff, main } = await opened({})
  fireEvent.click(cardBox(main, 1))
  fireEvent.click(cardBox(main, 0))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ gpu: '1,0' })
})

test('109 SG109.4: unchecking every card sends null for gpu', async () => {
  const { bff, main } = await opened({ gpu: '1,0' })
  fireEvent.click(cardBox(main, 1))
  fireEvent.click(cardBox(main, 0))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ gpu: null })
})

test('109 SG109.4: a card the file names that the probe lacks is a checked row "(not detected)", kept', async () => {
  const { bff, main } = await opened({ gpu: '0,5' })
  const row5 = rowOf(main, 5)
  expect(row5.querySelector('input')!.checked).toBe(true)
  expect(label(row5)).toContain(en('model-profile-gpu-not-detected'))
  fireEvent.click(cardBox(main, 1))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ gpu: '0,5,1' })
})

test('109 SG109.4: a value that is not a comma list shows its line, checks no row and is sent unchanged until a box is touched', async () => {
  const { bff, main } = await opened({ gpu: 'abc' })
  within(main).getByText(en('strata-entry-gpu-unreadable', 'abc'))
  expect(checkedOrder(main)).toEqual([])
  dirty(main)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff), 'gpu is not sent').toEqual({ kv: 'q4_0' })
})

test('109 SG109.4: touching a box replaces an unreadable value', async () => {
  const { bff, main } = await opened({ gpu: 'abc' })
  fireEvent.click(cardBox(main, 0))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ gpu: '0' })
})

test("109 SG109.5: a probe that failed shows the failed line and the file's cards as checked rows with no name and no memory line", async () => {
  const { main } = await opened(
    { gpu: '1,0' },
    { devices: () => reply(500, { error: 'internal' }) },
  )
  await within(main).findByText(en('model-profile-gpu-failed'))
  expect(order(main)).toEqual([1, 0])
  expect(checkedOrder(main)).toEqual([1, 0])
  for (const li of gpuRows(main)) {
    expect(label(li), 'the card alone').toMatch(/^Card \d$/)
    expect(li.querySelector('p.muted'), 'no memory line').toBeNull()
  }
})

test('109 SG109.5: on the failed-probe rows unchecking and Move work, and no other card can be added', async () => {
  const { bff, main } = await opened(
    { gpu: '1,0' },
    { devices: () => reply(500, { error: 'internal' }) },
  )
  await within(main).findByText(en('model-profile-gpu-failed'))
  expect(gpuRows(main), 'only the file cards').toHaveLength(2)
  fireEvent.click(move(rowOf(main, 1), 'down'))
  expect(order(main)).toEqual([0, 1])
  fireEvent.click(cardBox(main, 1))
  expect(checkedOrder(main)).toEqual([0])
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ gpu: '0' })
})

test('109 SG109.5: a failed probe and no gpu in the file: the failed line alone, no row', async () => {
  const { main } = await opened(
    {},
    { devices: () => reply(500, { error: 'internal' }) },
  )
  await within(main).findByText(en('model-profile-gpu-failed'))
  expect(gpuRows(main)).toHaveLength(0)
  expect(within(gpuGroup(main)).queryAllByRole('checkbox')).toHaveLength(0)
})

test('109 SG109.5: while the probe is pending the page is in its loading state, no GPUs row yet', async () => {
  const held = deferred()
  const bff = fakeBff({
    instanceProfiles: [
      {
        id: PROFILE,
        engine: 'strata',
        engineAvailable: true,
        server: SERVER,
        models: [ORIGINAL],
        usedBy: [],
      },
    ],
    serverProfiles: [
      { id: SERVER, engine: 'strata', engineAvailable: true, tags: [] },
    ],
    modelProfiles: [
      {
        id: ORIGINAL,
        engine: 'strata',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: '',
      },
    ],
    profileNames: NAMES,
    instanceProfileModelEntry: () => reply(200, strataEntry({ gpu: '0' })),
    serverProfile: () => reply(200, server('hip')),
    devices: () => held.promise,
    modelInfo: FACTS,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(bff.to('GET', '/api/node/devices')).toHaveLength(1),
  )
  expect(
    within(main).queryByRole('group', { name: en('strata-entry-gpu') }),
    'no GPUs row while pending',
  ).toBeNull()
  held.resolve(reply(200, PROBE))
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  expect(order(main).length).toBeGreaterThan(0)
})

test('109 SG109.5: a probe with no row of the backend keeps the number list field', async () => {
  const { main } = await opened(
    { gpu: '0,1' },
    {
      devices: {
        probedAt: '2026-11-20T09:14:03Z',
        devices: [
          {
            id: 'Vulkan0',
            name: 'Intel Arc',
            backend: 'Vulkan',
            totalMib: 8129,
            freeMib: 7900,
          },
        ],
      },
    },
  )
  const field = within(gpuGroup(main)).getByRole('textbox', {
    name: en('strata-entry-gpu'),
  }) as HTMLInputElement
  expect(field.value).toBe('0,1')
  expect(within(gpuGroup(main)).queryAllByRole('checkbox')).toHaveLength(0)
})

// ── Layer split ─────────────────────────────────────────────────────────

test('109 SG109.6: the Layer split is drawn with two cards checked: the Default box and one slider named by the later card', async () => {
  const { main } = await opened({ gpu: '1,0' })
  const sliders = splitSliders(main)
  expect(sliders).toHaveLength(1)
  expect(sliders[0]!.getAttribute('step')).toBe('1')
  expect(sliders[0]!.type).toBe('range')
  expect(
    within(splitGroup(main)).getByRole('slider', {
      name: en('strata-entry-split-first', '0'),
    }),
  ).toBe(sliders[0])
  expect(splitBox(main).checked, 'no key: ticked').toBe(true)
})

test('109 SG109.6: three cards draw two sliders, named by the second and the third card', async () => {
  const { main } = await opened({ gpu: '0,1,2', 'layer-split': '10,20' })
  within(splitGroup(main)).getByRole('slider', {
    name: en('strata-entry-split-first', '1'),
  })
  within(splitGroup(main)).getByRole('slider', {
    name: en('strata-entry-split-first', '2'),
  })
  expect(splitSliders(main)).toHaveLength(2)
})

test('109 SG109.6: with fewer than two cards checked the field is gone and the save sends null for a key the file holds', async () => {
  const { bff, main } = await opened({ gpu: '0', 'layer-split': '26' })
  expect(
    within(main).queryByRole('group', { name: en('strata-entry-layer-split') }),
  ).toBeNull()
  dirty(main)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ kv: 'q4_0', 'layer-split': null })
})

test('109 SG109.6: checking a second card draws the group, unchecking it removes it', async () => {
  const { main } = await opened({ gpu: '0' })
  fireEvent.click(cardBox(main, 1))
  expect(splitSliders(main)).toHaveLength(1)
  fireEvent.click(cardBox(main, 1))
  expect(
    within(main).queryByRole('group', { name: en('strata-entry-layer-split') }),
  ).toBeNull()
})

test('109 SG109.7: a boundary slider reads the file value, between 2 and L - 1, with its bounds and value shown', async () => {
  const { main } = await opened({ gpu: '1,0', 'layer-split': '26' })
  const [slider] = splitSliders(main)
  expect(slider!.value).toBe('26')
  expect(slider!.getAttribute('min')).toBe('2')
  expect(slider!.getAttribute('max')).toBe('47')
  const group = splitGroup(main)
  const hidden = [...group.querySelectorAll('[aria-hidden="true"]')].map(
    (e) => e.textContent,
  )
  expect(hidden, 'min and max at the track ends').toEqual(
    expect.arrayContaining(['2', '47']),
  )
  expect(slider!.getAttribute('aria-valuetext')).toBe(
    en('strata-entry-split-valuetext', '26', '1', '0', '25', '0'),
  )
})

test('109 SG109.7: L is blockCount minus the MTP heads', async () => {
  const { main } = await opened(
    { gpu: '0,1', 'layer-split': '26' },
    { modelInfo: facts(50, 2) },
  )
  expect(splitSliders(main)[0]!.getAttribute('max')).toBe('47')
})

test('109 SG109.7: the split is told card by card and follows the slider', async () => {
  const { main } = await opened({ gpu: '1,0', 'layer-split': '26' })
  const lines = () =>
    [...splitGroup(main).querySelectorAll('ul.plain > li')].map(
      (e) => e.textContent,
    )
  const line = (s: number) => [
    en('strata-entry-split-line', '1', '0', `${s - 1}`, `${s}`),
    en('strata-entry-split-line', '0', `${s}`, '47', `${48 - s}`),
  ]
  expect(lines()).toEqual(line(26))
  slide(splitSliders(main)[0]!, 30)
  expect(splitSliders(main)[0]!.value).toBe('30')
  expect(lines()).toEqual(line(30))
})

test('109 SG109.7: three cards: each boundary is bounded by its neighbours', async () => {
  const { main } = await opened({ gpu: '0,1,2', 'layer-split': '10,20' })
  const [a, b] = splitSliders(main)
  expect([a!.getAttribute('min'), a!.getAttribute('max')]).toEqual(['2', '46'])
  expect([b!.getAttribute('min'), b!.getAttribute('max')]).toEqual(['11', '47'])
  expect(a!.value).toBe('10')
  expect(b!.value).toBe('20')
  expect(
    [...splitGroup(main).querySelectorAll('ul.plain > li')].map(
      (e) => e.textContent,
    ),
  ).toEqual([
    en('strata-entry-split-line', '0', '0', '9', '10'),
    en('strata-entry-split-line', '1', '10', '19', '10'),
    en('strata-entry-split-line', '2', '20', '47', '28'),
  ])
  slide(a!, 15)
  expect(splitSliders(main)[1]!.getAttribute('min')).toBe('16')
})

test('109 SG109.8: the Default box ticked: sliders disabled at the even split, the words in the value text', async () => {
  const { main } = await opened({ gpu: '0,1' })
  const [slider] = splitSliders(main)
  expect(slider!.disabled).toBe(true)
  expect(slider!.value).toBe('24')
  expect(slider!.getAttribute('aria-valuetext')).toBe(
    en('strata-entry-split-auto'),
  )
  expect(splitGroup(main).textContent).toContain(en('strata-entry-split-auto'))
})

test('109 SG109.8: three cards ticked: the thumbs sit at round(L x (i + 1) / n)', async () => {
  const { main } = await opened({ gpu: '0,1,2' })
  expect(splitSliders(main).map((s) => s.value)).toEqual(['16', '32'])
})

test('109 SG109.8: unticking enables the sliders at the even split, and ticking again keeps where the thumb was held', async () => {
  const { main } = await opened({ gpu: '0,1' })
  fireEvent.click(splitBox(main))
  expect(splitSliders(main)[0]!.disabled).toBe(false)
  expect(splitSliders(main)[0]!.value).toBe('24')
  slide(splitSliders(main)[0]!, 30)
  fireEvent.click(splitBox(main))
  expect(splitSliders(main)[0]!.disabled).toBe(true)
  fireEvent.click(splitBox(main))
  expect(splitSliders(main)[0]!.value).toBe('30')
})

test('109 SG109.8: unticking marks the field changed', async () => {
  const { main } = await opened({ gpu: '0,1' })
  fireEvent.click(splitBox(main))
  expect(
    within(splitGroup(main)).getByText(en('field-changed')),
    'the changed mark',
  ).toBeDefined()
})

test('109 SG109.9: with no layer count there is no slider: a number field per boundary and the line saying why', async () => {
  const { main } = await opened(
    { gpu: '0,1,2', 'layer-split': '10,20' },
    { modelInfo: undefined },
  )
  const group = splitGroup(main)
  expect(within(group).queryAllByRole('slider')).toHaveLength(0)
  const first = within(group).getByRole('textbox', {
    name: en('strata-entry-split-first', '1'),
  }) as HTMLInputElement
  within(group).getByRole('textbox', {
    name: en('strata-entry-split-first', '2'),
  })
  expect(first.getAttribute('inputmode')).toBe('numeric')
  expect(first.value).toBe('10')
  within(group).getByText(en('strata-entry-split-no-count'))
})

test('109 SG109.9: a number below 2 is refused on Save, on its field, and nothing is sent', async () => {
  const { bff, main } = await opened(
    { gpu: '0,1', 'layer-split': '26' },
    { modelInfo: undefined },
  )
  const field = within(splitGroup(main)).getByRole('textbox', {
    name: en('strata-entry-split-first', '1'),
  })
  fireEvent.change(field, { target: { value: '1' } })
  save(main)
  await within(main).findByText(en('strata-entry-split-rising'))
  expect(field.getAttribute('aria-invalid')).toBe('true')
  expect(bff.to('PUT', ENTRY_PATH)).toHaveLength(0)
})

test('109 SG109.9: a number not above the one before is refused on Save', async () => {
  const { bff, main } = await opened(
    { gpu: '0,1,2', 'layer-split': '10,20' },
    { modelInfo: undefined },
  )
  const second = within(splitGroup(main)).getByRole('textbox', {
    name: en('strata-entry-split-first', '2'),
  })
  fireEvent.change(second, { target: { value: '10' } })
  save(main)
  await within(main).findByText(en('strata-entry-split-rising'))
  expect(second.getAttribute('aria-invalid')).toBe('true')
  expect(bff.to('PUT', ENTRY_PATH)).toHaveLength(0)
})

test('109 SG109.9: rising numbers are sent joined by a comma', async () => {
  const { bff, main } = await opened(
    { gpu: '0,1,2', 'layer-split': '10,20' },
    { modelInfo: undefined },
  )
  fireEvent.change(
    within(splitGroup(main)).getByRole('textbox', {
      name: en('strata-entry-split-first', '2'),
    }),
    { target: { value: '30' } },
  )
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ 'layer-split': '10,30' })
})

test('109 SG109.10: unticked, the sliders are sent joined by a comma; ticked, null', async () => {
  const { bff, main } = await opened({ gpu: '0,1,2', 'layer-split': '10,20' })
  slide(splitSliders(main)[0]!, 12)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ 'layer-split': '12,20' })
})

test('109 SG109.10: ticking the box sends null for a key the file holds', async () => {
  const { bff, main } = await opened({ gpu: '0,1', 'layer-split': '26' })
  fireEvent.click(splitBox(main))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ 'layer-split': null })
})

test('109 SG109.10: a card checked or unchecked while unticked redraws the boundaries at the even split', async () => {
  const { main } = await opened({ gpu: '0,1', 'layer-split': '30' })
  expect(splitSliders(main)[0]!.value).toBe('30')
  fireEvent.click(cardBox(main, 2))
  expect(splitSliders(main).map((s) => s.value)).toEqual(['16', '32'])
})

test('109 SG109.10: Move keeps the boundaries, they belong to positions', async () => {
  const { main } = await opened({ gpu: '0,1', 'layer-split': '30' })
  fireEvent.click(move(rowOf(main, 0), 'down'))
  expect(splitSliders(main)[0]!.value).toBe('30')
  expect(splitGroup(main).textContent).toContain(
    en('strata-entry-split-line', '1', '0', '29', '30'),
  )
})

test('109 SG109.10: a file auto reads as ticked and is sent unchanged unless touched', async () => {
  const { bff, main } = await opened({ gpu: '0,1', 'layer-split': 'auto' })
  expect(splitBox(main).checked).toBe(true)
  dirty(main)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ kv: 'q4_0' })
})

test('109 SG109.10: a file value the cards cannot hold shows its line, the box unticked, the thumbs at the even split, sent unchanged', async () => {
  const { bff, main } = await opened({ gpu: '0,1', 'layer-split': '10,20' })
  within(main).getByText(en('strata-entry-split-unreadable', '10,20'))
  expect(splitBox(main).checked).toBe(false)
  expect(splitSliders(main)[0]!.value).toBe('24')
  dirty(main)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ kv: 'q4_0' })
})

test('109 SG109.10: a value not rising is unreadable too, and a slider replaces it', async () => {
  const { bff, main } = await opened({ gpu: '0,1,2', 'layer-split': '20,10' })
  within(main).getByText(en('strata-entry-split-unreadable', '20,10'))
  slide(splitSliders(main)[0]!, 14)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ 'layer-split': '14,32' })
})

// ── Expert cache ────────────────────────────────────────────────────────

test('109 SG109.11: the expert cache is the Default box, the number field, then a slider 0 to blockCount x expertCount', async () => {
  const { main } = await opened({ 'expert-cache': '5000' })
  const group = expertGroup(main)
  const box = expertBox(main)
  const field = expertField(main)
  const slider = expertSlider(main)
  expect(box.checked).toBe(false)
  expect(field.value).toBe('5000')
  expect(field.getAttribute('inputmode')).toBe('numeric')
  expect(slider.value).toBe('5000')
  expect(slider.getAttribute('min')).toBe('0')
  expect(slider.getAttribute('max')).toBe(`${MAX_EXPERTS}`)
  expect(slider.getAttribute('step')).toBe('1')
  expect(
    before(box, field) && before(field, slider),
    'box, field, slider',
  ).toBe(true)
  const hidden = [...group.querySelectorAll('[aria-hidden="true"]')].map(
    (e) => e.textContent,
  )
  expect(hidden).toEqual(expect.arrayContaining(['0', `${MAX_EXPERTS}`]))
  expect(slider.getAttribute('aria-valuetext')).toBe(
    en('strata-entry-expert-valuetext', '5000', `${MAX_EXPERTS}`),
  )
})

test('109 SG109.11: the maximum counts the layers without the MTP heads', async () => {
  const { main } = await opened(
    { 'expert-cache': '100' },
    { modelInfo: facts(50, 2) },
  )
  expect(expertSlider(main).getAttribute('max')).toBe(`${MAX_EXPERTS}`)
})

test('109 SG109.11: moving the slider writes its value into the field, and the field is sent', async () => {
  const { bff, main } = await opened({ 'expert-cache': '5000' })
  slide(expertSlider(main), 7000)
  expect(expertField(main).value).toBe('7000')
  expect(bff.to('PUT', ENTRY_PATH), 'a slide writes nothing').toHaveLength(0)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ 'expert-cache': '7000' })
})

test('109 SG109.11: a number typed is read into the slider, clamped to its range', async () => {
  const { main } = await opened({ 'expert-cache': '5000' })
  fireEvent.change(expertField(main), { target: { value: '99999' } })
  expect(expertSlider(main).value).toBe(`${MAX_EXPERTS}`)
  fireEvent.change(expertField(main), { target: { value: '300' } })
  expect(expertSlider(main).value).toBe('300')
})

test('109 SG109.11: typing auto leaves the slider where it was', async () => {
  const { main } = await opened({ 'expert-cache': '5000' })
  fireEvent.change(expertField(main), { target: { value: 'auto' } })
  expect(expertField(main).value).toBe('auto')
  expect(expertSlider(main).value).toBe('5000')
})

test('109 SG109.12: the Default box ticked: the field disabled showing 0, the slider disabled at 0 with the default words', async () => {
  const { main } = await opened({})
  expect(expertBox(main).checked).toBe(true)
  expect(expertField(main).disabled).toBe(true)
  expect(expertField(main).value).toBe('0')
  expect(expertSlider(main).disabled).toBe(true)
  expect(expertSlider(main).value).toBe('0')
  expect(expertSlider(main).getAttribute('aria-valuetext')).toBe(
    en('strata-entry-expert-none'),
  )
})

test('109 SG109.12: a file value auto: the box unticked, the field auto, the slider disabled at the middle with the auto words', async () => {
  const { bff, main } = await opened({ 'expert-cache': 'auto' })
  expect(expertBox(main).checked).toBe(false)
  expect(expertField(main).value).toBe('auto')
  expect(expertSlider(main).disabled).toBe(true)
  expect(expertSlider(main).value).toBe(`${MAX_EXPERTS / 2}`)
  expect(expertSlider(main).getAttribute('aria-valuetext')).toBe(
    en('strata-entry-expert-auto'),
  )
  dirty(main)
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff), 'auto is sent unchanged').toEqual({ kv: 'q4_0' })
})

test('109 SG109.12: unticking the box lets the number be set, and ticking it back sends null', async () => {
  const { bff, main } = await opened({ 'expert-cache': '5000' })
  fireEvent.click(expertBox(main))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(sent(bff)).toEqual({ 'expert-cache': null })
})

test('109 SG109.13: with no model facts the expert cache is the number field with its box, no slider', async () => {
  const { main } = await opened(
    { 'expert-cache': '5000' },
    { modelInfo: undefined },
  )
  const group = expertGroup(main)
  expect(within(group).queryAllByRole('slider')).toHaveLength(0)
  expect(expertField(main).value).toBe('5000')
  expect(expertBox(main).checked).toBe(false)
})

test('109 SG109.13: a model that is not a mixture of experts has no slider either', async () => {
  const { main } = await opened(
    { 'expert-cache': '5000' },
    { modelInfo: facts(48, 0, false, 0) },
  )
  expect(within(expertGroup(main)).queryAllByRole('slider')).toHaveLength(0)
  expect(expertField(main).value).toBe('5000')
})

// ── Errors and focus ────────────────────────────────────────────────────

/** A save answered with a 422 on `field`. */
function refuse(field: string): BffOptions {
  return {
    instanceProfileModelSave: () =>
      reply(422, { key: 'strata-gpu-list', args: ['x'], field }),
  }
}

test('109 SG109.15: a 422 on gpu marks and focuses the first checkbox', async () => {
  const { main } = await opened({ gpu: '1,0' }, refuse('gpu'))
  fireEvent.click(cardBox(main, 2))
  save(main)
  await within(main).findByText(en('api-strata-gpu-list', 'x'))
  const first = gpuRows(main)[0]!.querySelector('input')!
  expect(first.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(first))
})

test('109 SG109.15: a 422 on layer-split marks and focuses the first slider', async () => {
  const { main } = await opened(
    { gpu: '0,1,2', 'layer-split': '10,20' },
    refuse('layer-split'),
  )
  slide(splitSliders(main)[0]!, 12)
  save(main)
  await within(main).findByText(en('api-strata-gpu-list', 'x'))
  await waitFor(() =>
    expect(document.activeElement).toBe(splitSliders(main)[0]),
  )
  expect(splitSliders(main)[0]!.getAttribute('aria-invalid')).toBe('true')
})

test('109 SG109.15: a 422 on layer-split with the box ticked focuses the box', async () => {
  const { main } = await opened({ gpu: '0,1' }, refuse('layer-split'))
  dirty(main)
  save(main)
  await within(main).findByText(en('api-strata-gpu-list', 'x'))
  await waitFor(() => expect(document.activeElement).toBe(splitBox(main)))
})

test('109 SG109.15: a 422 on expert-cache marks and focuses the number field', async () => {
  const { main } = await opened(
    { 'expert-cache': '5000' },
    refuse('expert-cache'),
  )
  slide(expertSlider(main), 6000)
  save(main)
  await within(main).findByText(en('api-strata-gpu-list', 'x'))
  await waitFor(() => expect(document.activeElement).toBe(expertField(main)))
  expect(expertField(main).getAttribute('aria-invalid')).toBe('true')
})

test('109 SG109.15: a 422 on expert-cache with the box ticked focuses the box', async () => {
  const { main } = await opened({}, refuse('expert-cache'))
  dirty(main)
  save(main)
  await within(main).findByText(en('api-strata-gpu-list', 'x'))
  await waitFor(() => expect(document.activeElement).toBe(expertBox(main)))
})

test('109 SG109.15: a check, a move and a slide write nothing', async () => {
  const { bff, main } = await opened({ gpu: '0,1', 'layer-split': '30' })
  fireEvent.click(cardBox(main, 2))
  fireEvent.click(move(rowOf(main, 0), 'down'))
  slide(splitSliders(main)[0]!, 20)
  await waitFor(() => expect(splitSliders(main)[0]!.value).toBe('20'))
  expect(bff.to('PUT', ENTRY_PATH)).toHaveLength(0)
})

// ── Layout (designer review of SG2: R1.1 to R1.3, advice 3) ─────────────

/** The `span.range-track` of a range input: the min, the input, the max. */
function trackOf(slider: HTMLElement): HTMLElement {
  const track = slider.parentElement!
  expect(track.matches('span.range-track'), 'the input sits in a track').toBe(
    true,
  )
  return track
}

function expectEnds(track: HTMLElement, min: string, max: string) {
  const kids = [...track.children] as HTMLElement[]
  expect(kids).toHaveLength(3)
  expect(kids[0]!.getAttribute('aria-hidden')).toBe('true')
  expect(kids[0]!.textContent).toBe(min)
  expect(kids[1]!.matches('input[type="range"]')).toBe(true)
  expect(kids[2]!.getAttribute('aria-hidden')).toBe('true')
  expect(kids[2]!.textContent).toBe(max)
}

test('109 SG109.7: each layer split slider sits with its min and max in one span.range-track', async () => {
  const { main } = await opened({ gpu: '0,1,2', 'layer-split': '10,20' })
  const [a, b] = splitSliders(main)
  expectEnds(trackOf(a!), '2', '46')
  expectEnds(trackOf(b!), '11', '47')
})

test('109 SG109.11: the expert cache slider sits with its 0 and its max in one span.range-track', async () => {
  const { main } = await opened({ 'expert-cache': '5000' })
  expectEnds(trackOf(expertSlider(main)), '0', `${MAX_EXPERTS}`)
})

/** The item before a slider's track: a wrapper span holding the label and the
 * value's own span, no punctuation added. */
function joinedItem(slider: HTMLElement) {
  const item = trackOf(slider).previousElementSibling as HTMLElement
  expect(item, 'an item before the track').not.toBeNull()
  expect(item.tagName).toBe('SPAN')
  const label = item.querySelector('label')
  expect(label, 'the label is in the item').not.toBeNull()
  const spans = [...item.children].filter((e) => e.tagName === 'SPAN')
  expect(spans, "the value's own span").toHaveLength(1)
  expect(item.textContent, 'no punctuation added').not.toMatch(/[:;,.]/)
  return { item, label: label!, value: spans[0]! }
}

test("109 SG109.7: a layer split slider's value is joined to its label as one item before the track", async () => {
  const { main } = await opened({ gpu: '1,0', 'layer-split': '26' })
  const slider = splitSliders(main)[0]!
  const { label, value } = joinedItem(slider)
  expect(label.textContent).toBe(en('strata-entry-split-first', '0'))
  expect(value.textContent).toBe('26')
  expect(before(label, value)).toBe(true)
  expect(
    within(splitGroup(main)).getByRole('slider', {
      name: en('strata-entry-split-first', '0'),
    }),
    'the label is still the accessible name',
  ).toBe(slider)
})

test('109 SG109.8: ticked, the joined item holds the label and the auto words', async () => {
  const { main } = await opened({ gpu: '0,1' })
  const { value } = joinedItem(splitSliders(main)[0]!)
  expect(value.textContent).toBe(en('strata-entry-split-auto'))
})

test('109 SG109.6: each boundary is its own block, one per slider', async () => {
  const { main } = await opened({ gpu: '0,1,2', 'layer-split': '10,20' })
  const group = splitGroup(main)
  const blocks = splitSliders(main).map((slider) => {
    const block = trackOf(slider).parentElement!
    expect(block, 'inside the group, not the group').not.toBe(group)
    expect(group.contains(block)).toBe(true)
    expect(block.querySelectorAll('input[type="range"]')).toHaveLength(1)
    return block
  })
  expect(new Set(blocks).size).toBe(2)
})

test('109 SG109.7: the split line is a plain list, one li per card', async () => {
  const { main } = await opened({ gpu: '1,0', 'layer-split': '26' })
  const lis = [...splitGroup(main).querySelectorAll('ul.plain > li')]
  expect(lis.map((e) => e.textContent)).toEqual([
    en('strata-entry-split-line', '1', '0', '25', '26'),
    en('strata-entry-split-line', '0', '26', '47', '22'),
  ])
})

// ── 120 FU120.3: the value is bold and the track keeps its own line ─────

test('120 FU120.3: the split value is a span with class range-value, after the label inside the wrapper, and the label text is unchanged', async () => {
  const { main } = await opened({ gpu: '0,1,2', 'layer-split': '10,20' })
  const [a] = splitSliders(main)
  const item = trackOf(a!).previousElementSibling as HTMLElement
  const value = item.querySelector('span.range-value')
  expect(value, 'the value carries range-value').not.toBeNull()
  expect(value!.textContent).toBe('10')
  const label = item.querySelector('label')!
  expect(label.textContent).toBe(en('strata-entry-split-first', '1'))
  expect(
    label.compareDocumentPosition(value!) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('120 FU120.3: ticking Default keeps the value in a range-value span (the word replaces the number)', async () => {
  const { main } = await opened({ gpu: '0,1,2' })
  const [a] = splitSliders(main)
  const item = trackOf(a!).previousElementSibling as HTMLElement
  expect(item.querySelector('span.range-value')!.textContent).toBe(
    en('strata-entry-split-auto'),
  )
})

test('120 FU120.3: the stylesheet gives .range-value font-weight 600 and --space-2 before it, and .range-block > .range-track its own line (flex-basis 100%)', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const body = (sel: string): string => {
    const m = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].find((x) =>
      x[1]!
        .split(',')
        .map((s) => s.replace(/\s+/g, ' ').trim())
        .some((one) =>
          sel === '.range-value' ? one.endsWith(sel) : one === sel,
        ),
    )
    expect(m, sel).toBeTruthy()
    return m![2]!
  }
  const val = (b: string, p: string) =>
    new RegExp(`(?:^|[;\\s])${p}\\s*:\\s*([^;]+)`).exec(b)?.[1]?.trim()
  const value = body('.range-value')
  expect(val(value, 'font-weight')).toBe('600')
  expect(value).toMatch(/var\(--space-2\)/)
  const track = body('.range-block > .range-track')
  expect(val(track, 'flex-basis')).toBe('100%')
})
