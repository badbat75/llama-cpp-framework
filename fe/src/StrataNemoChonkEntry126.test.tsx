// Brief 126 (fe/briefs/126-nemochonk-web-ui.md), slice NM4c: the Strata
// configuration of a `nemochonk` model, plus the `conversation-cache-min-free-mib`
// row of the shapes that take it. Names `126 NM126.n:`; `126 min-free:` and
// `126 whole:` are the coordinator's two additions. New English is literal here.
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
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const PROFILE = 'strata-ip'
const SERVER = 'strata-edge'
const ORIGINAL = 'strata-a'
const ENTRY = 'a1b2c3d4'
const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${ENTRY}`

const PROBE = {
  probedAt: '2026-11-20T09:14:03Z',
  devices: [0, 1].map((n) => ({
    id: `ROCm${n}`,
    name: 'AMD Radeon AI PRO R9700',
    backend: 'ROCm',
    totalMib: 32624,
    freeMib: 32000,
  })),
}

const L = {
  gpu: () => en('strata-entry-gpu'),
  replicas: () => en('strata-entry-replicas'),
  context: () => en('strata-entry-context'),
  kv: () => en('strata-entry-kv'),
  split: () => en('strata-entry-layer-split'),
  convMib: () => en('strata-entry-conv-mib'),
  convSlots: () => en('strata-entry-conv-slots'),
  minFree: () => 'Free RAM to keep',
  ram: () => 'RAM for experts',
  mmap: () => en('strata-entry-mmap'),
  vision: () => en('strata-entry-vision-label'),
}

const HINT = {
  gpu: 'The card this model runs on. This program uses one card: check more only to run a copy on each with Replicas.\ndefault = one card, the first that can run the model.\nKey: gpu',
  context:
    "The largest context the engine holds, in tokens. The model takes up to 1048576; Strata's own setup uses 131072.\ndefault = 8192 (the engine's own).\nKey: max-context (flag --ctx)",
  convMib:
    "RAM for parked conversations, in MiB. Going back to a parked conversation does not read it all again.\ndefault = off (the engine's own).\nKey: conversation-cache-mib (flag --conversation-cache-mib)",
  convSlots:
    "How many conversations can be parked at once. It has no effect while the conversation cache size is off.\ndefault = 12 (the engine's own).\nKey: conversation-cache-slots (flag --conversation-cache-slots)",
  ram: "RAM set aside at the start for the experts the card has no room for, in GiB. With 0 they are read from the pack when needed: slower, but the RAM stays free for parked conversations.\ndefault = 0, the framework's.\nKey: ram-gib (flag --ram-gib)",
}
const ONE_CARD =
  'The model runs on one of the checked cards. The others are used only by Replicas.'
const FILLS =
  'This is not a limit: above 0 the engine also loads the remaining experts into free RAM, until about 4 GiB is left. Use 0 to keep the RAM for parked conversations.'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

type Values = Record<string, string | null>

/** The configuration page; `shape` null: the model profile's read fails. */
async function page(
  shape: string | null,
  values: Values = {},
  options: BffOptions = {},
) {
  const none = Object.fromEntries(
    Object.keys(instanceProfileModelEntryDoc().values).map((k) => [k, null]),
  )
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  const listed = { engine: 'strata', engineAvailable: true }
  const bff = fakeBff({
    instanceProfiles: [
      {
        ...listed,
        id: PROFILE,
        server: SERVER,
        models: [ORIGINAL],
        usedBy: [],
      },
    ],
    serverProfiles: [{ ...listed, id: SERVER, tags: [] }],
    modelProfiles: [{ ...listed, id: ORIGINAL, usedBy: [PROFILE], model: '' }],
    profileNames: {
      server: { [SERVER]: 'Edge' },
      instance: { [PROFILE]: 'Strata' },
      model: { [ORIGINAL]: ORIGINAL },
    },
    devices: PROBE,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [
          {
            id: ENTRY,
            name: 'Nemo',
            keys: 3,
            enabled: true,
            shadowOf: null,
          },
        ],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { ...none, ...values },
          {
            ...listed,
            profile: PROFILE,
            server: SERVER,
            model: ENTRY,
            name: 'Nemo',
            shadowOf: { id: ORIGINAL, name: ORIGINAL },
            enabled: true,
            revision: 'r-nm4c',
          },
        ),
      ),
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r2', running: [], notConverged: [] }),
    serverProfile: () =>
      reply(200, {
        ...listed,
        id: SERVER,
        values: { Backend: 'hip' },
        revision: 'r-s1',
        usedBy: [],
        tags: [],
        backends: ['hip'],
      }),
    modelProfile: () =>
      shape === null
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, {
            ...listed,
            id: ORIGINAL,
            name: ORIGINAL,
            values: shape === 'default' ? {} : { shape },
            projectUrl: null,
            revision: 'r-m1',
            usedBy: [],
            tags: [],
            shadows: [],
          }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  await quiet(bff)
  for (const toggle of main.querySelectorAll<HTMLElement>(
    'h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(toggle)
  return { bff, main }
}

const rowOf = (main: HTMLElement, name: string) =>
  within(main).queryByRole('group', { name, hidden: true })
const group = (main: HTMLElement, name: string) =>
  within(main).getByRole('group', { name })
const boxOf = (main: HTMLElement, name: string) =>
  within(group(main, name)).getByRole('checkbox', {
    name: new RegExp(`^(${en('option-default')}|${en('field-default')})$`),
  }) as HTMLInputElement
const textOf = (main: HTMLElement, name: string) =>
  within(group(main, name)).getByRole('textbox', { name }) as HTMLInputElement
const selectOf = (main: HTMLElement, name: string) =>
  within(group(main, name)).getByRole('combobox', {
    name,
  }) as HTMLSelectElement
const describedText = (el: HTMLElement) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
const flat = (hint: string) => hint.replaceAll('\n', '')
const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })
const save = (main: HTMLElement) =>
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
const puts = (bff: Awaited<ReturnType<typeof page>>['bff']) =>
  bff.to('PUT', ENTRY_PATH).map((p) => (p.body as { values: Values }).values)
async function saved(main: HTMLElement) {
  save(main)
  await within(main).findByText(en('save-saved'))
}
function inOrder(main: HTMLElement, names: string[]) {
  const rows = names.map((name) => group(main, name))
  rows.slice(1).forEach((row, i) => {
    expect(
      rows[i]!.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING,
      `${names[i + 1]} follows ${names[i]}`,
    ).toBeTruthy()
  })
}

/** Save is refused on the page with the shape's words on the control. */
async function refused(
  bff: Awaited<ReturnType<typeof page>>['bff'],
  main: HTMLElement,
  key: string,
  shape: string,
  control: () => HTMLElement,
) {
  save(main)
  await within(main).findByText(en('api-strata-shape-key', key, shape))
  expect(puts(bff), 'no request').toEqual([])
  expect(control().getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(control()))
}

test('126 NM126.13: on nemochonk the rows, their page order, defaults, units, untick starts and hints, and no other row', async () => {
  const { main } = await page('nemochonk')
  inOrder(main, [
    L.gpu(),
    L.replicas(),
    L.context(),
    L.convMib(),
    L.convSlots(),
    L.ram(),
    L.vision(),
  ])
  for (const name of [
    L.kv(),
    L.split(),
    en('strata-entry-prefill'),
    en('strata-entry-expert-cache'),
    en('strata-entry-reserve'),
    L.minFree(),
    L.mmap(),
    en('strata-entry-adapt-every'),
    en('strata-entry-adapt-swaps'),
  ])
    expect(rowOf(main, name), `${name} is absent`).toBeNull()
  expect(
    within(main).queryByRole('button', {
      name: en('strata-entry-adaptive'),
    }),
  ).toBeNull()
  expect(group(main, L.gpu()).textContent).toContain(flat(HINT.gpu))
  expect(group(main, L.convMib()).textContent).toContain(
    en('field-default-words-off'),
  )
  for (const [name, hint, shown, start, unit] of [
    [L.context(), HINT.context, '8192', '8192', 'tokens'],
    [L.convMib(), HINT.convMib, null, '', 'MiB'],
    [L.convSlots(), HINT.convSlots, '12', '12', null],
    [L.ram(), HINT.ram, '0', '0', 'GiB'],
  ] as const) {
    expect(group(main, name).textContent, name).toContain(flat(hint))
    expect(boxOf(main, name).checked, name).toBe(true)
    if (shown !== null) expect(textOf(main, name).value, name).toBe(shown)
    fireEvent.click(boxOf(main, name))
    expect(textOf(main, name).value, `${name} unticked`).toBe(start)
    if (unit !== null)
      expect(describedText(textOf(main, name)), name).toContain(unit)
  }
})

test.each(['default', 'q4_lite', 'hy4', 'inkling2'])(
  '126 NM126.14: on shape %s there is no RAM for experts row',
  async (shape) => {
    const { main } = await page(shape)
    expect(rowOf(main, L.context())).not.toBeNull()
    expect(rowOf(main, L.ram())).toBeNull()
  },
)

test('126 NM126.14: on a shape that cannot be read, RAM for experts and the free-RAM row are drawn', async () => {
  const { main } = await page(null)
  expect(rowOf(main, L.ram())).not.toBeNull()
  expect(rowOf(main, L.minFree())).not.toBeNull()
})

test.each(['default', 'hy4'])(
  '126 NM126.15: a held ram-gib = 0 on %s is drawn and marked, refuses Save, and ticking default clears it',
  async (shape) => {
    const { bff, main } = await page(shape, { 'ram-gib': '0' })
    expect(describedText(textOf(main, L.ram()))).toContain(
      en('strata-shape-not-taken-default', shape),
    )
    fireEvent.click(boxOf(main, L.context()))
    type(textOf(main, L.context()), '4096')
    await refused(bff, main, 'ram-gib', shape, () => textOf(main, L.ram()))
    fireEvent.click(boxOf(main, L.ram()))
    await saved(main)
    expect(puts(bff)).toEqual([{ 'ram-gib': null, 'max-context': '4096' }])
  },
)

test.each(['bf16', 'q8_0'])(
  '126 NM126.16: a held kv = %s on nemochonk is shown, marked as not taken, refused, and cleared as null',
  async (kv) => {
    const { bff, main } = await page('nemochonk', { kv })
    const select = selectOf(main, L.kv())
    expect(select.options[select.selectedIndex]?.textContent).toBe(kv)
    expect(describedText(select)).toContain(
      en('strata-shape-not-taken-default', 'nemochonk'),
    )
    expect(group(main, L.kv()).textContent).not.toContain(
      'does not take the format',
    )
    await refused(bff, main, 'kv', 'nemochonk', () => selectOf(main, L.kv()))
    fireEvent.click(boxOf(main, L.kv()))
    await saved(main)
    expect(puts(bff)).toEqual([{ kv: null }])
  },
)

test('126 NM126.17: a held layer-split with two cards on nemochonk is drawn, marked, refused, and cleared', async () => {
  const { bff, main } = await page('nemochonk', {
    gpu: '0,1',
    'layer-split': '24',
  })
  const row = group(main, L.split())
  expect(
    within(row).getByText(en('strata-shape-not-taken-default', 'nemochonk')),
  ).toBeDefined()
  save(main)
  await within(main).findByText(
    en('api-strata-shape-key', 'layer-split', 'nemochonk'),
  )
  expect(puts(bff)).toEqual([])
  fireEvent.click(boxOf(main, L.split()))
  await saved(main)
  expect(puts(bff)).toEqual([{ 'layer-split': null }])
})

test.each([
  ['auto with two cards', { gpu: '0,1', 'layer-split': 'auto' }, {}],
  [
    'a split with one card',
    { gpu: '0', 'layer-split': '24' },
    { 'layer-split': null },
  ],
])(
  '126 NM126.17: on nemochonk, %s draws no Layer split row and refuses nothing',
  async (_n, values, dropped) => {
    const { bff, main } = await page('nemochonk', values)
    expect(rowOf(main, L.split())).toBeNull()
    fireEvent.click(boxOf(main, L.context()))
    await saved(main)
    expect(puts(bff)).toEqual([{ 'max-context': '8192', ...dropped }])
  },
)

test('126 NM126.18: on nemochonk two checked cards carry the one-card line and no first or last role; one card carries none', async () => {
  const { main } = await page('nemochonk', { gpu: '0,1' })
  const gpus = group(main, L.gpu())
  expect(describedText(gpus)).toContain(ONE_CARD)
  expect(gpus.textContent).not.toContain(en('strata-entry-card-first'))
  expect(gpus.textContent).not.toContain(en('strata-entry-card-last'))
  expect(
    within(gpus).getAllByRole('button', {
      name: new RegExp(en('model-profile-gpu-move-up')),
    }),
  ).toHaveLength(2)
  fireEvent.click(within(gpus).getAllByRole('checkbox')[1]!)
  expect(within(main).queryByText(ONE_CARD)).toBeNull()
})

test('126 NM126.19: the RAM note stands under an unticked number above 0, in the input description, and nowhere else', async () => {
  const { main } = await page('nemochonk', { 'ram-gib': '8' })
  expect(describedText(textOf(main, L.ram()))).toContain(FILLS)
  type(textOf(main, L.ram()), '0')
  expect(within(main).queryByText(FILLS)).toBeNull()
  type(textOf(main, L.ram()), '4')
  expect(within(main).queryByText(FILLS)).not.toBeNull()
  fireEvent.click(boxOf(main, L.ram()))
  expect(within(main).queryByText(FILLS)).toBeNull()
})

test.each([
  ['an unticked 0', {}, '0', '0'],
  ['a number with spaces', {}, ' 8 ', '8'],
  ['a ticked box over a held number', { 'ram-gib': '8' }, null, null],
])('126 NM126.20: %s is sent as ram-gib', async (_n, values, typed, sent) => {
  const { bff, main } = await page('nemochonk', values)
  fireEvent.click(boxOf(main, L.ram()))
  if (typed !== null) type(textOf(main, L.ram()), typed)
  await saved(main)
  expect(puts(bff)).toEqual([{ 'ram-gib': sent }])
})

test.each(['default', 'q4_lite'])(
  '126 min-free: on %s the row stands after the cache slots, ticked at 2560 MiB, with its hint; unticked it sends 2560',
  async (shape) => {
    const { bff, main } = await page(shape)
    inOrder(main, [L.convMib(), L.convSlots(), L.minFree(), L.mmap()])
    expect(boxOf(main, L.minFree()).checked).toBe(true)
    expect(textOf(main, L.minFree()).value).toBe('2560')
    expect(describedText(textOf(main, L.minFree()))).toContain('MiB')
    const text = group(main, L.minFree()).textContent
    expect(text).toMatch(/default = 2560/)
    expect(text).toContain('Key: conversation-cache-min-free-mib')
    fireEvent.click(boxOf(main, L.minFree()))
    expect(textOf(main, L.minFree()).value).toBe('2560')
    await saved(main)
    expect(puts(bff)).toEqual([{ 'conversation-cache-min-free-mib': '2560' }])
  },
)

test.each(['hy4', 'inkling2', 'nemochonk'])(
  '126 min-free: on %s an empty row is absent; a held one is marked, refused, and cleared as null',
  async (shape) => {
    const empty = await page(shape)
    expect(rowOf(empty.main, L.minFree())).toBeNull()
    cleanup()
    const { bff, main } = await page(shape, {
      'conversation-cache-min-free-mib': '100',
    })
    expect(describedText(textOf(main, L.minFree()))).toContain(
      en('strata-shape-not-taken-default', shape),
    )
    await refused(bff, main, 'conversation-cache-min-free-mib', shape, () =>
      textOf(main, L.minFree()),
    )
    fireEvent.click(boxOf(main, L.minFree()))
    await saved(main)
    expect(puts(bff)).toEqual([{ 'conversation-cache-min-free-mib': null }])
  },
)

test.each([
  ['max-context', L.context, 'default'],
  ['conversation-cache-mib', L.convMib, 'default'],
  ['conversation-cache-slots', L.convSlots, 'default'],
  ['conversation-cache-min-free-mib', L.minFree, 'default'],
  ['ram-gib', L.ram, 'nemochonk'],
])(
  '126 whole: a 422 not-whole-number-in-range of %s marks and focuses its field (NM126.20)',
  async (key, label, shape) => {
    const args = [key, '5', '0', '2147483647']
    const { main } = await page(
      shape,
      { [key]: '7' },
      {
        instanceProfileModelSave: () =>
          reply(422, { key: 'not-whole-number-in-range', args }),
      },
    )
    type(textOf(main, label()), '5')
    save(main)
    await within(main).findByText(en('api-not-whole-number-in-range', ...args))
    const input = textOf(main, label())
    expect(input.getAttribute('aria-invalid')).toBe('true')
    await waitFor(() => expect(document.activeElement).toBe(input))
  },
)

test('126 NM126.21: a refused row with a default box says to tick default', async () => {
  const { main } = await page('nemochonk', { kv: 'q8_0' })
  expect(group(main, L.kv()).textContent).toContain(
    'The nemochonk program does not take this setting. Tick default before saving.',
  )
  expect(group(main, L.kv()).textContent).not.toContain(
    'Clear it before saving',
  )
})

test('126 NM126.22: conversation cache size has no unit while ticked (off), MiB unticked; another shape keeps it ticked', async () => {
  const unit = (main: HTMLElement) =>
    group(main, L.convMib()).querySelector('.unit')?.textContent ?? null
  const other = await page('default')
  expect(unit(other.main), 'default shape, ticked').toBe('MiB')
  cleanup()
  const { main } = await page('nemochonk')
  expect(boxOf(main, L.convMib()).checked).toBe(true)
  expect(
    group(main, L.convMib()).querySelector('.default-words')?.textContent,
  ).toBe(en('field-default-words-off'))
  expect(unit(main), 'nemochonk, ticked').toBeNull()
  fireEvent.click(boxOf(main, L.convMib()))
  expect(unit(main), 'nemochonk, unticked').toBe('MiB')
})

test('126 NM126.23: the RAM note and the one-card line are small field hints, not muted text', async () => {
  const { main } = await page('nemochonk', { gpu: '0,1', 'ram-gib': '8' })
  for (const text of [FILLS, ONE_CARD])
    expect(within(main).getByText(text).className, text).toBe('field-hint')
})
