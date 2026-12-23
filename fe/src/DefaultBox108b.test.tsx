// Brief 108b (fe/briefs/108-default-box.md): the llama.cpp cards, the shared
// renderer of `ModelProfileCards.tsx` as the instance profile's model entry
// (`EntryCards.tsx`, InstanceProfileModelEntry.tsx) and the llama.cpp model
// profile page (ModelProfilePage.tsx) draw them. Criteria DB108b.1 to
// DB108b.6, names `DB108b.n:`; DB108a.1, .2, .9 and .10 apply to every row and
// are pinned here as `DB108b.1 (DB108a.n)`.
// Geometry (the box and the select on one line at 320 px) and the checked and
// enabled probe are the UX check's (fe/ux/check.js, probe `default-box`, the
// states `instance-profile-entry` and `model-profile`): pinned by source below.
// A test never drives a control whose box is ticked: it unticks first.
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
import {
  MODEL_PROFILE_ID,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  isHidden,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const MODEL_PUT = `/api/profiles/model/${MODEL}`

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [MODEL], usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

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

function texts(select: HTMLSelectElement): string[] {
  return [...select.options].map((o) => o.textContent ?? '')
}

function shown(select: HTMLSelectElement): string {
  return select.options[select.selectedIndex]?.textContent ?? ''
}

function tabbable(root: HTMLElement): HTMLElement[] {
  return [
    ...root.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el),
  )
}

function groupOf(main: HTMLElement, label: string): HTMLElement {
  return within(main).getByRole('group', { name: label })
}

function boxIn(main: HTMLElement, label: string): HTMLInputElement {
  return within(groupOf(main, label)).getByRole('checkbox', {
    name: en('field-default'),
  }) as HTMLInputElement
}

function selectIn(main: HTMLElement, label: string): HTMLSelectElement {
  return within(groupOf(main, label)).getByRole('combobox', {
    name: label,
  }) as HTMLSelectElement
}

function textIn(main: HTMLElement, label: string): HTMLInputElement {
  return within(groupOf(main, label)).getByRole('textbox', {
    name: label,
  }) as HTMLInputElement
}

function aboutOf(main: HTMLElement, label: string): HTMLElement {
  return within(main).getByRole('button', {
    name: `${en('field-about')} ${label}`,
  })
}

function changedMark(main: HTMLElement, label: string) {
  return within(groupOf(main, label)).queryByText(en('field-changed'))
}

function saveButton(main: HTMLElement) {
  return within(main).getByRole('button', { name: en('save-button') })
}

function discardButton(main: HTMLElement) {
  return within(main).getByRole('button', { name: en('save-discard') })
}

function noDefaultOption(main: HTMLElement) {
  const bad = [...main.querySelectorAll('select')].flatMap((s) =>
    [...s.options]
      .filter((o) => (o.textContent ?? '').trim() === en('option-default'))
      .map(() => s.id),
  )
  expect(bad, 'selects that list a "default" option').toEqual([])
}

function errorUnder(el: HTMLElement, text: string) {
  expect(el.getAttribute('aria-invalid'), 'aria-invalid').toBe('true')
  const linked = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent)
  expect(linked, 'the error is in aria-describedby').toContain(text)
}

function type(el: HTMLElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

// ── The two pages ───────────────────────────────────────────────────────

/** One select row of the cards: its key and label, a value the file may hold
 * and what the select shows for it, the option the select takes when a field
 * loaded unset is unticked (the first of its list, `default` gone) and what
 * Save sends for it. */
type Row = {
  key: string
  label: string
  file: string
  shownAs: string
  first: string
  sent: string
  /** What the select shows while ticked: the engine's known default (DB108d.3), else the empty option. */
  ticked: string
}

const ON = en('option-on')
const OFF = en('option-off')

/** The ten rows of the configuration (the entry page) that had `default`. */
const ENTRY_ROWS: Row[] = [
  {
    key: 'cache-type-k',
    label: en('model-profile-k-cache-type'),
    file: 'q8_0',
    shownAs: 'q8_0',
    first: 'f16',
    sent: 'f16',
    ticked: 'f16',
  },
  {
    key: 'cache-type-v',
    label: en('model-profile-v-cache-type'),
    file: 'q8_0',
    shownAs: 'q8_0',
    first: 'f16',
    sent: 'f16',
    ticked: 'f16',
  },
  {
    key: 'op-offload',
    label: en('model-profile-op-offload'),
    file: 'false',
    shownAs: OFF,
    first: ON,
    sent: 'true',
    ticked: ON,
  },
  {
    key: 'repack',
    label: en('model-profile-repack'),
    file: 'false',
    shownAs: OFF,
    first: ON,
    sent: 'true',
    ticked: ON,
  },
  {
    key: 'kv-unified',
    label: en('model-profile-unified-kv'),
    file: 'false',
    shownAs: OFF,
    first: OFF,
    sent: 'false',
    ticked: OFF,
  },
  {
    key: 'flash-attn',
    label: en('model-profile-flash-attention'),
    file: 'false',
    shownAs: OFF,
    first: en('option-auto'),
    sent: 'auto',
    ticked: en('option-auto'),
  },
  {
    key: 'lazy-mode',
    label: en('model-profile-lazy-tensors'),
    file: 'auto',
    shownAs: en('option-auto'),
    first: en('option-auto'),
    sent: 'auto',
    ticked: en('option-auto'),
  },
  {
    key: 'load-mode',
    label: en('model-profile-load-mode'),
    file: 'mmap',
    shownAs: 'mmap',
    first: en('option-auto'),
    sent: 'auto',
    ticked: '',
  },
  {
    key: 'spec-draft-type-k',
    label: en('model-profile-draft-k-cache-type'),
    file: 'q8_0',
    shownAs: 'q8_0',
    first: 'f16',
    sent: 'f16',
    ticked: 'f16',
  },
  {
    key: 'spec-draft-type-v',
    label: en('model-profile-draft-v-cache-type'),
    file: 'q8_0',
    shownAs: 'q8_0',
    first: 'f16',
    sent: 'f16',
    ticked: 'f16',
  },
]

/** The four rows of the model profile page that had `default`. */
const MODEL_ROWS: Row[] = [
  {
    key: 'pooling',
    label: en('model-profile-pooling'),
    file: 'last',
    shownAs: en('option-last'),
    first: en('option-none'),
    sent: 'none',
    ticked: '',
  },
  {
    key: 'reasoning-effort',
    label: en('model-sampling-effort'),
    file: 'high',
    shownAs: en('option-high'),
    first: en('option-minimal'),
    sent: 'minimal',
    ticked: '',
  },
  {
    key: 'reasoning-preserve',
    label: en('model-profile-keep-past-thinking'),
    file: 'false',
    shownAs: OFF,
    first: ON,
    sent: 'true',
    ticked: '',
  },
  {
    key: 'backend-sampling',
    label: en('model-profile-backend-sampling'),
    file: 'false',
    shownAs: OFF,
    first: ON,
    sent: 'true',
    ticked: '',
  },
]

const PARALLEL = en('model-profile-parallel-slots')
const SHARE = en('model-profile-moe-cache-share')
const FIT_TARGET = en('model-profile-fit-free-vram')

type Open = { bff: ReturnType<typeof fakeBff>; main: HTMLElement }

/** The entry page. `set`: every row holds its file value; else every key is
 * null. Parallel is set in both so that Unified KV is enabled; `values` and
 * `modelValues` are read over them. */
async function entry(
  set: boolean,
  values: Record<string, string | null> = {},
  options: BffOptions = {},
  modelValues: Record<string, string> = {},
): Promise<Open> {
  startAt(`#/profiles/instance/${PROFILE}/models/${MODEL}`)
  const rows: Record<string, string | null> = { parallel: '2' }
  for (const r of ENTRY_ROWS) rows[r.key] = set ? r.file : null
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: MODEL, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { ...rows, ...values },
          { profile: PROFILE, server: SERVER },
        ),
      ),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'spec-type': 'draft-mtp', 'model-draft': '/m/draft.gguf' },
          {
            enabled: undefined,
            usedBy: [PROFILE],
            values: {
              model: '/m/Qwen3-27B.gguf',
              'spec-type': 'draft-mtp',
              'model-draft': '/m/draft.gguf',
              ...modelValues,
            },
          },
        ),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return { bff, main }
}

/** The model profile page, the same way. */
async function model(
  set: boolean,
  values: Record<string, string> = {},
  options: BffOptions = {},
): Promise<Open> {
  startAt(`#/profiles/model/${MODEL}`)
  const rows: Record<string, string> = {}
  if (set) for (const r of MODEL_ROWS) rows[r.key] = r.file
  const bff = fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {},
          {
            revision: 'r1',
            values: { model: '/m/Qwen3-27B.gguf', ...rows, ...values },
          },
        ),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await within(main).findByRole('heading', {
    level: 3,
    name: en('model-profile-assets'),
  })
  return { bff, main }
}

const PAGES = [
  { name: 'the configuration', rows: ENTRY_ROWS, open: entry },
  { name: 'the model profile', rows: MODEL_ROWS, open: model },
] as const

async function sent(bff: ReturnType<typeof fakeBff>, path: string) {
  await waitFor(() => expect(bff.to('PUT', path)).toHaveLength(1))
  return (bff.to('PUT', path)[0]!.body as { values: Record<string, unknown> })
    .values
}

// ── DB108b.1 (DB108a.1): a group, the box first, the select second ──────

for (const page of PAGES) {
  test(`DB108b.1 (DB108a.1): on ${page.name} page each row is a group named by its label holding the default box, then the select`, async () => {
    const { main } = await page.open(true)
    for (const r of page.rows) {
      const group = groupOf(main, r.label)
      const controls = [...group.querySelectorAll('input, select')]
      expect(controls.length, `${r.key}: two controls`).toBe(2)
      expect((controls[0] as HTMLInputElement).type, `${r.key}: box`).toBe(
        'checkbox',
      )
      expect(controls[1]!.tagName, `${r.key}: select`).toBe('SELECT')
      expect(boxIn(main, r.label)).toBe(controls[0])
      expect(selectIn(main, r.label)).toBe(controls[1])
    }
  })

  test(`DB108b.1 (DB108a.1): on ${page.name} page Tab goes About, box, select`, async () => {
    const { main } = await page.open(true)
    for (const r of page.rows) {
      const stops = tabbable(main)
      const a = stops.indexOf(aboutOf(main, r.label))
      const b = stops.indexOf(boxIn(main, r.label))
      const s = stops.indexOf(selectIn(main, r.label))
      expect(a, `${r.key}: About is a stop`).toBeGreaterThanOrEqual(0)
      expect(b, `${r.key}: the box follows About`).toBe(a + 1)
      expect(s, `${r.key}: the select follows the box`).toBe(b + 1)
    }
  })

  test(`DB108b.1: no select of ${page.name} page offers an option whose text is default, set or unset`, async () => {
    for (const set of [true, false]) {
      const { main } = await page.open(set)
      for (const r of page.rows)
        expect(boxIn(main, r.label), `${r.key} has a box`).toBeTruthy()
      noDefaultOption(main)
      cleanup()
      vi.unstubAllGlobals()
    }
  })

  test(`DB108b.1 (DB108a.2): on ${page.name} page ticked, the select is disabled at the engine default (else empty) with the other options listed; unticked it is enabled, the empty option is gone and the held value returns`, async () => {
    const { main } = await page.open(true)
    for (const r of page.rows) {
      const box = boxIn(main, r.label)
      const select = selectIn(main, r.label)
      expect(box.checked, `${r.key}: set in the file`).toBe(false)
      expect(shown(select)).toBe(r.shownAs)
      fireEvent.click(box)
      expect(box.checked, `${r.key}: ticked`).toBe(true)
      expect(select.disabled, `${r.key}: disabled`).toBe(true)
      expect(shown(select), `${r.key}: the default, else empty`).toBe(r.ticked)
      expect(texts(select), `${r.key}: ${r.shownAs} stays`).toContain(r.shownAs)
      fireEvent.click(box)
      expect(select.disabled, `${r.key}: enabled`).toBe(false)
      expect(texts(select), `${r.key}: no empty option`).not.toContain('')
      expect(shown(select), `${r.key}: the held value`).toBe(r.shownAs)
    }
  })

  test(`DB108b.1 (DB108a.2): on ${page.name} page a field loaded unset is ticked over the engine default (else empty), and unticking shows the default (else the first option), marked changed`, async () => {
    const { main } = await page.open(false)
    for (const r of page.rows) {
      const box = boxIn(main, r.label)
      const select = selectIn(main, r.label)
      expect(box.checked, `${r.key}: ticked`).toBe(true)
      expect(select.disabled).toBe(true)
      expect(shown(select), `${r.key}: default or empty`).toBe(r.ticked)
      expect(changedMark(main, r.label), `${r.key}: not marked`).toBeNull()
      fireEvent.click(box)
      expect(shown(select), `${r.key}: the first option`).toBe(r.first)
      expect(changedMark(main, r.label), `${r.key}: marked`).not.toBeNull()
    }
  })

  test(`DB108b.1 (DB108a.9): on ${page.name} page ticking writes nothing and marks the field changed; Discard restores the box`, async () => {
    const { bff, main } = await page.open(true)
    const r = page.rows[0]!
    fireEvent.click(boxIn(main, r.label))
    expect(changedMark(main, r.label), 'marked').not.toBeNull()
    await quiet(bff)
    expect(bff.calls.filter((c) => c.method === 'PUT')).toHaveLength(0)
    fireEvent.click(discardButton(main))
    expect(boxIn(main, r.label).checked, 'the box is back').toBe(false)
    expect(shown(selectIn(main, r.label))).toBe(r.shownAs)
    expect(changedMark(main, r.label)).toBeNull()
  })
}

// ── DB108b.1 (DB108a.10): a refusal on a ticked row marks the box ───────

test('DB108b.1 (DB108a.10): on the configuration page a refusal on a ticked row marks the box, not the disabled select, and focuses the box', async () => {
  const { main } = await entry(
    false,
    {},
    {
      instanceProfileModelSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['cache-type-k', 'x', 'f32, f16'],
          field: 'cache-type-k',
        }),
    },
  )
  const row = ENTRY_ROWS[0]!
  const other = ENTRY_ROWS[2]!
  fireEvent.click(boxIn(main, other.label))
  fireEvent.click(saveButton(main))
  const text = en('api-not-one-of', 'cache-type-k', 'x', 'f32, f16')
  await within(groupOf(main, row.label)).findByText(text)
  expect(boxIn(main, row.label).checked, 'still ticked').toBe(true)
  errorUnder(boxIn(main, row.label), text)
  await waitFor(() =>
    expect(document.activeElement, 'focus on the box').toBe(
      boxIn(main, row.label),
    ),
  )
  expect(
    selectIn(main, row.label).getAttribute('aria-invalid'),
    'the disabled select carries no mark',
  ).toBeNull()
})

test('DB108b.1 (DB108a.10): on the model profile page a refusal on a ticked row marks the box, not the disabled select, and focuses the box', async () => {
  const { main } = await model(
    false,
    {},
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['pooling', 'x', 'none, mean'],
          field: 'pooling',
        }),
    },
  )
  const row = MODEL_ROWS[0]!
  fireEvent.click(boxIn(main, MODEL_ROWS[1]!.label))
  fireEvent.click(saveButton(main))
  const text = en('api-not-one-of', 'pooling', 'x', 'none, mean')
  await within(groupOf(main, row.label)).findByText(text)
  expect(boxIn(main, row.label).checked, 'still ticked').toBe(true)
  errorUnder(boxIn(main, row.label), text)
  await waitFor(() =>
    expect(document.activeElement, 'focus on the box').toBe(
      boxIn(main, row.label),
    ),
  )
  expect(
    selectIn(main, row.label).getAttribute('aria-invalid'),
    'the disabled select carries no mark',
  ).toBeNull()
})

// ── DB108b.2: the unset note follows the box ────────────────────────────

const LOAD = ENTRY_ROWS.find((r) => r.key === 'load-mode')!

test('DB108b.2: Load mode shows its unset note while the box is ticked, and loses it when unticked', async () => {
  const { main } = await entry(false)
  const note = en('model-profile-load-mode-default')
  expect(within(main).queryByText(note), 'ticked: the note').not.toBeNull()
  fireEvent.click(boxIn(main, LOAD.label))
  expect(within(main).queryByText(note), 'unticked: no note').toBeNull()
})

test('DB108b.2: a Load mode set in the file has no note, and ticking its box shows it', async () => {
  const { main } = await entry(true)
  const note = en('model-profile-load-mode-default')
  expect(within(main).queryByText(note), 'set: no note').toBeNull()
  fireEvent.click(boxIn(main, LOAD.label))
  expect(within(main).queryByText(note), 'ticked: the note').not.toBeNull()
})

// ── DB108b.3: a value the select does not list ──────────────────────────

test('DB108b.3: a file value the select does not list is the extra last option, box unticked; ticking shows the empty option', async () => {
  const row = ENTRY_ROWS[0]!
  const { main } = await entry(true, { [row.key]: 'q9_9' })
  const box = boxIn(main, row.label)
  const select = selectIn(main, row.label)
  expect(box.checked, 'unticked').toBe(false)
  expect(shown(select)).toBe('q9_9')
  expect(texts(select).at(-1), 'the extra option is last').toBe('q9_9')
  expect(texts(select), 'no empty option').not.toContain('')
  fireEvent.click(box)
  expect(shown(select), 'ticked: the default').toBe(row.ticked)
})

test('DB108b.3: the written-as line stands while the box is unticked and goes with the tick', async () => {
  const row = ENTRY_ROWS.find((r) => r.key === 'op-offload')!
  const { main } = await entry(true, { [row.key]: 'on' })
  const line = () => document.getElementById('model-profile-written-op-offload')
  expect(line(), 'unticked: the line').not.toBeNull()
  expect(boxIn(main, row.label).checked).toBe(false)
  fireEvent.click(boxIn(main, row.label))
  expect(line(), 'ticked: no line').toBeNull()
})

// ── DB108b.4: a row disabled by a rule disables its box too ─────────────

test('DB108b.4: Unified KV under a ticked Parallel box has its box disabled, keeping its state; unticking Parallel enables it', async () => {
  const label = en('model-profile-unified-kv')
  const { main } = await entry(true, { parallel: null, 'kv-unified': 'true' })
  expect(boxIn(main, PARALLEL).checked, 'Parallel ticked').toBe(true)
  const box = boxIn(main, label)
  expect(box.disabled, 'the box is disabled').toBe(true)
  expect(box.checked, 'it keeps its state: set, unticked').toBe(false)
  expect(selectIn(main, label).disabled).toBe(true)
  fireEvent.click(boxIn(main, PARALLEL))
  expect(boxIn(main, label).disabled, 'enabled again').toBe(false)
  expect(boxIn(main, label).checked, 'state kept').toBe(false)
})

test('DB108b.4: Unified KV left unset under a ticked Parallel box has its box disabled and ticked', async () => {
  const label = en('model-profile-unified-kv')
  const { main } = await entry(true, { parallel: null, 'kv-unified': null })
  expect(boxIn(main, label).disabled, 'disabled').toBe(true)
  expect(boxIn(main, label).checked, 'ticked').toBe(true)
})

test('DB108b.4: Fit free VRAM with Fit off has its box and input disabled, the box keeping its state', async () => {
  const { main } = await entry(true, { fit: 'off', 'fit-target': '2048' })
  const box = boxIn(main, FIT_TARGET)
  expect(box.disabled, 'the box is disabled').toBe(true)
  expect(box.checked, 'set, unticked').toBe(false)
  expect(textIn(main, FIT_TARGET).disabled).toBe(true)
})

// ── DB108b.5: the two text rows ─────────────────────────────────────────

const TEXTS = [
  {
    key: 'moe-cache-cpu-share',
    label: SHARE,
    file: '0.5',
    typed: '0.25',
    dflt: '0',
  },
  {
    key: 'fit-target',
    label: FIT_TARGET,
    file: '2048',
    typed: '1536',
    dflt: '1024',
  },
]

test.each(TEXTS)(
  'DB108b.5: $key is a group with the default box before its input; set, the box is unticked and the input shows the value',
  async (f) => {
    const { main } = await entry(true, { [f.key]: f.file })
    const box = boxIn(main, f.label)
    const input = textIn(main, f.label)
    const controls = [...groupOf(main, f.label).querySelectorAll('input')]
    expect(controls[0], 'the box first').toBe(box)
    expect(box.checked).toBe(false)
    expect(input.disabled).toBe(false)
    expect(input.value).toBe(f.file)
  },
)

test.each(TEXTS)(
  'DB108b.5: $key loaded unset is ticked with a disabled input showing its default number (DB108d.4); unticking enables it and marks the field changed',
  async (f) => {
    const { main } = await entry(true, { [f.key]: null })
    const input = textIn(main, f.label)
    expect(boxIn(main, f.label).checked, 'ticked').toBe(true)
    expect(input.disabled, 'disabled').toBe(true)
    expect(input.value, 'the default').toBe(f.dflt)
    expect(changedMark(main, f.label)).toBeNull()
    fireEvent.click(boxIn(main, f.label))
    expect(input.disabled, 'enabled').toBe(false)
    expect(changedMark(main, f.label), 'marked').not.toBeNull()
  },
)

test.each(TEXTS)(
  'DB108b.5: $key ticked from a set value disables the input, which shows the default number',
  async (f) => {
    const { main } = await entry(true, { [f.key]: f.file })
    fireEvent.click(boxIn(main, f.label))
    expect(textIn(main, f.label).disabled).toBe(true)
    expect(textIn(main, f.label).value).toBe(f.dflt)
  },
)

test('DB108b.5: the share off note is unchanged: shown with the MoE cache off, ticked or not, gone with a cache set', async () => {
  const note = en('model-profile-moe-cache-share-off')
  const off = await entry(true, {
    'moe-cache-mib': null,
    'moe-cache-cpu-share': null,
  })
  expect(within(off.main).queryByText(note), 'ticked, cache off').not.toBeNull()
  cleanup()
  vi.unstubAllGlobals()
  const on = await entry(true, {
    'moe-cache-mib': '512',
    'moe-cache-cpu-share': null,
  })
  expect(within(on.main).queryByText(note), 'cache set').toBeNull()
})

// ── DB108b.6: what a row sends; the Copy settings panel ─────────────────

test('DB108b.6: on the configuration page every row ticked from a set value sends null', async () => {
  const { bff, main } = await entry(true)
  for (const r of ENTRY_ROWS) fireEvent.click(boxIn(main, r.label))
  fireEvent.click(saveButton(main))
  const values = await sent(bff, ENTRY)
  for (const r of ENTRY_ROWS) expect(values[r.key], r.key).toBeNull()
})

test('DB108b.6: on the configuration page every row unticked from unset sends its default (else its first option)', async () => {
  const { bff, main } = await entry(false)
  for (const r of ENTRY_ROWS) fireEvent.click(boxIn(main, r.label))
  fireEvent.click(saveButton(main))
  const values = await sent(bff, ENTRY)
  for (const r of ENTRY_ROWS) expect(values[r.key], r.key).toBe(r.sent)
})

test('DB108b.6: on the model profile page every row ticked from a set value sends null, unticked from unset its first option', async () => {
  const set = await model(true)
  for (const r of MODEL_ROWS) fireEvent.click(boxIn(set.main, r.label))
  fireEvent.click(saveButton(set.main))
  const nulls = await sent(set.bff, MODEL_PUT)
  for (const r of MODEL_ROWS) expect(nulls[r.key], r.key).toBeNull()
  cleanup()
  vi.unstubAllGlobals()
  const unset = await model(false)
  for (const r of MODEL_ROWS) fireEvent.click(boxIn(unset.main, r.label))
  fireEvent.click(saveButton(unset.main))
  const firsts = await sent(unset.bff, MODEL_PUT)
  for (const r of MODEL_ROWS) expect(firsts[r.key], r.key).toBe(r.sent)
})

test.each(TEXTS)(
  'DB108b.6: $key ticked sends null, unticked from unset sends the typed value',
  async (f) => {
    const ticked = await entry(true, { [f.key]: f.file })
    fireEvent.click(boxIn(ticked.main, f.label))
    fireEvent.click(saveButton(ticked.main))
    expect((await sent(ticked.bff, ENTRY))[f.key]).toBeNull()
    cleanup()
    vi.unstubAllGlobals()
    const typed = await entry(true, { [f.key]: null })
    fireEvent.click(boxIn(typed.main, f.label))
    type(textIn(typed.main, f.label), f.typed)
    fireEvent.click(saveButton(typed.main))
    expect((await sent(typed.bff, ENTRY))[f.key]).toBe(f.typed)
  },
)

test('DB108b.6: Copy settings sets the boxes from the copied values, a key the source lacks ticking the box', async () => {
  const OTHER = 'Qwen3-14B'
  const SOURCE = `/api/profiles/instance/${PROFILE}/models/${OTHER}`
  const own = instanceProfileModelEntryDoc(
    {
      parallel: '2',
      'op-offload': 'false',
      'cache-type-k': 'f16',
      'cache-type-v': null,
    },
    { profile: PROFILE, server: SERVER, revision: 'r-own' },
  )
  const source = {
    profile: PROFILE,
    server: SERVER,
    model: OTHER,
    values: { device: 'ROCm0', 'ctx-size': '4096', 'cache-type-v': 'q8_0' },
    revision: 'r-source',
  }
  const { main } = await entry(
    true,
    {},
    {
      instanceProfile: () =>
        reply(200, {
          id: PROFILE,
          server: SERVER,
          models: [
            { id: MODEL, keys: 10 },
            { id: OTHER, keys: 3 },
          ],
          usedBy: ['default'],
          revision: 'r1',
        }),
      instanceProfileModelEntry: (_p: string, m: string) =>
        reply(200, m === OTHER ? source : own),
      modelProfiles: [
        ...MODEL_POOL,
        { ...MODEL_POOL[0]!, id: OTHER, name: 'Qwen 14B' },
      ],
      instanceProfiles: [
        {
          id: PROFILE,
          server: SERVER,
          models: [MODEL, OTHER],
          usedBy: ['default'],
        },
      ],
    },
  )
  void SOURCE
  const opOffload = ENTRY_ROWS[2]!
  const k = ENTRY_ROWS[0]!
  const v = ENTRY_ROWS[1]!
  expect(boxIn(main, opOffload.label).checked, 'own: set').toBe(false)
  expect(boxIn(main, v.label).checked, 'own: unset').toBe(true)
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('instance-profile-entry-copy-open'),
    }),
  )
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-entry-copy-from'),
  })) as HTMLSelectElement
  const option = [...select.options].find((o) => o.textContent === 'Qwen 14B')
  fireEvent.change(select, { target: { value: option!.value } })
  await waitFor(() =>
    expect(select.selectedOptions[0]?.textContent).toBe('Qwen 14B'),
  )
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('instance-profile-entry-copy-button'),
    }),
  )
  await waitFor(() => expect(boxIn(main, v.label).checked).toBe(false))
  expect(shown(selectIn(main, v.label)), 'copied value').toBe('q8_0')
  expect(boxIn(main, opOffload.label).checked, 'lacking: ticked').toBe(true)
  expect(boxIn(main, k.label).checked, 'lacking: ticked').toBe(true)
})

// ── Unchanged rows send nothing new (reviewer pins) ─────────────────────

test.each([
  ['cache-type-k', en('model-profile-k-cache-type')],
  ['load-mode', en('model-profile-load-mode')],
])(
  'DB108b.3: a file holding the word default on %s shows it as the extra last option with the box unticked, and a save after another row changed sends it back as it is',
  async (key, label) => {
    const { bff, main } = await entry(true, { [key]: 'default' })
    const select = selectIn(main, label)
    expect(boxIn(main, label).checked, 'unticked').toBe(false)
    expect(shown(select)).toBe('default')
    expect(texts(select).at(-1), 'the extra option is last').toBe('default')
    expect(texts(select).filter((t) => t === 'default')).toHaveLength(1)
    fireEvent.click(boxIn(main, en('model-profile-repack')))
    fireEvent.click(saveButton(main))
    expect((await sent(bff, ENTRY))[key]).toBe('default')
  },
)

test('DB108b.6: on the configuration page an unchanged boxed select sends what the read gave when only another row changed: unticked the same value, ticked nothing', async () => {
  const { bff, main } = await entry(true, {
    'cache-type-v': 'q8_0',
    repack: null,
  })
  expect(boxIn(main, en('model-profile-repack')).checked).toBe(true)
  fireEvent.click(boxIn(main, en('model-profile-lazy-tensors')))
  fireEvent.click(saveButton(main))
  const values = await sent(bff, ENTRY)
  // Observed: the entry sends every key it holds, so an unticked row goes back as read.
  expect(values['cache-type-v'], 'unticked, unchanged: as read').toBe('q8_0')
  expect(values['repack'], 'ticked, unchanged').toBeUndefined()
})

test('DB108b.6: on the model profile page an unchanged boxed select, ticked or unticked, is not sent when only another row changed', async () => {
  const { bff, main } = await model(false, { pooling: 'last' })
  expect(boxIn(main, en('model-sampling-effort')).checked).toBe(true)
  fireEvent.click(boxIn(main, en('model-profile-backend-sampling')))
  fireEvent.click(saveButton(main))
  const values = await sent(bff, MODEL_PUT)
  expect(values).not.toHaveProperty('pooling')
  expect(values).not.toHaveProperty('reasoning-effort')
})

test.each(TEXTS)(
  'DB108b.5: $key unset on the configuration page, unticked, starts at its default number, is marked changed and its save sends it (the 108d.6 rule, assumed here too)',
  async (f) => {
    const { bff, main } = await entry(true, { [f.key]: null })
    fireEvent.click(boxIn(main, f.label))
    expect(textIn(main, f.label).value).toBe(f.dflt)
    expect(changedMark(main, f.label), 'marked').not.toBeNull()
    fireEvent.click(saveButton(main))
    expect((await sent(bff, ENTRY))[f.key]).toBe(f.dflt)
  },
)

// ── The UX check's states (fe/ux/check.js), pinned by source ────────────

function stateOf(name: string): string {
  const source = readFileSync(
    join(import.meta.dirname, '..', 'ux', 'check.js'),
    'utf8',
  )
  const at = source.indexOf(`name: '${name}',`)
  expect(at, `the state ${name}`).toBeGreaterThan(-1)
  const end = source.indexOf('\n  },', at)
  return source.slice(at, end)
}

test.each([
  [
    'instance-profile-entry',
    ['model-profile-hardware-config', 'model-profile-kv-cache'],
  ],
  ['model-profile', []],
])('DB108b.UX: the state %s runs the default-box probe', (name, cards) => {
  const state = stateOf(name)
  expect(state, 'the probe').toMatch(/probe:[^\n]*'default-box'/)
  for (const key of cards)
    expect(state, `opens the card ${key}`).toContain(`S['${key}']`)
})
