// Brief 95 (fe/briefs/95-moe-cache-editable.md): the entry page's "MoE cache"
// row (`moe-cache-mib`) becomes editable. The criteria are 95.1 to 95.14 of the
// brief's section 4; the UX check's states (section 5) are pinned by source in
// InstanceProfileMoeCache95Ux.test.ts. Criterion 95.13 (320 px, 200% text, the
// grid) is a layout fact jsdom does not draw: it is the UX check's, not here.
//
// The words are read from strings/en_US.json, as InstanceProfileShare94.test.tsx
// reads them: a key the coder has not added reads as the key in brackets, so
// each test fails on the row or the text it cannot find.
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
import { fieldId } from './ModelProfileCards.tsx'
import { instanceProfileModelHref, modelProfileHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  MODEL_PROFILE_ID,
  before,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelInfo,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const CACHE = 'moe-cache-mib'
const SHARE = 'moe-cache-cpu-share'
const SPLIT = 'split-mode'
const MODEL_FILE = '/m/Qwen3-27B.gguf'

/** The entry's read. The cache is 512 unless a test says otherwise, and the
 *  split mode is `layer` (the entry doc's default), so no tensor note by default. */
function entryDoc(
  values: Record<string, string | null> = {},
  extra: Record<string, unknown> = {},
) {
  return instanceProfileModelEntryDoc(
    { [CACHE]: '512', ...values },
    { profile: PROFILE, server: SERVER, ...extra },
  )
}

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
    model: MODEL_FILE,
  },
]

/** A model file with experts: the page's facts read it as a MoE model. */
const EXPERTS: ModelInfo = {
  model: MODEL_FILE,
  info: { blockCount: 48, moe: true, expertCount: 128, expertUsed: 8 },
  reason: null,
}

/** A dense model file: the page's facts read it with no experts. */
const DENSE: ModelInfo = {
  model: MODEL_FILE,
  info: { blockCount: 40, moe: false, expertCount: 0, expertUsed: 0 },
  reason: null,
}

function modelDoc() {
  return modelProfileDoc(
    { 'spec-type': 'draft-mtp' },
    { enabled: undefined, usedBy: [PROFILE] },
  )
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt(instanceProfileModelHref(PROFILE, MODEL))
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The English of a key, read from strings/en_US.json as the page reads it. */
function words(key: string, ...args: string[]): string {
  const english = (strings as Record<string, string>)[key] ?? `[${key}]`
  let out = english
  args.forEach((a, i) => {
    out = out.replace(`{${i}}`, a)
  })
  return out
}

function open(
  options: BffOptions = {},
  values: Record<string, string | null> = {},
) {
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
    instanceProfileModelEntry: () => reply(200, entryDoc(values)),
    modelProfile: () => reply(200, modelDoc()),
    modelInfo: EXPERTS,
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** The page with its read in: the h1 is the model id and the bff is quiet. */
async function loaded(
  options: BffOptions = {},
  values: Record<string, string | null> = {},
) {
  const r = open(options, values)
  await within(r.main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(r.bff)
  return r
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function typeInto(el: HTMLInputElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

/** The control of a field, by its key (`ModelProfileCards.tsx`'s `-control`). */
function controlOf(key: string): HTMLElement {
  const el = document.getElementById(`${fieldId(key)}-control`)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  return el as HTMLElement
}

/** The MoE cache's input: a text field, not disabled. */
function cache(main: HTMLElement): HTMLInputElement {
  const el = controlOf(CACHE)
  expect(el.tagName, 'the MoE cache is a text input').toBe('INPUT')
  expect(main.contains(el), 'the MoE cache is on the page').toBe(true)
  return el as HTMLInputElement
}

/** The GPU split mode's select (the entry's draft). */
function split(main: HTMLElement): HTMLSelectElement {
  const el = controlOf(SPLIT)
  expect(el.tagName, 'the split mode is a select').toBe('SELECT')
  expect(main.contains(el), 'the split mode is on the page').toBe(true)
  return el as HTMLSelectElement
}

/** Every field control of the page, in DOM order. */
function controlsIn(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('[id$="-control"]')]
}

/** The texts of the control's `aria-describedby`, each one as its text. */
function described(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
}

function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the sticky Save bar').toBeTruthy()
  return el as HTMLElement
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(bar(main)).getByRole('button', { name: words('save-button') })
}

async function save(main: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  press(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
}

/** The whole body of the n-th PUT of the entry. */
function sentSave(
  bff: ReturnType<typeof fakeBff>,
  n = 1,
): Record<string, unknown> {
  const calls = bff.to('PUT', ENTRY)
  expect(calls.length, `the page sent ${n} save`).toBeGreaterThanOrEqual(n)
  return calls[n - 1]!.body as Record<string, unknown>
}

function offerButtons(root: HTMLElement): HTMLButtonElement[] {
  return within(root).queryAllByRole('button', {
    name: /^Restart /,
  }) as HTMLButtonElement[]
}

/** Picks a GPU split mode by its value; the option is found by the text the page
 *  shows for it (`model-profile-split-<value>`), never by its value. */
async function pickSplit(main: HTMLElement, mode: string) {
  const select = split(main)
  const label = words(`model-profile-split-${mode}`)
  await waitFor(() =>
    expect(
      Array.from(select.options).some((o) => o.textContent?.trim() === label),
      `the option ${label}`,
    ).toBe(true),
  )
  const option = Array.from(select.options).find(
    (o) => o.textContent?.trim() === label,
  )!
  fireEvent.change(select, { target: { value: option.value } })
}

const OFF_NOTE = () => words('model-profile-moe-cache-share-off')
const TENSOR_NOTE = () => words('model-profile-moe-cache-tensor-note')

// ── 95.1: the input is open ─────────────────────────────────────────────

test('95.1: the MoE cache input is enabled, not disabled and not aria-disabled', async () => {
  const { main } = await loaded()
  const input = cache(main)
  expect(input.disabled, 'not disabled').toBe(false)
  expect(input.getAttribute('aria-disabled'), 'not aria-disabled').not.toBe(
    'true',
  )
})

test.each([
  ['dense', { modelInfo: DENSE }],
  ['experts', { modelInfo: EXPERTS }],
  [
    'failed',
    {
      modelInfo: {
        model: MODEL_FILE,
        info: null,
        reason: { key: 'model-info-missing', args: [MODEL_FILE] },
      },
    },
  ],
])(
  '95.1: with the model facts %s the MoE cache input stays enabled, shows MiB, has no slider and no placeholder',
  async (_state, options) => {
    const { main } = await loaded(options as BffOptions)
    expect(
      controlOf('ctx-size'),
      'positive control: a card field is drawn in this facts state',
    ).toBeTruthy()
    const input = cache(main)
    expect(input.disabled, 'not disabled').toBe(false)
    expect(input.getAttribute('aria-disabled')).not.toBe('true')
    expect(input.placeholder, 'no placeholder (criterion 87)').toBe('')
    const row = input.closest('.field')!
    expect(row.querySelector('.unit')?.textContent, 'the unit is shown').toBe(
      'MiB',
    )
    expect(row.querySelector('input[type="range"]'), 'no slider').toBeNull()
  },
)

// ── 95.2: the value ─────────────────────────────────────────────────────

test("95.2: the MoE cache shows the entry's moe-cache-mib", async () => {
  const { main } = await loaded({}, { [CACHE]: '512' })
  expect(cache(main).value).toBe('512')
})

test('95.2 (amended by 108e): the MoE cache shows its default 0 when the entry has no moe-cache-mib', async () => {
  const { main } = await loaded({}, { [CACHE]: null })
  expect(cache(main).value).toBe('0')
})

// ── 95.3: the removed note ──────────────────────────────────────────────

test('95.3: the old note "stays as the file has it" is nowhere on the entry page', async () => {
  const { main } = await loaded()
  expect(
    controlOf('n-cpu-moe'),
    'positive control: the MoE CPU layers row is drawn',
  ).toBeTruthy()
  expect(
    within(main).queryByText(/MoE cache stays as the file has it/),
    'no moe-later note',
  ).toBeNull()
})

test('95.3: the key model-profile-moe-later is not in en_US.json', () => {
  const table = strings as Record<string, string>
  expect(table['model-profile-moe-later'], 'the retired key').toBeUndefined()
})

// ── 95.4: client validation ─────────────────────────────────────────────

test.each(['', '0', '512'])(
  '95.4: the value %j is valid: no error, aria-invalid not true',
  async (value) => {
    const { main } = await loaded()
    typeInto(cache(main), value)
    expect(cache(main).getAttribute('aria-invalid')).not.toBe('true')
    expect(
      within(main).queryByText(words('field-error-number-min', '0')),
    ).toBeNull()
  },
)

test.each(['abc', '-1', '1.5', '1e3'])(
  '95.4: the value %j is refused: aria-invalid, the minimum error under the field, and no request on Save',
  async (value) => {
    const { bff, main } = await loaded()
    typeInto(cache(main), value)
    press(saveButton(main))
    await within(main).findByText(words('save-invalid'))
    const el = cache(main)
    expect(el.getAttribute('aria-invalid'), 'marked').toBe('true')
    expect(described(el), "the error is the field's description").toContain(
      words('field-error-number-min', '0'),
    )
    await waitFor(() =>
      expect(document.activeElement, 'focus on the cache').toBe(el),
    )
    expect(
      within(main).getByText(words('save-invalid')).closest('[role="alert"]'),
      'save-invalid is in the alert',
    ).not.toBeNull()
    expect(bff.to('PUT', ENTRY), 'no save request was sent').toHaveLength(0)
  },
)

// ── 95.5: the save body ─────────────────────────────────────────────────

test('95.5: a valid value is sent as typed', async () => {
  const { bff, main } = await loaded()
  typeInto(cache(main), '1024')
  await save(main, bff)
  expect(sentSave(bff)['values'] as Record<string, unknown>).toMatchObject({
    [CACHE]: '1024',
  })
})

test('95.5: a blank MoE cache is sent as the key removed (null)', async () => {
  const { bff, main } = await loaded({}, { [CACHE]: '512' })
  typeInto(cache(main), '')
  await save(main, bff)
  expect(
    (sentSave(bff)['values'] as Record<string, unknown>)[CACHE],
    'the key removed',
  ).toBeNull()
})

test('95.5: a save with no change to the MoE cache sends the value the read gave', async () => {
  const { bff, main } = await loaded({}, { [CACHE]: '512' })
  typeInto(controlOf('ctx-size') as HTMLInputElement, '16384')
  await save(main, bff)
  expect(
    (sentSave(bff)['values'] as Record<string, unknown>)[CACHE],
    'unchanged',
  ).toBe('512')
})

// ── 95.6: the share's off note follows the cache ────────────────────────

test('95.6: typing 512 in the MoE cache removes the share off note before any Save', async () => {
  const { main } = await loaded({}, { [CACHE]: null })
  expect(
    within(main).getByText(OFF_NOTE()),
    'positive control: the off note is shown with the cache blank',
  ).toBeTruthy()
  typeInto(cache(main), '512')
  expect(within(main).queryByText(OFF_NOTE())).toBeNull()
})

test('95.6: clearing the MoE cache brings the share off note back; 0 does too', async () => {
  const { main } = await loaded({}, { [CACHE]: '512' })
  typeInto(cache(main), '')
  expect(within(main).getByText(OFF_NOTE())).toBeTruthy()
  typeInto(cache(main), '512')
  expect(within(main).queryByText(OFF_NOTE())).toBeNull()
  typeInto(cache(main), '0')
  expect(within(main).getByText(OFF_NOTE())).toBeTruthy()
})

// ── 95.7: the tensor note ───────────────────────────────────────────────

test('95.7: with the cache 512 and split mode tensor loaded, the tensor note is under the cache and named by it', async () => {
  const { main } = await loaded({}, { [CACHE]: '512', [SPLIT]: 'tensor' })
  const note = within(main).getByText(TENSOR_NOTE())
  expect(note.id, 'the note has an id').not.toBe('')
  expect(
    cache(main).getAttribute('aria-describedby') ?? '',
    'the cache names the note',
  ).toContain(note.id)
})

// Each absence case flips the same page into the case that shows the note
// (the positive control): an absence pin that stays green by absence alone is
// not a pin.
test.each([
  [
    'cache 0',
    { [CACHE]: '0', [SPLIT]: 'tensor' },
    async (m: HTMLElement) => typeInto(cache(m), '512'),
  ],
  [
    'cache blank',
    { [CACHE]: null, [SPLIT]: 'tensor' },
    async (m: HTMLElement) => typeInto(cache(m), '512'),
  ],
  [
    'split layer',
    { [CACHE]: '512', [SPLIT]: 'layer' },
    (m: HTMLElement) => pickSplit(m, 'tensor'),
  ],
  [
    'split row',
    { [CACHE]: '512', [SPLIT]: 'row' },
    (m: HTMLElement) => pickSplit(m, 'tensor'),
  ],
  [
    'split none',
    { [CACHE]: '512', [SPLIT]: 'none' },
    (m: HTMLElement) => pickSplit(m, 'tensor'),
  ],
  [
    'split blank',
    { [CACHE]: '512', [SPLIT]: null },
    (m: HTMLElement) => pickSplit(m, 'tensor'),
  ],
])(
  '95.7: with %s the tensor note is not in the DOM, and it shows once the case flips to cache 512 with tensor',
  async (_case, values, flip) => {
    const { main } = await loaded({}, values as Record<string, string | null>)
    expect(
      cache(main),
      'positive control: the cache is on the page',
    ).toBeTruthy()
    expect(within(main).queryByText(TENSOR_NOTE())).toBeNull()
    await flip(main)
    expect(
      within(main).getByText(TENSOR_NOTE()),
      'the flipped case shows the note',
    ).toBeTruthy()
  },
)

test('95.7: the note follows the split mode picked and the cache typed, with no Save', async () => {
  const { bff, main } = await loaded({}, { [CACHE]: '512', [SPLIT]: 'layer' })
  expect(within(main).queryByText(TENSOR_NOTE())).toBeNull()
  await pickSplit(main, 'tensor')
  expect(
    within(main).getByText(TENSOR_NOTE()),
    'the note appears on the pick',
  ).toBeTruthy()
  typeInto(cache(main), '0')
  expect(within(main).queryByText(TENSOR_NOTE())).toBeNull()
  expect(bff.to('PUT', ENTRY), 'no save was sent').toHaveLength(0)
})

test('95.7: the tensor note is not role="alert"', async () => {
  const { main } = await loaded({}, { [CACHE]: '512', [SPLIT]: 'tensor' })
  const note = within(main).getByText(TENSOR_NOTE())
  expect(note.closest('[role="alert"]'), 'not an alert').toBeNull()
})

// ── 95.8: the live region ───────────────────────────────────────────────

test('95.8: the container with role="status" is in the DOM before the note appears, and holds the note', async () => {
  const { main } = await loaded({}, { [CACHE]: '512', [SPLIT]: 'layer' })
  const row = cache(main).closest('.field')!
  const region = row.querySelector('[role="status"]')
  expect(region, 'the status container is there before the note').not.toBeNull()
  expect(within(main).queryByText(TENSOR_NOTE())).toBeNull()
  await pickSplit(main, 'tensor')
  const note = within(main).getByText(TENSOR_NOTE())
  expect(
    region!.contains(note),
    'the note sits inside the status container that was already there',
  ).toBe(true)
})

// ── 95.9: the manager's refusal ─────────────────────────────────────────

test('95.9: a 422 moe-cache-with-tensor-split on Save shows its text under the cache, marks it and moves focus to it', async () => {
  const { bff, main } = await loaded(
    {
      instanceProfileModelSave: () =>
        reply(422, {
          key: 'moe-cache-with-tensor-split',
          args: [],
          field: CACHE,
        }),
    },
    { [CACHE]: '512', [SPLIT]: 'layer' },
  )
  const input = cache(main)
  await pickSplit(main, 'tensor')
  await save(main, bff)
  await waitFor(() =>
    expect(input.getAttribute('aria-invalid'), 'the field is marked').toBe(
      'true',
    ),
  )
  expect(described(input), "the refusal is the cache field's error").toContain(
    words('api-moe-cache-with-tensor-split'),
  )
  await waitFor(() =>
    expect(document.activeElement, 'focus on the cache').toBe(input),
  )
})

test('95.9: the refusal is not in the page alert', async () => {
  const { bff, main } = await loaded(
    {
      instanceProfileModelSave: () =>
        reply(422, {
          key: 'moe-cache-with-tensor-split',
          args: [],
          field: CACHE,
        }),
    },
    { [CACHE]: '512', [SPLIT]: 'layer' },
  )
  await pickSplit(main, 'tensor')
  await save(main, bff)
  await waitFor(() =>
    expect(cache(main).getAttribute('aria-invalid')).toBe('true'),
  )
  const alerts = within(main).queryAllByRole('alert')
  expect(
    alerts.some((a) =>
      (a.textContent ?? '').includes(words('api-moe-cache-with-tensor-split')),
    ),
    'not in the page alert',
  ).toBe(false)
})

test('95.9: while the refusal shows, the tensor note is hidden; editing the cache clears the refusal', async () => {
  const { bff, main } = await loaded(
    {
      instanceProfileModelSave: () =>
        reply(422, {
          key: 'moe-cache-with-tensor-split',
          args: [],
          field: CACHE,
        }),
    },
    { [CACHE]: '512', [SPLIT]: 'tensor' },
  )
  expect(
    within(main).getByText(TENSOR_NOTE()),
    'positive control: the tensor note shows before the refusal',
  ).toBeTruthy()
  typeInto(cache(main), '1024')
  await save(main, bff)
  await waitFor(() =>
    expect(cache(main).getAttribute('aria-invalid')).toBe('true'),
  )
  expect(
    within(main).queryByText(TENSOR_NOTE()),
    'hidden under the error',
  ).toBeNull()
  typeInto(cache(main), '0')
  expect(cache(main).getAttribute('aria-invalid')).not.toBe('true')
})

// The words are a literal here: read from en_US.json they would pin whatever
// text the file holds.
test('95.9: a 422 moe-cache-below-floor shows its text, filled in, under the cache, marks it and moves focus to it', async () => {
  const { bff, main } = await loaded(
    {
      instanceProfileModelSave: () =>
        reply(422, {
          key: 'moe-cache-below-floor',
          args: ['1', '27'],
          field: CACHE,
        }),
    },
    { [CACHE]: '512', [SPLIT]: 'layer' },
  )
  const input = cache(main)
  typeInto(input, '1')
  await save(main, bff)
  await waitFor(() =>
    expect(input.getAttribute('aria-invalid'), 'the field is marked').toBe(
      'true',
    ),
  )
  expect(described(input), "the refusal is the cache field's error").toContain(
    'MoE cache 1 MiB is too small: this model needs at least 27 MiB, room for the experts of one token, or llama.cpp would not load it. Raise the MoE cache, or set it to 0 for no cache.',
  )
  await waitFor(() =>
    expect(document.activeElement, 'focus on the cache').toBe(input),
  )
})

// ── 95.10: the model profile page keeps no row ──────────────────────────

test('95.10: the model profile page draws no MoE cache and no MoE cache CPU share row', async () => {
  startAt(modelProfileHref(MODEL))
  const r = open()
  await within(r.main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(r.bff)
  expect(
    document.getElementById(`${fieldId('temperature')}-box`),
    'positive control: a model profile field is drawn (its Default box: 108e.4b draws words, no input, while ticked)',
  ).toBeTruthy()
  expect(
    document.getElementById(`${fieldId(CACHE)}-control`),
    'no MoE cache row on the model profile page',
  ).toBeNull()
  expect(
    document.getElementById(`${fieldId(SHARE)}-control`),
    'no share row on the model profile page',
  ).toBeNull()
})

// ── 95.11: the restart offer ────────────────────────────────────────────

test("95.11: a saved MoE cache shows the page's Restart offer when the instance runs", async () => {
  const { bff, main } = await loaded({
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-2', running: ['default'], notConverged: [] }),
  })
  typeInto(cache(main), '1024')
  await save(main, bff)
  await waitFor(() => expect(offerButtons(bar(main))).toHaveLength(1))
})

// ── 95.12: keyboard and reader ──────────────────────────────────────────

test('95.12: the tab order is MoE CPU layers, MoE cache, MoE cache CPU share, Dense FFN CPU layers', async () => {
  const { main } = await loaded()
  const ctl = controlsIn(main)
  const moeCpu = ctl.indexOf(controlOf('n-cpu-moe'))
  const at = ctl.indexOf(cache(main))
  const share = ctl.indexOf(controlOf(SHARE))
  const ffn = ctl.indexOf(controlOf('n-cpu-ffn'))
  expect(moeCpu, 'MoE CPU layers is a stop').toBeGreaterThanOrEqual(0)
  expect(at, 'MoE cache is a stop').toBeGreaterThan(moeCpu)
  expect(share, 'the share is a stop').toBeGreaterThan(at)
  expect(ffn, 'Dense FFN CPU layers is a stop').toBeGreaterThan(share)
  expect(before(controlOf('n-cpu-moe'), cache(main))).toBe(true)
})

test('95.12: the MoE cache is named by its visible label "MoE cache"', async () => {
  const { main } = await loaded()
  expect(
    within(main).getByRole('textbox', {
      name: words('model-profile-moe-cache'),
    }),
  ).toBe(cache(main))
})

test('95.12: the tensor note does not take focus from the split mode it was picked in', async () => {
  const { main } = await loaded({}, { [CACHE]: '512', [SPLIT]: 'layer' })
  const select = split(main)
  select.focus()
  await pickSplit(main, 'tensor')
  within(main).getByText(TENSOR_NOTE())
  expect(document.activeElement, 'focus stays on the select').toBe(select)
})

// ── 95.14: the strings ──────────────────────────────────────────────────

const KEYS = [
  'model-profile-moe-cache',
  'model-profile-moe-cache-tensor-note',
  'api-moe-cache-with-tensor-split',
]

test('95.14: en_US.json holds every key the MoE cache row reads', () => {
  const table = strings as Record<string, string>
  expect(
    KEYS.filter((k) => table[k] === undefined),
    'missing keys',
  ).toEqual([])
})

test('95.14: no MoE cache string holds an em-dash', () => {
  const table = strings as Record<string, string>
  expect(
    KEYS.filter((k) => typeof table[k] !== 'string' || table[k].includes('—')),
    'keys with an em-dash',
  ).toEqual([])
})

test("95.14: the tensor note and the refusal are the brief's English", () => {
  const table = strings as Record<string, string>
  expect(table['model-profile-moe-cache-tensor-note']).toBe(
    'GPU split mode is tensor, which does not work with a MoE cache: Save will be refused. Set the cache to 0 or pick another split mode.',
  )
  expect(table['api-moe-cache-with-tensor-split']).toBe(
    "MoE cache with GPU split mode tensor: llama.cpp's MoE cache does not support tensor parallelism and the model would not load. Set the MoE cache to 0 or pick another GPU split mode.",
  )
})

test("95.14: the label is the brief's English", () => {
  const table = strings as Record<string, string>
  expect(table['model-profile-moe-cache']).toBe('MoE cache')
})
