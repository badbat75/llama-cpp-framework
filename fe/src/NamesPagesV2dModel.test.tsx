// Brief 28, slice V2d, the model profile page (fe/briefs/28-names.md, section 3,
// 28 V2d.1 to V2d.8): the rename in place with the pencil after the h1, the
// refusals, what a rename leaves alone, the warning inside the form (V2d.7) and
// the outcome of a 200 with its running and unfit instances (V2d.8). The server
// and instance pages are NamesPagesV2d.test.tsx. Test names cite the criterion
// first, `28 V2d.n`. Every fixture id is 8 hex digits and no name equals its id,
// so an id on the page is caught.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  deferred,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { modelProfileHref } from './route.ts'

const MODEL_ID = 'e5f6a7b8'
const MODEL_NAME = 'Qwen chat'
const NEW_NAME = 'Qwen garden'
// The warning shows only for a valid change: letters, digits, '.', '-' and '_'.
const VALID_NAME = 'Qwen-garden'
const INSTANCE_ID = 'f0e1d2c3'
const INSTANCE_NAME = 'Night rig'
const OTHER_INSTANCE_ID = '1c2d3e4f'
const OTHER_INSTANCE_NAME = 'Loft box'
const HASH = modelProfileHref(MODEL_ID)
const PUT = `/api/profiles/model/${MODEL_ID}/name`

/** The instance list: the two instances the rename answers name (never their ids). */
const INSTANCES = [
  {
    id: INSTANCE_ID,
    label: INSTANCE_NAME,
    engine: 'llama.cpp',
    state: 'active',
    port: 9931,
    tags: [],
    instanceTags: [],
    boot: true,
    instanceProfile: null,
  },
  {
    id: OTHER_INSTANCE_ID,
    label: OTHER_INSTANCE_NAME,
    engine: 'llama.cpp',
    state: 'active',
    port: 9932,
    tags: [],
    instanceTags: [],
    boot: true,
    instanceProfile: null,
  },
]

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The production text of `key` in the strings file, `{N}` filled by position.
 *  A key the file lacks throws, so the red names it. */
function s(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key]
  if (text === undefined) throw new Error(`no string ${key} in en_US.json`)
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

type Names = {
  server: Record<string, string | null>
  instance: Record<string, string | null>
  model: Record<string, string | null>
}

function newNames(): Names {
  return { server: {}, instance: {}, model: { [MODEL_ID]: MODEL_NAME } }
}

/** The page's read of the model profile, named as `names` holds it. */
function doc(names: Names, revision = 'r1') {
  return reply(
    200,
    modelProfileDoc(
      {},
      { id: MODEL_ID, name: names.model[MODEL_ID], usedBy: [], revision },
    ),
  )
}

/** The app at the model page. The names store and the page's read follow
 *  `names`, and a rename writes it, as the manager does. */
function open(names = newNames(), options: BffOptions = {}) {
  startAt(HASH)
  const bff = fakeBff({
    instances: INSTANCES,
    profileNames: () => reply(200, structuredClone(names)),
    modelProfile: () => doc(names),
    profileRename: (k, body) => {
      names[k][MODEL_ID] = (body as { name: string }).name
      return reply(200, { running: [], notConverged: [] })
    },
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main'), names }
}

async function ready(main: HTMLElement, names: Names) {
  return within(main).findByRole('heading', {
    level: 1,
    name: names.model[MODEL_ID]!,
  })
}

function pencil(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: s('profile-name-edit') })
}

async function openForm(main: HTMLElement): Promise<HTMLInputElement> {
  fireEvent.click(pencil(main))
  return within(main).findByRole('textbox', {
    name: s('profile-name-label'),
  })
}

function typeIn(box: HTMLElement, text: string): void {
  fireEvent.change(box, { target: { value: text } })
}

const renames = (bff: ReturnType<typeof open>['bff']) => bff.to('PUT', PUT)

/** The elements the box describes (aria-describedby resolves to them). */
function describedBy(box: HTMLElement): Element[] {
  return (box.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .map((id) => document.getElementById(id))
    .filter((el): el is HTMLElement => el !== null)
}

function refused(
  status: number,
  key: string,
  args: string[] = [],
  field?: string,
) {
  return () => reply(status, { key, args, ...(field ? { field } : {}) })
}

// ── 28 V2d.1: the pencil ────────────────────────────────────────────────

test('28 V2d.1: the model pencil is a button named Edit name, after the h1, collapsed', async () => {
  const names = newNames()
  const { main } = open(names)
  const h1 = await ready(main, names)
  const edit = pencil(main)
  expect(
    h1.compareDocumentPosition(edit) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(edit.getAttribute('aria-expanded')).toBe('false')
})

test('28 V2d.1: the model pencil controls the form it opens', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  expect(box.closest('form')?.id).toBe(
    pencil(main).getAttribute('aria-controls'),
  )
  expect(pencil(main).getAttribute('aria-expanded')).toBe('true')
})

test('28 V2d.1: no model pencil while the name is null', async () => {
  const names = newNames()
  names.model[MODEL_ID] = null
  const { main } = open(names)
  await within(main).findByRole('heading', {
    level: 1,
    name: s('model-profile-heading'),
  })
  await within(main).findByText(s('names-failed'))
  expect(
    within(main).queryByRole('button', { name: s('profile-name-edit') }),
  ).toBeNull()
})

test('28 V2d.1: no model pencil when the page is not found', async () => {
  const names = newNames()
  const { main } = open(names, {
    modelProfile: () =>
      reply(404, { key: 'no-model-profile-named', args: [MODEL_ID] }),
  })
  await within(main).findByText(s('model-profile-gone'))
  expect(
    within(main).queryByRole('button', { name: s('profile-name-edit') }),
  ).toBeNull()
})

// ── 28 V2d.2: the form ──────────────────────────────────────────────────

test('28 V2d.2: opening the model form selects the name and focuses its box', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  expect(box.value).toBe(MODEL_NAME)
  expect(document.activeElement).toBe(box)
  expect(box.selectionStart).toBe(0)
  expect(box.selectionEnd).toBe(box.value.length)
})

test('28 V2d.2: Enter sends the typed model name', async () => {
  const names = newNames()
  const { bff, main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() => expect(renames(bff)).toHaveLength(1))
  expect(renames(bff)[0]!.body).toEqual({ name: NEW_NAME })
})

test('28 V2d.2: Escape closes the model form, sends nothing and returns the focus to the pencil', async () => {
  const names = newNames()
  const { bff, main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Escape' })
  await waitFor(() =>
    expect(
      within(main).queryByRole('textbox', { name: s('profile-name-label') }),
    ).toBeNull(),
  )
  expect(document.activeElement).toBe(pencil(main))
  expect(renames(bff)).toHaveLength(0)
})

test('28 V2d.2: while a model rename is sent, Save and Cancel are aria-disabled and Escape and the pencil do nothing', async () => {
  const names = newNames()
  const pending = deferred()
  const { bff, main } = open(names, { profileRename: () => pending.promise })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() => expect(renames(bff)).toHaveLength(1))
  const save = within(main).getByRole('button', {
    name: s('profile-name-save'),
  })
  const cancel = within(main).getByRole('button', {
    name: s('profile-name-cancel'),
  })
  expect(save.getAttribute('aria-disabled')).toBe('true')
  expect(cancel.getAttribute('aria-disabled')).toBe('true')
  fireEvent.keyDown(box, { key: 'Escape' })
  fireEvent.click(pencil(main))
  expect(
    within(main).getByRole('textbox', { name: s('profile-name-label') }),
  ).toBe(box)
  expect(renames(bff), 'nothing else is sent').toHaveLength(1)
  pending.resolve(reply(200, { running: [], notConverged: [] }))
})

// ── 28 V2d.3: the text ──────────────────────────────────────────────────

test('28 V2d.3: spaces and tabs at the ends of a model name are trimmed before it is sent', async () => {
  const names = newNames()
  const { bff, main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, `\t${NEW_NAME} `)
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() => expect(renames(bff)).toHaveLength(1))
  expect(renames(bff)[0]!.body).toEqual({ name: NEW_NAME })
})

test('28 V2d.3: an empty model name shows field-error-required under the box and sends nothing', async () => {
  const names = newNames()
  const { bff, main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, '  ')
  fireEvent.keyDown(box, { key: 'Enter' })
  const error = await within(main).findByText(s('field-error-required'))
  expect(describedBy(box)).toContain(error)
  expect(renames(bff)).toHaveLength(0)
})

test('28 V2d.3: an unchanged model name closes the form and sends nothing', async () => {
  const names = newNames()
  const { bff, main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, MODEL_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() =>
    expect(
      within(main).queryByRole('textbox', { name: s('profile-name-label') }),
    ).toBeNull(),
  )
  expect(renames(bff)).toHaveLength(0)
})

// ── 28 V2d.4: a saved name ──────────────────────────────────────────────

test('28 V2d.4: a 200 moves the model h1 and the page title to the new name', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByRole('heading', { level: 1, name: NEW_NAME })
  await waitFor(() => expect(document.title).toBe(s('page-title', NEW_NAME)))
})

test('28 V2d.4: the line after the title row says the model name is saved, in a status, and the focus is on the pencil', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  const line = await within(main).findByText(s('profile-name-saved', NEW_NAME))
  expect(line.closest('[role="status"]')).not.toBeNull()
  expect(document.activeElement).toBe(pencil(main))
})

// ── 28 V2d.5: the refusals ──────────────────────────────────────────────

for (const [what, answer, text] of [
  [
    '422 invalid-model-profile-id',
    refused(422, 'invalid-model-profile-id', ['a;b'], 'name'),
    () => s('api-invalid-model-profile-id', 'a;b'),
  ],
  [
    '409 model-profile-name-taken',
    refused(409, 'model-profile-name-taken', [NEW_NAME], 'name'),
    () => s('api-model-profile-name-taken', NEW_NAME),
  ],
] as const) {
  test(`28 V2d.5: a ${what} shows its text under the box, marks it aria-invalid, and keeps the form open with the focus in it`, async () => {
    const names = newNames()
    const { main } = open(names, { profileRename: answer })
    await ready(main, names)
    const box = await openForm(main)
    typeIn(box, NEW_NAME)
    fireEvent.keyDown(box, { key: 'Enter' })
    const shown = await within(main).findByText(text())
    expect(describedBy(box)).toContain(shown)
    expect(box.getAttribute('aria-invalid')).toBe('true')
    expect(document.activeElement).toBe(box)
  })
}

test('28 V2d.5: a 503 on the model rename goes to the alert, not under the box', async () => {
  const names = newNames()
  const { main } = open(names, {
    profileRename: refused(503, 'client-unavailable'),
  })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  const alert = await within(main).findByRole('alert')
  expect(alert.textContent).toContain(s('api-client-unavailable'))
  expect(box.getAttribute('aria-invalid')).toBeNull()
})

test('28 V2d.5: a 401 on the model rename goes to the alert with session-ended-retry and a Sign in after it', async () => {
  const names = newNames()
  const { main } = open(names, {
    profileRename: refused(401, 'session-required'),
  })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  const alert = await within(main).findByText(s('session-ended-retry'))
  const signIn = within(main).getByRole('button', {
    name: s('session-sign-in'),
  })
  expect(
    alert.compareDocumentPosition(signIn) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('28 V2d.5: a 504 on the model rename goes to the alert with write-timeout and reads the names again', async () => {
  const names = newNames()
  const { bff, main } = open(names, {
    profileRename: refused(504, 'client-timeout'),
  })
  await ready(main, names)
  const reads = bff.to('GET', '/api/profiles/names').length
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByText(s('write-timeout'))
  expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(reads)
})

test('28 V2d.5: a 404 on the model rename shows the model page gone state', async () => {
  const names = newNames()
  let gone = false
  const { main } = open(names, {
    profileRename: () => {
      gone = true
      return reply(404, { key: 'no-model-profile-named', args: [] })
    },
    modelProfile: () =>
      gone
        ? reply(404, { key: 'no-model-profile-named', args: [] })
        : doc(names),
  })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByText(s('model-profile-gone'))
})

// ── 28 V2d.6: what a rename leaves alone (the model page holds a revision) ─

test('28 V2d.6: a model rename keeps the unsaved edit and its dirty mark, and asks nothing to leave', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const field = within(main).getAllByRole('textbox')[0] as HTMLInputElement
  fireEvent.change(field, { target: { value: field.value + 'x' } })
  const edited = field.value
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByRole('heading', { level: 1, name: NEW_NAME })
  expect(field.value, 'the edit is kept').toBe(edited)
  expect(main.textContent ?? '', 'still dirty').toContain(s('save-unsaved'))
  expect(screen.queryByRole('dialog'), 'nothing asks to leave').toBeNull()
})

test('28 V2d.6: a model fresh read with the same values adopts its new revision, and the next save sends it', async () => {
  const names = newNames()
  let revision = 'r1'
  const { bff, main } = open(names, {
    modelProfile: () => doc(names, revision),
    profileRename: (k, body) => {
      names[k][MODEL_ID] = (body as { name: string }).name
      revision = 'r2'
      return reply(200, { running: [], notConverged: [] })
    },
  })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByRole('heading', { level: 1, name: NEW_NAME })
  const field = within(main).getAllByRole('textbox')[0] as HTMLInputElement
  fireEvent.change(field, { target: { value: '3' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  const saves = `/api/profiles/model/${MODEL_ID}`
  await waitFor(() => expect(bff.to('PUT', saves)).toHaveLength(1))
  expect((bff.to('PUT', saves)[0]!.body as { revision: string }).revision).toBe(
    'r2',
  )
})

// ── 28 V2d.7: the warning inside the form ───────────────────────────────

test('28 V2d.7: a valid change shows model-profile-name-warning with the old and the new name, in the box description', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, VALID_NAME)
  const warning = await within(main).findByText(
    s('model-profile-name-warning', MODEL_NAME, VALID_NAME),
  )
  expect(describedBy(box)).toContain(warning)
  expect(warning.closest('[aria-live]'), 'not a live region').toBeNull()
  expect(
    warning.closest('[role="status"],[role="alert"]'),
    'not a status or alert',
  ).toBeNull()
})

test('28 V2d.7: an empty box shows model-profile-name-warning-empty with the old name, in the box description', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, '')
  const warning = await within(main).findByText(
    s('model-profile-name-warning-empty', MODEL_NAME),
  )
  expect(describedBy(box)).toContain(warning)
})

test('28 V2d.7: a name the rules refuse shows no warning', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, 'Qwen garden')
  await within(main).findByRole('textbox', { name: s('profile-name-label') })
  expect(
    within(main).queryByText(
      s('model-profile-name-warning', MODEL_NAME, 'Qwen garden'),
    ),
  ).toBeNull()
})

test('28 V2d.7: the warning shows when no instance profile lists the model', async () => {
  const names = newNames()
  const { main } = open(names, { instances: [] })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, VALID_NAME)
  await within(main).findByText(
    s('model-profile-name-warning', MODEL_NAME, VALID_NAME),
  )
})

// ── 28 V2d.8: the outcome of a 200 ──────────────────────────────────────

test('28 V2d.8: a model rename answering no running instance says profile-name-saved, with no restart offer', async () => {
  const names = newNames()
  const { main } = open(names)
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByText(s('profile-name-saved', NEW_NAME))
  expect(
    within(main).queryByRole('button', {
      name: s('restart-offer-button', INSTANCE_NAME),
    }),
  ).toBeNull()
})

test('28 V2d.8: a model rename answering running instances says the restart line with their names, and offers each restart', async () => {
  const names = newNames()
  const { main } = open(names, {
    profileRename: () =>
      reply(200, { running: [INSTANCE_ID], notConverged: [] }),
  })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByText(
    s('model-profile-name-saved-restart', NEW_NAME, INSTANCE_NAME),
  )
  await within(main).findByRole('button', {
    name: s('restart-offer-button', INSTANCE_NAME),
  })
  expect(main.textContent ?? '', 'no instance id is shown').not.toContain(
    INSTANCE_ID,
  )
})

test('28 V2d.8: a model rename with unfit rows says which instances could not take the new name, by name', async () => {
  const names = newNames()
  const { main } = open(names, {
    profileRename: () =>
      reply(200, {
        running: [],
        notConverged: [
          { instance: OTHER_INSTANCE_ID, key: 'device', args: [] },
          { instance: INSTANCE_ID, key: 'device', args: [] },
        ],
      }),
  })
  await ready(main, names)
  const box = await openForm(main)
  typeIn(box, NEW_NAME)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByText(
    s(
      'model-profile-name-saved-unfit',
      `${OTHER_INSTANCE_NAME}, ${INSTANCE_NAME}`,
    ),
  )
  expect(main.textContent ?? '', 'no instance id is shown').not.toContain(
    OTHER_INSTANCE_ID,
  )
})

// ── N1: a rename accepted, its re-read not (28 V2d, the model page) ─────

const UNREAD = (): Response =>
  reply(503, { key: 'client-unavailable', args: [] })
const MALFORMED = (): Response => reply(200, { nope: true })
const GONE = (): Response =>
  reply(404, { key: 'no-model-profile-named', args: [] })

/** The page's first read answers its document, every later read (a rename's
 *  re-read) answers `after`. */
function readOnceThen(names: Names, after: () => Response): BffOptions {
  let reads = 0
  return {
    modelProfile: () => {
      reads += 1
      return reads === 1 ? doc(names) : after()
    },
  }
}

async function renameTo(main: HTMLElement, text: string) {
  const box = await openForm(main)
  typeIn(box, text)
  fireEvent.keyDown(box, { key: 'Enter' })
}

for (const [what, after] of [
  ['503', UNREAD],
  ['a malformed body', MALFORMED],
] as const) {
  test(`N1 28 V2d: a model rename accepted whose re-read answers ${what} keeps the h1 and the title on the sent name`, async () => {
    const names = newNames()
    const { main } = open(names, readOnceThen(names, after))
    await ready(main, names)
    await renameTo(main, NEW_NAME)
    await within(main).findByRole('heading', { level: 1, name: NEW_NAME })
    await waitFor(() => expect(document.title).toBe(s('page-title', NEW_NAME)))
  })
}

test('N1 28 V2d: a model rename accepted whose re-read answers 503 says Name saved', async () => {
  const names = newNames()
  const { main } = open(names, readOnceThen(names, UNREAD))
  await ready(main, names)
  await renameTo(main, NEW_NAME)
  await within(main).findByText(s('profile-name-saved', NEW_NAME))
})

test('N1 28 V2d: a model rename accepted whose re-read answers 503 keeps the unsaved edit and its dirty mark', async () => {
  const names = newNames()
  const { main } = open(names, readOnceThen(names, UNREAD))
  await ready(main, names)
  const field = within(main).getAllByRole('textbox')[0] as HTMLInputElement
  fireEvent.change(field, { target: { value: field.value + 'x' } })
  const edited = field.value
  await renameTo(main, NEW_NAME)
  await within(main).findByText(s('profile-name-saved', NEW_NAME))
  expect(field.isConnected, 'the page keeps its form').toBe(true)
  expect(field.value, 'the edit is kept').toBe(edited)
  expect(main.textContent ?? '', 'still dirty').toContain(s('save-unsaved'))
})

// ── N2: a fresh read adopts its revision (28 V2d.6, the display-name key) ─

/** The document with its values in the reverse key order: the same values. */
function reordered(doc: { values: Record<string, string> }) {
  return {
    ...doc,
    values: Object.fromEntries(Object.entries(doc.values).reverse()),
  }
}

test('N2 28 V2d: a model rename that changes only display-name adopts the fresh revision, and the next save sends it', async () => {
  const names = newNames()
  let revision = 'r1'
  let shown = MODEL_NAME
  const { bff, main } = open(names, {
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'display-name': shown },
          { id: MODEL_ID, name: names.model[MODEL_ID], usedBy: [], revision },
        ),
      ),
    profileRename: (k, body) => {
      names[k][MODEL_ID] = (body as { name: string }).name
      shown = (body as { name: string }).name
      revision = 'r2'
      return reply(200, { running: [], notConverged: [] })
    },
  })
  await ready(main, names)
  await renameTo(main, NEW_NAME)
  await within(main).findByRole('heading', { level: 1, name: NEW_NAME })
  const field = within(main).getAllByRole('textbox')[0] as HTMLInputElement
  fireEvent.change(field, { target: { value: '3' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  const saves = `/api/profiles/model/${MODEL_ID}`
  await waitFor(() => expect(bff.to('PUT', saves)).toHaveLength(1))
  expect((bff.to('PUT', saves)[0]!.body as { revision: string }).revision).toBe(
    'r2',
  )
})

test('N2 28 V2d: a model fresh read whose values are in another key order counts as equal, so its revision is adopted', async () => {
  const names = newNames()
  let revision = 'r1'
  let moved = false
  const { bff, main } = open(names, {
    modelProfile: () => {
      const body = modelProfileDoc(
        {},
        { id: MODEL_ID, name: names.model[MODEL_ID], usedBy: [], revision },
      )
      return reply(200, moved ? reordered(body) : body)
    },
    profileRename: (k, body) => {
      names[k][MODEL_ID] = (body as { name: string }).name
      moved = true
      revision = 'r2'
      return reply(200, { running: [], notConverged: [] })
    },
  })
  await ready(main, names)
  await renameTo(main, NEW_NAME)
  await within(main).findByRole('heading', { level: 1, name: NEW_NAME })
  const field = within(main).getAllByRole('textbox')[0] as HTMLInputElement
  fireEvent.change(field, { target: { value: '3' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  const saves = `/api/profiles/model/${MODEL_ID}`
  await waitFor(() => expect(bff.to('PUT', saves)).toHaveLength(1))
  expect((bff.to('PUT', saves)[0]!.body as { revision: string }).revision).toBe(
    'r2',
  )
})

test('N2 28 V2d: save, rename, save of a model profile sends the revision each read gave, and no save answers 409', async () => {
  const names = newNames()
  let revision = 'r1'
  // The file's values: a save writes the keys it sends (the changed ones),
  // and the re-read returns what the saves wrote.
  let saved: Record<string, string> = { ...modelProfileDoc().values }
  const { bff, main } = open(names, {
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc(
          {},
          { id: MODEL_ID, name: names.model[MODEL_ID], usedBy: [], revision },
        ),
        values: saved,
      }),
    modelProfileSave: (body) => {
      const sent = body as {
        revision: string
        values: Record<string, string>
      }
      if (sent.revision !== revision)
        return reply(409, { key: 'stale-revision', args: [] })
      revision = 'r2'
      saved = { ...saved, ...sent.values }
      return reply(200, { revision, running: [] })
    },
    profileRename: (k, body) => {
      names[k][MODEL_ID] = (body as { name: string }).name
      revision = 'r3'
      return reply(200, { running: [], notConverged: [] })
    },
  })
  await ready(main, names)
  const saves = `/api/profiles/model/${MODEL_ID}`
  let field = within(main).getAllByRole('textbox')[0] as HTMLInputElement
  fireEvent.change(field, { target: { value: '3' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  await waitFor(() => expect(bff.to('PUT', saves)).toHaveLength(1))
  await renameTo(main, NEW_NAME)
  await within(main).findByRole('heading', { level: 1, name: NEW_NAME })
  field = within(main).getAllByRole('textbox')[0] as HTMLInputElement
  fireEvent.change(field, { target: { value: '4' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  await waitFor(() => expect(bff.to('PUT', saves)).toHaveLength(2))
  expect((bff.to('PUT', saves)[1]!.body as { revision: string }).revision).toBe(
    'r3',
  )
  expect(within(main).queryByRole('alert'), 'no 409 shown').toBeNull()
})

// ── N3: a 404 is the gone state, with the focus on the h1 (28 V2d) ──────

test('N3 28 V2d: a 404 on the model rename shows the gone state, with the focus on the h1', async () => {
  const names = newNames()
  const state = { gone: false }
  const { main } = open(names, {
    modelProfile: () => (state.gone ? GONE() : doc(names)),
    profileRename: () => {
      state.gone = true
      return reply(404, { key: 'no-model-profile-named', args: [] })
    },
  })
  await ready(main, names)
  await renameTo(main, NEW_NAME)
  await within(main).findByText(s('model-profile-gone'))
  const h1 = await within(main).findByRole('heading', { level: 1 })
  await waitFor(() => expect(document.activeElement).toBe(h1))
})

test('N3 28 V2d: a 404 on the model re-read after a rename shows the gone state, with the focus on the h1', async () => {
  const names = newNames()
  const state = { gone: false }
  const { main } = open(names, {
    modelProfile: () => (state.gone ? GONE() : doc(names)),
    profileRename: (k, body) => {
      names[k][MODEL_ID] = (body as { name: string }).name
      state.gone = true
      return reply(200, { running: [], notConverged: [] })
    },
  })
  await ready(main, names)
  await renameTo(main, NEW_NAME)
  await within(main).findByText(s('model-profile-gone'))
  const h1 = await within(main).findByRole('heading', { level: 1 })
  await waitFor(() => expect(document.activeElement).toBe(h1))
})

// ── S2: a timed-out rename shows no restart offer of the one before ──────

test('S2 28 V2d: after a 504 on a second model rename, the restart offer of the first rename does not show', async () => {
  const names = newNames()
  let renames = 0
  const { main } = open(names, {
    profileRename: (k, body) => {
      renames += 1
      if (renames > 1) return reply(504, { key: 'client-timeout', args: [] })
      names[k][MODEL_ID] = (body as { name: string }).name
      return reply(200, { running: [INSTANCE_ID], notConverged: [] })
    },
  })
  await ready(main, names)
  await renameTo(main, NEW_NAME)
  await within(main).findByRole('button', {
    name: s('restart-offer-button', INSTANCE_NAME),
  })
  await renameTo(main, 'Qwen third')
  await within(main).findByText(s('write-timeout'))
  expect(
    within(main).queryByRole('button', {
      name: s('restart-offer-button', INSTANCE_NAME),
    }),
    'the first rename offered this restart',
  ).toBeNull()
})

// ── U: the unfit line stands between the status and the Restart button ───

test('U 28 V2d: the unfit line of a model rename stands between its status line and the Restart button', async () => {
  const names = newNames()
  const { main } = open(names, {
    profileRename: (k, body) => {
      names[k][MODEL_ID] = (body as { name: string }).name
      return reply(200, {
        running: [INSTANCE_ID],
        notConverged: [
          { instance: OTHER_INSTANCE_ID, key: 'device', args: [] },
        ],
      })
    },
  })
  await ready(main, names)
  await renameTo(main, NEW_NAME)
  const status = await within(main).findByText(
    s('model-profile-name-saved-restart', NEW_NAME, INSTANCE_NAME),
  )
  const unfit = await within(main).findByText(
    s('model-profile-name-saved-unfit', OTHER_INSTANCE_NAME),
  )
  const restart = await within(main).findByRole('button', {
    name: s('restart-offer-button', INSTANCE_NAME),
  })
  const following = Node.DOCUMENT_POSITION_FOLLOWING
  expect(
    status.compareDocumentPosition(unfit) & following,
    'after the status',
  ).toBeTruthy()
  expect(
    unfit.compareDocumentPosition(restart) & following,
    'before the Restart button',
  ).toBeTruthy()
})
