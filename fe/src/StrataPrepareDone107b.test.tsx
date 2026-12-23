// Brief 107b (fe/briefs/107-strata-web-polish.md) criteria 107.7 to 107.15: the copy
// question's "This cannot be undone." on its own line in strong, the Dismiss button on the
// done row, and the configuration's name in the done row (the row's `shadowName`, mocked
// here: the bff field is a Rust slice). Names: `107 107.n:`. Green guards are marked
// `(guard)`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  EN,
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
  build,
  scanBody,
} from './test/prepare99.tsx'

const NAME = 'qwen-pack'
const NEW_PROFILE = 'ab12cd34'
const SHADOW = `${PROFILE}/zz99yy88`
const GIB2 = 2147483648
const MODEL_PATH = '/var/lib/private-ai/models/qwen.gguf'
const MODEL_ROW = {
  role: 'model',
  path: MODEL_PATH,
  shards: 1,
  size: GIB2,
  usedBy: [],
  deletable: true,
}

let serial = 0
const freshJob = () => `pr107b${String(++serial).padStart(4, '0')}`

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
const doneJob = (extra: Record<string, unknown> = {}) =>
  jobRow(freshJob(), 'done', { profile: NEW_PROFILE, ...extra })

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

const press = (el: HTMLElement) => {
  el.focus()
  fireEvent.click(el)
}
async function tick(ms = 2000) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
}
const panelHeading = (main: HTMLElement) =>
  within(main).findByRole('heading', {
    level: 2,
    name: en('prepare-panel-title'),
  })
const sectionOf = async (main: HTMLElement) =>
  (await panelHeading(main)).closest('section') as HTMLElement
const dismissOf = (panel: HTMLElement) =>
  within(panel).getByRole('button', { name: en('download-dismiss') })
const noDismiss = (panel: HTMLElement) =>
  within(panel).queryByRole('button', { name: en('download-dismiss') })

/** The Models list, the first read answered with `rows`. */
async function listWith(rows: Job[], options: BffOptions = {}) {
  jobs = rows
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
  return { bff, main }
}

/** The Models list with a Strata job seen running, then done with its source. */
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
  const panel = await sectionOf(main)
  jobs = [
    jobRow(id, 'done', {
      profile: NEW_PROFILE,
      source: LLAMA,
      shadow: SHADOW,
    }),
  ]
  await tick()
  await within(panel).findByRole('button', { name: en('prepare-copy-delete') })
  return { bff, main, panel }
}

const GROUP = `${en('prepare-copy-question', LLAMA_NAME, fileSize(GIB2))} ${en('prepare-copy-undone')}`
async function openConfirm(main: HTMLElement, panel: HTMLElement) {
  press(within(panel).getByRole('button', { name: en('prepare-copy-delete') }))
  return within(main).findByRole('group', { name: GROUP })
}

// ── 107.7: "This cannot be undone." on its own line ─────────────────────

test('107 107.7: the confirm group holds the question p, then a p with the warning in strong, then the buttons', async () => {
  const { main, panel } = await copyOffer()
  const group = await openConfirm(main, panel)
  const [question, undone] = [...group.children] as HTMLElement[]
  expect(question!.tagName).toBe('P')
  expect(question!.textContent).toBe(
    en('prepare-copy-question', LLAMA_NAME, fileSize(GIB2)),
  )
  expect(undone!.tagName).toBe('P')
  const strong = undone!.querySelector('strong')
  expect(strong, 'a strong in the second paragraph').not.toBeNull()
  expect(undone!.textContent).toBe(en('prepare-copy-undone'))
  expect(strong!.textContent).toBe(en('prepare-copy-undone'))
  expect(group.querySelector('.save-actions')).not.toBeNull()
  expect(
    undone!.compareDocumentPosition(group.querySelector('.save-actions')!) &
      Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('107 107.7: the group is named by both paragraphs through aria-labelledby, the strong adds no inline colour and no paragraph override', async () => {
  const { main, panel } = await copyOffer()
  const group = await openConfirm(main, panel)
  const [question, undone] = [...group.children] as HTMLElement[]
  expect(group.getAttribute('aria-labelledby')).toBe(
    `${question!.id} ${undone!.id}`,
  )
  expect(question!.id).not.toBe('')
  expect(undone!.id).not.toBe('')
  expect(undone!.id).not.toBe(question!.id)
  expect(undone!.querySelector('strong')!.getAttribute('style')).toBeNull()
  expect(undone!.getAttribute('style')).toBeNull()
  expect(undone!.className).toBe('')
})

test('107 107.7: the muted also-kept line stays between the warning and the buttons', async () => {
  const { main, panel } = await copyOffer({
    modelProfileFiles: () =>
      reply(200, {
        files: [
          MODEL_ROW,
          { ...MODEL_ROW, role: 'mmproj', path: '/m/pic.gguf' },
        ],
      }),
  })
  const group = await openConfirm(main, panel)
  const kids = [...group.children] as HTMLElement[]
  expect(kids[1]!.querySelector('strong')).not.toBeNull()
  expect(kids[2]!.classList.contains('muted')).toBe(true)
  expect(kids[3]!.classList.contains('save-actions')).toBe(true)
})

// ── 107.8: strings ──────────────────────────────────────────────────────

test('107 107.8: the strings file holds the question without its last sentence and the warning key', () => {
  const file = strings as Record<string, string>
  expect(file['prepare-copy-question']).toBe(
    'Delete the llama.cpp model profile {0} and its model file, up to {1}? {0} will then run only on Strata.',
  )
  expect(file['prepare-copy-undone']).toBe('This cannot be undone.')
  expect(EN['prepare-copy-undone']).toBe('This cannot be undone.')
})

// ── 107.9: the Dismiss control ──────────────────────────────────────────

test('107 107.9: a done Strata row ends with a secondary Dismiss after the links and the copy offer', async () => {
  const { panel } = await copyOffer()
  const dismiss = dismissOf(panel)
  expect(dismiss.classList.contains('secondary')).toBe(true)
  expect(dismiss.getAttribute('type')).toBe('button')
  const order = [...panel.querySelectorAll<HTMLElement>('a[href], button')].map(
    (el) => el.textContent,
  )
  expect(order).toEqual([
    en('prepare-open-profile', NAME),
    // the configuration's link: its text is the id or the name (107.13)
    expect.any(String),
    en('prepare-copy-delete'),
    en('download-dismiss'),
  ])
})

test('107 107.9 (amended by 120 FU120.5): with the confirm open there is no Dismiss in the panel; Cancel brings it back, and it is the panel’s last control again', async () => {
  const { main, panel } = await copyOffer()
  await openConfirm(main, panel)
  expect(noDismiss(panel), 'hidden while the question is open').toBeNull()
  const order = [...panel.querySelectorAll<HTMLElement>('a[href], button')].map(
    (el) => el.textContent,
  )
  expect(order).toContain(en('confirm-cancel'))
  press(within(panel).getByRole('button', { name: en('confirm-cancel') }))
  await waitFor(() => expect(noDismiss(panel)).not.toBeNull())
  const after = [...panel.querySelectorAll<HTMLElement>('a[href], button')].map(
    (el) => el.textContent,
  )
  expect(after.at(-1)).toBe(en('download-dismiss'))
})

test('107 107.9: a done row with no offer ends with Dismiss after the links', async () => {
  const { main } = await listWith([doneJob({ shadow: SHADOW })])
  const panel = await sectionOf(main)
  const order = [...panel.querySelectorAll<HTMLElement>('a[href], button')].map(
    (el) => el.textContent,
  )
  expect(order.at(-1)).toBe(en('download-dismiss'))
  expect(order).toHaveLength(3)
})

test('107 107.9: a llama.cpp download seen running then done also shows Dismiss', async () => {
  const id = freshJob()
  const { main } = await listWith([
    jobRow(id, 'running', { engine: 'llama.cpp', repo: 'o/r' }),
  ])
  const panel = (await waitFor(() => {
    const el = main.querySelector('section.download-panel')
    if (el === null) throw new Error('no panel yet')
    return el
  })) as HTMLElement
  jobs = [
    jobRow(id, 'done', {
      engine: 'llama.cpp',
      repo: 'o/r',
      profile: NEW_PROFILE,
    }),
  ]
  await within(main).findByRole(
    'link',
    { name: en('download-open', NAME) },
    { timeout: 5000 },
  )
  expect(dismissOf(panel)).toBeDefined()
})

test.each(['running', 'failed', 'cancelled'])(
  '107 107.9 (guard): no Dismiss on a %s job (the control: a done row has it)',
  async (state) => {
    const { main } = await listWith([
      jobRow(freshJob(), state, {
        error:
          state === 'failed' ? { key: 'download-failed', args: ['x'] } : null,
      }),
    ])
    const panel = await sectionOf(main)
    expect(noDismiss(panel)).toBeNull()
  },
)

test('107 107.9 (control): the same page draws Dismiss on a done row', async () => {
  const { main } = await listWith([doneJob()])
  expect(dismissOf(await sectionOf(main))).toBeDefined()
})

// ── 107.10 and 107.11: what Dismiss does ────────────────────────────────

test('107 107.10: a click takes the whole panel away, sends no request, leaves the status lines alone and puts the focus on the page heading', async () => {
  const { bff, main } = await listWith([doneJob()])
  const panel = await sectionOf(main)
  const outside = () =>
    [...main.querySelectorAll('[role="status"]')]
      .filter((el) => !panel.contains(el))
      .map((el) => el.textContent)
  const before = outside()
  const writes = bff.calls.filter((c) => c.method !== 'GET').length
  press(dismissOf(panel))
  await waitFor(() =>
    expect(main.querySelector('section.download-panel')).toBeNull(),
  )
  expect(bff.calls.filter((c) => c.method !== 'GET')).toHaveLength(writes)
  expect(outside()).toEqual(before)
  expect(document.activeElement).toBe(document.getElementById('page-heading'))
})

test('107 107.10: the dismissed row is not drawn again when the user leaves the page and returns in the same load', async () => {
  const { main } = await listWith([doneJob()])
  press(dismissOf(await sectionOf(main)))
  await waitFor(() =>
    expect(main.querySelector('section.download-panel')).toBeNull(),
  )
  window.location.hash = '#/profiles/instance'
  await waitFor(() =>
    expect(
      within(main).queryByRole('table', { name: en('model-profiles-title') }),
    ).toBeNull(),
  )
  window.location.hash = '#/profiles/model'
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50))
  })
  expect(main.querySelector('section.download-panel')).toBeNull()
})

test('107 107.10: a Strata job seen running, then done, then dismissed is not drawn again after leaving the page and returning', async () => {
  const id = freshJob()
  const { main } = await listWith([jobRow(id, 'running')])
  await panelHeading(main)
  jobs = [jobRow(id, 'done', { profile: NEW_PROFILE })]
  const panel = await sectionOf(main)
  await within(panel).findByRole(
    'button',
    { name: en('download-dismiss') },
    { timeout: 5000 },
  )
  press(dismissOf(panel))
  await waitFor(() =>
    expect(main.querySelector('section.download-panel')).toBeNull(),
  )
  window.location.hash = '#/profiles/instance'
  await waitFor(() =>
    expect(
      within(main).queryByRole('table', { name: en('model-profiles-title') }),
    ).toBeNull(),
  )
  window.location.hash = '#/profiles/model'
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50))
  })
  expect(main.querySelector('section.download-panel')).toBeNull()
})

test('107 107.10: a prepare started after a dismiss shows the panel again', async () => {
  jobs = [doneJob()]
  const { main, select } = await addForm({
    downloads: () => reply(200, { jobs }),
    strataScan: () => scanBody([build()]),
    strataPrepare: () => reply(202, { job: 'pr107bnew' }),
  })
  press(dismissOf(await sectionOf(main)))
  await waitFor(() =>
    expect(main.querySelector('section.download-panel')).toBeNull(),
  )
  fireEvent.change(select!, { target: { value: LLAMA } })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  jobs = [jobRow('pr107bnew', 'running')]
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-start') }),
  )
  await panelHeading(main)
})

test('107 107.11 (amended by 120 FU120.5): the copy confirm leaves no Dismiss to press, so nothing can remove the panel and send no delete from inside the question', async () => {
  const { bff, main, panel } = await copyOffer()
  await openConfirm(main, panel)
  expect(noDismiss(panel)).toBeNull()
  expect(main.querySelector('section.download-panel')).not.toBeNull()
  expect(bff.calls.filter((c) => c.method === 'DELETE')).toHaveLength(0)
})

// ── 107.12: strings ─────────────────────────────────────────────────────

test('107 107.12: the strings file holds download-dismiss', () => {
  expect((strings as Record<string, string>)['download-dismiss']).toBe(
    'Dismiss',
  )
  expect(EN['download-dismiss']).toBe('Dismiss')
})

// ── 107.13 to 107.15: the done row names the configuration ──────────────

const configLink = (main: HTMLElement) =>
  main.querySelector<HTMLAnchorElement>(
    `a[href="${instanceProfileModelHref(PROFILE, 'zz99yy88')}"]`,
  )

test('107 107.13: a row with shadowName shows that name as the configuration link text, the link target unchanged', async () => {
  const { main } = await listWith([
    doneJob({ shadow: SHADOW, shadowName: 'Qwen 27B' }),
  ])
  await sectionOf(main)
  const link = configLink(main)
  expect(link, 'the link to the configuration').not.toBeNull()
  expect(link!.textContent).toBe('Qwen 27B')
  expect(link!.closest('p')!.textContent).toBe(
    en('prepare-done-shadow', 'Strata', 'Qwen 27B'),
  )
})

test.each([
  ['null', { shadowName: null }],
  ['absent', {}],
  ['empty', { shadowName: '' }],
])(
  '107 107.13 (guard): a row with shadowName %s shows the id as today',
  async (_label, extra) => {
    const { main } = await listWith([doneJob({ shadow: SHADOW, ...extra })])
    await sectionOf(main)
    expect(configLink(main)!.textContent).toBe('zz99yy88')
  },
)

test('131 UL131.13: with no shadowName the link shows the entry id, never the name a model profile of that id has', async () => {
  const { main } = await listWith([doneJob({ shadow: SHADOW })], {
    profileNames: {
      ...NAMES,
      model: { ...NAMES.model, zz99yy88: 'Another profile' },
    },
  })
  await sectionOf(main)
  expect(configLink(main)!.textContent).toBe('zz99yy88')
})

test('107 107.13: the name comes from the row, with no read of the instance profile for it', async () => {
  const { bff, main } = await listWith([
    doneJob({ shadow: SHADOW, shadowName: 'Qwen 27B' }),
  ])
  await sectionOf(main)
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50))
  })
  expect(
    bff.calls.filter(
      (c) =>
        c.method === 'GET' && c.path === `/api/profiles/instance/${PROFILE}`,
    ),
  ).toHaveLength(0)
})

test('107 107.14: the sentence is unchanged and its name wraps anywhere (sheet text)', () => {
  expect(EN['prepare-done-shadow']).toBe('Added to {0} as {1}.')
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
    sel: m[1]!.replace(/\s+/g, ' ').trim(),
    body: m[2]!.replace(/\s+/g, ' ').trim(),
  }))
  const rule = rules.find((r) =>
    r.sel.split(',').some((x) => x.trim() === '.download-panel a'),
  )
  const wraps = /overflow-wrap:\s*anywhere/.test(rule?.body ?? '')
  expect(wraps, 'a rule making a link of the done row wrap anywhere').toBe(true)
})

// ── 120 FU120.5 (reviewer): Dismiss returns whenever the confirm ends ───

test('107 107.9 (120 FU120.5): after a finished delete the confirm is gone and Dismiss is back, last', async () => {
  const { main, panel } = await copyOffer({
    modelProfileDeleteWithFiles: () => reply(200, { removed: [] }),
  })
  const group = await openConfirm(main, panel)
  expect(noDismiss(panel)).toBeNull()
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  await waitFor(() => expect(noDismiss(panel)).not.toBeNull())
  const order = [...panel.querySelectorAll<HTMLElement>('a[href], button')].map(
    (el) => el.textContent,
  )
  expect(order.at(-1)).toBe(en('download-dismiss'))
})

test('107 107.9 (120 FU120.5): after a refusal that closes the confirm, Dismiss is back', async () => {
  const { main, panel } = await copyOffer({
    modelProfileDeleteWithFiles: () =>
      reply(500, { key: 'client-other', args: [] }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  await within(panel).findByRole('alert')
  await waitFor(() => expect(noDismiss(panel)).not.toBeNull())
})
