// Brief 94 (fe/briefs/94-moe-cache-cpu-share.md): the entry page's "MoE cache
// CPU share" row, the fraction 0..1 llama.cpp takes for `--moe-cache-cpu-share`.
// The row sits in the entry's card right after "MoE cache" (`moe-cache-mib`),
// is editable, and carries a note while the MoE cache is off. The criteria are
// 94.1 to 94.11 of the brief's section 5; the UX check's states (section 6) are
// pinned by source in InstanceProfileShare94Ux.test.ts.
//
// The words are read from strings/en_US.json, as InstanceProfiles3.test.tsx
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
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const SHARE = 'moe-cache-cpu-share'
const SHARE_LABEL = 'MoE cache CPU share'
const FLAG_LINE = 'Flag: --moe-cache-cpu-share'

/** The entry's read. `moe-cache-mib` is 512 unless a test says otherwise, so the
 *  share's off note is absent by default. */
function entryDoc(
  values: Record<string, string | null> = {},
  extra: Record<string, unknown> = {},
) {
  return instanceProfileModelEntryDoc(
    { 'moe-cache-mib': '512', ...values },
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
    model: '/m/Qwen3-27B.gguf',
  },
]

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
function controlOf(key: string): HTMLInputElement {
  const el = document.getElementById(`${fieldId(key)}-control`)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  return el as HTMLInputElement
}

/** The share's input: a text field, found by the label it is named with. */
function share(main: HTMLElement): HTMLInputElement {
  const el = controlOf(SHARE)
  expect(el.tagName, 'the share is a text input').toBe('INPUT')
  expect(main.contains(el), 'the share is on the page').toBe(true)
  return el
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

const OFF_NOTE = () => words('model-profile-moe-cache-share-off')

// ── 94.1: the row ────────────────────────────────────────────────────────

test('94.1: the entry shows a row labelled "MoE cache CPU share" directly after the row "MoE cache", in the same card', async () => {
  const { main } = await loaded()
  const ctl = controlsIn(main)
  const moe = ctl.indexOf(controlOf('moe-cache-mib'))
  expect(moe, 'the MoE cache row is on the page').toBeGreaterThanOrEqual(0)
  expect(ctl[moe + 1], 'the next field after MoE cache is the share').toBe(
    share(main),
  )
  const card = share(main).closest('section')
  expect(card, 'the share sits in a card').not.toBeNull()
  expect(
    card!.contains(controlOf('moe-cache-mib')),
    'the same card as MoE cache',
  ).toBe(true)
})

test('94.1 (amended by 108b): the share is an enabled text input once its Default box is unticked, not aria-disabled', async () => {
  const { main } = await loaded()
  const input = share(main)
  expect(input.disabled, 'unset: ticked box, disabled input').toBe(true)
  fireEvent.click(
    document.getElementById(`${fieldId(SHARE)}-box`) as HTMLInputElement,
  )
  expect(input.tagName, 'a text input').toBe('INPUT')
  expect(input.disabled, 'not disabled').toBe(false)
  expect(input.getAttribute('aria-disabled'), 'not aria-disabled').not.toBe(
    'true',
  )
})

test('94.1 (section 2): the share takes a decimal keyboard and draws no unit', async () => {
  const { main } = await loaded()
  const input = share(main)
  expect(input.getAttribute('inputmode'), 'a decimal keyboard').toBe('decimal')
  const row = input.closest('.field')
  expect(row?.textContent ?? '', 'no unit suffix in the row').not.toMatch(
    /\bMiB\b/,
  )
})

test("94.1 (section 1): the model profile page draws no share row, the key is the entry's", async () => {
  startAt(modelProfileHref(MODEL))
  const r = open()
  await within(r.main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(r.bff)
  expect(
    document.getElementById(`${fieldId('temperature')}-box`),
    'positive control: a model profile field is drawn (its Default box: 108e.4b draws words, no input, while ticked)',
  ).toBeTruthy()
  expect(
    document.getElementById(`${fieldId(SHARE)}-control`),
    'no share row on the model profile page',
  ).toBeNull()
})

// ── 94.2: the value ──────────────────────────────────────────────────────

test("94.2: the share shows the entry's moe-cache-cpu-share", async () => {
  const { main } = await loaded({}, { [SHARE]: '0.25' })
  expect(share(main).value).toBe('0.25')
})

test('94.2 (amended by 108d): the share shows the default 0 when the entry has no moe-cache-cpu-share', async () => {
  const { main } = await loaded()
  expect(share(main).value).toBe('0')
})

// ── 94.3: the hint ───────────────────────────────────────────────────────

test("94.3: the share's hint opens from its About control and ends with the Flag line", async () => {
  const { main } = await loaded()
  const row = share(main).closest('.field')!
  const about = row.querySelector('button.about') as HTMLButtonElement | null
  expect(about, 'the row has its About control').not.toBeNull()
  fireEvent.click(about!)
  const panel = document.getElementById(
    about!.getAttribute('aria-controls') ?? '',
  )
  expect(panel, 'the About names its hint panel').not.toBeNull()
  expect(panel!.hidden, 'the hint opens').toBe(false)
  expect(panel!.textContent ?? '', "the hint is the brief's text").toContain(
    words('model-profile-moe-cache-share-hint').split('\n')[0]!,
  )
  expect(
    (panel!.textContent ?? '').trim(),
    'the Flag line closes the hint',
  ).toMatch(new RegExp(`${FLAG_LINE.replace(/[-.]/g, '\\$&')}$`))
})

// ── 94.4: the off note ───────────────────────────────────────────────────

test.each([
  ['absent', { 'moe-cache-mib': null }],
  ['blank', { 'moe-cache-mib': '' }],
  ['zero', { 'moe-cache-mib': '0' }],
])(
  '94.4: with moe-cache-mib %s the off note shows under the share and the share names it in aria-describedby',
  async (_case, values) => {
    const { main } = await loaded({}, values)
    const note = within(main).getByText(OFF_NOTE())
    expect(note.id, 'the note has an id').not.toBe('')
    expect(
      described(share(main)),
      'the share is described by the note',
    ).toContain(OFF_NOTE())
    expect(share(main).getAttribute('aria-describedby')).toContain(note.id)
  },
)

test('94.4: with moe-cache-mib above 0 the off note is not in the DOM', async () => {
  const { main } = await loaded({}, { 'moe-cache-mib': '512' })
  expect(share(main), 'positive control: the share is on the page').toBeTruthy()
  expect(within(main).queryByText(OFF_NOTE())).toBeNull()
})

test('94.4: editing the share does not change the off note', async () => {
  const { main } = await loaded({}, { 'moe-cache-mib': '0' })
  typeInto(share(main), '0.5')
  expect(within(main).getByText(OFF_NOTE())).toBeTruthy()
  expect(described(share(main))).toContain(OFF_NOTE())
})

test('94.4: editing the share with the MoE cache on does not bring the off note in', async () => {
  const { main } = await loaded({}, { 'moe-cache-mib': '512' })
  typeInto(share(main), '0.5')
  expect(share(main).value, 'positive control: the edit landed').toBe('0.5')
  expect(within(main).queryByText(OFF_NOTE())).toBeNull()
})

// ── 94.5: client validation ──────────────────────────────────────────────

test.each(['', '0', '0.25', '0,25', '1'])(
  '94.5: the value %j is valid: no error, aria-invalid not true',
  async (value) => {
    const { main } = await loaded()
    typeInto(share(main), value)
    expect(share(main).getAttribute('aria-invalid')).not.toBe('true')
    expect(within(main).queryByText(words('field-error-share'))).toBeNull()
  },
)

test.each(['-0.1', '1.01', '2', 'abc', '1e', 'Infinity', 'NaN'])(
  '94.5: the value %j is refused: aria-invalid, the error under the field, and no request on Save',
  async (value) => {
    const { bff, main } = await loaded()
    typeInto(share(main), value)
    expect(
      share(main).getAttribute('aria-invalid'),
      'the field is marked',
    ).toBe('true')
    expect(
      described(share(main)),
      "the error is the field's description",
    ).toContain(words('field-error-share'))
    press(saveButton(main))
    await quiet(bff)
    expect(bff.to('PUT', ENTRY), 'no save request was sent').toHaveLength(0)
  },
)

// ── 94.6: the save body ──────────────────────────────────────────────────

test('94.6: a valid value is sent as typed with a decimal comma turned into a point', async () => {
  const { bff, main } = await loaded()
  typeInto(share(main), '0,25')
  await save(main, bff)
  expect(sentSave(bff)['values'] as Record<string, unknown>).toMatchObject({
    [SHARE]: '0.25',
  })
})

test('94.6: a blank share is sent as the key removed (null)', async () => {
  const { bff, main } = await loaded({}, { [SHARE]: '0.5' })
  typeInto(share(main), '')
  await save(main, bff)
  expect(
    (sentSave(bff)['values'] as Record<string, unknown>)[SHARE],
    'the key removed',
  ).toBeNull()
})

test('94.6: a save with no change to the share sends the value the read gave', async () => {
  const { bff, main } = await loaded({}, { [SHARE]: '0.5' })
  typeInto(controlOf('ctx-size'), '16384')
  await save(main, bff)
  expect(
    (sentSave(bff)['values'] as Record<string, unknown>)[SHARE],
    'unchanged',
  ).toBe('0.5')
})

// ── 94.7: the server's refusal ───────────────────────────────────────────

test('94.7: a share-out-of-range refusal names the share with its args, marks it, and moves focus to it', async () => {
  const { bff, main } = await loaded({
    instanceProfileModelSave: () =>
      reply(422, {
        key: 'share-out-of-range',
        field: SHARE,
        args: [SHARE, '1.5'],
      }),
  })
  const input = share(main)
  // The page checks 0 to 1 itself (94.5), so a value outside it never reaches the
  // server from the page: the field holds 0.25, and the server's own answer
  // names the value it judged, 1.5 (a stale check or a rule of the server).
  typeInto(input, '0.25')
  await save(main, bff)
  await waitFor(() =>
    expect(input.getAttribute('aria-invalid'), 'the field is marked').toBe(
      'true',
    ),
  )
  expect(
    described(input),
    "the refusal with its args is the field's error",
  ).toContain('moe-cache-cpu-share = `1.5` is outside 0 to 1')
  await waitFor(() =>
    expect(document.activeElement, 'focus on the field').toBe(input),
  )
})

// ── 94.8: the restart offer ──────────────────────────────────────────────

test("94.8: a saved share shows the page's Restart offer when the instance is running", async () => {
  const { bff, main } = await loaded({
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-2', running: ['default'], notConverged: [] }),
  })
  typeInto(share(main), '0.25')
  await save(main, bff)
  await waitFor(() => expect(offerButtons(bar(main))).toHaveLength(1))
})

// ── 94.9: keyboard and reader ────────────────────────────────────────────

test('94.9: the share comes after "MoE CPU layers" and before "Dense FFN CPU layers" in the tab order', async () => {
  const { main } = await loaded()
  const ctl = controlsIn(main)
  const moeCpu = ctl.indexOf(controlOf('n-cpu-moe'))
  const ffn = ctl.indexOf(controlOf('n-cpu-ffn'))
  const at = ctl.indexOf(share(main))
  expect(moeCpu, 'MoE CPU layers is a stop').toBeGreaterThanOrEqual(0)
  expect(ffn, 'Dense FFN CPU layers is a stop').toBeGreaterThanOrEqual(0)
  expect(at, 'the share is a stop').toBeGreaterThan(moeCpu)
  expect(at, 'the share is a stop before Dense FFN CPU layers').toBeLessThan(
    ffn,
  )
  expect(before(controlOf('n-cpu-moe'), share(main))).toBe(true)
})

test('94.9: the share is named by its visible label "MoE cache CPU share"', async () => {
  const { main } = await loaded()
  expect(within(main).getByRole('textbox', { name: SHARE_LABEL })).toBe(
    share(main),
  )
})

test('94.9: the error stays linked to the share once it has focus', async () => {
  const { main } = await loaded()
  const input = share(main)
  typeInto(input, '2')
  input.focus()
  expect(document.activeElement).toBe(input)
  expect(described(input), 'the error is announced on focus').toContain(
    words('field-error-share'),
  )
})

// ── 94.11: the strings ───────────────────────────────────────────────────

const KEYS = [
  'model-profile-moe-cache-share',
  'model-profile-moe-cache-share-hint',
  'model-profile-moe-cache-share-off',
  'field-error-share',
  'api-share-out-of-range',
]

test('94.11: en_US.json holds every key the share row reads', () => {
  const table = strings as Record<string, string>
  expect(
    KEYS.filter((k) => table[k] === undefined),
    'missing keys',
  ).toEqual([])
})

test('94.11: no share string holds an em-dash', () => {
  const table = strings as Record<string, string>
  expect(
    KEYS.filter(
      (k) => typeof table[k] !== 'string' || table[k].includes('\u2014'),
    ),
    'keys with an em-dash',
  ).toEqual([])
})

test("94.11: the refusal text is the brief's English", () => {
  const table = strings as Record<string, string>
  expect(table['api-share-out-of-range']).toBe('{0} = `{1}` is outside 0 to 1')
})

test("94.11: the label is the brief's English", () => {
  const table = strings as Record<string, string>
  expect(table['model-profile-moe-cache-share']).toBe(SHARE_LABEL)
})
