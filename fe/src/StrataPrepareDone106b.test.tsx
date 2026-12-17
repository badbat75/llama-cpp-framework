// Brief 106b (fe/briefs/106-strata-web-follow-ups.md) criteria 106.10 to 106.17:
// the instance page's status line emptied at a later prepare (106.10), a Strata
// `done` job drawn as the done row the first time a panel reads it in a page load
// (106.11, 106.12), the copy offer's 401 cleared by a sign-in (106.14, 106.15) and
// the question that carries the size while the offer sentence is removed (106.16,
// 106.17). Names: `106 106.n:`. Green guards are marked `(guard)`.
//
// 106.13: the module-level Set of drawn done jobs is cleared by `resetDrawnDone`
// in a beforeEach; every test also uses a job id of its own. 106.14 and 106.15 need a session that ends
// mid-state, which the UX stub cannot do: they are unit tests only, with a mocked
// 401 and the real sign-in dialog (106.20), as PrepareCopy99b.test.tsx does its 401s.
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
import { fileSize } from './ModelSource.tsx'
import { instanceProfileHref } from './route.ts'
import {
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import {
  ENGINES_TWO,
  LLAMA,
  LLAMA_NAME,
  MODEL_POOL,
  NAMES,
  PROFILE,
  addForm,
  base,
  build,
  modelPage,
  scanBody,
} from './test/prepare99.tsx'

const NAME = 'qwen-pack'
const NEW_PROFILE = 'ab12cd34'
const GIB2 = 2147483648
/** The confirm group's name since 107.7: the question, then the warning (both ids of its aria-labelledby). */
const COPY_GROUP = `${en('prepare-copy-question', LLAMA_NAME, fileSize(GIB2))} ${en('prepare-copy-undone')}`
const MODEL_PATH = '/var/lib/private-ai/models/qwen.gguf'

let serial = 0
/** A job id no other test of this file uses (106.13). */
const freshJob = () => `pr106b${String(++serial).padStart(4, '0')}`

function jobRow(
  job: string,
  state: string,
  extra: Record<string, unknown> = {},
): Job {
  return {
    job,
    state,
    name: NAME,
    repo: '',
    done: 1,
    total: 2,
    profile: null,
    error: null,
    engine: 'strata',
    phase: null,
    shadow: null,
    source: null,
    ...extra,
  }
}

let jobs: Job[] = []
let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  resetDrawnDone()
  jobs = []
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

const panelHeading = (main: HTMLElement) =>
  within(main).findByRole('heading', {
    level: 2,
    name: en('prepare-panel-title'),
  })

// ── 106.10: the instance page's status empties at a later prepare ───────

const DISCARDED = en('prepare-discarded', NAME)

function discardLines(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('[role="status"]')].filter(
    (el) => el.textContent === DISCARDED,
  )
}

/** The Strata instance page with a cancelled prepare, its Add form open. */
async function discardedPage(prepare: () => Response | Promise<Response>) {
  jobs = [jobRow(freshJob(), 'cancelled', { phase: 'Converting the weights' })]
  const page = await addForm({
    downloads: () => reply(200, { jobs }),
    downloadDiscard: () => reply(204),
    strataScan: () => scanBody([build()]),
    strataPrepare: prepare,
  })
  const panel = (await panelHeading(page.main)).closest(
    'section',
  ) as HTMLElement
  fireEvent.click(
    within(panel).getByRole('button', { name: en('prepare-discard') }),
  )
  jobs = []
  await waitFor(() => expect(discardLines(page.main)).toHaveLength(1))
  return page
}

test.each([
  ['a 202', () => reply(202, { job: 'pr106b9999' })],
  [
    'an unsure start (504)',
    () => reply(504, { key: 'client-timeout', args: [] }),
  ],
])(
  '106 106.10: the instance page empties the discard sentence when a prepare from its Add form is started (%s), and keeps the paragraph mounted',
  async (_label, prepare) => {
    const { main, select } = await discardedPage(prepare)
    const line = discardLines(main)[0]!
    fireEvent.change(select!, { target: { value: LLAMA } })
    await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
    fireEvent.click(
      within(main).getByRole('button', { name: en('prepare-start') }),
    )
    await waitFor(() => expect(discardLines(main)).toHaveLength(0))
    expect(line.isConnected, 'the same paragraph stays mounted').toBe(true)
    expect(line.getAttribute('role')).toBe('status')
    expect(line.textContent).toBe('')
  },
)

test('106 106.10 (guard): the status paragraph is mounted empty at load', async () => {
  const { main } = await addForm({ downloads: () => reply(200, { jobs: [] }) })
  const empty = [...main.querySelectorAll('[role="status"]')].filter(
    (el) => el.textContent === '',
  )
  expect(empty.length).toBeGreaterThan(0)
})

// ── 106.11 and 106.12: a done job read on mount is drawn once per load ──

/** The Models list, the panel mounted, the first read answered with `jobs`. */
async function listWith(rows: Job[], options: BffOptions = {}) {
  jobs = rows
  startAt('#/profiles/model')
  const bff = fakeBff({
    engines: ENGINES_TWO,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    downloads: () => reply(200, { jobs }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  return { bff, main }
}

const doneJob = (extra: Record<string, unknown> = {}) =>
  jobRow(freshJob(), 'done', { profile: NEW_PROFILE, ...extra })

test('106 106.11: on the Models list a done Strata job never drawn is drawn as the done row on the first read', async () => {
  const { main } = await listWith([doneJob()])
  await within(main).findByRole('link', {
    name: en('prepare-open-profile', NAME),
  })
  const status = within(main).getByText(en('prepare-done', NAME))
  expect(status.closest('[role="status"]'), 'a live status (106.12)').not.toBe(
    null,
  )
})

test('106 106.11: on the Strata instance page the done row is drawn on the first read', async () => {
  jobs = [doneJob()]
  startAt(instanceProfileHref(PROFILE))
  fakeBff(base({ downloads: () => reply(200, { jobs }) }))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('link', {
    name: en('prepare-open-profile', NAME),
  })
  expect(within(main).getByText(en('prepare-done', NAME))).toBeDefined()
})

test('106 106.11: on the llama.cpp model page the done row is drawn on the first read', async () => {
  jobs = [doneJob()]
  const { main } = await modelPage({ downloads: () => reply(200, { jobs }) })
  await within(main).findByRole('link', {
    name: en('prepare-open-profile', NAME),
  })
})

test('106 106.11: the same job is not drawn again when a panel mounts later in the same load', async () => {
  const { bff, main } = await listWith([doneJob()])
  await within(main).findByRole('link', {
    name: en('prepare-open-profile', NAME),
  })
  window.location.hash = '#/profiles/instance'
  await waitFor(() =>
    expect(main.querySelector('section.download-panel')).toBeNull(),
  )
  const reads = bff.to('GET', '/api/downloads').length
  window.location.hash = '#/profiles/model'
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/downloads').length,
      'the new panel read the jobs',
    ).toBeGreaterThan(reads),
  )
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(
    within(main).queryByRole('link', {
      name: en('prepare-open-profile', NAME),
    }),
  ).toBeNull()
  expect(main.querySelector('section.download-panel')).toBeNull()
})

test('106 106.11 (guard): a Strata prepare seen running then done draws the row once; a second panel mount in the same load does not draw it again', async () => {
  const id = freshJob()
  const { bff, main } = await listWith([jobRow(id, 'running')])
  await panelHeading(main)
  jobs = [jobRow(id, 'done', { profile: NEW_PROFILE })]
  const link = await within(main).findByRole(
    'link',
    { name: en('prepare-open-profile', NAME) },
    { timeout: 5000 },
  )
  expect(link).toBeDefined()
  window.location.hash = '#/profiles/instance'
  await waitFor(() =>
    expect(main.querySelector('section.download-panel')).toBeNull(),
  )
  const reads = bff.to('GET', '/api/downloads').length
  window.location.hash = '#/profiles/model'
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  await waitFor(() =>
    expect(bff.to('GET', '/api/downloads').length).toBeGreaterThan(reads),
  )
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(
    within(main).queryByRole('link', {
      name: en('prepare-open-profile', NAME),
    }),
  ).toBeNull()
})

test('106 106.11 (guard): a done llama.cpp job never seen running is not drawn', async () => {
  const { bff, main } = await listWith([
    jobRow(freshJob(), 'done', {
      engine: 'llama.cpp',
      profile: NEW_PROFILE,
      repo: 'o/r',
    }),
  ])
  await waitFor(() =>
    expect(bff.to('GET', '/api/downloads').length).toBeGreaterThan(0),
  )
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(main.querySelector('section.download-panel')).toBeNull()
})

test('106 106.11 (guard): a done Strata job with no profile is not drawn', async () => {
  const { bff, main } = await listWith([
    jobRow(freshJob(), 'done', { profile: null }),
  ])
  await waitFor(() =>
    expect(bff.to('GET', '/api/downloads').length).toBeGreaterThan(0),
  )
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(within(main).queryByText(en('prepare-done', NAME))).toBeNull()
})

test('106 106.11 (guard): a failed Strata job is drawn on the first read, as today', async () => {
  const { main } = await listWith([
    jobRow(freshJob(), 'failed', {
      error: { key: 'download-failed', args: ['boom'] },
    }),
  ])
  await panelHeading(main)
})

// ── 106.14 and 106.15: the copy offer after signing in again ────────────

const MODEL_ROW = {
  role: 'model',
  path: MODEL_PATH,
  shards: 1,
  size: GIB2,
  usedBy: [],
  deletable: true,
}
const SESSION_ENDED = () => reply(401, { key: 'session-required', args: [] })

async function tick(ms = 2000) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The Models list with the Strata job seen running, then done with its source. */
async function copyOffer(options: BffOptions = {}) {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const id = freshJob()
  jobs = [jobRow(id, 'running', { source: LLAMA })]
  startAt('#/profiles/model')
  const bff = fakeBff({
    engines: ENGINES_TWO,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    downloads: () => reply(200, { jobs }),
    modelProfileFiles: () => reply(200, { files: [MODEL_ROW] }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  const panel = (await panelHeading(main)).closest('section') as HTMLElement
  jobs = [jobRow(id, 'done', { profile: NEW_PROFILE, source: LLAMA })]
  await tick()
  return { bff, main, panel }
}

async function signInAgain(
  bff: ReturnType<typeof fakeBff>,
  panel: HTMLElement,
) {
  press(within(panel).getByRole('button', { name: en('session-sign-in') }))
  const dialog = await screen.findByRole('dialog', { name: en('signin-title') })
  fireEvent.change(
    within(dialog).getByRole('textbox', { name: en('signin-username') }),
    { target: { value: 'alice' } },
  )
  fireEvent.change(within(dialog).getByLabelText(en('signin-password')), {
    target: { value: 'a-password' },
  })
  press(within(dialog).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(bff.to('POST', '/api/session')).toHaveLength(1))
}

const offerButton = (panel: HTMLElement) =>
  within(panel).getByRole('button', { name: en('prepare-copy-delete') })

test('106 106.14: after a sign-in the 401 of the first read goes, the reads repeat, and the offer takes the focus', async () => {
  let allowed = false
  const { bff, panel } = await copyOffer({
    modelProfile: () =>
      allowed ? reply(200, { usedBy: [] }) : SESSION_ENDED(),
  })
  const alert = await within(panel).findByRole('alert')
  expect(alert.textContent).toContain(en('session-ended-retry'))
  const reads = bff.calls.filter(
    (c) => c.method === 'GET' && c.path === `/api/profiles/model/${LLAMA}`,
  ).length
  allowed = true
  await signInAgain(bff, panel)
  await waitFor(() =>
    expect(
      within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
    ).not.toBeNull(),
  )
  expect(within(panel).queryByRole('alert'), 'the alert is gone').toBeNull()
  expect(
    within(panel).queryByRole('button', { name: en('session-sign-in') }),
    'no Sign in button',
  ).toBeNull()
  expect(
    bff.calls.filter(
      (c) => c.method === 'GET' && c.path === `/api/profiles/model/${LLAMA}`,
    ).length,
    'the reads were repeated',
  ).toBeGreaterThan(reads)
  await waitFor(() => expect(document.activeElement).toBe(offerButton(panel)))
})

test('106 106.14, 106.15: after a 401 on Delete and a sign-in the alert goes at once, the offer stays on screen while the reads run, and it takes the focus', async () => {
  let held: ReturnType<typeof deferred> | null = null
  const { bff, main, panel } = await copyOffer({
    modelProfile: () =>
      held === null ? reply(200, { usedBy: [] }) : held.promise,
    modelProfileDeleteWithFiles: SESSION_ENDED,
  })
  await within(panel).findByRole('button', { name: en('prepare-copy-delete') })
  press(offerButton(panel))
  const group = await within(main).findByRole('group', {
    name: COPY_GROUP,
  })
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  expect(alert.textContent).toContain(en('session-ended-retry'))
  await tick()
  held = deferred()
  await signInAgain(bff, panel)
  await waitFor(() =>
    expect(within(panel).queryByRole('alert'), 'the alert is gone').toBeNull(),
  )
  expect(
    within(panel).queryByRole('button', { name: en('session-sign-in') }),
  ).toBeNull()
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
    'the last answer stays while the reads run (106.15)',
  ).not.toBeNull()
  held.resolve(reply(200, { usedBy: [] }))
  await waitFor(() => expect(document.activeElement).toBe(offerButton(panel)))
})

// ── 106.16 and 106.17: the question carries the size, the offer goes ────

const OFFER_TEXT = en('prepare-copy-offer', LLAMA_NAME, fileSize(GIB2))
const offerParagraphs = (panel: HTMLElement) =>
  [...panel.querySelectorAll('p')].filter((p) => p.textContent === OFFER_TEXT)

test('106 106.16: the confirm question names the profile and the size, up to', async () => {
  const { main, panel } = await copyOffer()
  await within(panel).findByRole('button', { name: en('prepare-copy-delete') })
  press(offerButton(panel))
  const group = await within(main).findByRole('group', {
    name: COPY_GROUP,
  })
  expect(group.textContent).toContain(`up to ${fileSize(GIB2)}`)
})

test('106 106.17: while the confirm is open the offer sentence is not drawn; Cancel draws it again and the focus returns to the button', async () => {
  const { main, panel } = await copyOffer()
  await within(panel).findByRole('button', { name: en('prepare-copy-delete') })
  expect(offerParagraphs(panel), 'drawn before').toHaveLength(1)
  press(offerButton(panel))
  const group = await within(main).findByRole('group', {
    name: COPY_GROUP,
  })
  expect(offerParagraphs(panel), 'removed while open').toHaveLength(0)
  press(within(group).getByRole('button', { name: en('confirm-cancel') }))
  await waitFor(() => expect(offerParagraphs(panel)).toHaveLength(1))
  await waitFor(() => expect(document.activeElement).toBe(offerButton(panel)))
})

test('106 106.17: a refusal that closes the confirm draws the offer sentence again', async () => {
  const { main, panel } = await copyOffer({
    modelProfileDeleteWithFiles: () =>
      reply(500, { key: 'client-other', args: [] }),
  })
  await within(panel).findByRole('button', { name: en('prepare-copy-delete') })
  press(offerButton(panel))
  const group = await within(main).findByRole('group', {
    name: COPY_GROUP,
  })
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  await within(panel).findByRole('alert')
  await waitFor(() => expect(offerParagraphs(panel)).toHaveLength(1))
})
