// Brief 109s (fe/briefs/109-strata-shapes.md), slice SH2c: the Strata model
// profile and the Strata configuration offer only the keys and kv formats the
// model's shape takes (hy4 takes native, max-context, kv; inkling2 adds
// vram-reserve-mib; default and q4_lite take every flag key; the kv lists are
// default fp16, int8, q4_0, k8v4; q4_lite adds fp8; hy4 fp16, q8, auto;
// inkling2 auto, fp16, fp8). Criteria SH2c.1 to SH2c.11; names `SH2c.n:`.
// The 320 px, 200 % text and probe parts are the UX check's (the five states
// `*-sh2c` of fe/ux/check.js). A test never drives a control whose box is
// ticked: it unticks first.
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
import { instanceProfileModelHref, modelProfileHref } from './route.ts'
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
const MODEL_HASH = '#/profiles/model/strata-a'
const MODEL_PATH = '/api/profiles/model/strata-a'
const NAMES = {
  server: { [SERVER]: 'Edge' },
  instance: { [PROFILE]: 'Strata' },
  model: { [ORIGINAL]: 'strata-a' },
}
const BASE = {
  pack: '/var/lib/private-ai/strata/packs/qwen',
  native: '/var/lib/private-ai/strata/models/qwen.gguf',
}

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

// ── Helpers ─────────────────────────────────────────────────────────────

type Values = Record<string, string | null>
type Puts = { to: (m: string, p: string) => { body: unknown }[] }

const putsOf = (bff: Puts, path: string) =>
  bff.to('PUT', path).map((p) => (p.body as { values: Values }).values)

/** The ids an element's aria-describedby names, as their texts. */
function linked(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? '')
}

/** A row's fieldset, or null; `hidden` reaches a folded card's rows. */
function rowOf(main: HTMLElement, key: string) {
  return within(main).queryByRole('group', { name: en(key), hidden: true })
}

const group = (main: HTMLElement, key: string) =>
  within(main).getByRole('group', { name: en(key) })
const boxOf = (main: HTMLElement, key: string) =>
  within(group(main, key)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
const selectOf = (main: HTMLElement, key: string) =>
  within(group(main, key)).getByRole('combobox', {
    name: en(key),
  }) as HTMLSelectElement
const textOf = (main: HTMLElement, key: string) =>
  within(group(main, key)).getByRole('textbox', {
    name: en(key),
  }) as HTMLInputElement

const texts = (s: HTMLSelectElement) =>
  [...s.options].map((o) => o.textContent ?? '')
const shown = (s: HTMLSelectElement) =>
  s.options[s.selectedIndex]?.textContent ?? ''

function choose(select: HTMLSelectElement, text: string) {
  const o = [...select.options].find((x) => x.textContent === text)
  expect(o, `the option ${text}`).toBeDefined()
  fireEvent.change(select, { target: { value: o!.value } })
}

const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })

const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })

/** Opens every folded card the page draws. */
function openAll(main: HTMLElement) {
  for (const toggle of main.querySelectorAll<HTMLElement>(
    'h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(toggle)
}

const notTaken = (shape: string) => en('strata-shape-not-taken', shape)
/** The same notice on a row with a default box (NM126.21). */
const notTakenBoxed = (shape: string) =>
  en('strata-shape-not-taken-default', shape)

// ── The model profile page ──────────────────────────────────────────────

function modelDoc(values: Record<string, string> = {}) {
  return {
    id: ORIGINAL,
    name: ORIGINAL,
    engine: 'strata',
    engineAvailable: true,
    values: { ...BASE, ...values },
    projectUrl: null,
    revision: 'r-strata-m1',
    usedBy: [],
    tags: [],
    shadows: [],
  }
}

async function modelPage(
  values: Record<string, string> = {},
  options: BffOptions = {},
) {
  startAt(MODEL_HASH)
  const bff = fakeBff({
    profileNames: { server: {}, instance: {}, model: { [ORIGINAL]: ORIGINAL } },
    modelProfile: () => reply(200, modelDoc(values)),
    modelProfileSave: () => reply(200, { revision: 'r2', running: false }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: en('strata-model-files') },
    { timeout: 1500 },
  )
  return { bff, main }
}

const M = {
  shape: 'strata-model-shape',
  pack: 'strata-model-pack',
  native: 'strata-model-native',
  ple: 'strata-model-ple',
  dense: 'strata-model-dense',
  mtp: 'strata-model-mtp',
  expert: 'strata-model-expert',
  expertSave: 'strata-model-expert-save',
  spec: 'strata-model-spec',
  specMinP: 'strata-model-spec-min-p',
}
/** The rows hy4 and inkling2 do not take (section 1's "no" cells). */
const NOT_TAKEN = [
  M.pack,
  M.ple,
  M.dense,
  M.mtp,
  M.expert,
  M.expertSave,
  M.spec,
  M.specMinP,
]
/** Rows that stay on every shape. */
const ALWAYS = [
  M.shape,
  'strata-model-arch',
  M.native,
  'strata-model-tokenizer',
  'strata-model-mmproj',
  'model-sampling-temperature',
  'model-sampling-effort',
]

test.each(['hy4', 'inkling2'])(
  'SH2c.1: on shape %s the empty rows the shape does not take are absent, and so is the Speculation card',
  async (shape) => {
    const { main } = await modelPage({ shape, pack: '' })
    for (const key of NOT_TAKEN)
      expect(rowOf(main, key), `${key} is absent`).toBeNull()
    expect(
      within(main).queryByRole('button', {
        name: en('strata-model-speculation'),
      }),
      'the Speculation card is absent',
    ).toBeNull()
    for (const key of ALWAYS)
      expect(rowOf(main, key), `${key} is drawn`).not.toBeNull()
  },
)

test.each([
  ['default (no shape key)', {}],
  ['q4_lite', { shape: 'q4_lite' }],
])('SH2c.1: on shape %s every row is drawn', async (_n, values) => {
  const { main } = await modelPage(values)
  for (const key of [...NOT_TAKEN, ...ALWAYS])
    expect(rowOf(main, key), `${key} is drawn`).not.toBeNull()
  expect(
    within(main).getByRole('button', { name: en('strata-model-speculation') }),
  ).toBeDefined()
})

test('SH2c.1: with the Shape box ticked (no shape key) every row is drawn, as today', async () => {
  const { main } = await modelPage()
  expect(boxOf(main, M.shape).checked).toBe(true)
  expect(rowOf(main, M.pack)).not.toBeNull()
  expect(rowOf(main, M.mtp)).not.toBeNull()
})

test.each(['hy4', 'inkling2'])(
  'SH2c.2: under the Shape select of %s a muted line names the fewer settings, in its aria-describedby',
  async (shape) => {
    const { main } = await modelPage({ shape })
    const line = within(main).getByText(en('strata-shape-fewer', shape))
    expect(linked(selectOf(main, M.shape))).toContain(line.textContent)
    expect(line.closest('fieldset')).toBe(group(main, M.shape))
  },
)

test.each([
  ['default', {}],
  ['q4_lite', { shape: 'q4_lite' }],
])('SH2c.2: shape %s shows no such line', async (_n, values) => {
  const { main } = await modelPage(values)
  expect(within(main).queryByText(/program takes fewer settings/)).toBeNull()
})

test('SH2c.3: changing the Shape from q4_lite to hy4 keeps and marks a held Pack folder and Draft window, drops the empty rows, and back restores every row; focus stays on the select, nothing is sent', async () => {
  const { bff, main } = await modelPage({ shape: 'q4_lite', spec: '4' })
  const select = selectOf(main, M.shape)
  select.focus()
  choose(select, 'hy4')
  expect(document.activeElement, 'focus stays on Shape').toBe(
    selectOf(main, M.shape),
  )
  expect(rowOf(main, M.mtp), 'empty Multi-token prediction is gone').toBeNull()
  expect(rowOf(main, M.ple)).toBeNull()
  const pack = textOf(main, M.pack)
  expect(pack.value).toBe(BASE.pack)
  expect(linked(pack)).toContain(notTaken('hy4'))
  openAll(main)
  const spec = textOf(main, M.spec)
  expect(spec.value).toBe('4')
  expect(linked(spec)).toContain(notTakenBoxed('hy4'))
  choose(selectOf(main, M.shape), 'q4_lite')
  expect(rowOf(main, M.mtp), 'every row is back').not.toBeNull()
  expect(textOf(main, M.pack).value, 'with what it held').toBe(BASE.pack)
  expect(linked(textOf(main, M.pack))).not.toContain(notTaken('hy4'))
  await quiet(bff)
  expect(bff.to('PUT', MODEL_PATH), 'nothing sent').toHaveLength(0)
})

test('SH2c.3: from the ticked Shape box, unticking and choosing hy4 re-draws too', async () => {
  const { main } = await modelPage({})
  fireEvent.click(boxOf(main, M.shape))
  choose(selectOf(main, M.shape), 'hy4')
  expect(rowOf(main, M.mtp)).toBeNull()
  expect(linked(textOf(main, M.pack))).toContain(notTaken('hy4'))
})

test('SH2c.4: a held key the shape does not take stays enabled with a notice linked from its control; clearing its text removes the notice', async () => {
  const { main } = await modelPage({ shape: 'hy4' })
  const pack = textOf(main, M.pack)
  expect(pack.disabled).toBe(false)
  expect(linked(pack)).toContain(notTaken('hy4'))
  const notice = within(group(main, M.pack)).getByText(notTaken('hy4'))
  expect(
    notice.compareDocumentPosition(pack) & Node.DOCUMENT_POSITION_PRECEDING,
  ).toBeTruthy()
  type(pack, '')
  expect(linked(textOf(main, M.pack))).not.toContain(notTaken('hy4'))
  expect(within(main).queryByText(notTaken('hy4'))).toBeNull()
})

test('SH2c.4: ticking the Default box of a held Draft window removes its notice', async () => {
  const { main } = await modelPage({ shape: 'hy4', spec: '4' })
  openAll(main)
  expect(
    within(group(main, M.spec)).getByText(notTakenBoxed('hy4')),
  ).toBeDefined()
  fireEvent.click(boxOf(main, M.spec))
  expect(
    within(group(main, M.spec)).queryByText(notTakenBoxed('hy4')),
  ).toBeNull()
})

test('SH2c.8: Save is refused on the page while a marked row holds a value: no request, the alert in the manager words, the first marked row marked and focused', async () => {
  const { bff, main } = await modelPage({ shape: 'hy4', spec: '4' })
  type(textOf(main, M.native), '/var/lib/private-ai/strata/models/other.gguf')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('api-strata-shape-key', 'pack', 'hy4'))
  expect(bff.to('PUT', MODEL_PATH), 'no request').toHaveLength(0)
  const pack = textOf(main, M.pack)
  expect(pack.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(pack))
})

test('SH2c.8, SH2c.11: clearing the marked rows lets Save send, with their removal and only the changes', async () => {
  const { bff, main } = await modelPage({ shape: 'hy4', spec: '4' })
  type(textOf(main, M.native), '/var/lib/private-ai/strata/models/other.gguf')
  type(textOf(main, M.pack), '')
  openAll(main)
  fireEvent.click(boxOf(main, M.spec))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, MODEL_PATH)).toEqual([
    {
      native: '/var/lib/private-ai/strata/models/other.gguf',
      pack: null,
      spec: null,
    },
  ])
})

test('SH2c.11: on hy4 with nothing held, an edit sends that key alone: the hidden rows send nothing', async () => {
  const { bff, main } = await modelPage({ shape: 'hy4', pack: '' })
  type(textOf(main, M.native), '/m/x.gguf')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, MODEL_PATH)).toEqual([{ native: '/m/x.gguf' }])
})

test('SH2c.10: a 422 strata-shape-key on a model profile shows the alert and marks and focuses the row of its key', async () => {
  const { main } = await modelPage(
    { shape: 'q4_lite' },
    {
      modelProfileSave: () =>
        reply(422, { key: 'strata-shape-key', args: ['pack', 'q4_lite'] }),
    },
  )
  type(textOf(main, M.native), '/m/x.gguf')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('api-strata-shape-key', 'pack', 'q4_lite'))
  const pack = textOf(main, M.pack)
  expect(pack.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(pack))
})

test('SH2c.10: a 422 strata-shape-key for a key with no row on the page marks the Shape row', async () => {
  const { main } = await modelPage(
    { shape: 'q4_lite' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'strata-shape-key',
          args: ['expert-profile-learn', 'q4_lite'],
        }),
    },
  )
  type(textOf(main, M.native), '/m/x.gguf')
  fireEvent.click(saveButton(main))
  await within(main).findByText(
    en('api-strata-shape-key', 'expert-profile-learn', 'q4_lite'),
  )
  const select = selectOf(main, M.shape)
  expect(select.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(select))
})

// ── The configuration page ──────────────────────────────────────────────

function strataEntry(values: Values = {}) {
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
      revision: 'r-109s-1',
    },
  )
}

type Cfg = {
  keepFolded?: boolean
  shape?: string
  mmproj?: boolean
  modelFails?: boolean
  options?: BffOptions
}

async function cfgPage(values: Values = {}, cfg: Cfg = {}) {
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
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
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-109s-2', running: [], notConverged: [] }),
    serverProfile: () =>
      reply(200, {
        id: SERVER,
        engine: 'strata',
        engineAvailable: true,
        values: { Backend: 'hip' },
        revision: 'r-s1',
        usedBy: [],
        tags: [],
        backends: ['hip'],
      }),
    modelProfile: () =>
      cfg.modelFails === true
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(
            200,
            modelDoc({
              ...(cfg.shape !== undefined ? { shape: cfg.shape } : {}),
              ...(cfg.mmproj === true ? { mmproj: '/m/mmproj.gguf' } : {}),
            }),
          ),
    ...cfg.options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  await quiet(bff)
  if (cfg.keepFolded !== true) openAll(main)
  return { bff, main }
}

const C = {
  gpu: 'strata-entry-gpu',
  replicas: 'strata-entry-replicas',
  context: 'strata-entry-context',
  kv: 'strata-entry-kv',
  prefill: 'strata-entry-prefill',
  expertCache: 'strata-entry-expert-cache',
  reserve: 'strata-entry-reserve',
  convMib: 'strata-entry-conv-mib',
  convSlots: 'strata-entry-conv-slots',
  mmap: 'strata-entry-mmap',
  vision: 'strata-entry-vision-label',
  adaptEvery: 'strata-entry-adapt-every',
  adaptSwaps: 'strata-entry-adapt-swaps',
}
const ADAPTIVE = 'strata-entry-adaptive'
const KV_DROPPED = [
  C.prefill,
  C.expertCache,
  C.convMib,
  C.convSlots,
  C.mmap,
  C.adaptEvery,
  C.adaptSwaps,
]
const ALWAYS_CFG = [C.gpu, C.replicas, C.context, C.kv, C.vision]

test.each([
  ['hy4', false],
  ['inkling2', true],
] as const)(
  'SH2c.5: on shape %s the configuration draws context and KV, never the flags the program refuses (card memory kept free: %s)',
  async (shape, reserve) => {
    const { main } = await cfgPage({}, { shape })
    for (const key of ALWAYS_CFG)
      expect(rowOf(main, key), `${key} is drawn`).not.toBeNull()
    for (const key of KV_DROPPED)
      expect(rowOf(main, key), `${key} is absent`).toBeNull()
    expect(
      within(main).queryByRole('button', { name: en(ADAPTIVE) }),
      'the Adaptive experts card is absent',
    ).toBeNull()
    expect(rowOf(main, C.reserve) !== null, 'card memory kept free').toBe(
      reserve,
    )
  },
)

test.each([
  ['default (no shape key)', undefined],
  ['default', 'default'],
  ['q4_lite', 'q4_lite'],
])('SH2c.5: on shape %s every row is drawn, as today', async (_n, shape) => {
  const { main } = await cfgPage({}, { shape })
  for (const key of [...ALWAYS_CFG, ...KV_DROPPED, C.reserve])
    expect(rowOf(main, key), `${key} is drawn`).not.toBeNull()
  expect(within(main).getByRole('button', { name: en(ADAPTIVE) })).toBeDefined()
})

const KV_LISTS: [string | undefined, string[]][] = [
  [undefined, ['fp16', 'int8', 'q4_0', 'k8v4']],
  ['default', ['fp16', 'int8', 'q4_0', 'k8v4']],
  ['q4_lite', ['fp16', 'int8', 'q4_0', 'k8v4', 'fp8']],
  ['hy4', ['fp16', 'q8', 'auto']],
  ['inkling2', ['auto', 'fp16', 'fp8']],
]

test.each(KV_LISTS)(
  'SH2c.6: on shape %s the KV cache format lists its shape_kv values in order, no other',
  async (shape, list) => {
    const { main } = await cfgPage({ kv: list[0]! }, { shape })
    expect(texts(selectOf(main, C.kv))).toEqual(list)
  },
)

test('SH2c.6: ticked, the KV cache format shows fp16 on the default shape', async () => {
  const { main } = await cfgPage({}, {})
  expect(boxOf(main, C.kv).checked).toBe(true)
  expect(shown(selectOf(main, C.kv))).toBe('fp16')
})

test.each(['q4_lite', 'hy4', 'inkling2'])(
  'SH2c.6: ticked, on shape %s the KV cache format says the engine decides, not fp16',
  async (shape) => {
    const { main } = await cfgPage({}, { shape })
    expect(boxOf(main, C.kv).checked).toBe(true)
    expect(group(main, C.kv).textContent).toContain(
      en('field-default-words-engine'),
    )
    const select = within(group(main, C.kv)).queryByRole('combobox')
    if (select !== null)
      expect(shown(select as HTMLSelectElement)).not.toBe('fp16')
  },
)

test('SH2c.6: a held kv the shape does not take is a last extra option, selected, with a notice naming the shape and the value', async () => {
  const { main } = await cfgPage({ kv: 'q4_0' }, { shape: 'hy4' })
  const select = selectOf(main, C.kv)
  expect(texts(select)).toEqual(['fp16', 'q8', 'auto', 'q4_0'])
  expect(shown(select)).toBe('q4_0')
  expect(linked(select)).toContain(
    en('strata-shape-kv-not-taken', 'hy4', 'q4_0'),
  )
})

test('SH2c.6: choosing a listed format removes the extra option and the notice', async () => {
  const { main } = await cfgPage({ kv: 'q4_0' }, { shape: 'hy4' })
  choose(selectOf(main, C.kv), 'q8')
  expect(texts(selectOf(main, C.kv))).toEqual(['fp16', 'q8', 'auto'])
  expect(
    within(main).queryByText(en('strata-shape-kv-not-taken', 'hy4', 'q4_0')),
  ).toBeNull()
})

test('SH2c.6: ticking the box removes the notice', async () => {
  const { main } = await cfgPage({ kv: 'q4_0' }, { shape: 'hy4' })
  fireEvent.click(boxOf(main, C.kv))
  expect(
    within(main).queryByText(en('strata-shape-kv-not-taken', 'hy4', 'q4_0')),
  ).toBeNull()
})

test('SH2c.6: a kv the shape lists carries no notice (fp8 on q4_lite)', async () => {
  const { main } = await cfgPage({ kv: 'fp8' }, { shape: 'q4_lite' })
  expect(shown(selectOf(main, C.kv))).toBe('fp8')
  expect(main.textContent).not.toContain('does not take the format')
})

test('SH2c.6: fp8 on the default shape is not taken: the notice names default and fp8', async () => {
  const { main } = await cfgPage({ kv: 'fp8' }, {})
  expect(linked(selectOf(main, C.kv))).toContain(
    en('strata-shape-kv-not-taken', 'default', 'fp8'),
  )
})

test('SH2c.4: a held flag key on hy4 keeps its row, marked, on the configuration page', async () => {
  const { main } = await cfgPage({ prefill: '1024' }, { shape: 'hy4' })
  const input = textOf(main, C.prefill)
  expect(input.disabled).toBe(false)
  expect(linked(input)).toContain(notTakenBoxed('hy4'))
})

test.each([
  ['with a projector', true],
  ['without one', false],
])(
  'SH2c.7: on hy4 the Picture reader behaves as on the default shape, %s',
  async (_n, mmproj) => {
    const { main } = await cfgPage({}, { shape: 'hy4', mmproj })
    const select = selectOf(main, C.vision)
    expect(select.disabled).toBe(!mmproj)
    expect(
      within(main).queryByText(en('strata-entry-vision-needs')) !== null,
      'the line to set the projector first',
    ).toBe(!mmproj)
    expect(
      main.querySelector(`a[href="${modelProfileHref(ORIGINAL)}"]`) !== null,
      'with the link to the model profile',
    ).toBe(!mmproj)
    expect(group(main, C.vision).textContent).not.toContain(
      'program does not take',
    )
  },
)

test('SH2c.7: a held vision = cpu on inkling2 is not marked', async () => {
  const { main } = await cfgPage(
    { vision: 'cpu' },
    { shape: 'inkling2', mmproj: true },
  )
  const select = selectOf(main, C.vision)
  expect(select.getAttribute('aria-invalid')).toBeNull()
  expect(linked(select)).not.toContain(notTaken('inkling2'))
  expect(within(main).queryByText(notTaken('inkling2'))).toBeNull()
})

test('SH2c.8: the configuration refuses Save on a held kv the shape does not take: no request, the kv alert, the select marked and focused; a listed choice then meets the next marked row', async () => {
  const { bff, main } = await cfgPage(
    { kv: 'q4_0', prefill: '1024', 'max-context': '8192' },
    { shape: 'hy4' },
  )
  type(textOf(main, C.context), '4096')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('api-strata-kv-value', 'q4_0', 'hy4'))
  expect(bff.to('PUT', ENTRY_PATH), 'no request').toHaveLength(0)
  const select = selectOf(main, C.kv)
  expect(select.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(select))
  choose(select, 'q8')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('api-strata-shape-key', 'prefill', 'hy4'))
  expect(bff.to('PUT', ENTRY_PATH), 'still no request').toHaveLength(0)
  const prefill = textOf(main, C.prefill)
  expect(prefill.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(prefill))
})

test('SH2c.8, SH2c.11: once the marked rows are cleared Save sends the changes and the removal, and no key the page did not touch', async () => {
  const { bff, main } = await cfgPage(
    { kv: 'q4_0', prefill: '1024', 'max-context': '8192' },
    { shape: 'hy4' },
  )
  type(textOf(main, C.context), '4096')
  choose(selectOf(main, C.kv), 'q8')
  fireEvent.click(boxOf(main, C.prefill))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([
    { 'max-context': '4096', kv: 'q8', prefill: null },
  ])
})

test('SH2c.11: on hy4 with nothing held an edit sends that key alone', async () => {
  const { bff, main } = await cfgPage(
    { 'max-context': '8192' },
    { shape: 'hy4' },
  )
  type(textOf(main, C.context), '4096')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ 'max-context': '4096' }])
})

test('SH2c.9: when the model profile cannot be read, every row is drawn, the unknown line sits under the intro and nothing is marked', async () => {
  const { main } = await cfgPage(
    { prefill: '1024', kv: 'fp8' },
    { modelFails: true },
  )
  for (const key of [...ALWAYS_CFG, ...KV_DROPPED, C.reserve])
    expect(rowOf(main, key), `${key} is drawn`).not.toBeNull()
  const line = within(main).getByText(en('strata-shape-unknown'))
  const intro = within(main).getByText(en('entry-strata-intro'))
  expect(
    intro.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the line follows the intro',
  ).toBeTruthy()
  expect(within(main).queryByText(notTaken('default'))).toBeNull()
  expect(main.querySelector('[aria-invalid="true"]')).toBeNull()
  expect(
    within(main).queryByText(/program does not take this setting/),
    'no row notice',
  ).toBeNull()
})

test('SH2c.9: a readable shape draws no unknown line', async () => {
  const { main } = await cfgPage({}, { shape: 'hy4' })
  expect(within(main).queryByText(en('strata-shape-unknown'))).toBeNull()
})

test('SH2c.10: a 422 strata-shape-key on a configuration shows the alert and marks and focuses the row of its key', async () => {
  const { main } = await cfgPage(
    { 'max-context': '8192', prefill: '1024' },
    {
      shape: 'q4_lite',
      options: {
        instanceProfileModelSave: () =>
          reply(422, { key: 'strata-shape-key', args: ['prefill', 'q4_lite'] }),
      },
    },
  )
  type(textOf(main, C.context), '4096')
  fireEvent.click(saveButton(main))
  await within(main).findByText(
    en('api-strata-shape-key', 'prefill', 'q4_lite'),
  )
  const prefill = textOf(main, C.prefill)
  expect(prefill.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(prefill))
})

test('SH2c.10: a strata-shape-key for a key with no row on the configuration is the intro alert alone, marking no control', async () => {
  const { main } = await cfgPage(
    { 'max-context': '8192' },
    {
      shape: 'q4_lite',
      options: {
        instanceProfileModelSave: () =>
          reply(422, {
            key: 'strata-shape-key',
            args: ['expert-profile-learn', 'q4_lite'],
          }),
      },
    },
  )
  type(textOf(main, C.context), '4096')
  fireEvent.click(saveButton(main))
  await within(main).findByText(
    en('api-strata-shape-key', 'expert-profile-learn', 'q4_lite'),
  )
  expect(main.querySelector('[aria-invalid="true"]')).toBeNull()
})

test('SH2c.10: a 422 strata-kv-value marks and focuses the KV cache format row', async () => {
  const { main } = await cfgPage(
    { 'max-context': '8192', kv: 'q4_0' },
    {
      shape: 'q4_lite',
      options: {
        instanceProfileModelSave: () =>
          reply(422, { key: 'strata-kv-value', args: ['int4', 'q4_lite'] }),
      },
    },
  )
  type(textOf(main, C.context), '4096')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('api-strata-kv-value', 'int4', 'q4_lite'))
  const select = selectOf(main, C.kv)
  expect(select.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(select))
})

// ── Review additions: SH2c.4a, .12 to .15 ───────────────────────────────

const expanded = (main: HTMLElement, card: string) =>
  within(main)
    .getByRole('button', { name: en(card) })
    .getAttribute('aria-expanded')

const firstLine = (text: string) => text.split('\n')[0]!

/** Opens a row's About hint. */
function openAbout(main: HTMLElement, key: string) {
  fireEvent.click(
    within(main).getByRole('button', {
      name: `${en('field-about')} ${en(key)}`,
    }),
  )
}

test('SH2c.4a: a card holding a marked row is open on arrival: the Speculation card with a held Draft window on hy4', async () => {
  const { main } = await modelPage({ shape: 'hy4', spec: '4' })
  expect(expanded(main, 'strata-model-speculation')).toBe('true')
  expect(
    within(group(main, M.spec)).getByText(notTakenBoxed('hy4')),
  ).toBeDefined()
})

test('SH2c.4a: the card stays folded when no row in it is marked, and the user can fold it again', async () => {
  const { main } = await modelPage({ shape: 'q4_lite', spec: '4' })
  expect(expanded(main, 'strata-model-speculation')).toBe('false')
  choose(selectOf(main, M.shape), 'hy4')
  expect(
    expanded(main, 'strata-model-speculation'),
    'opened by the change',
  ).toBe('true')
  fireEvent.click(
    within(main).getByRole('button', { name: en('strata-model-speculation') }),
  )
  expect(expanded(main, 'strata-model-speculation'), 'the user folds it').toBe(
    'false',
  )
})

test('SH2c.4a: on the configuration the Adaptive experts card opens itself on a held adapt-every on hy4', async () => {
  const { main } = await cfgPage(
    { 'adapt-every': '100' },
    { shape: 'hy4', keepFolded: true },
  )
  expect(expanded(main, ADAPTIVE)).toBe('true')
})

test.each(['hy4', 'inkling2'])(
  'SH2c.12: on %s the Tokenizer folder has no placeholder and its hint is the own one',
  async (shape) => {
    const { main } = await modelPage({ shape, tokenizer: '/t' })
    expect(
      textOf(main, 'strata-model-tokenizer').getAttribute('placeholder') ?? '',
    ).not.toBe(en('strata-model-tokenizer-placeholder'))
    expect(
      textOf(main, 'strata-model-tokenizer').getAttribute('placeholder') ?? '',
    ).toBe('')
    openAbout(main, 'strata-model-tokenizer')
    expect(group(main, 'strata-model-tokenizer').textContent).toContain(
      firstLine(en('strata-model-tokenizer-hint-own', shape)),
    )
  },
)

test.each([
  ['default', {}],
  ['q4_lite', { shape: 'q4_lite' }],
])(
  'SH2c.12: on %s the Tokenizer folder keeps its placeholder and hint',
  async (_n, values) => {
    const { main } = await modelPage(values)
    expect(
      textOf(main, 'strata-model-tokenizer').getAttribute('placeholder'),
    ).toBe(en('strata-model-tokenizer-placeholder'))
    openAbout(main, 'strata-model-tokenizer')
    expect(group(main, 'strata-model-tokenizer').textContent).toContain(
      firstLine(en('strata-model-tokenizer-hint')),
    )
  },
)

test.each(['hy4', 'inkling2'])(
  'SH2c.12: on %s the Notice is the own one while the model file or the tokenizer is empty, and the pack does not count',
  async (shape) => {
    const own = en('strata-model-incomplete-own')
    const old = en('strata-model-incomplete')
    // native and tokenizer named, no pack: no Notice at all.
    let r = await modelPage({ shape, tokenizer: '/t', pack: '' })
    expect(within(r.main).queryByText(own)).toBeNull()
    expect(within(r.main).queryByText(old)).toBeNull()
    cleanup()
    // no tokenizer: the own Notice, never the old one.
    r = await modelPage({ shape })
    expect(within(r.main).queryByText(own)).not.toBeNull()
    expect(within(r.main).queryByText(old)).toBeNull()
    cleanup()
    // no model file: the own Notice.
    r = await modelPage({ shape, tokenizer: '/t', native: '' })
    expect(within(r.main).queryByText(own)).not.toBeNull()
  },
)

test('SH2c.12: on default and q4_lite the Notice is the old one, for the pack or the model file', async () => {
  for (const values of [
    { pack: '' },
    { shape: 'q4_lite', native: '' },
  ] as Record<string, string>[]) {
    const { main } = await modelPage(values)
    expect(
      within(main).queryByText(en('strata-model-incomplete')),
    ).not.toBeNull()
    expect(
      within(main).queryByText(en('strata-model-incomplete-own')),
    ).toBeNull()
    cleanup()
  }
})

test.each(['hy4', 'inkling2'])(
  'SH2c.13: on %s the Pack folder hint drops "Required to start" for the shape one',
  async (shape) => {
    const { main } = await modelPage({ shape, tokenizer: '/t' })
    openAbout(main, M.pack)
    const text = group(main, M.pack).textContent ?? ''
    expect(text).toContain(firstLine(en('strata-model-pack-hint-shape', shape)))
    expect(text).not.toContain('Required to start')
  },
)

test('SH2c.14: while a marked row is invalid its notice is not drawn and its aria-describedby names the error and the hint', async () => {
  const { main } = await modelPage({ shape: 'hy4', tokenizer: '/t' })
  type(textOf(main, M.native), '/m/x.gguf')
  fireEvent.click(saveButton(main))
  await within(main).findAllByText(en('api-strata-shape-key', 'pack', 'hy4'))
  const pack = textOf(main, M.pack)
  expect(pack.getAttribute('aria-invalid')).toBe('true')
  expect(within(group(main, M.pack)).queryByText(notTaken('hy4'))).toBeNull()
  const texts = linked(pack)
  expect(texts).not.toContain(notTaken('hy4'))
  expect(
    texts.some((t) => t.includes(en('api-strata-shape-key', 'pack', 'hy4'))),
  ).toBe(true)
  expect(texts.some((t) => t.includes('Key: pack'))).toBe(true)
})

test('SH2c.14: once the invalid row is changed and still holds a value the shape does not take, the notice is back', async () => {
  const { main } = await modelPage({ shape: 'hy4', tokenizer: '/t' })
  type(textOf(main, M.native), '/m/x.gguf')
  fireEvent.click(saveButton(main))
  await within(main).findAllByText(en('api-strata-shape-key', 'pack', 'hy4'))
  type(textOf(main, M.pack), '/other/pack')
  expect(textOf(main, M.pack).getAttribute('aria-invalid')).toBeNull()
  expect(
    within(group(main, M.pack)).queryByText(notTaken('hy4')),
  ).not.toBeNull()
})

test('SH2c.14: on the configuration the kv notice is not drawn while the KV select is invalid', async () => {
  const { main } = await cfgPage(
    { kv: 'q4_0', 'max-context': '8192' },
    { shape: 'hy4' },
  )
  type(textOf(main, C.context), '4096')
  fireEvent.click(saveButton(main))
  await within(main).findAllByText(en('api-strata-kv-value', 'q4_0', 'hy4'))
  const select = selectOf(main, C.kv)
  expect(select.getAttribute('aria-invalid')).toBe('true')
  expect(
    within(main).queryByText(en('strata-shape-kv-not-taken', 'hy4', 'q4_0')),
  ).toBeNull()
  expect(linked(select)).not.toContain(
    en('strata-shape-kv-not-taken', 'hy4', 'q4_0'),
  )
})

test.each(['hy4', 'inkling2'])(
  'SH2c.15: on %s the configuration puts the fewer-settings line right under the intro',
  async (shape) => {
    const { main } = await cfgPage({}, { shape })
    const intro = within(main).getByText(en('entry-strata-intro'))
    const line = within(main).getByText(en('strata-shape-fewer', shape))
    const next = intro.nextElementSibling
    expect(next === line || next?.contains(line), 'right under the intro').toBe(
      true,
    )
  },
)

test.each([
  ['default', undefined],
  ['q4_lite', 'q4_lite'],
])(
  'SH2c.15: on %s the configuration has no fewer-settings line',
  async (_n, shape) => {
    const { main } = await cfgPage({}, { shape })
    expect(within(main).queryByText(/program takes fewer settings/)).toBeNull()
  },
)

test('SH2c.15: with an unknown shape the unknown line shows, not the fewer-settings one', async () => {
  const { main } = await cfgPage({}, { modelFails: true })
  expect(within(main).queryByText(/program takes fewer settings/)).toBeNull()
  expect(within(main).queryByText(en('strata-shape-unknown'))).not.toBeNull()
})

// ── A refusal reveals a marked row in a card the user folded ────────────

const fold = (main: HTMLElement, card: string) =>
  fireEvent.click(within(main).getByRole('button', { name: en(card) }))

test('SH2c.4a, SH2c.8: the model page refuses Save with a held Draft window in the card the user folded: no request, the card opens again and the focus lands on the marked control', async () => {
  const { bff, main } = await modelPage({
    shape: 'hy4',
    spec: '4',
    tokenizer: '/t',
    pack: '',
  })
  expect(expanded(main, 'strata-model-speculation')).toBe('true')
  fold(main, 'strata-model-speculation')
  expect(expanded(main, 'strata-model-speculation')).toBe('false')
  type(textOf(main, M.native), '/m/x.gguf')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(expanded(main, 'strata-model-speculation')).toBe('true'),
  )
  expect(bff.to('PUT', MODEL_PATH), 'no request').toHaveLength(0)
  const spec = textOf(main, M.spec)
  expect(spec.getAttribute('aria-invalid')).toBe('true')
  expect(document.activeElement, 'focus on the marked control').toBe(spec)
})

test('SH2c.4a, SH2c.10: a 422 strata-shape-key naming a row in a folded card opens the card and focuses the row', async () => {
  const { main } = await modelPage(
    { shape: 'q4_lite', spec: '4' },
    {
      modelProfileSave: () =>
        reply(422, { key: 'strata-shape-key', args: ['spec', 'q4_lite'] }),
    },
  )
  expect(expanded(main, 'strata-model-speculation')).toBe('false')
  type(textOf(main, M.native), '/m/x.gguf')
  fireEvent.click(saveButton(main))
  await within(main).findAllByText(
    en('api-strata-shape-key', 'spec', 'q4_lite'),
  )
  expect(expanded(main, 'strata-model-speculation')).toBe('true')
  const spec = textOf(main, M.spec)
  expect(spec.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(spec))
})

test('SH2c.4a, SH2c.8: the configuration refuses Save with a held adapt-every in the card the user folded: the card opens again and the focus lands on the marked control', async () => {
  const { bff, main } = await cfgPage(
    { 'adapt-every': '100', 'max-context': '8192' },
    { shape: 'hy4', keepFolded: true },
  )
  expect(expanded(main, ADAPTIVE)).toBe('true')
  openAll(main) // the other folded cards: Context and memory holds Context size
  fold(main, ADAPTIVE)
  expect(expanded(main, ADAPTIVE)).toBe('false')
  type(textOf(main, C.context), '4096')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(expanded(main, ADAPTIVE)).toBe('true'))
  expect(bff.to('PUT', ENTRY_PATH), 'no request').toHaveLength(0)
  const every = textOf(main, C.adaptEvery)
  expect(every.getAttribute('aria-invalid')).toBe('true')
  expect(document.activeElement).toBe(every)
})
