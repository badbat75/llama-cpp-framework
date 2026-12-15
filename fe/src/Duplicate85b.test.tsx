// Brief 85, part B (slice 85b, fe/briefs/85-duplicate-entry.md, criteria 85.6 to
// 85.11): the Duplicate of a listed model on the instance profile page. One test
// per behaviour; the test name cites the criterion. The fixture is a profile
// that lists two models (SOURCE, named Qwen3-27B, and OTHER), and the names
// store names every model, so every label is a name.
//
// The two writes are the wire shapes of the brief's section 0:
// POST /api/profiles/model {name, from} answers 201 {id}, then
// POST /api/profiles/instance/{p}/models {model, fromProfile, fromModel}
// answers 201 {running, notConverged}. The names store is read after the pair,
// then the page goes to the new entry.
//
// What jsdom cannot see is left out: the 320 px reflow of 85.12 and the UX
// check states of 85.13 (fe/ux/check.js), which the designer runs.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { StrictMode } from 'react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
} from './route.ts'
import {
  before,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  navigate,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
/** The listed model the tests duplicate, and its name in the names store. */
const SOURCE = '1ffa699d'
const SOURCE_NAME = 'Qwen3-27B'
/** A second listed model, for the one-form-at-a-time pin of 85.7. */
const OTHER = '3c8d52be'
const OTHER_NAME = 'Gemma3-4B'
/** An unlisted model the names store names, to take a `-N` name in use. */
const IN_USE = 'a0c9e412'
/** The id the create draws, and the copy's name the default prefill gives. */
const NEW = 'e7c41b09'
const COPY = 'Qwen3-27B-2'

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Office' },
  model: { [SOURCE]: SOURCE_NAME, [OTHER]: OTHER_NAME },
}

/** The names store once the copy exists: the copy is named as it was sent. */
const WITH_COPY: ProfileNamesBody = {
  ...NAMES,
  model: { ...NAMES.model, [NEW]: COPY },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE, OTHER], usedBy: [] },
]

/** The page's read: the profile lists SOURCE and OTHER, over `over`. */
function doc(over: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [
      { id: SOURCE, keys: 0 },
      { id: OTHER, keys: 0 },
    ],
    usedBy: [],
    revision: 'r1',
    ...over,
  }
}

/** The writes that work: the create draws NEW, the add lists it, and the names
 *  store names the copy once it exists. `over` replaces any of them. */
function copyOptions(over: BffOptions = {}): BffOptions {
  const made = { value: false }
  return {
    modelProfileCreate: () => {
      made.value = true
      return reply(201, { id: NEW })
    },
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
    profileNames: () => reply(200, made.value ? WITH_COPY : NAMES),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          { profile: PROFILE, server: 'default' },
        ),
      ),
    ...over,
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

/** The page on the profile, quiet. */
function fixture(options: BffOptions) {
  return fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc()),
    serverProfiles: SERVERS,
    profileNames: NAMES,
    ...options,
  })
}

async function loaded(options: BffOptions = {}) {
  const bff = fixture(options)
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

/** The Duplicate button of a row, by its accessible name. */
function duplicateButton(main: HTMLElement, name = SOURCE_NAME): HTMLElement {
  return within(main).getByRole('button', {
    name: en('instance-profile-duplicate-title', name),
  })
}

/** Press a row's Duplicate and return the form it opened, in place. */
async function openDuplicate(
  main: HTMLElement,
  name = SOURCE_NAME,
): Promise<HTMLElement> {
  press(duplicateButton(main, name))
  return within(main).findByRole('form', {
    name: en('instance-profile-duplicate-title', name),
  })
}

function nameField(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en('instance-profile-duplicate-name'),
  }) as HTMLInputElement
}

function primary(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', {
    name: en('instance-profile-duplicate-button'),
  })
}

/** The text an element shows, its spaces folded: a sentence with a link in it. */
function sentence(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The arrival line of 85.11 as one element: the paragraph in the status slot
 *  whose text is the sentence. Its names are links from 86.17 on, so no single
 *  text node holds the sentence; the match is on the element's text (brief 86). */
function arrivalText(_content: string, el: Element | null): boolean {
  return (
    el !== null &&
    el.tagName === 'P' &&
    el.closest('[role="status"]') !== null &&
    sentence(el) === en('instance-profile-duplicated', COPY, SOURCE_NAME)
  )
}

/** The POST calls to one path, in order. */
function posts(bff: ReturnType<typeof fakeBff>, path: string) {
  return bff.to('POST', path)
}

const MODEL_POST = '/api/profiles/model'
const ADD_POST = `/api/profiles/instance/${PROFILE}/models`

// ── 85.6: the button ────────────────────────────────────────────────────

test('85.6: each row has a Duplicate button named with its model', async () => {
  const { main } = await loaded()
  const button = duplicateButton(main, SOURCE_NAME)
  expect(button.tagName, 'the control is a button').toBe('BUTTON')
  expect(
    within(main).getAllByRole('button', {
      name: en('instance-profile-duplicate-title', OTHER_NAME),
    }),
    'the other row has its own Duplicate',
  ).toHaveLength(1)
})

test('85.6: the Duplicate button sits in the actions cell before the minus, with the id of its row', async () => {
  const { main } = await loaded()
  const duplicate = duplicateButton(main)
  expect(duplicate.id, 'the id is the row id and -duplicate').toBe(
    `model-${SOURCE}-duplicate`,
  )
  const minus = document.getElementById(`model-${SOURCE}-minus`)
  expect(minus, 'the row keeps its minus').not.toBeNull()
  expect(duplicate.closest('td'), 'both sit in one actions cell').toBe(
    minus!.closest('td'),
  )
  expect(before(duplicate, minus!), 'the Duplicate comes first').toBe(true)
})

test('85.6: the Duplicate button says it is expanded while its form is open', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  expect(duplicateButton(main).getAttribute('aria-expanded')).toBe('true')
  press(within(form).getByRole('button', { name: en('create-cancel') }))
  await waitFor(() =>
    expect(duplicateButton(main).getAttribute('aria-expanded')).toBe('false'),
  )
})

test('85.6: the entry page has no Duplicate: its hint links to the list instead', async () => {
  const { main, bff } = await loaded()
  // The positive control: the list page has the Duplicate this test then
  // looks for on the entry page (red until 85.6 is built).
  duplicateButton(main)
  navigate(instanceProfileModelHref(PROFILE, SOURCE))
  await within(main).findByRole('heading', { level: 1, name: SOURCE_NAME })
  await quiet(bff)
  expect(
    document.getElementById('instance-profile-entry-split'),
    'the entry page shows its split paragraph',
  ).not.toBeNull()
  expect(
    within(main).queryByRole('button', {
      name: en('instance-profile-duplicate-title', SOURCE_NAME),
    }),
    'no Duplicate on the entry page',
  ).toBeNull()
})

// ── 85.7: the form in place ─────────────────────────────────────────────

test('85.7: the form opens in place, as a row under its model spanning the three columns', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  const row = duplicateButton(main).closest('tr')
  expect(row, 'the button sits in the model row').not.toBeNull()
  const formRow = row!.nextElementSibling
  expect(formRow?.contains(form), 'the form is in the row after its own').toBe(
    true,
  )
  expect(
    formRow?.querySelector('td')?.colSpan,
    'it spans the three columns',
  ).toBe(3)
})

test('85.7: the form is labelled by its heading, which names the model', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  within(form).getByRole('heading', {
    level: 3,
    name: en('instance-profile-duplicate-title', SOURCE_NAME),
  })
})

test('85.7: the prefilled name adds -2 to the source name', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  expect(nameField(form).value).toBe(COPY)
})

test('85.7: the prefilled name takes off the source name trailing -digits before adding -2', async () => {
  const { main } = await loaded({
    profileNames: {
      ...NAMES,
      model: { ...NAMES.model, [SOURCE]: 'Qwen3-27B-4' },
    },
  })
  const form = await openDuplicate(main, 'Qwen3-27B-4')
  expect(nameField(form).value).toBe(COPY)
})

test('85.7: the prefilled name skips a -2 already in use and takes the next free -N', async () => {
  const { main } = await loaded({
    profileNames: { ...NAMES, model: { ...NAMES.model, [IN_USE]: COPY } },
  })
  const form = await openDuplicate(main)
  expect(nameField(form).value).toBe('Qwen3-27B-3')
})

test('85.7: the names in use are compared without letter case when the prefilled name is chosen', async () => {
  const { main } = await loaded({
    profileNames: {
      ...NAMES,
      model: { ...NAMES.model, [IN_USE]: 'QWEN3-27B-2' },
    },
  })
  const form = await openDuplicate(main)
  expect(nameField(form).value).toBe('Qwen3-27B-3')
})

test('85.7: the name field takes the focus on open, with its text selected', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  const field = nameField(form)
  await waitFor(() => expect(document.activeElement).toBe(field))
  expect(field.selectionStart, 'the selection starts at the first letter').toBe(
    0,
  )
  expect(field.selectionEnd, 'and ends at the last').toBe(field.value.length)
})

test('85.7: the name field is described by its hint', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  const describedBy = nameField(form).getAttribute('aria-describedby')
  expect(describedBy, 'the field names the hint').toBeTruthy()
  const hint = document.getElementById(describedBy!)
  expect(sentence(hint)).toBe(en('instance-profile-duplicate-name-hint'))
})

test('85.7: the form carries the independence note with the source name', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  within(form).getByText(en('instance-profile-duplicate-note', SOURCE_NAME))
})

test('85.7: Cancel closes the form and returns the focus to the row Duplicate button', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  press(within(form).getByRole('button', { name: en('create-cancel') }))
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-duplicate-title', SOURCE_NAME),
      }),
    ).toBeNull(),
  )
  await waitFor(() =>
    expect(document.activeElement).toBe(duplicateButton(main)),
  )
})

test('85.7: a Duplicate pressed on another row closes the open form: one at a time', async () => {
  const { main } = await loaded()
  await openDuplicate(main, SOURCE_NAME)
  await openDuplicate(main, OTHER_NAME)
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-duplicate-title', SOURCE_NAME),
    }),
    'the first form is gone',
  ).toBeNull()
  within(main).getByRole('form', {
    name: en('instance-profile-duplicate-title', OTHER_NAME),
  })
})

test('85.7: a Duplicate opened over a row whose remove confirm is open closes that confirm', async () => {
  const { main } = await loaded()
  press(
    within(main).getByRole('button', {
      name: en('instance-profile-models-remove-row', SOURCE_NAME),
    }),
  )
  const question = en('instance-profile-models-remove-question', SOURCE_NAME)
  await within(main).findByText(question)
  await openDuplicate(main)
  expect(
    within(main).queryByText(question),
    'the remove confirm is closed',
  ).toBeNull()
})

// ── 85.8: the two writes, the empty name, the busy state ────────────────

test('85.8: an empty name, once trimmed, sends nothing', async () => {
  const { main, bff } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  fireEvent.change(nameField(form), { target: { value: '   ' } })
  press(primary(form))
  await quiet(bff)
  expect(bff.calls.filter((c) => c.method === 'POST')).toHaveLength(0)
})

test('85.8: an empty name marks the field, names the fault and takes the focus', async () => {
  const { main } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  const field = nameField(form)
  fireEvent.change(field, { target: { value: '' } })
  press(primary(form))
  within(form).getByText(en('field-error-required'))
  expect(field.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(field))
})

test('85.8: the two requests go out in order, with exactly their bodies', async () => {
  const { main, bff } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  press(primary(form))
  await within(main).findByRole('heading', { level: 1, name: COPY })
  expect(
    bff.calls.filter((c) => c.method === 'POST').map((c) => [c.path, c.body]),
  ).toEqual([
    [MODEL_POST, { name: COPY, from: SOURCE }],
    [ADD_POST, { model: NEW, fromProfile: PROFILE, fromModel: SOURCE }],
  ])
})

test('85.8: the name is sent trimmed', async () => {
  const { main, bff } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  fireEvent.change(nameField(form), { target: { value: `  ${COPY}  ` } })
  press(primary(form))
  await within(main).findByRole('heading', { level: 1, name: COPY })
  expect(posts(bff, MODEL_POST)[0]?.body).toEqual({ name: COPY, from: SOURCE })
})

test('85.8: while the pair is sent the status says Duplicating and the row controls are aria-disabled', async () => {
  const pending = deferred()
  const { main } = await loaded(
    copyOptions({ modelProfileCreate: () => pending.promise }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  const status = await within(main).findByText(
    en('instance-profile-duplicating'),
  )
  expect(
    status.closest('[role="status"]'),
    'the word is a status line',
  ).not.toBeNull()
  const s = await modelsSection(main)
  expect(duplicateButton(main).getAttribute('aria-disabled')).toBe('true')
  expect(
    document
      .getElementById(`model-${SOURCE}-minus`)
      ?.getAttribute('aria-disabled'),
    'the minus is disabled too',
  ).toBe('true')
  expect(
    within(s)
      .getByRole('button', { name: en('instance-profile-models-add') })
      .getAttribute('aria-disabled'),
    'the add is disabled too',
  ).toBe('true')
  pending.resolve(
    reply(409, {
      key: 'model-profile-name-taken',
      args: [COPY],
      field: 'name',
    }),
  )
  await within(form).findByText(en('api-model-profile-name-taken', COPY))
})

test('85.8: a second press while the pair is sent sends nothing more', async () => {
  const pending = deferred()
  const { main, bff } = await loaded(
    copyOptions({ modelProfileCreate: () => pending.promise }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  press(primary(form))
  await quiet(bff)
  expect(posts(bff, MODEL_POST), 'one create only').toHaveLength(1)
  pending.resolve(
    reply(409, {
      key: 'model-profile-name-taken',
      args: [COPY],
      field: 'name',
    }),
  )
  await within(form).findByText(en('api-model-profile-name-taken', COPY))
})

test('85.8: a failed names read after the pair still opens the new entry', async () => {
  const made = { value: false }
  const { main } = await loaded(
    copyOptions({
      modelProfileCreate: () => {
        made.value = true
        return reply(201, { id: NEW })
      },
      profileNames: () => (made.value ? reply(500) : reply(200, NAMES)),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  await waitFor(() =>
    expect(window.location.hash).toBe(instanceProfileModelHref(PROFILE, NEW)),
  )
})

// ── 85.9: step 1 refused: nothing was made ──────────────────────────────

test.each([
  [
    '409 model-profile-name-taken',
    409,
    { key: 'model-profile-name-taken', args: [COPY], field: 'name' },
    en('api-model-profile-name-taken', COPY),
  ],
  [
    '422 invalid-model-profile-id',
    422,
    { key: 'invalid-model-profile-id', args: [COPY], field: 'name' },
    en('api-invalid-model-profile-id', COPY),
  ],
])(
  '85.9: a name the create refuses (%s) marks the field with its words and takes the focus',
  async (_title, status, body, words) => {
    const { main } = await loaded(
      copyOptions({ modelProfileCreate: () => reply(status, body) }),
    )
    const form = await openDuplicate(main)
    const field = nameField(form)
    press(primary(form))
    await within(form).findByText(words)
    expect(field.getAttribute('aria-invalid')).toBe('true')
    await waitFor(() => expect(document.activeElement).toBe(field))
    expect(field.value, 'the name is kept').toBe(COPY)
  },
)

test('85.9: a refused name sends no second request', async () => {
  const { main, bff } = await loaded(
    copyOptions({
      modelProfileCreate: () =>
        reply(409, {
          key: 'model-profile-name-taken',
          args: [COPY],
          field: 'name',
        }),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  await within(form).findByText(en('api-model-profile-name-taken', COPY))
  await quiet(bff)
  expect(posts(bff, ADD_POST), 'the add is not sent').toHaveLength(0)
})

test('85.9: a source deleted elsewhere (422 from) answers its words in the form alert', async () => {
  const { main, bff } = await loaded(
    copyOptions({
      modelProfileCreate: () =>
        reply(422, { key: 'no-model-profile-named', args: [], field: 'from' }),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  await within(form).findByText(en('api-no-model-profile-named'))
  await quiet(bff)
  expect(posts(bff, ADD_POST), 'the add is not sent').toHaveLength(0)
})

test('85.9: a lapsed session answers session-ended-retry with a sign-in button in the form', async () => {
  const { main } = await loaded(
    copyOptions({
      modelProfileCreate: () =>
        reply(401, { key: 'session-required', args: [] }),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  const alert = await within(form).findByText(en('session-ended-retry'))
  const signIn = within(form).getByRole('button', {
    name: en('session-sign-in'),
  })
  expect(before(alert, signIn), 'the sign-in follows the words').toBe(true)
})

test('85.9: a session that is not an administrator answers session-revoked', async () => {
  const { main } = await loaded(
    copyOptions({
      modelProfileCreate: () =>
        reply(403, { key: 'session-not-administrator', args: [] }),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  await within(form).findByText(en('session-revoked'))
})

test.each([
  ['504', 504, undefined],
  ['503', 503, undefined],
  ['201 with no id', 201, {}],
])(
  '85.9: an unanswered create (%s) says the copy may exist and points to the model profiles',
  async (_title, status, body) => {
    const { main } = await loaded(
      copyOptions({
        modelProfileCreate: () =>
          body === undefined
            ? reply(status, { key: 'client-timeout', args: [] })
            : reply(status, body),
      }),
    )
    const form = await openDuplicate(main)
    press(primary(form))
    const text = en(
      'instance-profile-duplicate-unknown',
      en('nav-model-profiles'),
    )
    await waitFor(() =>
      expect(sentence(within(form).getByRole('alert'))).toBe(text),
    )
    const link = within(form).getByRole('link', {
      name: en('nav-model-profiles'),
    })
    expect(link.getAttribute('href')).toBe('#/profiles/model')
  },
)

test('85.9: any other refusal of the create answers request-failed', async () => {
  const { main } = await loaded(
    copyOptions({ modelProfileCreate: () => reply(500) }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  await within(form).findByText(en('request-failed'))
})

// ── 85.10: step 2 refused: the copy exists, unlisted ────────────────────

test.each([
  [
    '404 no-instance-profile-named',
    404,
    { key: 'no-instance-profile-named', args: [] },
    en('api-no-instance-profile-named'),
  ],
  [
    '422 no-instance-profile-model',
    422,
    { key: 'no-instance-profile-model', args: [SOURCE_NAME], field: 'from' },
    en('api-no-instance-profile-model', SOURCE_NAME),
  ],
  [
    '422 no-model-profile-named',
    422,
    { key: 'no-model-profile-named', args: [], field: 'model' },
    en('instance-profile-duplicate-gone'),
  ],
  [
    '409 instance-profile-model-listed',
    409,
    { key: 'instance-profile-model-listed', args: [COPY] },
    en('api-instance-profile-model-listed', COPY),
  ],
])(
  '85.10: a refused add (%s) leaves the copy made and says so in the section alert, with a link to the copy',
  async (_title, status, body, reason) => {
    const { main } = await loaded(
      copyOptions({ instanceProfileModelAdd: () => reply(status, body) }),
    )
    const form = await openDuplicate(main)
    press(primary(form))
    const s = await modelsSection(main)
    const alert = await within(s).findByRole('alert')
    expect(sentence(alert)).toBe(
      en('instance-profile-duplicate-unlisted', COPY, reason),
    )
    const link = within(alert).getByRole('link', { name: COPY })
    expect(link.getAttribute('href')).toBe(modelProfileHref(NEW))
  },
)

test('85.10: the refused add rolls nothing back: no DELETE is sent and the form closes', async () => {
  const { main, bff } = await loaded(
    copyOptions({
      instanceProfileModelAdd: () =>
        reply(409, { key: 'instance-profile-model-listed', args: [COPY] }),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  const s = await modelsSection(main)
  await within(s).findByRole('alert')
  await quiet(bff)
  expect(
    bff.calls.filter((c) => c.method === 'DELETE'),
    'no rollback',
  ).toHaveLength(0)
  expect(posts(bff, MODEL_POST), 'the copy was made').toHaveLength(1)
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-duplicate-title', SOURCE_NAME),
    }),
  ).toBeNull()
})

test('85.10: the focus goes to the link to the copy in the section alert', async () => {
  const { main } = await loaded(
    copyOptions({
      instanceProfileModelAdd: () =>
        reply(409, { key: 'instance-profile-model-listed', args: [COPY] }),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  const s = await modelsSection(main)
  const link = within(await within(s).findByRole('alert')).getByRole('link', {
    name: COPY,
  })
  await waitFor(() => expect(document.activeElement).toBe(link))
})

test('85.10: a lapsed session on the add answers session-ended-retry in the alert, with the sign-in button', async () => {
  const { main } = await loaded(
    copyOptions({
      instanceProfileModelAdd: () =>
        reply(401, { key: 'session-required', args: [] }),
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  const s = await modelsSection(main)
  const alert = await within(s).findByRole('alert')
  expect(sentence(alert)).toBe(
    en('instance-profile-duplicate-unlisted', COPY, en('session-ended-retry')),
  )
  within(s).getByRole('button', { name: en('session-sign-in') })
})

test.each([
  ['504', 504],
  ['503', 503],
])(
  '85.10: an unanswered add (%s) says the add did not answer in time',
  async (_title, status) => {
    const { main } = await loaded(
      copyOptions({
        instanceProfileModelAdd: () =>
          reply(status, { key: 'client-timeout', args: [] }),
      }),
    )
    const form = await openDuplicate(main)
    press(primary(form))
    const s = await modelsSection(main)
    const alert = await within(s).findByRole('alert')
    expect(sentence(alert)).toBe(
      en(
        'instance-profile-duplicate-unlisted',
        COPY,
        en('instance-profile-duplicate-add-unknown'),
      ),
    )
  },
)

// ── 85.11: arrival ──────────────────────────────────────────────────────

test('85.11: the new entry shows the arrival line once, in a status region', async () => {
  const { main } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  press(primary(form))
  await within(main).findByRole('heading', { level: 1, name: COPY })
  const line = await within(main).findByText(arrivalText)
  expect(
    line.closest('[role="status"]'),
    'the line is announced',
  ).not.toBeNull()
})

test('85.11: a later arrival at the entry, after the list, shows no arrival line', async () => {
  const { main, bff } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  press(primary(form))
  await within(main).findByRole('heading', { level: 1, name: COPY })
  await within(main).findByText(arrivalText)
  // The positive control above is red until the line is built; this arrival
  // is the one the brief says shows no line (a Back, a reload, a link).
  navigate(instanceProfileHref(PROFILE))
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  navigate(instanceProfileModelHref(PROFILE, NEW))
  await within(main).findByRole('heading', { level: 1, name: COPY })
  await quiet(bff)
  expect(
    within(main).queryByText(arrivalText),
    'no arrival line on a later arrival',
  ).toBeNull()
})

// ── Review defects: the sequence, the refusals, the arrival, Escape ─────

const MODEL_LIST_HASH = '#/profiles/model'
const INSTANCE_READ = `/api/profiles/instance/${PROFILE}`

/** The GET calls to one path. */
function gets(bff: ReturnType<typeof fakeBff>, path: string) {
  return bff.calls.filter((c) => c.method === 'GET' && c.path === path)
}

/** Escape with the name field focused: the form closes, the focus goes home. */
test('85.7: Escape closes the form and returns the focus to the row Duplicate', async () => {
  const { main } = await loaded()
  const form = await openDuplicate(main)
  fireEvent.keyDown(nameField(form), { key: 'Escape' })
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-duplicate-title', SOURCE_NAME),
      }),
    ).toBeNull(),
  )
  await waitFor(() =>
    expect(document.activeElement).toBe(duplicateButton(main)),
  )
})

/** The copy's create held while the user goes to the model list; the create
 *  then answers 201 and the add goes out. Returns the fake bff. */
async function leaveWhilePending() {
  const pending = deferred()
  const { main, bff } = await loaded(
    copyOptions({ modelProfileCreate: () => pending.promise }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  await within(main).findByText(en('instance-profile-duplicating'))
  navigate(MODEL_LIST_HASH)
  await waitFor(() =>
    expect(
      screen.queryByRole('heading', { level: 1, name: PROFILE }),
    ).toBeNull(),
  )
  pending.resolve(reply(201, { id: NEW }))
  await waitFor(() => expect(posts(bff, ADD_POST)).toHaveLength(1))
  await quiet(bff)
  return bff
}

test('85.8: leaving the page while the pair is sent does not move the hash to the copy entry', async () => {
  await leaveWhilePending()
  expect(window.location.hash).toBe(MODEL_LIST_HASH)
})

test('85.11: a later plain arrival at the copy entry shows no arrival line for a copy the user left the page for', async () => {
  const bff = await leaveWhilePending()
  navigate(instanceProfileModelHref(PROFILE, NEW))
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(
      document.getElementById('instance-profile-entry-split'),
    ).not.toBeNull(),
  )
  await quiet(bff)
  expect(
    within(main).queryByText(arrivalText),
    'no line for the copy the user left the page for',
  ).toBeNull()
})

test('85.11: under StrictMode the copy entry shows its arrival line once', async () => {
  const bff = fixture(copyOptions())
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  const form = await openDuplicate(main)
  press(primary(form))
  await within(main).findByRole('heading', { level: 1, name: COPY })
  const line = await within(main).findByText(arrivalText)
  expect(
    line.closest('[role="status"]'),
    'the line is announced',
  ).not.toBeNull()
  expect(within(main).getAllByText(arrivalText), 'once').toHaveLength(1)
})

test('85.8: the names are read after the add succeeds and before the page moves to the copy', async () => {
  const { main, bff } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  // The snapshot of the requests at the moment the hash reaches the copy.
  const moved: { calls: string[] | null } = { calls: null }
  const onHash = () => {
    if (
      moved.calls === null &&
      window.location.hash === instanceProfileModelHref(PROFILE, NEW)
    ) {
      moved.calls = bff.calls.map((c) => `${c.method} ${c.path}`)
    }
  }
  window.addEventListener('hashchange', onHash)
  try {
    press(primary(form))
    await within(main).findByRole('heading', { level: 1, name: COPY })
  } finally {
    window.removeEventListener('hashchange', onHash)
  }
  expect(moved.calls, 'the hash moved to the copy').not.toBeNull()
  const sent = moved.calls ?? []
  const add = sent.lastIndexOf(`POST ${ADD_POST}`)
  expect(add, 'the add was sent').toBeGreaterThan(-1)
  expect(
    sent.slice(add + 1),
    'a names read after the add, before the move',
  ).toContain('GET /api/profiles/names')
})

test.each([
  ['401 session-required', 401, { key: 'session-required', args: [] }],
  [
    '403 session-not-administrator',
    403,
    { key: 'session-not-administrator', args: [] },
  ],
  ['503', 503, { key: 'client-timeout', args: [] }],
  ['504', 504, { key: 'client-timeout', args: [] }],
  ['201 with no id', 201, {}],
])(
  '85.9: after a create that leaves no copy made (%s) the add is not sent',
  async (_title, status, body) => {
    const { main, bff } = await loaded(
      copyOptions({ modelProfileCreate: () => reply(status, body) }),
    )
    const form = await openDuplicate(main)
    press(primary(form))
    await waitFor(() => expect(posts(bff, MODEL_POST)).toHaveLength(1))
    await quiet(bff)
    expect(posts(bff, ADD_POST), 'the add is not sent').toHaveLength(0)
  },
)

test('85.10: a 409 on the add re-reads the page', async () => {
  const { main, bff } = await loaded(
    copyOptions({
      instanceProfileModelAdd: () =>
        reply(409, { key: 'instance-profile-model-listed', args: [COPY] }),
    }),
  )
  const before = gets(bff, INSTANCE_READ).length
  const form = await openDuplicate(main)
  press(primary(form))
  const s = await modelsSection(main)
  await within(s).findByRole('alert')
  await quiet(bff)
  expect(
    gets(bff, INSTANCE_READ).length,
    'the page is read again',
  ).toBeGreaterThan(before)
})
