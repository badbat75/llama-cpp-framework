// Brief 121 (fe/briefs/121-one-model-profile.md) NB8c, criteria MP121.12 to
// MP121.17 (web UI half): the Engines row and Add to Strata, the prepare without
// a name, Remove from <engine> with its confirm, what the instance profile entry
// reads of the model profile, and the retired per-engine routes. The user's rule
// of 2026-12-22: a profile with only a Strata form (a `.strata` file) offers no
// way to add llama.cpp. Geometry is the UX check's (fe/ux/check.js). The copy
// offer of the done row (MP121.16) is in PrepareCopy99b.test.tsx.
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
import { resetDrawnDone, type Job } from './DownloadPanel.tsx'
import { Icon } from './Icon.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  DOCUMENT_ID,
  ENGINES_TWO,
  accName,
  before,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  llamaForm,
  profileDocument,
  quiet,
  reply,
  serverDoc,
  startAt,
  strataForm,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import { build, scanBody } from './test/prepare99.tsx'

const ID = DOCUMENT_ID
const NAME = 'Swift-Qwen4'
const HASH = `#/profiles/model/${ID}`
const DOC_PATH = `/api/profiles/model/${ID}/document`
const PREPARE = '/api/strata/prepare'
const formPath = (engine: string) => `/api/profiles/model/${ID}/forms/${engine}`
const NAMES = {
  server: { edge: 'Edge' },
  instance: { 'ip-a': 'Chat', 'ip-b': 'Code' },
  model: { [ID]: NAME },
}
const LLAMA = 'llama.cpp'
const STRATA = 'Strata'
/** The card that only a Strata form draws. */
const FILES = en('strata-model-files')

type Doc = ReturnType<typeof profileDocument>
type Bff = ReturnType<typeof fakeBff>

const BOTH = () => profileDocument()
const LLAMA_ONLY = () =>
  profileDocument({ forms: { 'llama.cpp': llamaForm(), strata: null } })
const STRATA_ONLY = () =>
  profileDocument({ forms: { 'llama.cpp': null, strata: strataForm() } })

/** One Shadow of the model on `engine`, in instance profile `profile`. */
function shadow(engine: string, profile: string, n: number) {
  return {
    profile,
    profileName: profile === 'ip-a' ? 'Chat' : 'Code',
    id: `s${n}`,
    name: `${NAME}-${n}`,
    enabled: n !== 2,
    engine,
  }
}

/** GET answers in order, the last repeated. */
function docs(...answers: Doc[]) {
  return (_id: string, n: number) =>
    reply(200, answers[Math.min(n, answers.length) - 1])
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  resetDrawnDone()
  startAt(HASH)
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
  vi.restoreAllMocks()
})

// ── Helpers ─────────────────────────────────────────────────────────────

async function open(
  doc: Doc = BOTH(),
  options: BffOptions = {},
): Promise<{ bff: Bff; main: HTMLElement }> {
  const bff = fakeBff({
    engines: ENGINES_TWO,
    profileNames: NAMES,
    modelDocument: docs(doc),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 }, { timeout: 1500 })
  await within(main).findByRole(
    'heading',
    { name: en('model-profile-tags') },
    { timeout: 1500 },
  )
  await quiet(bff)
  return { bff, main }
}

/** The Engines row's list of chips, null when the page draws no row. */
function chips(main: HTMLElement): HTMLElement | null {
  return within(main).queryByRole('list', {
    name: en('model-profile-engines'),
  })
}

function chipTexts(main: HTMLElement): string[] {
  const list = chips(main)
  if (list === null) throw new Error('no Engines list')
  return within(list)
    .getAllByRole('listitem')
    .map((li) => (li.textContent ?? '').trim())
}

function addButton(main: HTMLElement): HTMLElement | null {
  return within(main).queryByRole('button', { name: en('prepare-open-add') })
}

function removeName(engine: string): string {
  return en('model-profile-remove-form', engine)
}

function removeButton(main: HTMLElement, engine: string): HTMLElement {
  return within(main).getByRole('button', { name: removeName(engine) })
}

function question(engine: string): string {
  // llama.cpp cannot be added back from the page, so its question says it.
  const key =
    engine === LLAMA
      ? 'model-profile-remove-form-question-llama'
      : 'model-profile-remove-form-question'
  return en(key, NAME, engine)
}

function confirmGroup(main: HTMLElement, engine: string): HTMLElement | null {
  return within(main).queryByRole('group', { name: question(engine) })
}

function openConfirm(main: HTMLElement, engine: string): HTMLElement {
  const opener = removeButton(main, engine)
  opener.focus()
  fireEvent.click(opener)
  const group = confirmGroup(main, engine)
  if (group === null) throw new Error('the confirm did not open')
  return group
}

function verbOf(group: HTMLElement): HTMLElement {
  return within(group).getByRole('button', {
    name: en('model-profile-remove-form-verb'),
  })
}

function cancelOf(group: HTMLElement): HTMLElement {
  return within(group).getByRole('button', { name: en('confirm-cancel') })
}

const deletes = (bff: Bff) => bff.calls.filter((c) => c.method === 'DELETE')

const reads = (bff: Bff) =>
  bff.documents.filter((c) => c.method === 'GET').length

/** The reason a control is described by. */
function describedBy(el: HTMLElement): string {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

/** The drawn shapes of an icon, for a comparison. */
function shapesOf(name: 'plus' | 'minus'): string {
  const { container, unmount } = render(<Icon name={name} />)
  const shapes = container.querySelector('svg')!.innerHTML
  unmount()
  return shapes
}

function classes(el: HTMLElement): string[] {
  return el.className.split(/\s+/)
}

/** A role=status element of the page whose whole text is `text`. */
function statusSays(main: HTMLElement, text: string): boolean {
  return within(main)
    .queryAllByRole('status')
    .some((s) => (s.textContent ?? '').trim() === text)
}

// ── MP121.12: the Engines row and Add to Strata ─────────────────────────

test('121 MP121.12: a llama.cpp-only profile on a two-engine node draws the Engines row, one llama.cpp chip, right under the h1', async () => {
  const { main } = await open(LLAMA_ONLY())
  expect(chipTexts(main)).toEqual([LLAMA])
  const h1 = within(main).getByRole('heading', { level: 1 })
  const list = chips(main)!
  expect(before(h1, list), 'after the h1').toBe(true)
  expect(
    before(
      list,
      within(main).getByRole('heading', {
        name: en('model-profiles-column-used-by'),
      }),
    ),
    'before Used by',
  ).toBe(true)
  expect(
    within(main).getByText(en('model-profile-engines')),
    'the label is visible',
  ).toBeTruthy()
  expect(
    within(list).queryAllByRole('button'),
    'the chips are fixed, no Tab stop',
  ).toEqual([])
})

test('121 MP121.12: Add to Strata follows the chips, a secondary button with the plus icon, collapsed', async () => {
  const { main } = await open(LLAMA_ONLY())
  const add = addButton(main)!
  expect(add, 'Add to Strata').not.toBeNull()
  expect(before(chips(main)!, add)).toBe(true)
  expect(classes(add)).toContain('secondary')
  expect(add.querySelector('svg')?.innerHTML).toBe(shapesOf('plus'))
  expect(add.getAttribute('aria-expanded')).toBe('false')
  fireEvent.click(add)
  expect(add.getAttribute('aria-expanded')).toBe('true')
  expect(
    document.getElementById(add.getAttribute('aria-controls') ?? ''),
    'it controls an element',
  ).not.toBeNull()
})

test('121 MP121.12: a profile on both engines draws both chips, llama.cpp first, and no Add to Strata', async () => {
  const { main } = await open(BOTH())
  expect(chipTexts(main)).toEqual([LLAMA, STRATA])
  expect(addButton(main)).toBeNull()
})

test("121 MP121.12 (user's rule): a Strata-only profile draws its one chip and offers no way to add llama.cpp", async () => {
  const { main } = await open(STRATA_ONLY())
  expect(chipTexts(main)).toEqual([STRATA])
  expect(addButton(main), 'no Add to Strata').toBeNull()
  expect(
    within(main).queryAllByRole('button', {
      name: /(add|prepare|convert).*llama/i,
    }),
    'no button that would add llama.cpp',
  ).toEqual([])
})

test('121 MP121.12: an engine that is not installed reads as such in its chip', async () => {
  const { main } = await open(
    profileDocument({
      forms: {
        'llama.cpp': llamaForm(),
        strata: strataForm({}, { available: false }),
      },
    }),
  )
  expect(chipTexts(main)).toEqual([
    LLAMA,
    en('model-profiles-engine-not-available', STRATA),
  ])
})

test('121 MP121.12 (guard, green today): a llama.cpp-only profile on a one-engine node draws no Engines row at all', async () => {
  const { main } = await open(LLAMA_ONLY(), { engines: undefined })
  expect(chips(main)).toBeNull()
  expect(within(main).queryByText(en('model-profile-engines'))).toBeNull()
  expect(addButton(main)).toBeNull()
})

// ── MP121.13: the prepare card and what follows ─────────────────────────

/** The page with the prepare card open and its scan answered. */
async function card(options: BffOptions = {}, doc: Doc = LLAMA_ONLY()) {
  const page = await open(doc, {
    strataScan: () => scanBody([build()]),
    ...options,
  })
  fireEvent.click(addButton(page.main)!)
  await within(page.main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  return page
}

const start = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('prepare-start') })

test('121 MP121.13: the card opened by Add to Strata has no name field and no hint of one', async () => {
  const { main } = await card()
  expect(
    within(main).getByRole('heading', {
      level: 3,
      name: en('prepare-title', NAME),
    }),
    'the card (positive control)',
  ).toBeTruthy()
  expect(
    within(main).queryByRole('textbox', {
      name: 'Name of the Strata model profile',
    }),
  ).toBeNull()
  expect(main.textContent).not.toContain("Strata's own list")
})

test('121 MP121.13: the card says the profile will be served by Strata too, under the same name', async () => {
  const { main } = await card()
  expect(within(main).getByText(en('prepare-adds-form', NAME))).toBeTruthy()
})

test('121 MP121.13 and MP121.17: the start sends the profile, the build and the two switches, and no name', async () => {
  const { bff, main } = await card()
  fireEvent.click(start(main))
  await waitFor(() => expect(bff.to('POST', PREPARE)).toHaveLength(1))
  expect(bff.to('POST', PREPARE)[0]!.body).toEqual({
    profile: ID,
    build: 0,
    mtp: true,
    vision: false,
  })
})

test('121 MP121.13 (failure): a start refused because the profile is on Strata already says so in the card', async () => {
  const { main } = await card({
    strataPrepare: () =>
      reply(409, { key: 'strata-form-exists', args: [NAME] }),
  })
  fireEvent.click(start(main))
  const text = en('api-strata-form-exists', NAME)
  await waitFor(() =>
    expect(
      within(main)
        .queryAllByRole('alert')
        .map((a) => a.textContent),
    ).toContain(text),
  )
})

test('121 MP121.13: a done job reads the document again, the Strata part appears and the Add button goes, focus kept in the panel', async () => {
  let jobs: Job[] = []
  const running = {
    job: 'pr00000001',
    state: 'running',
    name: NAME,
    repo: '',
    done: 1,
    total: 2,
    profile: null,
    error: null,
    engine: 'strata',
    phase: null,
    shadow: null,
    source: ID,
  } as Job
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await card({
    modelDocument: docs(LLAMA_ONLY(), BOTH()),
    downloads: () => reply(200, { jobs }),
    strataPrepare: () => {
      jobs = [running]
      return reply(202, { job: running.job })
    },
  })
  expect(
    within(main).queryByRole('heading', { name: FILES }),
    'no Strata part yet',
  ).toBeNull()
  fireEvent.click(start(main))
  const panelTitle = await within(main).findByRole('heading', {
    level: 2,
    name: en('prepare-panel-title'),
  })
  await waitFor(() => expect(document.activeElement).toBe(panelTitle))
  const before_ = reads(bff)
  jobs = [{ ...running, state: 'done', profile: ID } as Job]
  await act(async () => {
    await vi.advanceTimersByTimeAsync(2500)
  })
  await within(main).findByRole('heading', { name: FILES })
  expect(reads(bff), 'the document read again').toBeGreaterThan(before_)
  expect(addButton(main), 'the button goes').toBeNull()
  expect(chipTexts(main)).toEqual([LLAMA, STRATA])
  expect(document.activeElement, 'focus stays in the panel').toBe(panelTitle)
})

// ── MP121.14: Remove from <engine> ──────────────────────────────────────

test('121 MP121.14: each engine part of a two-form profile holds its Remove button in the h2 row, secondary, with the minus icon', async () => {
  const { main } = await open(BOTH())
  for (const engine of [LLAMA, STRATA]) {
    const region = within(main).getByRole('region', { name: engine })
    const button = within(region).getByRole('button', {
      name: removeName(engine),
    })
    const heading = within(region).getByRole('heading', {
      level: 2,
      name: engine,
    })
    const row = heading.parentElement!
    expect(row.contains(button), `${engine}: in the heading's row`).toBe(true)
    expect(
      row.querySelector('section.card'),
      `${engine}: a row of its own, not the part`,
    ).toBeNull()
    expect(before(heading, button), `${engine}: after the heading`).toBe(true)
    expect(accName(button)).toBe(removeName(engine))
    expect(classes(button)).toContain('secondary')
    expect(button.querySelector('svg')?.innerHTML).toBe(shapesOf('minus'))
    expect(button.getAttribute('aria-disabled')).not.toBe('true')
  }
})

test.each<[string, () => Doc]>([
  ['llama.cpp', LLAMA_ONLY],
  ['Strata', STRATA_ONLY],
])(
  '121 MP121.14 (guard, green today): a profile with only a %s form draws no Remove button',
  async (_engine, doc) => {
    const { main } = await open(doc())
    expect(
      within(main).queryAllByRole('button', { name: /^Remove from / }),
    ).toEqual([])
  },
)

test.each<[string, string, string]>([
  ['strata', STRATA, LLAMA],
  ['llama.cpp', LLAMA, STRATA],
])(
  '121 MP121.14: configurations on %s disable only that Remove, its reason naming their instance profiles',
  async (engine, shown, other) => {
    const { main } = await open(
      profileDocument({
        shadows: [
          shadow(engine, 'ip-a', 1),
          shadow(engine, 'ip-b', 2),
          shadow(engine, 'ip-a', 3),
        ],
      }),
    )
    const button = removeButton(main, shown)
    expect(button.getAttribute('aria-disabled')).toBe('true')
    const reason = en('model-profile-remove-form-in-use', 'Chat, Code')
    expect(describedBy(button)).toContain(reason)
    fireEvent.focus(button)
    await waitFor(() =>
      expect(
        button.closest('.hint-box')?.querySelector('.hint-tip')?.textContent,
      ).toBe(reason),
    )
    expect(
      removeButton(main, other).getAttribute('aria-disabled'),
      'the other engine can still be removed',
    ).not.toBe('true')
  },
)

test('121 MP121.14: a click on a Remove that configurations block opens no confirm and sends nothing', async () => {
  const { bff, main } = await open(
    profileDocument({ shadows: [shadow('strata', 'ip-a', 1)] }),
  )
  fireEvent.click(removeButton(main, STRATA))
  expect(confirmGroup(main, STRATA)).toBeNull()
  await quiet(bff)
  expect(deletes(bff)).toEqual([])
})

/** Edits the Temperature row, so the page holds unsaved edits. */
function dirty(main: HTMLElement) {
  const row = within(main).getByRole('group', { name: 'Temperature' })
  fireEvent.change(within(row).getByRole('textbox', { name: 'Temperature' }), {
    target: { value: '0.7' },
  })
}

test('121 MP121.14: with unsaved edits both Remove buttons are disabled with that reason, and a click sends nothing', async () => {
  const { bff, main } = await open(BOTH())
  dirty(main)
  for (const engine of [LLAMA, STRATA]) {
    const button = removeButton(main, engine)
    expect(button.getAttribute('aria-disabled'), engine).toBe('true')
    expect(describedBy(button), engine).toContain(
      en('model-profile-remove-form-unsaved'),
    )
    fireEvent.click(button)
    expect(confirmGroup(main, engine), engine).toBeNull()
  }
  await quiet(bff)
  expect(deletes(bff)).toEqual([])
})

test('121 MP121.14: Discard gives the Remove buttons back', async () => {
  const { main } = await open(BOTH())
  dirty(main)
  expect(removeButton(main, STRATA).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  await waitFor(() =>
    expect(removeButton(main, STRATA).getAttribute('aria-disabled')).not.toBe(
      'true',
    ),
  )
})

// ── MP121.15: the confirm and the DELETE ────────────────────────────────

test.each<[string, string]>([
  [LLAMA, 'model-profile-remove-form-question-llama'],
  [STRATA, 'model-profile-remove-form-question'],
])(
  '121 NB8c browser review: the confirm of Remove from %s asks %s',
  async (engine, key) => {
    const { main } = await open(BOTH())
    fireEvent.click(removeButton(main, engine))
    expect(
      within(main).queryByRole('group', { name: en(key, NAME, engine) }),
    ).not.toBeNull()
  },
)

test('121 MP121.15: pressing Remove opens the confirm under the heading row, focus on Cancel, nothing sent', async () => {
  const { bff, main } = await open(BOTH())
  const group = openConfirm(main, STRATA)
  const region = within(main).getByRole('region', { name: STRATA })
  expect(region.contains(group), 'in the Strata part').toBe(true)
  expect(
    before(group, within(region).getByRole('heading', { name: FILES })),
    'above the first card',
  ).toBe(true)
  const verb = verbOf(group)
  expect(classes(verb)).toEqual(expect.arrayContaining(['primary', 'danger']))
  await waitFor(() => expect(document.activeElement).toBe(cancelOf(group)))
  await quiet(bff)
  expect(deletes(bff)).toEqual([])
})

test.each<[string, (group: HTMLElement) => void]>([
  ['Escape', (g) => fireEvent.keyDown(cancelOf(g), { key: 'Escape' })],
  ['Cancel', (g) => fireEvent.click(cancelOf(g))],
])(
  '121 MP121.15: %s closes the confirm, returns the focus to the opener and sends nothing',
  async (_label, leave) => {
    const { bff, main } = await open(BOTH())
    leave(openConfirm(main, STRATA))
    await waitFor(() => expect(confirmGroup(main, STRATA)).toBeNull())
    expect(document.activeElement).toBe(removeButton(main, STRATA))
    await quiet(bff)
    expect(deletes(bff)).toEqual([])
  },
)

test.each<[string, string]>([
  ['strata', STRATA],
  ['llama.cpp', LLAMA],
])(
  '121 MP121.15: the verb sends one DELETE of the %s form and nothing else',
  async (engine, shown) => {
    const { bff, main } = await open(BOTH())
    fireEvent.click(verbOf(openConfirm(main, shown)))
    await waitFor(() => expect(deletes(bff)).toHaveLength(1))
    expect(deletes(bff)[0]).toMatchObject({
      path: formPath(engine),
      body: undefined,
    })
  },
)

test('121 MP121.15: while the DELETE runs a second press sends nothing and Escape does not close', async () => {
  const held = deferred()
  const { bff, main } = await open(BOTH(), {
    modelFormDelete: () => held.promise,
  })
  const group = openConfirm(main, STRATA)
  const verb = verbOf(group)
  fireEvent.click(verb)
  await waitFor(() => expect(deletes(bff)).toHaveLength(1))
  fireEvent.click(verb)
  fireEvent.keyDown(verb, { key: 'Escape' })
  expect(verb.getAttribute('aria-disabled')).toBe('true')
  expect(deletes(bff)).toHaveLength(1)
  expect(group.isConnected, 'the confirm stays').toBe(true)
  held.resolve(reply(200, { running: [], notConverged: [] }))
})

/** The page after a 200 on the removal of the Strata form. */
async function removed() {
  const page = await open(BOTH(), {
    modelDocument: docs(BOTH(), LLAMA_ONLY()),
  })
  fireEvent.click(verbOf(openConfirm(page.main, STRATA)))
  await waitFor(() =>
    expect(
      within(page.main).queryByRole('heading', { name: FILES }),
    ).toBeNull(),
  )
  return page
}

test('121 MP121.15: a 200 reads the document again and the Strata part, its Remove and the confirm go', async () => {
  const { bff, main } = await removed()
  expect(reads(bff)).toBe(2)
  expect(
    within(main).queryAllByRole('button', { name: /^Remove from / }),
  ).toEqual([])
  expect(confirmGroup(main, STRATA)).toBeNull()
  expect(chipTexts(main)).toEqual([LLAMA])
})

test('121 MP121.15: a 200 says the form was removed in a status line', async () => {
  const { main } = await removed()
  const text = en('model-profile-form-removed', NAME, STRATA)
  await waitFor(() => expect(statusSays(main, text)).toBe(true))
})

test('121 MP121.15: a 200 moves the focus to the page heading', async () => {
  await removed()
  const heading = document.getElementById('page-heading')
  expect(heading, 'the page heading').not.toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(heading))
})

/** The page after the DELETE was answered by `answer`. */
async function refused(answer: () => Response | Promise<Response>) {
  const page = await open(BOTH(), { modelFormDelete: answer })
  const group = openConfirm(page.main, STRATA)
  fireEvent.click(verbOf(group))
  await waitFor(() => expect(deletes(page.bff)).toHaveLength(1))
  return { ...page, group }
}

const alertsOf = (scope: HTMLElement) =>
  within(scope)
    .queryAllByRole('alert')
    .map((a) => (a.textContent ?? '').trim())

test('121 MP121.15: a 409 model-profile-assigned says so in the confirm, which stays with its part', async () => {
  const { main, group } = await refused(() =>
    reply(409, { key: 'model-profile-assigned', args: [NAME, 'Chat, Code'] }),
  )
  const text = en('api-model-profile-form-assigned', NAME, 'Chat, Code')
  await waitFor(() => expect(alertsOf(group)).toContain(text))
  expect(group.isConnected).toBe(true)
  expect(within(main).getByRole('heading', { name: FILES })).toBeTruthy()
})

test.each<[string, () => Response | Promise<Response>, string]>([
  [
    '503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
    en('api-client-unavailable'),
  ],
  [
    '422 unknown-engine',
    () => reply(422, { key: 'unknown-engine', args: ['strata'] }),
    en('api-other', 'unknown-engine'),
  ],
  [
    '502 client-other',
    () => reply(502, { key: 'client-other', args: [] }),
    en('request-failed'),
  ],
  [
    'no answer',
    () => Promise.reject(new TypeError('offline')),
    en('request-failed'),
  ],
])(
  '121 MP121.15 (failure): %s is said in the confirm, which stays with an active verb',
  async (_label, answer, text) => {
    const { main, group } = await refused(answer)
    await waitFor(() => expect(alertsOf(group)).toContain(text))
    expect(group.isConnected).toBe(true)
    expect(verbOf(group).getAttribute('aria-disabled')).not.toBe('true')
    expect(within(main).getByRole('heading', { name: FILES })).toBeTruthy()
  },
)

test('121 MP121.15 (failure): a 401 offers the sign-in in the confirm', async () => {
  const { group } = await refused(() =>
    reply(401, { key: 'session-required', args: [] }),
  )
  await waitFor(() =>
    expect(alertsOf(group)).toContain(en('session-ended-retry')),
  )
  expect(
    within(group).getByRole('button', { name: en('session-sign-in') }),
  ).toBeTruthy()
})

test('121 MP121.15 (failure): a 504 reads the document again and says in its own words that the removal is not confirmed', async () => {
  const { bff, main } = await refused(() =>
    reply(504, { key: 'client-timeout', args: [] }),
  )
  await waitFor(() => expect(reads(bff)).toBe(2))
  const words = en('model-profile-remove-form-unknown', NAME, STRATA)
  await waitFor(() => expect(alertsOf(main)).toContain(words))
  expect(main.textContent).not.toContain(en('delete-unknown'))
})

test('121 MP121.15 (failure): a 404 reads the document again', async () => {
  const { bff } = await refused(() =>
    reply(404, { key: 'no-model-profile-named', args: [NAME] }),
  )
  await waitFor(() => expect(reads(bff)).toBe(2))
})

// ── NB8c review: what a Remove leaves behind ────────────────────────────

const refusal503 = () => reply(503, { key: 'client-unavailable', args: [] })

test('121 NB8c review: while a DELETE is in flight the other part’s Remove changes nothing, and its failure stays with its own engine', async () => {
  const held = deferred()
  const { bff, main } = await open(BOTH(), {
    modelFormDelete: () => held.promise,
  })
  fireEvent.click(verbOf(openConfirm(main, STRATA)))
  await waitFor(() => expect(deletes(bff)).toHaveLength(1))
  fireEvent.click(removeButton(main, LLAMA))
  expect(confirmGroup(main, LLAMA), 'no confirm for llama.cpp').toBeNull()
  expect(confirmGroup(main, STRATA), 'Strata’s stays').not.toBeNull()
  held.resolve(refusal503())
  await waitFor(() =>
    expect(alertsOf(confirmGroup(main, STRATA)!)).toContain(
      en('api-client-unavailable'),
    ),
  )
  expect(confirmGroup(main, LLAMA)).toBeNull()
  expect(deletes(bff)).toHaveLength(1)
})

test('121 NB8c review: while a DELETE of a form is in flight the page’s Delete does not open', async () => {
  const held = deferred()
  const { bff, main } = await open(BOTH(), {
    modelFormDelete: () => held.promise,
  })
  const pageDelete = () =>
    within(main).getByRole('button', { name: en('model-profile-delete') })
  fireEvent.click(pageDelete())
  const asked = () =>
    within(main).queryByText(en('model-profile-delete-question', NAME))
  expect(asked(), 'it opens when nothing runs (control)').not.toBeNull()
  fireEvent.click(
    within(main).getByRole('button', { name: en('confirm-cancel') }),
  )
  fireEvent.click(verbOf(openConfirm(main, STRATA)))
  await waitFor(() => expect(deletes(bff)).toHaveLength(1))
  fireEvent.click(pageDelete())
  expect(asked(), 'no question for the whole profile').toBeNull()
  expect(confirmGroup(main, STRATA), 'the form’s confirm stays').not.toBeNull()
  held.resolve(refusal503())
})

const RUNNING = {
  job: 'pr00000002',
  state: 'running',
  name: NAME,
  repo: '',
  done: 1,
  total: 2,
  profile: null,
  error: null,
  engine: 'strata',
  phase: null,
  shadow: null,
  source: ID,
} as Job

/** A page whose prepare starts `RUNNING` and ends when `finish` is called. */
async function preparing(options: BffOptions, doc: Doc) {
  let jobs: Job[] = []
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const page = await open(doc, {
    strataScan: () => scanBody([build()]),
    downloads: () => reply(200, { jobs }),
    strataPrepare: () => {
      jobs = [RUNNING]
      return reply(202, { job: RUNNING.job })
    },
    ...options,
  })
  const add = async () => {
    fireEvent.click(addButton(page.main)!)
    await within(page.main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  }
  const run = async () => {
    fireEvent.click(start(page.main))
    await within(page.main).findByRole('heading', {
      level: 2,
      name: en('prepare-panel-title'),
    })
  }
  const finish = async () => {
    jobs = [{ ...RUNNING, state: 'done', profile: ID } as Job]
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2500)
    })
    await within(page.main).findByRole('heading', { name: FILES })
  }
  return { ...page, add, run, finish }
}

/** Removes the Strata form and waits for the part to go. */
async function removeStrata(main: HTMLElement) {
  fireEvent.click(verbOf(openConfirm(main, STRATA)))
  await waitFor(() =>
    expect(within(main).queryByRole('heading', { name: FILES })).toBeNull(),
  )
  await act(async () => {
    await vi.advanceTimersByTimeAsync(500)
  })
}

test('121 NB8c review: a 404 whose read again has no such form leaves a message outside the part, focus off the body', async () => {
  const { main } = await open(BOTH(), {
    modelDocument: docs(BOTH(), LLAMA_ONLY()),
    modelFormDelete: () =>
      reply(404, { key: 'no-model-profile-named', args: [NAME] }),
  })
  fireEvent.click(verbOf(openConfirm(main, STRATA)))
  await waitFor(() =>
    expect(within(main).queryByRole('heading', { name: FILES })).toBeNull(),
  )
  await waitFor(() =>
    expect(alertsOf(main).filter((text) => text !== '')).not.toEqual([]),
  )
  await waitFor(() => expect(document.activeElement).not.toBe(document.body))
})

test('121 NB8c review: after a 404 removed the part, the form coming back in a later read brings no open confirm', async () => {
  const page = await preparing(
    {
      modelDocument: docs(BOTH(), LLAMA_ONLY(), BOTH()),
      modelFormDelete: () =>
        reply(404, { key: 'no-model-profile-named', args: [NAME] }),
    },
    BOTH(),
  )
  await removeStrata(page.main)
  await page.add()
  await page.run()
  await page.finish()
  expect(confirmGroup(page.main, STRATA)).toBeNull()
})

test('121 NB8c review: an open confirm closes when the read again no longer has the other form', async () => {
  const { bff, main } = await open(BOTH(), {
    modelDocument: docs(BOTH(), STRATA_ONLY()),
    modelFormDelete: () =>
      reply(409, { key: 'model-profile-assigned', args: [NAME, 'Chat'] }),
  })
  fireEvent.click(verbOf(openConfirm(main, STRATA)))
  await waitFor(() => expect(reads(bff)).toBe(2))
  await waitFor(() => expect(chipTexts(main)).toEqual([STRATA]))
  expect(confirmGroup(main, STRATA), 'never remove the last form').toBeNull()
})

test('121 NB8c review: a card reopened while its job ran stays closed after a later Remove from Strata, the focus on the page heading', async () => {
  const page = await preparing(
    { modelDocument: docs(LLAMA_ONLY(), BOTH(), LLAMA_ONLY()) },
    LLAMA_ONLY(),
  )
  await page.add()
  await page.run()
  await page.add()
  await page.finish()
  await removeStrata(page.main)
  expect(addButton(page.main)!.getAttribute('aria-expanded')).toBe('false')
  expect(
    within(page.main).queryByRole('heading', {
      level: 3,
      name: en('prepare-title', NAME),
    }),
  ).toBeNull()
  expect(document.activeElement).toBe(document.getElementById('page-heading'))
})

test('121 NB8c review: Remove from Strata takes away the panel that says the profile is ready', async () => {
  const page = await preparing(
    { modelDocument: docs(LLAMA_ONLY(), BOTH(), LLAMA_ONLY()) },
    LLAMA_ONLY(),
  )
  await page.add()
  await page.run()
  await page.finish()
  const ready = () => within(page.main).queryByText(en('prepare-done', NAME))
  await waitFor(() => expect(ready(), 'ready (control)').not.toBeNull())
  await removeStrata(page.main)
  expect(ready()).toBeNull()
})

// ── NB8c recheck ────────────────────────────────────────────────────────

test('121 NB8c recheck: while the DELETE of the whole profile is in flight a part’s Remove opens nothing, and the delete’s confirm keeps its later error', async () => {
  const held = deferred()
  const { bff, main } = await open(BOTH(), {
    modelProfileDelete: () => held.promise,
  })
  const asked = () =>
    within(main).queryByText(en('model-profile-delete-question', NAME))
  fireEvent.click(
    within(main).getByRole('button', { name: en('model-profile-delete') }),
  )
  const group = asked()!.closest<HTMLElement>('[role="group"]')!
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(deletes(bff)).toHaveLength(1))
  fireEvent.click(removeButton(main, STRATA))
  expect(confirmGroup(main, STRATA), 'no Remove confirm').toBeNull()
  expect(asked(), 'the delete’s confirm stays').not.toBeNull()
  held.resolve(refusal503())
  await waitFor(() =>
    expect(alertsOf(group)).toContain(en('api-client-unavailable')),
  )
  expect(group.isConnected).toBe(true)
  expect(deletes(bff)).toHaveLength(1)
})

test('121 NB8c recheck: a DELETE that fails after the user typed still says why, the verb disabled for the unsaved edits', async () => {
  const held = deferred()
  const { bff, main } = await open(BOTH(), {
    modelFormDelete: () => held.promise,
  })
  fireEvent.click(verbOf(openConfirm(main, STRATA)))
  await waitFor(() => expect(deletes(bff)).toHaveLength(1))
  dirty(main)
  await act(async () => {
    held.resolve(refusal503())
  })
  await waitFor(() =>
    expect(alertsOf(main)).toContain(en('api-client-unavailable')),
  )
  const group = confirmGroup(main, STRATA)
  expect(group, 'the confirm holds the words').not.toBeNull()
  expect(verbOf(group!).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(verbOf(group!))
  await quiet(bff)
  expect(deletes(bff)).toHaveLength(1)
})

test('121 NB8c recheck: a 404 whose read again still finds the profile without that form says the form was removed, not that the profile was deleted', async () => {
  const { main } = await open(BOTH(), {
    modelDocument: docs(BOTH(), LLAMA_ONLY()),
    modelFormDelete: () =>
      reply(404, { key: 'no-model-profile-named', args: [NAME] }),
  })
  fireEvent.click(verbOf(openConfirm(main, STRATA)))
  await waitFor(() =>
    expect(within(main).queryByRole('heading', { name: FILES })).toBeNull(),
  )
  await waitFor(() =>
    expect(main.textContent).toContain(
      en('model-profile-form-removed', NAME, STRATA),
    ),
  )
  expect(main.textContent).not.toContain(en('api-no-model-profile-named', NAME))
})

test('121 NB8c recheck: after Remove from Strata, a new prepare whose start times out with no job does not bring the old ready row back', async () => {
  let jobs: Job[] = []
  let starts = 0
  const page = await preparing(
    {
      modelDocument: docs(LLAMA_ONLY(), BOTH(), LLAMA_ONLY()),
      downloads: () => reply(200, { jobs }),
      strataPrepare: () => {
        if (++starts > 1) return reply(504, { key: 'client-timeout', args: [] })
        jobs = [RUNNING]
        return reply(202, { job: RUNNING.job })
      },
    },
    LLAMA_ONLY(),
  )
  await page.add()
  await page.run()
  // `preparing` ends its own jobs list; this test holds the list it reads.
  jobs = [{ ...RUNNING, state: 'done', profile: ID } as Job]
  await act(async () => {
    await vi.advanceTimersByTimeAsync(2500)
  })
  await within(page.main).findByRole('heading', { name: FILES })
  const ready = () => within(page.main).queryByText(en('prepare-done', NAME))
  await waitFor(() => expect(ready(), 'ready (control)').not.toBeNull())
  await removeStrata(page.main)
  await page.add()
  const read = () => page.bff.to('GET', '/api/downloads').length
  const before_ = read()
  fireEvent.click(start(page.main))
  await within(page.main).findByText(en('prepare-start-unknown'))
  await waitFor(() => expect(read()).toBeGreaterThan(before_))
  await act(async () => {
    await vi.advanceTimersByTimeAsync(2500)
  })
  expect(ready()).toBeNull()
})

// ── MP121.16 and MP121.17: the instance profile entry ───────────────────

const PROFILE = 'ip-a'
const ENTRY = 'e4f1c2d3'

/** The configuration page of `engine`, the model profile's document `doc`. */
async function entryPage(
  engine: 'llama.cpp' | 'strata',
  doc: Doc,
): Promise<{ bff: Bff; main: HTMLElement }> {
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  const none = Object.fromEntries(
    Object.keys(instanceProfileModelEntryDoc().values).map((k) => [k, null]),
  )
  const bff = fakeBff({
    engines: ENGINES_TWO,
    profileNames: NAMES,
    modelDocument: docs(doc),
    instanceProfiles: [
      {
        id: PROFILE,
        engine,
        engineAvailable: true,
        server: 'edge',
        models: [ENTRY],
        usedBy: [],
      },
    ],
    serverProfiles: [
      { id: 'edge', engine, engineAvailable: true, tags: [], port: 8081 },
    ],
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'edge',
        models: [{ id: ENTRY, name: 'conf', keys: 1, shadowOf: null }],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(engine === 'strata' ? none : {}, {
          profile: PROFILE,
          server: 'edge',
          model: ENTRY,
          name: 'conf',
          shadowOf: { id: ID, name: NAME },
          engine,
          engineAvailable: true,
          enabled: true,
        }),
      ),
    serverProfile: () => reply(200, serverDoc({})),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  await quiet(bff)
  return { bff, main }
}

const infoReads = (bff: Bff) =>
  bff.calls.filter((c) => c.path.includes('/model-info')).map((c) => c.path)

test.each<['llama.cpp' | 'strata']>([['llama.cpp'], ['strata']])(
  '121 MP121.16: a %s configuration asks the model facts of its own engine',
  async (engine) => {
    const { bff } = await entryPage(engine, BOTH())
    expect(infoReads(bff)).toEqual([
      `/api/profiles/model/${ID}/model-info?engine=${engine}`,
    ])
  },
)

test.each<['llama.cpp' | 'strata']>([['llama.cpp'], ['strata']])(
  '121 MP121.17: a %s configuration reads the model profile by its document, never the retired route',
  async (engine) => {
    const { bff } = await entryPage(engine, BOTH())
    expect(bff.documents.map((c) => c.path)).toEqual([DOC_PATH])
    expect(
      bff.calls.filter(
        (c) => c.path === `/api/profiles/model/${ID}` && c.via === undefined,
      ),
    ).toEqual([])
  },
)

/** The Vision on GPU switch of a llama.cpp configuration. */
function offload(main: HTMLElement): HTMLInputElement {
  for (const b of main.querySelectorAll<HTMLElement>(
    'h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(b)
  const el = main.querySelector<HTMLInputElement>(
    'input[id^="model-profile-mmproj-offload"]',
  )
  if (el === null) throw new Error('no Vision on GPU control')
  return el
}

test('121 MP121.16: a llama.cpp configuration takes the projector from the llama.cpp form of the document, not the Strata one', async () => {
  const mmproj = { mmproj: '/m/mmproj.gguf' }
  const held = await entryPage(
    'llama.cpp',
    profileDocument({
      forms: { 'llama.cpp': llamaForm(mmproj), strata: strataForm() },
    }),
  )
  expect(offload(held.main).disabled, 'the llama.cpp form has one').toBe(false)
  cleanup()
  const other = await entryPage(
    'llama.cpp',
    profileDocument({
      forms: { 'llama.cpp': llamaForm(), strata: strataForm(mmproj) },
    }),
  )
  expect(offload(other.main).disabled, 'only the Strata form has one').toBe(
    true,
  )
})

test('121 MP121.16: a llama.cpp configuration takes the draft model from the llama.cpp form of the document', async () => {
  const off = en('model-profile-draft-group-off')
  const without = await entryPage(
    'llama.cpp',
    profileDocument({
      forms: {
        'llama.cpp': llamaForm({ 'spec-type': 'ngram-mod' }),
        strata: strataForm(),
      },
    }),
  )
  offload(without.main)
  expect(without.main.textContent, 'no drafter (control)').toContain(off)
  cleanup()
  const held = await entryPage(
    'llama.cpp',
    profileDocument({
      forms: {
        'llama.cpp': llamaForm({ 'model-draft': '/m/draft.gguf' }),
        strata: strataForm(),
      },
    }),
  )
  offload(held.main)
  expect(held.main.textContent).not.toContain(off)
})

// ── MP121.17: the list without the retired row fields ───────────────────

test('121 MP121.17: a list whose rows lack engine, engineAvailable and enabled draws normally', async () => {
  startAt('#/profiles/model')
  fakeBff({
    engines: ENGINES_TWO,
    profileNames: NAMES,
    modelProfilesRaw: true,
    modelProfiles: [
      {
        id: ID,
        engines: [
          { id: 'llama.cpp', available: true },
          { id: 'strata', available: true },
        ],
        usedBy: [],
        model: '/m/swift.gguf',
      } as never,
    ],
  })
  render(<App />)
  const main = screen.getByRole('main')
  const table = await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })
  expect(table.textContent).toContain(NAME)
  expect(table.textContent).toContain(STRATA)
})

test('121 MP121.17: the create form offers each profile as a copy source for the engines its row lists', async () => {
  startAt('#/profiles/model')
  const row = (id: string, ...ids: string[]) =>
    ({
      id,
      engines: ids.map((one) => ({ id: one, available: true })),
      usedBy: [],
      model: '',
    }) as never
  fakeBff({
    engines: ENGINES_TWO,
    profileNames: {
      server: {},
      instance: {},
      model: {
        'both-forms': 'both-forms',
        'llama-form': 'llama-form',
        'strata-form': 'strata-form',
      },
    },
    modelProfilesRaw: true,
    modelProfiles: [
      row('both-forms', 'llama.cpp', 'strata'),
      row('llama-form', 'llama.cpp'),
      row('strata-form', 'strata'),
    ],
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  fireEvent.click(
    within(main).getByRole('button', { name: en('model-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
  /** The copy select's options after the choose one. */
  const offered = async () => {
    fireEvent.click(
      await within(form).findByRole('radio', {
        name: en('model-source-copy'),
      }),
    )
    const select = within(form).getByRole('combobox', {
      name: en('model-profile-copy-from'),
    }) as HTMLSelectElement
    return [...select.options].slice(1).map((o) => o.textContent)
  }
  expect(await offered()).toEqual(['both-forms', 'llama-form'])
  const choice = await within(form).findByRole('group', {
    name: en('create-engine'),
  })
  fireEvent.click(within(choice).getByRole('radio', { name: STRATA }))
  expect(await offered()).toEqual(['both-forms', 'strata-form'])
})
