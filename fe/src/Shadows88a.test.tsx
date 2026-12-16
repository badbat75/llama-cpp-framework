// Brief 88, slice 88a (fe/briefs/88-shadows.md, criteria 88.2 to 88.11): the
// instance profile page's add form asks the name a Shadow is served under, the
// rows are Shadows ("Shadow of <original>"), and Remove deletes the Shadow. The
// suggestion itself (88.1) is pinned in shadowNames.test.ts; this file pins the
// page that feeds it. One test per behaviour; the test name cites the criterion.
//
// Not pinned here (jsdom draws no boxes and applies no sheet): the 320 px wrap
// and the focus ring, which the designer's `fe/ux` run covers.
//
// Not testable through the add form, so not pinned: 88.1's fallback to the
// model's id when the names store lacks the original. The add lists only
// named model profiles (`left`, 28 V2b.3), so the fallback never reaches a
// prefill from the form.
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
import strings from './strings/en_US.json'
import { instanceProfileHref, instanceProfileModelHref } from './route.ts'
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
/** The model profiles: two listed in PROFILE, one listed nowhere. */
const SOURCE = '1ffa699d' // named Qwen3-27B
const OTHER = '3c8d52be' // named Gemma3-4B
const THIRD = 'a0b1c2d3' // named Coder-30B, in no instance profile
/** The Shadows of PROFILE the page reads, in the record's order. */
const SHADOW_A = '5e6f7a8b' // a Shadow of SOURCE, named Qwen3-27B
const SHADOW_B = '9c0d1e2f' // a Shadow of SOURCE, named Qwen3-27B_cp01
const SHADOW_OTHER = '4a5b6c7d' // a Shadow of OTHER, named Gemma3-4B
/** The id the add answers for a new Shadow of SOURCE. */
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

/** The instance profile pool: PROFILE serves two originals; EDGE serves
 *  THIRD, which the copy choice must never list (88.10). */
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

/** The page's rows as the test changes them: the reads answer the current ones. */
function serving(initial: Row[]) {
  const state = { rows: initial }
  const options: BffOptions = {
    instanceProfile: () => reply(200, doc(state.rows)),
  }
  return { state, options }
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

/** The Models section, found by its heading. */
async function modelsSection(main: HTMLElement): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-models-title'),
  })
  const s = h2.closest('section') ?? h2.parentElement
  expect(s, 'the section holds its heading').not.toBeNull()
  return s as HTMLElement
}

/** Press the `+` and return the add form it opened in place. */
async function openAdd(s: HTMLElement): Promise<HTMLElement> {
  press(
    within(s).getByRole('button', { name: en('instance-profile-models-add') }),
  )
  return within(s).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
}

function modelSelect(form: HTMLElement): HTMLSelectElement {
  return within(form).getByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  }) as HTMLSelectElement
}

/** Choose a model in the add form's select, once its option is there. */
async function choose(form: HTMLElement, id: string) {
  const select = modelSelect(form)
  await waitFor(() =>
    expect(select.querySelector(`option[value="${id}"]`)).not.toBeNull(),
  )
  fireEvent.change(select, { target: { value: id } })
}

/** The name field, shown only once a model is chosen (88.2). */
function nameField(form: HTMLElement): HTMLInputElement | null {
  return within(form).queryByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  }) as HTMLInputElement | null
}

/** The name field, which must show here (88.2). */
function needName(form: HTMLElement): HTMLInputElement {
  const field = nameField(form)
  expect(field, 'the name field shows once a model is chosen').not.toBeNull()
  return field as HTMLInputElement
}

function typeName(field: HTMLInputElement, value: string) {
  fireEvent.change(field, { target: { value } })
}

function addButton(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', {
    name: en('instance-profile-models-add-button'),
  })
}

function sentAdd(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.to('POST', MODELS_POST).map((c) => c.body)
}

/** The text of every role=status in the section, folded. */
function statuses(s: HTMLElement): string[] {
  return [...s.querySelectorAll('[role="status"]')].map((el) => text(el))
}

/** The page's Shadow rows of the Models table, in the order the table shows.
 *  Brief 90.10: the configuration link is a direct child of the first cell; the
 *  Model line below 640 px (90.12) nests its own link in `.model-inline`. */
function rowLinks(s: HTMLElement): HTMLAnchorElement[] {
  return [
    ...s.querySelectorAll<HTMLAnchorElement>(
      'table tbody tr td:first-child > a',
    ),
  ]
}

/** The row whose link has `name` as its accessible name. */
function rowOf(s: HTMLElement, name: string): HTMLElement {
  const link = rowLinks(s).find((a) => accName(a) === name)
  expect(link, `a row named ${name}`).toBeDefined()
  const tr = link!.closest('tr')
  expect(tr, `${name} sits in a table row`).not.toBeNull()
  return tr as HTMLElement
}

/** The row link named `name`, asserted present. */
function linkNamed(s: HTMLElement, name: string): HTMLAnchorElement {
  const link = rowLinks(s).find((a) => accName(a) === name)
  expect(link, `a row linked as ${name}`).toBeDefined()
  return link as HTMLAnchorElement
}

/** Press a row's minus and return the Confirm group it opened in place. */
async function removeConfirm(
  s: HTMLElement,
  name: string,
): Promise<HTMLElement> {
  press(
    within(rowOf(s, name)).getByRole('button', {
      name: en('instance-profile-models-remove-row', name),
    }),
  )
  return within(s).findByRole('group', {
    name: `Remove ${name} from this instance profile? Its settings here are removed and clients can no longer select it by that name. The model profile stays.`,
  })
}

/** Open the copy choice of the add form and return its select. */
function copyChoice(form: HTMLElement): HTMLSelectElement {
  press(
    within(form).getByRole('radio', {
      name: en('instance-profile-models-source-copy'),
    }),
  )
  return within(form).getByRole('combobox', {
    name: en('instance-profile-models-copy-from'),
  }) as HTMLSelectElement
}

function optionTexts(select: HTMLSelectElement): string[] {
  return [...select.options].map((o) => (o.textContent ?? '').trim())
}

// ── 88.1: the prefill, from this profile's rows ─────────────────────────

test('88.1: the prefill ignores the model profiles that no row of this profile holds (Coder-30B stays as it is)', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, THIRD)
  expect(nameField(form)?.value).toBe('Coder-30B')
})

test('88.1: the prefill of a listed model skips the names this profile holds, in order (_cp02 after Qwen3-27B and _cp01)', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  expect(nameField(form)?.value).toBe('Qwen3-27B_cp02')
})

// ── 88.2: the add form asks the name ────────────────────────────────────

test('88.2: the name field is hidden until a model is chosen, and the first option hides it again', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  expect(nameField(form), 'no model chosen: no name field').toBeNull()
  await choose(form, SOURCE)
  expect(nameField(form), 'a model chosen: the name field shows').not.toBeNull()
  await choose(form, '')
  expect(nameField(form), 'back to the first option: hidden').toBeNull()
})

test('88.2: the name field comes after the select, is labelled, described by its hint, and has autocomplete and spellcheck off', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const field = needName(form)
  expect(
    modelSelect(form).compareDocumentPosition(field) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'the field follows the select in the form',
  ).toBeTruthy()
  const described = (field.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => text(document.getElementById(id)))
  expect(described, 'the hint describes the field').toContain(
    en('instance-profile-shadow-name-hint'),
  )
  expect(field.getAttribute('autocomplete')).toBe('off')
  expect(field.getAttribute('spellcheck')).toBe('false')
})

test('88.2: changing the choice re-prefills the name while the user has not typed in it', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  expect(nameField(form)?.value).toBe('Qwen3-27B_cp02')
  await choose(form, THIRD)
  expect(nameField(form)?.value).toBe('Coder-30B')
  await choose(form, OTHER)
  expect(nameField(form)?.value).toBe('Gemma3-4B_cp01')
})

test('88.2: once the user has typed in the name, the choice leaves it whatever it is', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  typeName(needName(form), 'my-qwen')
  await choose(form, THIRD)
  expect(nameField(form)?.value).toBe('my-qwen')
})

test('88.2: typing the prefill back counts as typing, so the choice leaves it alone', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  typeName(needName(form), 'Qwen3-27B_cp0')
  typeName(needName(form), 'Qwen3-27B_cp02')
  await choose(form, THIRD)
  expect(nameField(form)?.value).toBe('Qwen3-27B_cp02')
})

test('88.2: the select lists every named model profile in the pool order, none marked (listed) and none disabled', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  const select = modelSelect(form)
  expect(
    optionTexts(select),
    'the choice, then every named model, the listed ones included and unmarked',
  ).toEqual([
    en('instance-profile-models-add-choose'),
    'Qwen3-27B',
    'Gemma3-4B',
    'Coder-30B',
  ])
  for (const option of select.options) {
    expect(option.disabled, `${option.value} is not disabled`).toBe(false)
  }
})

test('88.2: whatever the record holds, the select marks no model and hides none: a record keyed by the model ids (the pre-Shadow shape) gets the same choice', async () => {
  // Control for the two tests above: with the rows of the Shadow record, the
  // current page cannot mark a model (its listed set is the row ids), so those
  // pass by accident. This record lists the two named models by their own ids,
  // which the current page marks "(listed)" or leaves out (82, 84.3); the new
  // page keeps both models in the choice, unmarked. The record is no contract
  // any more; the test pins only the select.
  const legacy = [SOURCE, OTHER].map((id) => ({
    id,
    keys: 0,
  })) as unknown as Row[]
  const { main } = await loaded({}, legacy)
  const s = await modelsSection(main)
  const form = await openAdd(s)
  expect(
    optionTexts(modelSelect(form)),
    'every named model is offered, none marked',
  ).toEqual([
    en('instance-profile-models-add-choose'),
    'Qwen3-27B',
    'Gemma3-4B',
    'Coder-30B',
  ])
})

test('88.2: after a 201 the form stays open on the model just added, prefilled with the next free name, and the focus stays on Add', async () => {
  const { state, options } = serving(BASE_ROWS)
  const { main, bff } = await loaded({
    ...options,
    instanceProfileModelAdd: () => {
      state.rows = [...BASE_ROWS, row(NEW, 'Qwen3-27B_cp02', SOURCE)]
      return reply(201, { id: NEW, name: 'Qwen3-27B_cp02' })
    },
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByRole('link', { name: 'Qwen3-27B_cp02' })
  await quiet(bff)
  const again = screen.getByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  expect(modelSelect(again).value, 'the select keeps the model added').toBe(
    SOURCE,
  )
  expect(needName(again).value, 'the next free name').toBe('Qwen3-27B_cp03')
  expect(document.activeElement, 'the focus stays on Add').toBe(
    addButton(again),
  )
})

test('88.2: a refused add is not typing: the next model choice re-prefills the name (88a review 88.2)', async () => {
  const replies = [
    reply(404, { key: 'no-model-profile-named', args: [SOURCE] }),
    reply(201, { id: NEW, name: 'Gemma3-4B_cp01' }),
  ]
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => replies.shift() ?? reply(500, {}),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('api-no-model-profile-named'))
  await quiet(bff)
  await choose(form, OTHER)
  expect(nameField(form)?.value, 'the prefill of the new model').toBe(
    'Gemma3-4B_cp01',
  )
  press(addButton(form))
  await waitFor(() => expect(sentAdd(bff)).toHaveLength(2))
  expect(sentAdd(bff)[1], 'the next Add sends the new prefill').toEqual({
    model: OTHER,
    name: 'Gemma3-4B_cp01',
  })
})

// ── 88.3: the locked name, said before it is made ───────────────────────

test('88.3 (amended by 91.1): the hint says clients ask for the model by the name, which characters it takes, and that it can be changed later on the page', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const field = needName(form)
  const hint = (field.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .find((el) => el?.textContent?.startsWith('Clients ask'))
  expect(text(hint ?? null)).toBe(
    "Clients ask for the model by this name. Letters, digits, '.', '-' and '_'. You can change it later on the configuration's page.",
  )
})

// ── 88.4: the write and its refusals ────────────────────────────────────

test('88.4: an empty name after trimming sends nothing, marks the field, and puts the focus on it', async () => {
  const { main, bff } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  typeName(needName(form), '   ')
  press(addButton(form))
  await quiet(bff)
  expect(sentAdd(bff), 'nothing sent').toEqual([])
  const field = needName(form)
  expect(field.getAttribute('aria-invalid'), 'the field is marked').toBe('true')
  expect(
    (field.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .some(
        (id) =>
          text(document.getElementById(id)) === en('field-error-required'),
      ),
    'the field is described by the words',
  ).toBe(true)
  expect(document.activeElement, 'the focus is on the field').toBe(field)
})

test('88.4: Add sends the name trimmed, with the model and nothing else', async () => {
  const { main, bff } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  typeName(needName(form), '  my-qwen  ')
  press(addButton(form))
  await waitFor(() => expect(sentAdd(bff)).toHaveLength(1))
  expect(sentAdd(bff)[0]).toEqual({ model: SOURCE, name: 'my-qwen' })
})

test('88.4: a 409 profile-name-taken marks the name field with the words for the name sent, keeps the form and its values, and reads the record again', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(409, { key: 'profile-name-taken', args: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const reads = bff.to('GET', READ).length
  press(addButton(form))
  await within(s).findByText(
    en('instance-profile-shadow-name-taken', 'Qwen3-27B_cp02'),
  )
  const field = needName(form)
  expect(field.getAttribute('aria-invalid'), 'the name is marked').toBe('true')
  expect(field.value, 'the name the user sees is kept').toBe('Qwen3-27B_cp02')
  expect(modelSelect(form).value, 'the model is kept').toBe(SOURCE)
  await waitFor(() =>
    expect(
      bff.to('GET', READ).length,
      'the record is read again',
    ).toBeGreaterThan(reads),
  )
})

test('88.4: a 422 invalid-model-profile-id marks the name field with the words for the name the user sent', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, { key: 'invalid-model-profile-id', args: ['my name!'] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  typeName(needName(form), 'my name!')
  press(addButton(form))
  await within(s).findByText(en('api-invalid-model-profile-id', 'my name!'))
  expect(nameField(form)?.getAttribute('aria-invalid')).toBe('true')
  await quiet(bff)
})

test('88.4: a 404 no-model-profile-named marks the model select and reads the names and the model profiles again', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(404, { key: 'no-model-profile-named', args: [SOURCE] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const models = bff.to('GET', MODEL_LIST).length
  const names = bff.to('GET', NAMES_READ).length
  press(addButton(form))
  await within(s).findByText(en('api-no-model-profile-named'))
  expect(modelSelect(form).getAttribute('aria-invalid')).toBe('true')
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

test('88.4: a 422 no-instance-profile-model marks the copy field with the words naming the source row by its name', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(422, { key: 'no-instance-profile-model', args: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const copy = copyChoice(form)
  fireEvent.change(copy, { target: { value: SHADOW_B } })
  press(addButton(form))
  await within(form).findByText(
    en('api-no-instance-profile-model', 'Qwen3-27B_cp01'),
  )
  expect(copy.getAttribute('aria-invalid')).toBe('true')
  await quiet(bff)
})

test('88.4: a 401 session-required shows session-ended-retry with a Sign in button in the section', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(401, { key: 'session-required', args: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('session-ended-retry'))
  expect(
    within(s).getByRole('button', { name: en('session-sign-in') }),
  ).toBeTruthy()
})

test('88.4: a 403 session-not-administrator shows session-revoked in the section', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('session-revoked'))
})

test('88.4: a 503 client-unavailable shows api-client-unavailable in the section and keeps the form open', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(503, { key: 'client-unavailable', args: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('api-client-unavailable'))
  expect(nameField(form)?.value, 'the form is still there').toBe(
    'Qwen3-27B_cp02',
  )
})

test('88.4: a 504 client-timeout shows instance-profile-shadow-add-unknown, keeps the name, and reads the record again', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(504, { key: 'client-timeout', args: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const reads = bff.to('GET', READ).length
  press(addButton(form))
  await within(s).findByText(en('instance-profile-shadow-add-unknown'))
  expect(nameField(form)?.value).toBe('Qwen3-27B_cp02')
  await waitFor(() => expect(bff.to('GET', READ).length).toBeGreaterThan(reads))
})

test('88.4: a 201 with no id is an unknown outcome too: instance-profile-shadow-add-unknown on the section', async () => {
  const { main } = await loaded({
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('instance-profile-shadow-add-unknown'))
})

test('88.4: another refusal shows api-other with its key, and a request that gets no reply shows request-failed', async () => {
  const refused = await loaded({
    instanceProfileModelAdd: () =>
      reply(500, { key: 'something-odd', args: [] }),
  })
  const s = await modelsSection(refused.main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('api-other', 'something-odd'))
  cleanup()
  const silent = await loaded({
    instanceProfileModelAdd: () => Promise.reject(new TypeError('no reply')),
  })
  const s2 = await modelsSection(silent.main)
  const form2 = await openAdd(s2)
  await choose(form2, SOURCE)
  press(addButton(form2))
  await within(s2).findByText(en('request-failed'))
})

test('88.4: while the add is in flight the status says Adding, Add and every row control are aria-disabled, and a second press sends nothing', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('instance-profile-shadow-adding'))
  expect(addButton(form).getAttribute('aria-disabled')).toBe('true')
  expect(
    within(rowOf(s, 'Gemma3-4B'))
      .getByRole('button', {
        name: en('instance-profile-models-remove-row', 'Gemma3-4B'),
      })
      .getAttribute('aria-disabled'),
    'a row control is aria-disabled',
  ).toBe('true')
  press(addButton(form))
  await quiet(bff)
  expect(sentAdd(bff), 'the second press sent nothing').toHaveLength(1)
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }))
  await quiet(bff)
})

test.each([
  [
    '409 profile-name-taken',
    409,
    { key: 'profile-name-taken', args: [] },
    en('instance-profile-shadow-name-taken', 'Qwen3-27B_cp02'),
  ],
  [
    '422 invalid-model-profile-id',
    422,
    { key: 'invalid-model-profile-id', args: ['Qwen3-27B_cp02'] },
    en('api-invalid-model-profile-id', 'Qwen3-27B_cp02'),
  ],
  [
    '503 client-unavailable',
    503,
    { key: 'client-unavailable', args: [] },
    en('api-client-unavailable'),
  ],
  [
    '504 client-timeout',
    504,
    { key: 'client-timeout', args: [] },
    en('instance-profile-shadow-add-unknown'),
  ],
])(
  '88.4: a refused add (%s) clears the Adding status (88a review 88.4)',
  async (_title, status, body, words) => {
    const { main } = await loaded({
      instanceProfileModelAdd: () => reply(status, body),
    })
    const s = await modelsSection(main)
    const form = await openAdd(s)
    await choose(form, SOURCE)
    press(addButton(form))
    await within(s).findByText(words)
    expect(
      within(s).queryByText(en('instance-profile-shadow-adding')),
      'no Adding after the refusal',
    ).toBeNull()
  },
)

// ── 88.5: success ───────────────────────────────────────────────────────

test('88.5: the status is mounted empty before any add, and a 201 fills it with the name sent', async () => {
  const { state, options } = serving(BASE_ROWS)
  const { main } = await loaded({
    ...options,
    instanceProfileModelAdd: () => {
      state.rows = [...BASE_ROWS, row(NEW, 'Qwen3-27B_cp02', SOURCE)]
      return reply(201, { id: NEW, name: 'Qwen3-27B_cp02' })
    },
  })
  const s = await modelsSection(main)
  expect(
    statuses(s).every((t) => t === ''),
    'every status is empty before the add',
  ).toBe(true)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByRole('link', { name: 'Qwen3-27B_cp02' })
  await waitFor(() =>
    expect(statuses(s)).toContain(
      en('instance-profile-model-added', 'Qwen3-27B_cp02'),
    ),
  )
  expect(window.location.hash, 'the page does not navigate').toBe(
    instanceProfileHref(PROFILE),
  )
})

test('88.5: an add with a copied row fills the status with the new name and the source row name', async () => {
  const { state, options } = serving(BASE_ROWS)
  const { main } = await loaded({
    ...options,
    instanceProfileModelAdd: () => {
      state.rows = [...BASE_ROWS, row(NEW, 'Qwen3-27B_cp02', SOURCE)]
      return reply(201, { id: NEW, name: 'Qwen3-27B_cp02' })
    },
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const copy = copyChoice(form)
  fireEvent.change(copy, { target: { value: SHADOW_B } })
  press(addButton(form))
  await waitFor(() =>
    expect(statuses(s)).toContain(
      en(
        'instance-profile-model-added-copied',
        'Qwen3-27B_cp02',
        'Qwen3-27B_cp01',
      ),
    ),
  )
})

// ── 88.6: the rows are Shadows ──────────────────────────────────────────

test('88.6 (amended by 90.10, 90.11): each row links its name to the entry page, and its Model cell links the original by name', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const expected: Array<[string, string, string]> = [
    [SHADOW_A, 'Qwen3-27B', 'Qwen3-27B'],
    [SHADOW_B, 'Qwen3-27B_cp01', 'Qwen3-27B'],
    [SHADOW_OTHER, 'Gemma3-4B', 'Gemma3-4B'],
  ]
  for (const [id, name, original] of expected) {
    const link = linkNamed(s, name)
    expect(link.getAttribute('href'), `${name} links its entry`).toBe(
      instanceProfileModelHref(PROFILE, id),
    )
    expect(
      text(link.closest('tr')!.cells[1]),
      `${name} names its original in the Model cell (90.11)`,
    ).toBe(original)
  }
})

test('88.6: two Shadows of one original are two rows with their own names and ids, in the record order', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  expect(rowLinks(s).map((a) => accName(a))).toEqual([
    'Qwen3-27B',
    'Qwen3-27B_cp01',
    'Gemma3-4B',
  ])
  expect(
    document.getElementById(`model-${SHADOW_A}-link`),
    'row A by its Shadow id',
  ).not.toBeNull()
  expect(
    document.getElementById(`model-${SHADOW_B}-link`),
    'row B by its Shadow id',
  ).not.toBeNull()
})

// ── 88.7: the link's accessible name ────────────────────────────────────

test('88.7 (amended by 90.10): the link is named by the Shadow name alone, and no line under it says Shadow of', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const link = linkNamed(s, 'Qwen3-27B_cp01')
  expect(accName(link), 'the name only').toBe('Qwen3-27B_cp01')
  expect(
    (link.closest('td') as HTMLElement).querySelector('.shadow-of'),
    'no Shadow of line in the cell',
  ).toBeNull()
})

// ── 88.8: remove ────────────────────────────────────────────────────────

test('88.8: the minus names the Shadow, and its Confirm asks the new question', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const group = await removeConfirm(s, 'Qwen3-27B_cp01')
  expect(group).toBeTruthy()
  expect(
    within(group).getByRole('button', {
      name: en('instance-profile-models-remove'),
    }),
  ).toBeTruthy()
})

test('88.8: Confirm sends DELETE of the Shadow id once, the row goes, and the status names the Shadow', async () => {
  const { state, options } = serving(BASE_ROWS)
  const { main, bff } = await loaded({
    ...options,
    instanceProfileModelRemove: () => {
      state.rows = BASE_ROWS.filter((r) => r.id !== SHADOW_B)
      return reply(200, { running: [], notConverged: [] })
    },
  })
  const s = await modelsSection(main)
  const group = await removeConfirm(s, 'Qwen3-27B_cp01')
  press(
    within(group).getByRole('button', {
      name: en('instance-profile-models-remove'),
    }),
  )
  await waitFor(() =>
    expect(
      bff.calls
        .filter((c) => c.method === 'DELETE' && c.path.startsWith(MODELS_POST))
        .map((c) => c.path),
    ).toEqual([`${MODELS_POST}/${SHADOW_B}`]),
  )
  await waitFor(() =>
    expect(statuses(s)).toContain(
      en('instance-profile-model-removed', 'Qwen3-27B_cp01'),
    ),
  )
  expect(
    rowLinks(s).map((a) => accName(a)),
    'the Shadow row left, the others stay',
  ).toEqual(['Qwen3-27B', 'Gemma3-4B'])
})

// ── 88.9: empty pool and add-none ───────────────────────────────────────

test('88.9: with no model profile in the pool the add form says there is no model profile to add, links the Model profiles page, and has no select', async () => {
  const { main } = await loaded({ modelProfiles: [] })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  expect(
    within(form).getByText(
      'There is no model profile to add. Create one on the Model profiles page.',
    ),
  ).toBeTruthy()
  expect(within(form).queryByRole('combobox')).toBeNull()
  expect(
    within(form)
      .getByRole('link', { name: en('nav-model-profiles') })
      .getAttribute('href'),
  ).toBe('#/profiles/model')
})

test('88.9: a record that lists every named model by its own id still gets the choice, never the already listed sentence (the retired case)', async () => {
  // Red today: the current page reads "listed" from the record's ids, finds
  // every named model listed, and shows "Every model profile is already
  // listed" with no select. The new page never empties the choice (88.9).
  const legacy = [SOURCE, OTHER, THIRD].map((id) => ({
    id,
    keys: 0,
  })) as unknown as Row[]
  const { main } = await loaded({}, legacy)
  const s = await modelsSection(main)
  const form = await openAdd(s)
  expect(optionTexts(modelSelect(form))).toEqual([
    en('instance-profile-models-add-choose'),
    'Qwen3-27B',
    'Gemma3-4B',
    'Coder-30B',
  ])
  expect(within(form).queryByText(/already listed/)).toBeNull()
})

test('88.9: with every named model profile already listed the select still offers them, and no already listed sentence shows', async () => {
  const { main } = await loaded({
    modelProfiles: [poolRow(SOURCE), poolRow(OTHER)],
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  expect(optionTexts(modelSelect(form))).toEqual([
    en('instance-profile-models-add-choose'),
    'Qwen3-27B',
    'Gemma3-4B',
  ])
  expect(within(form).queryByText(/already listed/)).toBeNull()
})

// ── 88.10: the copy choice ──────────────────────────────────────────────

test('88.10 (amended by 90b, 90.14): the copy choice is labelled Configuration to copy, and its hint is the new sentence', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  copyChoice(form)
  expect(
    within(form).getByText(
      "Its context, GPUs, layers, batch and cache are copied. The model profile's own settings are shared, not copied.",
    ),
  ).toBeTruthy()
  expect(en('instance-profile-models-copy-from')).toBe('Configuration to copy')
})

test('88.10: the copy choice comes after the name field', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const field = needName(form)
  const copy = copyChoice(form)
  expect(
    field.compareDocumentPosition(copy) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the copy select follows the name field',
  ).toBeTruthy()
})

test('88.10: the copy select lists this profile rows by their names, and no row of another instance profile', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const copy = copyChoice(form)
  expect(optionTexts(copy)).toEqual([
    en('instance-profile-models-copy-choose'),
    'Qwen3-27B',
    'Qwen3-27B_cp01',
    'Gemma3-4B',
  ])
})

test('88.10: picking a source changes neither the model choice nor the name', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const copy = copyChoice(form)
  fireEvent.change(copy, { target: { value: SHADOW_B } })
  expect(modelSelect(form).value).toBe(SOURCE)
  expect(nameField(form)?.value).toBe('Qwen3-27B_cp02')
})

// ── 88.11: the retired words and mapping ────────────────────────────────

test('88.11: a 409 instance-profile-model-listed is no longer a listed refusal: it reads as any other refusal, after a name-taken 409 still shows its words', async () => {
  const replies = [
    reply(409, { key: 'profile-name-taken', args: [] }),
    reply(409, { key: 'instance-profile-model-listed', args: [SOURCE] }),
  ]
  const { main } = await loaded({
    instanceProfileModelAdd: () => replies.shift() ?? reply(500, {}),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(
    en('instance-profile-shadow-name-taken', 'Qwen3-27B_cp02'),
  )
  press(addButton(form))
  await within(s).findByText(en('api-other', 'instance-profile-model-listed'))
  expect(within(s).queryByText(/already lists/)).toBeNull()
})

test('88.11: en_US.json no longer holds the two retired keys (instance-profile-models-add-listed, api-instance-profile-model-listed)', () => {
  const table: Record<string, string> = strings
  expect(Object.keys(table), 'the retired keys').not.toContain(
    'instance-profile-models-add-listed',
  )
  expect(Object.keys(table), 'the retired keys').not.toContain(
    'api-instance-profile-model-listed',
  )
})

// ── 88a review (D1, D2, D3, G1, G2): the defects the review found ─────────

test('88.9: a pool whose only model has no name shows the names-failed line in the add form, never the none sentence (88a review D1)', async () => {
  const { main } = await loaded(
    {
      modelProfiles: [poolRow(SOURCE)],
      profileNames: {
        server: NAMES.server,
        instance: NAMES.instance,
        model: {},
      },
    },
    [row(SHADOW_A, 'Qwen3-27B', SOURCE)],
  )
  const s = await modelsSection(main)
  await openAdd(s)
  await waitFor(() =>
    expect(
      within(s).queryByText(en('names-failed')),
      'the names-failed line shows',
    ).not.toBeNull(),
  )
  expect(
    within(s).queryByText(en('instance-profile-models-add-none')),
    'the none sentence is for an empty pool only',
  ).toBeNull()
})

test('88.4: while the top add is in flight a row Add another Shadow is aria-disabled, and a press sends nothing (88a review D2)', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('instance-profile-shadow-adding'))
  const another = main.querySelector<HTMLElement>(`#model-${SHADOW_A}-another`)
  expect(another, 'the row Add another Shadow button').not.toBeNull()
  expect(another!.getAttribute('aria-disabled')).toBe('true')
  press(another!)
  await quiet(bff)
  expect(sentAdd(bff), 'the row press sent nothing more').toHaveLength(1)
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }))
  await quiet(bff)
})

test('88.28: Cancel on the add form returns the focus to the + button (88a review D3)', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  press(within(form).getByRole('button', { name: en('confirm-cancel') }))
  await waitFor(() =>
    expect(
      within(s).queryByRole('form', {
        name: en('instance-profile-models-add-title'),
      }),
    ).toBeNull(),
  )
  expect(document.activeElement).toBe(
    within(s).getByRole('button', { name: en('instance-profile-models-add') }),
  )
})

test('88.28: Escape on the add form closes it and returns the focus to the + button (88a review D3)', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const form = await openAdd(s)
  // Focus leaves the + button first, so the focus pin is not met by chance.
  modelSelect(form).focus()
  fireEvent.keyDown(form, { key: 'Escape' })
  await waitFor(() =>
    expect(
      within(s).queryByRole('form', {
        name: en('instance-profile-models-add-title'),
      }),
    ).toBeNull(),
  )
  expect(document.activeElement).toBe(
    within(s).getByRole('button', { name: en('instance-profile-models-add') }),
  )
})

test('88.4: a copy add posts the model, the name, the profile and the chosen Shadow id, and nothing else (88a review G2)', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const copy = copyChoice(form)
  await waitFor(() =>
    expect(copy.querySelector(`option[value="${SHADOW_B}"]`)).not.toBeNull(),
  )
  fireEvent.change(copy, { target: { value: SHADOW_B } })
  press(addButton(form))
  await waitFor(() => expect(sentAdd(bff)).toHaveLength(1))
  expect(sentAdd(bff)[0]).toEqual({
    model: SOURCE,
    name: 'Qwen3-27B_cp02',
    fromProfile: PROFILE,
    fromModel: SHADOW_B,
  })
})

test('88.4: choosing the defaults after a copy pick posts the model and the name alone (88a review G2)', async () => {
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () =>
      reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  const copy = copyChoice(form)
  await waitFor(() =>
    expect(copy.querySelector(`option[value="${SHADOW_B}"]`)).not.toBeNull(),
  )
  fireEvent.change(copy, { target: { value: SHADOW_B } })
  press(
    within(form).getByRole('radio', {
      name: en('instance-profile-models-source-defaults'),
    }),
  )
  press(addButton(form))
  await waitFor(() => expect(sentAdd(bff)).toHaveLength(1))
  expect(sentAdd(bff)[0]).toEqual({
    model: SOURCE,
    name: 'Qwen3-27B_cp02',
  })
})

test('88.2: the models intro names adding another Shadow and never says duplicate (88a review G1)', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  const intro = s.querySelector('p.intro')
  expect(intro, 'the section has its intro paragraph').not.toBeNull()
  expect(
    text(intro),
    'the intro names Add another configuration (90.14)',
  ).toContain('Add another configuration')
  expect(
    text(intro).toLowerCase(),
    'the intro no longer says duplicate',
  ).not.toContain('duplicate')
})

// ── Review of 88c: the defects the coordinator decided (decisions 2 to 4) ─

/** The model names of the store without the original SOURCE: its name is unread. */
const NAMES_NO_SOURCE: ProfileNamesBody = {
  ...NAMES,
  model: { [OTHER]: 'Gemma3-4B', [THIRD]: 'Coder-30B' },
}

/** The record with its first row's original name sent as null (the bff's
 *  answer when its names store is unread, decision 2). */
function rowsWithNullOriginal(): Record<string, unknown> {
  return {
    ...doc(BASE_ROWS),
    models: [
      {
        ...BASE_ROWS[0],
        shadowOf: { id: SOURCE, name: null },
      },
      BASE_ROWS[1],
      BASE_ROWS[2],
    ],
  }
}

test('88.6 (amended by 90.11, the defect pin): a row whose reply names no original shows Name not read in its Model cell, never the original id (88c review, decision 2)', async () => {
  const { main } = await loaded({
    profileNames: NAMES_NO_SOURCE,
    instanceProfile: () => reply(200, rowsWithNullOriginal()),
  })
  const s = await modelsSection(main)
  const cell = (rowOf(s, 'Qwen3-27B') as HTMLTableRowElement).cells[1]
  expect(text(cell), 'the honest answer for an unread name').toBe(
    en('name-unread'),
  )
  expect(text(cell), 'the id is never shown').not.toContain(SOURCE)
})

test('88.4: a profile whose only model is unnamed and already a row, names-failed, shows exactly one Read again (88a review, decision 4)', async () => {
  const onlyUnnamed: InstanceProfile[] = [
    { id: PROFILE, server: 'default', models: [SOURCE], usedBy: [] },
  ]
  // 90f review: the row is a Shadow whose own name and whose original's name
  // are both empty, the original absent from the names read: truly unnamed, so
  // the page still says names-failed (the Shadow rule names a row by either).
  const unnamedShadow: Row = {
    id: SHADOW_A,
    name: '',
    shadowOf: { id: SOURCE, name: '' },
    keys: 0,
  }
  const { main } = await loaded({
    instanceProfiles: onlyUnnamed,
    profileNames: NAMES_NO_SOURCE,
    instanceProfile: () => reply(200, doc([unnamedShadow])),
  })
  await within(main).findByText(en('names-failed'))
  expect(
    within(main).getAllByRole('button', { name: en('read-again') }),
    'one Read again on the page',
  ).toHaveLength(1)
})

test('88.8: opening a remove confirm closes an open top add form (88c review, decision 3)', async () => {
  const { main } = await loaded()
  const s = await modelsSection(main)
  await openAdd(s)
  await removeConfirm(s, 'Qwen3-27B_cp01')
  expect(
    within(s).queryByRole('form', {
      name: en('instance-profile-models-add-title'),
    }),
    'one form open at a time',
  ).toBeNull()
})

test('88.8: while a remove DELETE is in flight the top add is aria-disabled and a press opens no form and sends nothing (88c review, decision 3)', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelRemove: () => h.answer(),
  })
  const s = await modelsSection(main)
  const group = await removeConfirm(s, 'Qwen3-27B_cp01')
  press(
    within(group).getByRole('button', {
      name: en('instance-profile-models-remove'),
    }),
  )
  await waitFor(() =>
    expect(bff.to('DELETE', `${MODELS_POST}/${SHADOW_B}`)).toHaveLength(1),
  )
  const plus = within(s).getByRole('button', {
    name: en('instance-profile-models-add'),
  })
  expect(plus.getAttribute('aria-disabled'), 'the top add is off').toBe('true')
  press(plus)
  await quiet(bff)
  expect(
    within(s).queryByRole('form', {
      name: en('instance-profile-models-add-title'),
    }),
    'no add form opens',
  ).toBeNull()
  expect(sentAdd(bff), 'no add was sent').toHaveLength(0)
  h.resolve(reply(200, { running: [], notConverged: [] }))
  await quiet(bff)
})

test('88.6: while a remove DELETE is in flight every row Add another Shadow is aria-disabled and a press sends nothing (88c review, decision 3)', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelRemove: () => h.answer(),
  })
  const s = await modelsSection(main)
  const group = await removeConfirm(s, 'Qwen3-27B_cp01')
  press(
    within(group).getByRole('button', {
      name: en('instance-profile-models-remove'),
    }),
  )
  await waitFor(() =>
    expect(bff.to('DELETE', `${MODELS_POST}/${SHADOW_B}`)).toHaveLength(1),
  )
  const another = main.querySelector<HTMLElement>(`#model-${SHADOW_A}-another`)
  expect(another, 'the row Add another Shadow button').not.toBeNull()
  expect(another!.getAttribute('aria-disabled')).toBe('true')
  press(another!)
  await quiet(bff)
  expect(
    within(s).queryByRole('form', {
      name: en('instance-profile-shadow-another-title', 'Qwen3-27B'),
    }),
    'no Add another form opens',
  ).toBeNull()
  expect(bff.to('POST', MODELS_POST)).toHaveLength(0)
  h.resolve(reply(200, { running: [], notConverged: [] }))
  await quiet(bff)
})

test('88.4: while the top add POST is in flight the row minus is aria-disabled and a press opens no remove confirm (88c review, decision 3)', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const s = await modelsSection(main)
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('instance-profile-shadow-adding'))
  const minus = within(rowOf(s, 'Qwen3-27B_cp01')).getByRole('button', {
    name: en('instance-profile-models-remove-row', 'Qwen3-27B_cp01'),
  })
  expect(minus.getAttribute('aria-disabled'), 'the minus is off').toBe('true')
  press(minus)
  await quiet(bff)
  expect(
    within(s).queryByRole('group', {
      name: `Remove Qwen3-27B_cp01 from this instance profile? Its settings here are removed and clients can no longer select it by that name. The model profile stays.`,
    }),
    'no remove confirm opens',
  ).toBeNull()
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }))
  await quiet(bff)
})

test('88.8: while the top add POST is in flight an open remove Confirm is aria-disabled and sends nothing (88c review, decision 3)', async () => {
  const h = held()
  const { main, bff } = await loaded({
    instanceProfileModelAdd: () => h.answer(),
  })
  const s = await modelsSection(main)
  const group = await removeConfirm(s, 'Qwen3-27B_cp01')
  const form = await openAdd(s)
  await choose(form, SOURCE)
  press(addButton(form))
  await within(s).findByText(en('instance-profile-shadow-adding'))
  // The confirm either closes when the add starts, or stays and cannot send.
  const confirm = within(group).queryByRole('button', {
    name: en('instance-profile-models-remove'),
  })
  if (confirm !== null) {
    expect(confirm.getAttribute('aria-disabled'), 'the Confirm is off').toBe(
      'true',
    )
    press(confirm)
  }
  await quiet(bff)
  expect(
    bff.calls.filter((c) => c.method === 'DELETE'),
    'no DELETE was sent',
  ).toHaveLength(0)
  h.resolve(reply(201, { id: NEW, name: 'Qwen3-27B_cp02' }))
  await quiet(bff)
})

// ── Review of 88a/88b: two Confirm presses in one tick (decision 8) ──────

test('88.8: two presses of Confirm before a render send one DELETE (88 review, decision 8)', async () => {
  const { state, options } = serving(BASE_ROWS)
  const { main, bff } = await loaded({
    ...options,
    instanceProfileModelRemove: () => {
      state.rows = BASE_ROWS.filter((r) => r.id !== SHADOW_B)
      return reply(200, { running: [], notConverged: [] })
    },
  })
  const s = await modelsSection(main)
  const group = await removeConfirm(s, 'Qwen3-27B_cp01')
  const confirm = within(group).getByRole('button', {
    name: en('instance-profile-models-remove'),
  })
  // Both events are dispatched inside one act scope, so no render runs between
  // them: the second press sees the state the first one saw.
  act(() => {
    confirm.dispatchEvent(
      new MouseEvent('click', { bubbles: true, cancelable: true }),
    )
    confirm.dispatchEvent(
      new MouseEvent('click', { bubbles: true, cancelable: true }),
    )
  })
  await quiet(bff)
  expect(
    bff.calls
      .filter((c) => c.method === 'DELETE' && c.path.startsWith(MODELS_POST))
      .map((c) => c.path),
    'one DELETE of the Shadow',
  ).toEqual([`${MODELS_POST}/${SHADOW_B}`])
})
