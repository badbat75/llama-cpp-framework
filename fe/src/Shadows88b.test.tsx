// Brief 88, slice 88b (fe/briefs/88-shadows.md, criteria 88.12 to 88.18): the
// row's copy button is "Add another Shadow", which opens its form in place and
// makes one write (the Shadow, not a model profile) that serves the same model
// with this row as the hardware source. The Duplicate's form, its two writes,
// its keys and its CSS are retired. One test per behaviour; the test name cites
// the criterion.
//
// Not pinned here (jsdom draws no boxes and applies no sheet): the 40 px boxes
// of 88.12 and the 320 px wrap of 88.17, which the designer's fe/ux run covers.
// Not pinned: the 400 `instance-profile-malformed` of 88.14. The page has no
// mapping for that key today (no key in en_US.json, no branch in the page), so
// the brief's "as the page already maps them" has nothing to pin.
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
import { instanceProfileHref } from './route.ts'
import {
  accName,
  en,
  fakeBff,
  held,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'coder'
const OTHER_PROFILE = 'edge'
/** The model profiles: two served by PROFILE, one by no profile of this page. */
const SOURCE = '1ffa699d' // named Qwen3-27B
const OTHER = '3c8d52be' // named Gemma3-4B
const THIRD = 'a0b1c2d3' // named Coder-30B, in OTHER_PROFILE only
/** The Shadows of PROFILE the page reads, in the record's order. */
const SHADOW_A = '5e6f7a8b' // a Shadow of SOURCE, named Qwen3-27B
const SHADOW_B = '9c0d1e2f' // a Shadow of SOURCE, named Qwen3-27B_cp01
const SHADOW_OTHER = '4a5b6c7d' // a Shadow of OTHER, named Gemma3-4B
/** The id the add answers for the new Shadow. */
const NEW = '7d8e9f01'

const READ = `/api/profiles/instance/${PROFILE}`
const MODELS_POST = `${READ}/models`
const MODEL_LIST = '/api/profiles/model'
const NAMES_READ = '/api/profiles/names'

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder', [OTHER_PROFILE]: 'Edge' },
  model: { [SOURCE]: 'Qwen3-27B', [OTHER]: 'Gemma3-4B', [THIRD]: 'Coder-30B' },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE, OTHER], usedBy: [] },
  { id: OTHER_PROFILE, server: 'default', models: [THIRD], usedBy: [] },
]

function poolRow(id: string): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: `/m/${id}.gguf`,
  }
}

const MODEL_POOL: ModelProfile[] = [
  poolRow(SOURCE),
  poolRow(OTHER),
  poolRow(THIRD),
]

type Row = {
  id: string
  name: string
  shadowOf: { id: string; name: string }
  keys: number
}

function row(id: string, name: string, original: string): Row {
  return {
    id,
    name,
    shadowOf: { id: original, name: NAMES.model[original] ?? original },
    keys: 0,
  }
}

const BASE_ROWS: Row[] = [
  row(SHADOW_A, 'Qwen3-27B', SOURCE),
  row(SHADOW_B, 'Qwen3-27B_cp01', SOURCE),
  row(SHADOW_OTHER, 'Gemma3-4B', OTHER),
]

/** The page's read of PROFILE, over the rows the test holds. */
function doc(rows: Row[]): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: rows,
    usedBy: [],
    revision: 'r1',
  }
}

/** An add that holds the new Shadow in the record from then on, and answers 201. */
function addServes(state: { rows: Row[] }) {
  return (body: unknown) => {
    const sent = body as { model: string; name: string }
    state.rows = [...state.rows, row(NEW, sent.name, sent.model)]
    return reply(201, { id: NEW, name: sent.name })
  }
}

beforeEach(() => startAt(instanceProfileHref(PROFILE)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The fixture's page on PROFILE, quiet, with the options a test changes. */
async function loaded(options: BffOptions = {}, rows: Row[] = BASE_ROWS) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    instanceProfile: () => reply(200, doc(rows)),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  return { bff, main }
}

/** The row's Add another Shadow button, found by the Shadow's id (88.12). */
function anotherButton(main: HTMLElement, shadow: string): HTMLElement {
  const button = main.querySelector<HTMLElement>(`#model-${shadow}-another`)
  expect(button, `the Add another Shadow button of ${shadow}`).not.toBeNull()
  return button!
}

/** The row's minus, found by the Shadow's id (88.8, 88.12). */
function minusButton(main: HTMLElement, shadow: string): HTMLElement {
  const button = main.querySelector<HTMLElement>(`#model-${shadow}-minus`)
  expect(button, `the minus of ${shadow}`).not.toBeNull()
  return button!
}

/** Press Add another on a row and return the form it opened in place. */
async function openAnother(
  main: HTMLElement,
  shadow: string,
  original: string,
): Promise<HTMLElement> {
  press(anotherButton(main, shadow))
  return within(main).findByRole('form', {
    name: en('instance-profile-shadow-another-title', original),
  })
}

/** The name field of the form (88.13, the name field of 88.2). */
function nameFieldOf(form: HTMLElement): HTMLInputElement {
  const field = within(form).queryByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  }) as HTMLInputElement | null
  expect(field, 'the form asks the name').not.toBeNull()
  return field!
}

/** The form's Add Shadow button (88.13). */
function addButtonOf(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', {
    name: en('instance-profile-shadow-another-button'),
  })
}

/** Every POST the fake bff has seen, by path. */
function posts(bff: ReturnType<typeof fakeBff>): string[] {
  return bff.calls.filter((c) => c.method === 'POST').map((c) => c.path)
}

/** The text of every role=status under `el`, folded. */
function statusesOf(el: HTMLElement): string[] {
  return [...el.querySelectorAll('[role="status"]')].map((s) => text(s))
}

const CSS = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

// ── 88.12: where the button is ──────────────────────────────────────────

test('88.12: each row keeps its Add another Shadow button in the actions cell, before its minus', async () => {
  const { main } = await loaded()
  const another = anotherButton(main, SHADOW_A)
  const minus = minusButton(main, SHADOW_A)
  expect(another.closest('td'), 'the same actions cell').toBe(
    minus.closest('td'),
  )
  expect(
    another.compareDocumentPosition(minus) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the minus follows the button',
  ).toBeTruthy()
})

test('88.12: the Add another Shadow button is named with the ORIGINAL model, so the two rows of one model read the same name', async () => {
  const { main } = await loaded()
  expect(accName(anotherButton(main, SHADOW_A))).toBe(
    en('instance-profile-shadow-another-row', 'Qwen3-27B'),
  )
  expect(accName(anotherButton(main, SHADOW_B))).toBe(
    en('instance-profile-shadow-another-row', 'Qwen3-27B'),
  )
})

test('88.12: the Add another Shadow button is a button whose id is its row id with -another', async () => {
  const { main } = await loaded()
  expect(anotherButton(main, SHADOW_B).tagName).toBe('BUTTON')
})

test('88.12: Add another Shadow says it is expanded only while its form is open', async () => {
  const { main } = await loaded()
  expect(anotherButton(main, SHADOW_A).getAttribute('aria-expanded')).toBe(
    'false',
  )
  await openAnother(main, SHADOW_A, 'Qwen3-27B')
  expect(anotherButton(main, SHADOW_A).getAttribute('aria-expanded')).toBe(
    'true',
  )
})

// ── 88.13: the form in place ────────────────────────────────────────────

test('88.13: the form opens right after its row, in one cell spanning the three columns', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  const tr = form.closest('tr')
  expect(tr, 'the form sits in a table row').not.toBeNull()
  expect(
    tr!.previousElementSibling?.querySelector(`#model-${SHADOW_A}-link`),
    'the row before it is the Shadow it adds to',
  ).not.toBeNull()
  expect(form.closest('td')?.getAttribute('colspan')).toBe('3')
})

test('88.13: the form is labelled by its h3 heading, which names the original model', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  const heading = within(form).getByRole('heading', {
    level: 3,
    name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
  })
  expect(heading).toBeTruthy()
})

test('88.13: the name is prefilled with the next free name of the ORIGINAL, not built on the row own name', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  expect(nameFieldOf(form).value).toBe('Qwen3-27B_cp02')
})

test('88.13: the prefill skips every name the rows of this profile hold', async () => {
  const rows = [...BASE_ROWS, row('6a7b8c9d', 'Qwen3-27B_cp02', SOURCE)]
  const { main } = await loaded({}, rows)
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  expect(nameFieldOf(form).value).toBe('Qwen3-27B_cp03')
})

test('88.13: the name field is labelled Name clients select and described by the name hint', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  const field = nameFieldOf(form)
  const described = (field.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => text(document.getElementById(id)))
  expect(described, 'the hint describes the name').toContain(
    en('instance-profile-shadow-name-hint'),
  )
})

test('88.13: the name field has autocomplete and spellcheck off, as the add form does (88.2)', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  const field = nameFieldOf(form)
  expect(field.getAttribute('autocomplete')).toBe('off')
  expect(field.getAttribute('spellcheck')).toBe('false')
})

test('88.13: the form has no model select: the model is this row', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  expect(within(form).queryByRole('combobox')).toBeNull()
})

test('88.13: the note names the original and the source row, in the brief words', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  expect(text(form)).toContain(
    en('instance-profile-shadow-another-note', 'Qwen3-27B', 'Qwen3-27B_cp01'),
  )
})

test('88.13: the form has Add Shadow, then Cancel, in that order', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  expect(
    within(form)
      .getAllByRole('button')
      .map((b) => accName(b)),
  ).toEqual([en('instance-profile-shadow-another-button'), en('create-cancel')])
})

test('88.13: the form has a status line for the add to report in', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  expect(form.querySelector('[role="status"]')).not.toBeNull()
})

test('88.13: on open the focus goes to the name field, with its text selected', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  const field = nameFieldOf(form)
  await waitFor(() => expect(document.activeElement).toBe(field))
  expect(field.selectionStart).toBe(0)
  expect(field.selectionEnd).toBe(field.value.length)
})

test('88.13: Cancel closes the form and returns the focus to the row Add another Shadow button', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  press(within(form).getByRole('button', { name: en('create-cancel') }))
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
      }),
    ).toBeNull(),
  )
  expect(document.activeElement).toBe(anotherButton(main, SHADOW_A))
})

test('88.13: Add another Shadow on a row closes that row remove confirm, and the form takes its place', async () => {
  const { main } = await loaded()
  press(minusButton(main, SHADOW_A))
  await within(main).findByRole('group', {
    name: en('instance-profile-models-remove-question', 'Qwen3-27B'),
  })
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  expect(
    within(main).queryByRole('group', {
      name: en('instance-profile-models-remove-question', 'Qwen3-27B'),
    }),
    'the remove confirm of that row is closed',
  ).toBeNull()
  expect(form).toBeTruthy()
})

test('88.13: one form at a time: Add another Shadow on another row closes the open form', async () => {
  const { main } = await loaded()
  await openAnother(main, SHADOW_A, 'Qwen3-27B')
  await openAnother(main, SHADOW_OTHER, 'Gemma3-4B')
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
      }),
    ).toBeNull(),
  )
  expect(
    within(main).getByRole('form', {
      name: en('instance-profile-shadow-another-title', 'Gemma3-4B'),
    }),
  ).toBeTruthy()
})

// ── 88.14: one write, and its refusals ──────────────────────────────────

test('88.14: Add Shadow sends one write, to the models route of the instance profile, and makes no model profile', async () => {
  const state = { rows: BASE_ROWS }
  const { main, bff } = await loaded({
    instanceProfile: () => reply(200, doc(state.rows)),
    instanceProfileModelAdd: addServes(state),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() => expect(posts(bff)).toHaveLength(1))
  await quiet(bff)
  expect(posts(bff), 'the only write is the Shadow add').toEqual([MODELS_POST])
})

test('88.14: the write carries the model, the name and this row as the source: its profile and its Shadow id', async () => {
  const state = { rows: BASE_ROWS }
  const { main, bff } = await loaded({
    instanceProfile: () => reply(200, doc(state.rows)),
    instanceProfileModelAdd: addServes(state),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() => expect(posts(bff)).toHaveLength(1))
  expect(bff.to('POST', MODELS_POST)[0]?.body).toEqual({
    model: SOURCE,
    name: 'Qwen3-27B_cp02',
    fromProfile: PROFILE,
    fromModel: SHADOW_B,
  })
})

test('88.14: on success the form closes, the record is read again, and the status names the new and the source row', async () => {
  const state = { rows: BASE_ROWS }
  const { main, bff } = await loaded({
    instanceProfile: () => reply(200, doc(state.rows)),
    instanceProfileModelAdd: addServes(state),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  const reads = bff.to('GET', READ).length
  press(addButtonOf(form))
  await waitFor(() =>
    expect(statusesOf(main)).toContain(
      en(
        'instance-profile-model-added-copied',
        'Qwen3-27B_cp02',
        'Qwen3-27B_cp01',
      ),
    ),
  )
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
    }),
  ).toBeNull()
  await waitFor(() => expect(bff.to('GET', READ).length).toBeGreaterThan(reads))
})

test('88.14: on success the focus lands on the new row link', async () => {
  const state = { rows: BASE_ROWS }
  const { main } = await loaded({
    instanceProfile: () => reply(200, doc(state.rows)),
    instanceProfileModelAdd: addServes(state),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() =>
    expect(document.activeElement).toBe(
      main.querySelector(`#model-${NEW}-link`),
    ),
  )
})

test('88.14: the page does not navigate after the add', async () => {
  const state = { rows: BASE_ROWS }
  const { main, bff } = await loaded({
    instanceProfile: () => reply(200, doc(state.rows)),
    instanceProfileModelAdd: addServes(state),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() => expect(posts(bff)).toHaveLength(1))
  await quiet(bff)
  expect(window.location.hash).toBe(instanceProfileHref(PROFILE))
})

test('88.14: a 409 profile-name-taken marks the name field under the form, keeps the form and its value, and reads the record again', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(409, { key: 'profile-name-taken', args: [] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  const reads = bff.to('GET', READ).length
  press(addButtonOf(form))
  await within(form).findByText(
    en('instance-profile-shadow-name-taken', 'Qwen3-27B_cp02'),
  )
  const field = nameFieldOf(form)
  expect(field.getAttribute('aria-invalid'), 'the name is marked').toBe('true')
  expect(field.value, 'the name the user sees is kept').toBe('Qwen3-27B_cp02')
  await waitFor(() => expect(bff.to('GET', READ).length).toBeGreaterThan(reads))
})

test('88.14: a 422 invalid-model-profile-id marks the name field with the words for the name sent', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, {
        key: 'invalid-model-profile-id',
        args: ['Qwen3-27B_cp02'],
      }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(form).findByText(
    en('api-invalid-model-profile-id', 'Qwen3-27B_cp02'),
  )
  expect(nameFieldOf(form).getAttribute('aria-invalid')).toBe('true')
})

test('88.14: a 404 no-model-profile-named has no select to mark, so it answers in the form alert, and reads the names and the pool again', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(404, { key: 'no-model-profile-named', args: [SOURCE] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  const models = bff.to('GET', MODEL_LIST).length
  const names = bff.to('GET', NAMES_READ).length
  press(addButtonOf(form))
  await within(form).findByText(en('api-no-model-profile-named'))
  await waitFor(() => {
    expect(
      bff.to('GET', MODEL_LIST).length,
      'the pool is read again',
    ).toBeGreaterThan(models)
    expect(
      bff.to('GET', NAMES_READ).length,
      'the names are read again',
    ).toBeGreaterThan(names)
  })
})

test('88.14: a 422 no-instance-profile-model answers in the form alert with the source row name', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, { key: 'no-instance-profile-model', args: [] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(form).findByText(
    en('api-no-instance-profile-model', 'Qwen3-27B_cp01'),
  )
})

test('88.14: a 404 no-instance-profile-named answers in the form alert', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(404, { key: 'no-instance-profile-named', args: [PROFILE] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(form).findByText(en('api-no-instance-profile-named'))
})

test('88.14: a 401 session-required answers session-ended-retry in the form, with a Sign in button', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(401, { key: 'session-required', args: [] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(form).findByText(en('session-ended-retry'))
  expect(
    within(form).getByRole('button', { name: en('session-sign-in') }),
  ).toBeTruthy()
})

test('88.14: a 403 session-not-administrator answers session-revoked in the form', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(form).findByText(en('session-revoked'))
})

test('88.14: a 503 client-unavailable answers in the form and keeps the form open with its name', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(503, { key: 'client-unavailable', args: [] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(form).findByText(en('api-client-unavailable'))
  expect(nameFieldOf(form).value).toBe('Qwen3-27B_cp02')
})

test('88.14: any other refusal answers api-other with its key in the form, and a request with no reply answers request-failed', async () => {
  const refused = await loaded({
    instanceProfileModelAdd: () =>
      reply(500, { key: 'something-odd', args: [] }),
  })
  const form = await openAnother(refused.main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(form).findByText(en('api-other', 'something-odd'))
  cleanup()
  const silent = await loaded({
    instanceProfileModelAdd: () => Promise.reject(new TypeError('no reply')),
  })
  const form2 = await openAnother(silent.main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form2))
  await within(form2).findByText(en('request-failed'))
})

// ── 88.15: empty name, busy, double press ───────────────────────────────

test('88.15: an empty name after trimming sends nothing', async () => {
  const { main, bff } = await loaded()
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  fireEvent.change(nameFieldOf(form), { target: { value: '   ' } })
  press(addButtonOf(form))
  await quiet(bff)
  expect(posts(bff)).toEqual([])
})

test('88.15: an empty name marks the name field, names the fault in it, and takes the focus', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  const field = nameFieldOf(form)
  fireEvent.change(field, { target: { value: '   ' } })
  press(addButtonOf(form))
  await within(form).findByText(en('field-error-required'))
  expect(field.getAttribute('aria-invalid')).toBe('true')
  expect(document.activeElement).toBe(field)
})

test('88.15: while the write is in flight the status says Adding and Add Shadow and every row control are aria-disabled', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() =>
    expect(statusesOf(form)).toContain(en('instance-profile-shadow-adding')),
  )
  expect(addButtonOf(form).getAttribute('aria-disabled')).toBe('true')
  expect(anotherButton(main, SHADOW_A).getAttribute('aria-disabled')).toBe(
    'true',
  )
  expect(minusButton(main, SHADOW_A).getAttribute('aria-disabled')).toBe('true')
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }))
  await quiet(bff)
})

test('88.15: a second press of Add Shadow while the write is in flight sends nothing more', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() =>
    expect(statusesOf(form)).toContain(en('instance-profile-shadow-adding')),
  )
  press(addButtonOf(form))
  await quiet(bff)
  expect(posts(bff), 'the second press sent nothing').toEqual([MODELS_POST])
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }))
  await quiet(bff)
})

// ── 88.16: the 504 ──────────────────────────────────────────────────────

test('88.16: a 504 answers instance-profile-shadow-add-unknown in the form alert, keeps the form open with its name, and reads the record again', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(504, { key: 'client-timeout', args: [] }),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  const reads = bff.to('GET', READ).length
  press(addButtonOf(form))
  await within(form).findByText(en('instance-profile-shadow-add-unknown'))
  expect(nameFieldOf(form).value).toBe('Qwen3-27B_cp02')
  await waitFor(() => expect(bff.to('GET', READ).length).toBeGreaterThan(reads))
})

test('88.16: a Shadow the 504 left made shows in the list once the record is read again', async () => {
  const state = { rows: BASE_ROWS }
  const { main } = await loaded({
    instanceProfile: () => reply(200, doc(state.rows)),
    instanceProfileModelAdd: (body) => {
      addServes(state)(body)
      return reply(504, { key: 'client-timeout', args: [] })
    },
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() =>
    expect(main.querySelector(`#model-${NEW}-link`)).not.toBeNull(),
  )
})

// ── 88.17: order in the form and the row ────────────────────────────────

test('88.17: the form controls follow in tab order: the name field, Add Shadow, then Cancel', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  const controls = [
    ...form.querySelectorAll<HTMLElement>(
      'input, select, textarea, button, a[href]',
    ),
  ]
  expect(
    controls.map((c) =>
      c === nameFieldOf(form) ? en('instance-profile-shadow-name') : accName(c),
    ),
  ).toEqual([
    en('instance-profile-shadow-name'),
    en('instance-profile-shadow-another-button'),
    en('create-cancel'),
  ])
})

test('88.17: in a row the name link comes first, then Add another Shadow, then the minus (tab order)', async () => {
  const { main } = await loaded()
  const tr = anotherButton(main, SHADOW_A).closest('tr')!
  const ids = [...tr.querySelectorAll<HTMLElement>('a[href], button')].map(
    (el) => el.id,
  )
  const at = (id: string) => ids.indexOf(id)
  expect(at(`model-${SHADOW_A}-link`)).toBeGreaterThanOrEqual(0)
  expect(at(`model-${SHADOW_A}-another`)).toBeGreaterThan(
    at(`model-${SHADOW_A}-link`),
  )
  expect(at(`model-${SHADOW_A}-minus`)).toBeGreaterThan(
    at(`model-${SHADOW_A}-another`),
  )
})

// ── 88.18: the Duplicate is retired ─────────────────────────────────────

test('88.18: no row keeps the Duplicate button: no element id ends in -duplicate', async () => {
  const { main } = await loaded()
  expect(main.querySelectorAll('[id$="-duplicate"]')).toHaveLength(0)
})

test('88.18: index.css holds no rule for the Notice row of an unlisted copy (td.unlisted-cell, p.unlisted-actions)', () => {
  expect(CSS.match(/unlisted-(cell|actions)/g) ?? []).toEqual([])
})

// ── 88.12, 88.13, 88.14: the strings the form uses ──────────────────────

test('88.12 to 88.14: en_US.json holds the four new strings in the brief words', () => {
  const table: Record<string, string> = strings
  const NEW_KEYS: Array<[string, string]> = [
    ['instance-profile-shadow-another-row', 'Add another Shadow of {0}'],
    ['instance-profile-shadow-another-title', 'Add another Shadow of {0}'],
    [
      'instance-profile-shadow-another-note',
      '{1} keeps its own settings. The new Shadow starts with its context, GPUs, layers, batch and cache and serves the same model profile, so a change to {0} reaches both.',
    ],
    ['instance-profile-shadow-another-button', 'Add Shadow'],
  ]
  expect(
    NEW_KEYS.filter(([key, words]) => table[key] !== words).map(([key]) => key),
    'keys missing or with other words',
  ).toEqual([])
})

// ── 88b review (D2, D3, G3): the defects the review found ─────────────────

/** The section's top "+" (Add a model profile), by its name. */
function plusButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', {
    name: en('instance-profile-models-add'),
  })
}

test('88.15: while an Add another Shadow write is in flight the top Add a model profile button is aria-disabled and sends nothing (88b review D2)', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() =>
    expect(statusesOf(form)).toContain(en('instance-profile-shadow-adding')),
  )
  expect(plusButton(main).getAttribute('aria-disabled')).toBe('true')
  press(plusButton(main))
  await quiet(bff)
  expect(posts(bff), 'the top press sent nothing more').toHaveLength(1)
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp03' }))
  await quiet(bff)
})

test('88.28: Escape on the Add Shadow form closes it and returns the focus to its row Add another Shadow button (88b review D3)', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  fireEvent.keyDown(nameFieldOf(form), { key: 'Escape' })
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
      }),
    ).toBeNull(),
  )
  expect(document.activeElement).toBe(anotherButton(main, SHADOW_A))
})

test('88.13: pressing the same row minus while its Add another Shadow form is open closes that form (88b review G3)', async () => {
  const { main } = await loaded()
  await openAnother(main, SHADOW_A, 'Qwen3-27B')
  press(minusButton(main, SHADOW_A))
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
      }),
    ).toBeNull(),
  )
})

test('88.13: opening the top add form closes an open Add another Shadow form (88b review G3)', async () => {
  const { main } = await loaded()
  await openAnother(main, SHADOW_A, 'Qwen3-27B')
  press(plusButton(main))
  await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
    }),
    'one form at a time',
  ).toBeNull()
})

test('88.13: opening an Add another Shadow form closes the open top add form (88b review G3)', async () => {
  const { main } = await loaded()
  press(plusButton(main))
  await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  await openAnother(main, SHADOW_OTHER, 'Gemma3-4B')
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-models-add-title'),
    }),
    'one form at a time',
  ).toBeNull()
})

// ── Review of 88c: the defects the coordinator decided (decisions 2 and 3) ─

test('88.14: a Shadow row whose reply names no original posts the original id as the model and the row Shadow as the source (88c review, decision 2)', async () => {
  const { main, bff } = await loaded({
    instanceProfile: () =>
      reply(200, {
        ...doc(BASE_ROWS),
        models: [
          { ...BASE_ROWS[0], shadowOf: { id: SOURCE, name: null } },
          BASE_ROWS[1],
          BASE_ROWS[2],
        ],
      }),
  })
  // The form is found by its name field: its heading names the original
  // by the name the reply gave, which is none here (decision 2).
  press(anotherButton(main, SHADOW_A))
  const field = await waitFor(() => {
    const el = main.querySelector<HTMLInputElement>(
      `#model-${SHADOW_A}-another-name`,
    )
    expect(el, 'the name field of the form opens').not.toBeNull()
    return el!
  })
  press(addButtonOf(field.closest('form') as HTMLElement))
  await waitFor(() => expect(posts(bff)).toHaveLength(1))
  expect(bff.to('POST', MODELS_POST)[0]?.body).toMatchObject({
    model: SOURCE,
    fromModel: SHADOW_A,
  })
})

test('88.13: while an Add another POST is in flight every row minus is aria-disabled and a press opens no remove confirm (88c review, decision 3)', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await waitFor(() =>
    expect(statusesOf(form)).toContain(en('instance-profile-shadow-adding')),
  )
  const minus = minusButton(main, SHADOW_A)
  expect(minus.getAttribute('aria-disabled'), 'the minus is off').toBe('true')
  press(minus)
  await quiet(bff)
  expect(
    within(main).queryByRole('group', {
      name: en('instance-profile-models-remove-question', 'Qwen3-27B'),
    }),
    'no remove confirm opens',
  ).toBeNull()
  expect(posts(bff), 'the minus sent nothing more').toHaveLength(1)
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp03' }))
  await quiet(bff)
})

// ── Review of 88c: the tip and the wrap of the Another row (designer D1, D2) ─

test('88.12: the Add another Shadow button shows its accessible name as a tip on hover and focus (designer D1, coordinator 2026-12-16)', async () => {
  const { main } = await loaded()
  const button = anotherButton(main, SHADOW_A)
  expect(button.getAttribute('title'), 'the tip is the accessible name').toBe(
    accName(button),
  )
})

/** The body of every top-level rule of index.css whose selector names `cls`,
 *  comments removed; jsdom applies no sheet, so the wrap is read as text. */
function cssBodiesOf(cls: string): string[] {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const re = new RegExp(`\\.${cls}\\b[^{}]*\\{([^{}]*)\\}`, 'g')
  return [...css.matchAll(re)].map((m) => m[1] ?? '')
}

test('88.17: the Shadow of line wraps at word boundaries, never inside a name (designer D2, coordinator 2026-12-16)', () => {
  const line = cssBodiesOf('shadow-of')
  expect(
    line.length,
    'index.css has a rule for the Shadow of line',
  ).toBeGreaterThan(0)
  expect(line.some((b) => /overflow-wrap:\s*break-word/.test(b))).toBe(true)
  expect(line.some((b) => /anywhere|break-all/.test(b))).toBe(false)
})

test('88.17: the Another form heading wraps at word boundaries, never inside a name (designer D2, coordinator 2026-12-16)', () => {
  const heading = cssBodiesOf('shadow-another-title')
  expect(
    heading.length,
    'index.css has a rule for the Another heading',
  ).toBeGreaterThan(0)
  expect(heading.some((b) => /overflow-wrap:\s*break-word/.test(b))).toBe(true)
  expect(heading.some((b) => /anywhere|break-all/.test(b))).toBe(false)
})

test('88.17: the Shadow of line and the Another heading carry the classes the wrap rules name (designer D2)', async () => {
  const { main } = await loaded()
  const line = within(main).getAllByText(
    en('instance-profile-shadow-of', 'Qwen3-27B'),
  )[0]!
  expect(line.classList.contains('shadow-of')).toBe(true)
  const form = await openAnother(main, SHADOW_A, 'Qwen3-27B')
  const heading = within(form).getByRole('heading', { level: 3 })
  expect(heading.classList.contains('shadow-another-title')).toBe(true)
})

// ── Review of 88b: the focus after a write whose read fails (decision 9) ──

test('88.14: on success whose follow-up read fails the focus lands on the source row Add another Shadow button (88 review, decision 9)', async () => {
  const state = { rows: BASE_ROWS }
  let reads = 0
  const { main } = await loaded({
    // The page's first read answers; every read after the add fails.
    instanceProfile: () => {
      reads += 1
      return reads === 1
        ? reply(200, doc(state.rows))
        : reply(503, { key: 'client-unavailable', args: [] })
    },
    instanceProfileModelAdd: addServes(state),
  })
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  press(addButtonOf(form))
  await within(main).findByText(en('request-failed'))
  await waitFor(() =>
    expect(document.activeElement).toBe(anotherButton(main, SHADOW_B)),
  )
})

// ── Review of 88b: the name field's accessible name (decision 13) ─────────

test('88.13: the Another form name field is named by its label alone, with no aria-label attribute (88 review, decision 13)', async () => {
  const { main } = await loaded()
  const form = await openAnother(main, SHADOW_B, 'Qwen3-27B')
  const field = nameFieldOf(form)
  expect(field.getAttribute('aria-label'), 'no aria-label').toBeNull()
  expect(nameFieldOf(form)).toBe(field)
})
