// Brief 108a (fe/briefs/108-default-box.md): the select with a Default box on
// the two server profile pages, the llama.cpp one (ServerForm) and the Strata
// one (StrataServerForm). Criteria DB108a.1 to DB108a.11, names `DB108a.n:`.
// Geometry (a box and a select on one line at 320 px) and the checked-and-
// enabled probe are the UX check's (fe/ux/check.js, `default-box`, the states
// `server-profile-default-box-108` and `server-profile-strata-default-box-108`).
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
import strings from './strings/en_US.json'
import {
  before,
  en,
  fakeBff,
  isHidden,
  reply,
  serverProfileDoc,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const PUT = ['PUT', '/api/profiles/server/default'] as const
const NAMES = {
  server: { default: 'default' },
  instance: { default: 'Main profile' },
  model: {},
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/profiles/server/default')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

function texts(select: HTMLSelectElement): string[] {
  return [...select.options].map((o) => o.textContent ?? '')
}

function shown(select: HTMLSelectElement): string {
  return select.options[select.selectedIndex]?.textContent ?? ''
}

/** The control an error is linked to: aria-invalid, an aria-describedby text. */
function errorUnder(el: HTMLElement, text: string) {
  expect(el.getAttribute('aria-invalid'), 'aria-invalid').toBe('true')
  const linked = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent)
  expect(linked, 'the error is in aria-describedby').toContain(text)
}

/** The elements Tab reaches inside `root`, in DOM order. */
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

function saveButton(main: HTMLElement) {
  return within(main).getByRole('button', { name: en('save-button') })
}

function changedMark(main: HTMLElement, label: string) {
  return within(groupOf(main, label)).queryByText(en('field-changed'))
}

function noDefaultOption(main: HTMLElement) {
  const bad = [...main.querySelectorAll('select')].flatMap((s) =>
    [...s.options]
      .filter((o) => (o.textContent ?? '').trim() === en('option-default'))
      .map(() => s.id),
  )
  expect(bad, 'selects that list a "default" option').toEqual([])
}

// ── The llama.cpp page ──────────────────────────────────────────────────

/** The three selects the brief gives a box: label, key, a value the file may
 * hold (read, as the wire spells it), its text, the options after the
 * empty one, and the first of them. */
const LLAMA = [
  {
    key: 'MoeCacheDirectIo',
    label: en('server-moe-direct-io'),
    file: true,
    shownAs: en('option-on'),
    rest: [en('option-on'), en('option-off')],
  },
  {
    key: 'RocblasUseHipblaslt',
    label: 'hipBLASLt',
    file: 'off',
    shownAs: en('option-off'),
    rest: [en('option-on'), en('option-off')],
  },
  {
    key: 'CudaAllreduce',
    label: en('server-allreduce'),
    file: 'internal',
    shownAs: en('option-internal'),
    rest: ['nccl', en('option-internal'), en('option-none')],
  },
] as const

/** The llama.cpp page, its document built by hand: `unset` keys left out. */
async function llama(
  values: Record<string, unknown> = {},
  options: BffOptions = {},
  extra: Record<string, unknown> = {},
  unset: string[] = [],
) {
  const doc = serverProfileDoc(values, extra)
  for (const key of unset) delete (doc.values as Record<string, unknown>)[key]
  const bff = fakeBff({
    profileNames: NAMES,
    serverProfile: () => reply(200, doc),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  return { bff, main }
}

/** All three read as unset (the key null). */
const UNSET = {
  MoeCacheDirectIo: null,
  RocblasUseHipblaslt: null,
  CudaAllreduce: null,
}
/** All three read as set. */
const SET = {
  MoeCacheDirectIo: true,
  RocblasUseHipblaslt: 'off',
  CudaAllreduce: 'internal',
}

async function saved(bff: ReturnType<typeof fakeBff>) {
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
  return (bff.to(...PUT)[0]!.body as { values: Record<string, unknown> }).values
}

test('DB108a.1: each of the three llama.cpp selects is a group named by its label holding the default box, then the select, About before both', async () => {
  const { main } = await llama(SET)
  for (const f of LLAMA) {
    const group = groupOf(main, f.label)
    const controls = [...group.querySelectorAll('input, select')]
    expect(controls.length, `${f.key}: two controls`).toBe(2)
    expect(controls[0]!.tagName, `${f.key}: the box first`).toBe('INPUT')
    expect((controls[0] as HTMLInputElement).type).toBe('checkbox')
    expect(controls[1]!.tagName, `${f.key}: the select second`).toBe('SELECT')
    expect(boxIn(main, f.label)).toBe(controls[0])
    expect(selectIn(main, f.label)).toBe(controls[1])
  }
})

test('DB108a.1: Tab goes About, box, select', async () => {
  const { main } = await llama(SET)
  for (const f of LLAMA) {
    const stops = tabbable(main)
    const a = stops.indexOf(aboutOf(main, f.label))
    const b = stops.indexOf(boxIn(main, f.label))
    const s = stops.indexOf(selectIn(main, f.label))
    expect(a, `${f.key}: About is a stop`).toBeGreaterThanOrEqual(0)
    expect(b, `${f.key}: the box follows About`).toBe(a + 1)
    expect(s, `${f.key}: the select follows the box`).toBe(b + 1)
  }
})

test('DB108a.2: ticked, the select is disabled and shows the empty option, the others stay in the list; unticked it is enabled, the empty option is gone and the value it held returns', async () => {
  const { main } = await llama(SET)
  for (const f of LLAMA) {
    const box = boxIn(main, f.label)
    const select = selectIn(main, f.label)
    expect(box.checked, `${f.key}: set in the file`).toBe(false)
    expect(shown(select)).toBe(f.shownAs)
    fireEvent.click(box)
    expect(box.checked, `${f.key}: ticked`).toBe(true)
    expect(select.disabled, `${f.key}: disabled`).toBe(true)
    expect(shown(select), `${f.key}: the empty option`).toBe('')
    for (const text of f.rest) {
      expect(texts(select), `${f.key}: ${text} stays listed`).toContain(text)
    }
    fireEvent.click(box)
    expect(select.disabled, `${f.key}: enabled`).toBe(false)
    expect(texts(select), `${f.key}: no empty option`).not.toContain('')
    expect(shown(select), `${f.key}: the held value`).toBe(f.shownAs)
  }
})

test('DB108a.2: a field loaded unset is ticked with the empty option, and unticking shows the first option, marked changed', async () => {
  const { main } = await llama(UNSET)
  for (const f of LLAMA) {
    const box = boxIn(main, f.label)
    const select = selectIn(main, f.label)
    expect(box.checked, `${f.key}: ticked`).toBe(true)
    expect(select.disabled).toBe(true)
    expect(shown(select), `${f.key}: no known default, empty`).toBe('')
    expect(changedMark(main, f.label), `${f.key}: not marked`).toBeNull()
    fireEvent.click(box)
    expect(shown(select), `${f.key}: the first option`).toBe(f.rest[0])
    expect(changedMark(main, f.label), `${f.key}: marked`).not.toBeNull()
  }
})

test('DB108a.3: no select of the llama.cpp page offers an option whose text is default', async () => {
  for (const values of [SET, UNSET]) {
    const { main } = await llama(values)
    expect(main.querySelectorAll('select').length).toBeGreaterThan(0)
    noDefaultOption(main)
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('DB108a.4: a key absent from the file reads ticked, and a ticked box sends null', async () => {
  const { main } = await llama({}, {}, {}, [
    'MoeCacheDirectIo',
    'RocblasUseHipblaslt',
    'CudaAllreduce',
  ])
  for (const f of LLAMA) {
    expect(boxIn(main, f.label).checked, `${f.key}: absent is ticked`).toBe(
      true,
    )
  }
})

test.each(LLAMA)(
  'DB108a.4: $key ticked from a set value saves null',
  async (f) => {
    const { bff, main } = await llama(SET)
    fireEvent.click(boxIn(main, f.label))
    fireEvent.click(saveButton(main))
    const values = await saved(bff)
    expect(values[f.key]).toBeNull()
  },
)

test.each(LLAMA)(
  'DB108a.4: $key unticked from unset saves its first option',
  async (f) => {
    const { bff, main } = await llama(UNSET)
    fireEvent.click(boxIn(main, f.label))
    fireEvent.click(saveButton(main))
    const values = await saved(bff)
    const want = { MoeCacheDirectIo: true, RocblasUseHipblaslt: 'on' }
    expect(values[f.key]).toBe(
      f.key === 'CudaAllreduce' ? 'nccl' : want[f.key as keyof typeof want],
    )
  },
)

// ── DB108a.5: the Bootstrap interface follows the AllReduce box ─────────

const IFNAME = en('server-nccl-ifname')

test('DB108a.5: the Bootstrap interface shows while the AllReduce box is ticked, and hides when it is unticked over internal', async () => {
  const { main } = await llama({
    CudaAllreduce: 'internal',
    NcclSocketIfname: 'eno1',
  })
  const label = en('server-allreduce')
  expect(
    within(main).queryByRole('group', { name: IFNAME }),
    'at internal',
  ).toBe(null)
  fireEvent.click(boxIn(main, label))
  expect(
    within(main).queryByRole('group', { name: IFNAME }),
    'ticked: shown',
  ).not.toBeNull()
  fireEvent.click(boxIn(main, label))
  expect(
    within(main).queryByRole('group', { name: IFNAME }),
    'unticked over internal: hidden',
  ).toBe(null)
})

test('DB108a.5: the Bootstrap interface shows at nccl, and a file with no AllReduce key', async () => {
  for (const values of [
    { CudaAllreduce: 'nccl', NcclSocketIfname: 'eno1' },
    { CudaAllreduce: null, NcclSocketIfname: 'eno1' },
  ]) {
    const { main } = await llama(values)
    expect(
      within(main).queryByRole('group', { name: IFNAME }),
      JSON.stringify(values),
    ).not.toBeNull()
    cleanup()
    vi.unstubAllGlobals()
  }
})

// ── DB108a.7: the Snapshot folder ───────────────────────────────────────

const SNAP = en('server-snapshot-folder')

test('DB108a.7: the Snapshot folder is a group with the default box before its text; ticked, the input is disabled and shows defaults.StateDir', async () => {
  const { main } = await llama({ StateDir: null })
  const box = boxIn(main, SNAP)
  const input = textIn(main, SNAP)
  expect(before(box, input), 'box before the input').toBe(true)
  expect(box.checked, 'a null StateDir is ticked').toBe(true)
  expect(input.disabled).toBe(true)
  expect(input.value).toBe(serverProfileDoc().defaults.StateDir)
  expect(input.getAttribute('placeholder') ?? '', 'no placeholder').toBe('')
})

test('DB108a.7: ticked, the input is empty when the read gives no default; unticked it takes the typed folder and Save sends it', async () => {
  const { bff, main } = await llama(
    { StateDir: null },
    {},
    { defaults: { ...serverProfileDoc().defaults, StateDir: null } },
  )
  const input = textIn(main, SNAP)
  expect(input.value).toBe('')
  fireEvent.click(boxIn(main, SNAP))
  expect(input.disabled).toBe(false)
  type(input, '/srv/state')
  fireEvent.click(saveButton(main))
  expect((await saved(bff)).StateDir).toBe('/srv/state')
})

test('DB108a.7: ticking a set folder sends null for StateDir', async () => {
  const { bff, main } = await llama({ StateDir: '/data/llama-state' })
  expect(boxIn(main, SNAP).checked).toBe(false)
  expect(textIn(main, SNAP).value).toBe('/data/llama-state')
  fireEvent.click(boxIn(main, SNAP))
  fireEvent.click(saveButton(main))
  expect((await saved(bff)).StateDir).toBeNull()
})

test('DB108a.7: with Save on shutdown off, the box and the input are both disabled, ticked or not', async () => {
  for (const StateDir of [null, '/data/llama-state']) {
    const { main } = await llama({ SaveStateOnShutdown: false, StateDir })
    expect(boxIn(main, SNAP).disabled, `${StateDir}: box`).toBe(true)
    expect(textIn(main, SNAP).disabled, `${StateDir}: input`).toBe(true)
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('DB108a.7: the two folder placeholder texts are dropped from the strings file', () => {
  const keys = Object.keys(strings)
  expect(keys).not.toContain('server-folder-instance-default')
  expect(keys).not.toContain('server-folder-unused-default')
})

// ── DB108a.9, DB108a.10 on the llama.cpp page ───────────────────────────

test('DB108a.9: ticking marks the field changed and writes nothing; Discard restores the box', async () => {
  const { bff, main } = await llama(SET)
  const label = en('server-allreduce')
  fireEvent.click(boxIn(main, label))
  await Promise.resolve()
  expect(changedMark(main, label), 'marked against the read').not.toBeNull()
  expect(bff.to(...PUT), 'nothing written').toHaveLength(0)
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  expect(boxIn(main, label).checked, 'the box is back').toBe(false)
  expect(shown(selectIn(main, label))).toBe(en('option-internal'))
  expect(changedMark(main, label)).toBeNull()
})

test('DB108a.9: unticking a field loaded unset marks it, and ticking it again unmarks it', async () => {
  const { main } = await llama(UNSET)
  const label = en('server-moe-direct-io')
  fireEvent.click(boxIn(main, label))
  expect(changedMark(main, label)).not.toBeNull()
  fireEvent.click(boxIn(main, label))
  expect(changedMark(main, label)).toBeNull()
})

test('DB108a.10: a refusal on a ticked field marks the box, not the disabled select, and focuses the box', async () => {
  const { main } = await llama(UNSET, {
    serverProfileSave: () =>
      reply(422, {
        key: 'not-one-of',
        args: ['MoeCacheDirectIo', 'yes', 'true, false'],
        field: 'MoeCacheDirectIo',
      }),
  })
  const label = en('server-moe-direct-io')
  type(within(main).getByRole('textbox', { name: 'Batch threads' }), '17')
  fireEvent.click(saveButton(main))
  const text = en('api-not-one-of', 'MoeCacheDirectIo', 'yes', 'true, false')
  await within(groupOf(main, label)).findByText(text)
  expect(boxIn(main, label).checked, 'still ticked').toBe(true)
  errorUnder(boxIn(main, label), text)
  await waitFor(() =>
    expect(document.activeElement, 'focus on the box').toBe(boxIn(main, label)),
  )
  expect(
    selectIn(main, label).getAttribute('aria-invalid'),
    'the disabled select carries no mark',
  ).toBeNull()
})

// ── The Strata page ─────────────────────────────────────────────────────

const ROOM = en('strata-server-answer-room')
const RETRY = en('strata-server-close-retry')
const HOSTS = en('strata-server-hosts')
const BACKEND = en('strata-server-backend')
const PARALLEL = en('strata-server-parallel')

function strataDoc(
  values: Record<string, string> = {},
  extra: Record<string, unknown> = {},
) {
  return {
    id: 'default',
    name: 'default',
    engine: 'strata',
    engineAvailable: true,
    values,
    defaults: {
      ShutdownTimeout: '30',
      AnswerRoom: 'on',
      ReasoningCloseRetry: 'off',
    },
    backends: ['hip'],
    tags: [],
    revision: 'r-strata-1',
    usedBy: ['default'],
    instance: 'default',
    ...extra,
  }
}

async function strata(
  values: Record<string, string> = {},
  extra: Record<string, unknown> = {},
  options: BffOptions = {},
) {
  const bff = fakeBff({
    profileNames: NAMES,
    serverProfile: () => reply(200, strataDoc(values, extra)),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('group', { name: PARALLEL }, { timeout: 1500 })
  return { bff, main }
}

const STRATA = [
  {
    key: 'AnswerRoom',
    label: ROOM,
    on: en('option-on'),
    other: en('option-off'),
  },
  {
    key: 'ReasoningCloseRetry',
    label: RETRY,
    on: en('option-off'),
    other: en('option-on'),
  },
] as const

test('DB108a.1 (Strata): Answer room and Close retry are groups holding the default box, then the select; Tab goes About, box, select', async () => {
  const { main } = await strata({
    AnswerRoom: 'off',
    ReasoningCloseRetry: 'on',
  })
  for (const f of STRATA) {
    const controls = [
      ...groupOf(main, f.label).querySelectorAll('input, select'),
    ]
    expect((controls[0] as HTMLInputElement).type, `${f.key}: box first`).toBe(
      'checkbox',
    )
    expect(controls[1]!.tagName, `${f.key}: select second`).toBe('SELECT')
    const stops = tabbable(main)
    const a = stops.indexOf(aboutOf(main, f.label))
    expect(stops.indexOf(boxIn(main, f.label)), `${f.key}: box`).toBe(a + 1)
    expect(stops.indexOf(selectIn(main, f.label)), `${f.key}: select`).toBe(
      a + 2,
    )
  }
})

test('DB108a.2 and DB108a.6: ticked, Answer room shows on and Close retry shows off, disabled, the other option still listed; unticking from a file value returns it', async () => {
  const { main } = await strata({
    AnswerRoom: 'off',
    ReasoningCloseRetry: 'on',
  })
  for (const f of STRATA) {
    const box = boxIn(main, f.label)
    const select = selectIn(main, f.label)
    expect(box.checked, `${f.key}: set in the file`).toBe(false)
    expect(shown(select)).toBe(f.other)
    fireEvent.click(box)
    expect(select.disabled, `${f.key}: disabled`).toBe(true)
    expect(shown(select), `${f.key}: the known default`).toBe(f.on)
    expect(texts(select), `${f.key}: both stay listed`).toEqual(
      expect.arrayContaining([en('option-on'), en('option-off')]),
    )
    fireEvent.click(box)
    expect(select.disabled).toBe(false)
    expect(shown(select), `${f.key}: the held value`).toBe(f.other)
  }
})

test('DB108a.2 and DB108a.6: unset, they read ticked at the known default; unticking keeps the default, marks the field and Save sends it', async () => {
  const { bff, main } = await strata({})
  for (const f of STRATA) {
    expect(boxIn(main, f.label).checked, `${f.key}: ticked`).toBe(true)
    expect(shown(selectIn(main, f.label))).toBe(f.on)
    fireEvent.click(boxIn(main, f.label))
    expect(shown(selectIn(main, f.label)), `${f.key}: still the default`).toBe(
      f.on,
    )
    expect(changedMark(main, f.label), `${f.key}: marked`).not.toBeNull()
  }
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
  expect((bff.to(...PUT)[0]!.body as { values: unknown }).values).toEqual({
    AnswerRoom: 'on',
    ReasoningCloseRetry: 'off',
  })
})

test('DB108a.6: ticking a set Answer room and Close retry sends null for both', async () => {
  const { bff, main } = await strata({
    AnswerRoom: 'off',
    ReasoningCloseRetry: 'on',
  })
  fireEvent.click(boxIn(main, ROOM))
  fireEvent.click(boxIn(main, RETRY))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
  expect((bff.to(...PUT)[0]!.body as { values: unknown }).values).toEqual({
    AnswerRoom: null,
    ReasoningCloseRetry: null,
  })
})

test('DB108a.6: Allowed hosts takes the text box: unset is ticked and shows the default words in a span in place of the input (108e.4b)', async () => {
  const { main } = await strata({})
  const box = boxIn(main, HOSTS)
  expect(box.checked).toBe(true)
  const span = box
    .closest('fieldset')!
    .querySelector<HTMLElement>('span.default-words')
  expect(span?.textContent).toBe(en('field-default-words-hosts'))
  expect(box.getAttribute('aria-describedby') ?? '').toContain(span!.id)
  expect(
    box.closest('fieldset')!.querySelector('input[type=text]'),
    'no input while ticked',
  ).toBeNull()
})

test('DB108a.6: a set Allowed hosts is unticked and editable; ticking disables the input and shows the default words, unticking brings the value back, Save sends null when ticked', async () => {
  const { bff, main } = await strata({ AllowedHosts: 'nas.local' })
  const input = textIn(main, HOSTS)
  expect(boxIn(main, HOSTS).checked).toBe(false)
  expect(input.value).toBe('nas.local')
  fireEvent.click(boxIn(main, HOSTS))
  expect(
    boxIn(main, HOSTS).closest('fieldset')!.querySelector('span.default-words')
      ?.textContent,
  ).toBe(en('field-default-words-hosts'))
  fireEvent.click(boxIn(main, HOSTS))
  expect(textIn(main, HOSTS).value, 'the typed text comes back').toBe(
    'nas.local',
  )
  fireEvent.click(boxIn(main, HOSTS))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
  expect((bff.to(...PUT)[0]!.body as { values: unknown }).values).toEqual({
    AllowedHosts: null,
  })
})

// ── DB108a.3 and DB108a.8 on the Strata page ────────────────────────────

test('DB108a.3: no select of the Strata page offers an option whose text is default, with one build or two', async () => {
  for (const extra of [{}, { backends: ['hip', 'cuda'] }]) {
    const { main } = await strata({}, extra)
    expect(main.querySelectorAll('select').length).toBeGreaterThan(0)
    noDefaultOption(main)
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('DB108a.8 (amended by 120 FU120.4): with one build installed and no key, the Backend is that build as text, not a one-option select, and a save sends nothing for it', async () => {
  const { bff, main } = await strata({})
  const group = groupOf(main, BACKEND)
  expect(within(group).queryByRole('combobox'), 'no select').toBeNull()
  expect(within(group).getByText(en('strata-backend-hip')).tagName).toBe('P')
  // Parallel's box is ticked at an absent key: untick it first.
  if (boxIn(main, PARALLEL).checked) fireEvent.click(boxIn(main, PARALLEL))
  type(textIn(main, PARALLEL), '6')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
  expect((bff.to(...PUT)[0]!.body as { values: unknown }).values).toEqual({
    Parallel: '6',
  })
})

test('DB108a.8: with two builds and none chosen the choose prompt stays, selected, and Save is refused with field-error-choose', async () => {
  const { bff, main } = await strata({}, { backends: ['hip', 'cuda'] })
  const select = selectIn(main, BACKEND)
  expect(texts(select)).toEqual([
    en('option-choose'),
    en('strata-backend-hip'),
    en('strata-backend-cuda'),
  ])
  expect(shown(select)).toBe(en('option-choose'))
  if (boxIn(main, PARALLEL).checked) fireEvent.click(boxIn(main, PARALLEL))
  type(textIn(main, PARALLEL), '6')
  fireEvent.click(saveButton(main))
  await within(groupOf(main, BACKEND)).findByText(en('field-error-choose'))
  expect(bff.to(...PUT), 'nothing sent').toHaveLength(0)
})

// ── DB108a.9, DB108a.10, DB108a.11 on the Strata page ───────────────────

test('DB108a.9 (Strata): ticking marks the field changed and writes nothing; Discard restores the box', async () => {
  const { bff, main } = await strata({ AnswerRoom: 'off' })
  fireEvent.click(boxIn(main, ROOM))
  expect(changedMark(main, ROOM), 'marked').not.toBeNull()
  expect(bff.to(...PUT), 'nothing written').toHaveLength(0)
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  expect(boxIn(main, ROOM).checked).toBe(false)
  expect(shown(selectIn(main, ROOM))).toBe(en('option-off'))
  expect(changedMark(main, ROOM)).toBeNull()
})

test('DB108a.10 (Strata): a refusal on a ticked Answer room marks the box, not the disabled select, and focuses the box', async () => {
  const { main } = await strata(
    {},
    {},
    {
      serverProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['AnswerRoom', 'maybe', 'on, off'],
          field: 'AnswerRoom',
        }),
    },
  )
  if (boxIn(main, PARALLEL).checked) fireEvent.click(boxIn(main, PARALLEL))
  type(textIn(main, PARALLEL), '6')
  fireEvent.click(saveButton(main))
  const text = en('api-not-one-of', 'AnswerRoom', 'maybe', 'on, off')
  await within(groupOf(main, ROOM)).findByText(text)
  expect(boxIn(main, ROOM).checked).toBe(true)
  errorUnder(boxIn(main, ROOM), text)
  await waitFor(() => expect(document.activeElement).toBe(boxIn(main, ROOM)))
  expect(selectIn(main, ROOM).getAttribute('aria-invalid')).toBeNull()
})

test('DB108a.11: the Strata form names its boxes with field-default, not option-default', () => {
  const source = readFileSync(
    join(import.meta.dirname, 'StrataServerForm.tsx'),
    'utf8',
  )
  expect(source).not.toContain("'option-default'")
  expect(source).toContain("'field-default'")
})
