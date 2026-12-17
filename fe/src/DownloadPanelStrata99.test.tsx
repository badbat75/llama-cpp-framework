// Brief 99 (S8d6b, fe/briefs/99-strata-prepare.md section B, 99.13 to 99.22; the
// strings of 99.23): the Download panel's rows of a Strata prepare. "99.n" names the
// criterion; the failure answers come first. The whole app renders against the fake
// bff (mocked fetch); its GET /api/downloads rows carry `engine`, `phase` and `shadow`
// (fe/briefs/api-contract.md).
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
import { fileSize } from './ModelSource.tsx'
import { instanceProfileHref, modelProfileHref } from './route.ts'
import {
  base,
  MODEL_POOL,
  modelPage,
  NAMES,
  PROFILE,
} from './test/prepare99.tsx'
import {
  before,
  deferred,
  ENGINES_TWO,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import strings from './strings/en_US.json'

const DOWNLOADS = '/api/downloads'
const JOB = 'pr00000001'
/** The Strata model profile the prepare makes (the row's name). */
const NAME = 'qwen-pack'
/** A step title, the manager's own English (the row's phase). */
const PHASE = 'Converting the weights'
const PHASE_NEXT = 'Building the draft layer'
const DONE = 1073741824
const TOTAL = 4294967296
/** The new Strata model profile's id (the done row's profile). */
const PROFILE_NEW = 'ab12cd34'
const SHADOW_PROFILE = 'strata-ip'
const SHADOW_MODEL = 'strata-a'

/** The rows GET /api/downloads answers; a test changes them between reads. */
let jobs: Record<string, unknown>[] = []

/** One Strata row of GET /api/downloads (api-contract.md), the bytes of a phase. */
function row(
  state: string,
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    job: JOB,
    state,
    name: NAME,
    repo: '',
    done: DONE,
    total: TOTAL,
    profile: null,
    error: null,
    engine: 'strata',
    phase: PHASE,
    shadow: null,
    ...extra,
  }
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  jobs = [row('running')]
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** Lets a poll of 2 s run (fake timers) and the reads it starts settle. */
async function tick(ms = 2000) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The Strata instance profile page, its jobs answered from `jobs`. */
async function instancePage(options: BffOptions = {}) {
  startAt(instanceProfileHref(PROFILE))
  const bff = fakeBff(
    base({ downloads: () => reply(200, { jobs }), ...options }),
  )
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  return { bff, main }
}

/** The Models list, its jobs from `jobs`; the table loaded. */
async function listPage(options: BffOptions = {}) {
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

/** The Models list where the job was seen running, then reads done with `extra`:
 * the panel shows a done row only after a running one (48.17's rule). */
async function finished(extra: Record<string, unknown>) {
  const page = await listPage()
  const panel = await panelOf(page.main)
  jobs = [row('done', extra)]
  await tick()
  return { ...page, panel }
}

/** A llama.cpp download running beside the Strata row: the Strata pages show none of it. */
const LLAMA_NAME_ROW = 'llama-dl'
const LLAMA_ROW = {
  job: 'dl00000009',
  state: 'running',
  name: LLAMA_NAME_ROW,
  repo: 'ggml-org/llama-dl-GGUF',
  done: 1,
  total: 2,
  profile: null,
  error: null,
  engine: 'llama.cpp',
  phase: null,
  shadow: null,
}

/** The Strata panel: the section of the h2 `prepare-panel-title`. */
async function panelOf(main: HTMLElement): Promise<HTMLElement> {
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('prepare-panel-title'),
  })
  const panel = heading.closest('section')
  expect(panel, 'the h2 sits in a section').not.toBeNull()
  return panel as HTMLElement
}

/** The panel's status paragraph (`role="status"`): the first one in the panel. */
function statusOf(panel: HTMLElement): HTMLElement {
  return panel.querySelector<HTMLElement>('p[role="status"]') as HTMLElement
}

/** The panel's button by its text, which changes while the row moves on. */
function buttonIn(panel: HTMLElement, text: string): HTMLElement {
  return within(panel).getByRole('button', { name: text })
}

// ── 99.16: discard, its refusal first ───────────────────────────────────

test('99.16: a 422 strata-discard-unsafe on Discard shows api-strata-discard-unsafe in the panel alert and keeps the row with Discard active', async () => {
  jobs = [row('cancelled')]
  const { main } = await instancePage({
    downloadDiscard: () =>
      reply(422, { key: 'strata-discard-unsafe', args: [] }),
  })
  const panel = await panelOf(main)
  press(buttonIn(panel, en('prepare-discard')))
  await waitFor(() =>
    expect(within(panel).getByRole('alert').textContent).toBe(
      en('api-strata-discard-unsafe'),
    ),
  )
  expect(
    buttonIn(panel, en('prepare-discard')).getAttribute('aria-disabled'),
    'Discard active again',
  ).not.toBe('true')
})

// ── 99.13: the running row ──────────────────────────────────────────────

test('99.13: a running Strata row shows the h2 Preparing for Strata and the status naming the model', async () => {
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-running', NAME))
})

test('99.13: the progress is the row bar of its phase, with the phase bytes and Cancel', async () => {
  const { main } = await instancePage()
  const panel = await panelOf(main)
  const bar = within(panel).getByRole('progressbar', {
    name: en('prepare-running', NAME),
  }) as HTMLProgressElement
  expect(bar.value, 'the bytes done').toBe(DONE)
  expect(bar.max, 'the bytes of the phase').toBe(TOTAL)
  expect(
    within(panel).getByText(
      en('download-progress', fileSize(DONE), fileSize(TOTAL), '25'),
    ),
    'the figures line',
  ).toBeDefined()
  expect(buttonIn(panel, en('prepare-cancel'))).toBeDefined()
})

test('99.13: the phase reads as plain text outside the live region', async () => {
  const { main } = await instancePage()
  const panel = await panelOf(main)
  const phase = within(panel).getByText(en('prepare-phase', PHASE))
  expect(phase.tagName, 'a paragraph').toBe('P')
  expect(phase.classList.contains('muted'), 'the muted line').toBe(true)
  expect(
    phase.closest('[role="status"], [aria-live], [role="alert"]'),
    'in no live region',
  ).toBeNull()
})

test('99.13: a row with no phase draws no phase line', async () => {
  jobs = [row('running', { phase: null })]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent, 'the row shows').toBe(
    en('prepare-running', NAME),
  )
  expect(panel.textContent).not.toContain('Now:')
})

test('99.13: a phase that changes updates its line and announces nothing', async () => {
  const { main } = await instancePage()
  const panel = await panelOf(main)
  const statusBefore = statusOf(panel).textContent
  jobs = [row('running', { phase: PHASE_NEXT })]
  await tick()
  await waitFor(() =>
    expect(
      within(panel).getByText(en('prepare-phase', PHASE_NEXT)),
    ).toBeDefined(),
  )
  expect(statusOf(panel).textContent, 'the status unchanged').toBe(statusBefore)
})

// ── 99.14: starting ─────────────────────────────────────────────────────

test('99.14: a row with no phase and no total shows the starting line on an indeterminate bar', async () => {
  jobs = [row('running', { phase: null, done: 0, total: 0 })]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(
    within(panel).getByText(en('prepare-starting-line')),
    'the starting line',
  ).toBeDefined()
  expect(
    within(panel).queryByText(en('download-progress-starting')),
    'not the llama.cpp line',
  ).toBeNull()
  const bar = within(panel).getByRole('progressbar', {
    name: en('prepare-running', NAME),
  })
  expect(bar.hasAttribute('value'), 'indeterminate').toBe(false)
})

// ── 99.15: cancel ───────────────────────────────────────────────────────

test('99.15: Cancel sends DELETE without a query and reads Cancelling while the row still runs', async () => {
  const { bff, main } = await instancePage()
  const panel = await panelOf(main)
  press(buttonIn(panel, en('prepare-cancel')))
  await waitFor(() =>
    expect(buttonIn(panel, en('prepare-cancelling'))).toBeDefined(),
  )
  expect(
    bff.to('DELETE', `${DOWNLOADS}/${JOB}`).length,
    'the cancel, no query',
  ).toBe(1)
  expect(
    buttonIn(panel, en('prepare-cancelling')).getAttribute('aria-disabled'),
  ).toBe('true')
  expect(statusOf(panel).textContent, 'not a false cancelled').toBe(
    en('prepare-running', NAME),
  )
})

test('99.15: when the row ends cancelled the focus moves to Discard', async () => {
  const { main } = await instancePage()
  const panel = await panelOf(main)
  press(buttonIn(panel, en('prepare-cancel')))
  jobs = [row('cancelled')]
  await tick()
  await waitFor(() =>
    expect(document.activeElement).toBe(buttonIn(panel, en('prepare-discard'))),
  )
})

// ── 99.16: cancelled and discarded ──────────────────────────────────────

test('99.16: a cancelled row reads prepare-cancelled and offers Discard partial files', async () => {
  jobs = [row('cancelled')]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-cancelled', NAME))
  expect(buttonIn(panel, en('prepare-discard')).className).toContain(
    'secondary',
  )
})

test('99.16: Discard sends DELETE with discard=1 and reads Discarding while it runs', async () => {
  jobs = [row('cancelled')]
  const gate = deferred()
  const { bff, main } = await instancePage({
    downloadDiscard: () => gate.promise,
  })
  const panel = await panelOf(main)
  press(buttonIn(panel, en('prepare-discard')))
  await waitFor(() =>
    expect(buttonIn(panel, en('prepare-discarding'))).toBeDefined(),
  )
  expect(bff.to('DELETE', `${DOWNLOADS}/${JOB}?discard=1`).length).toBe(1)
  gate.resolve(reply(204))
})

test('99.16: a 204 on Discard takes the panel away, says so on the list status and puts the focus on the page heading', async () => {
  jobs = [row('cancelled')]
  const { main } = await listPage({
    downloadDiscard: () => reply(204),
  })
  const panel = await panelOf(main)
  press(buttonIn(panel, en('prepare-discard')))
  jobs = []
  await waitFor(() =>
    // The list's status line also carries names-failed (the unnamed qwen-raw), so
    // the paragraph is matched by its text's prefix.
    expect(
      within(main).getByText(
        (_, el) =>
          el?.tagName === 'P' &&
          (el.textContent ?? '').startsWith(en('prepare-discarded', NAME)),
      ),
    ).toBeDefined(),
  )
  expect(
    within(main).queryByRole('heading', { name: en('prepare-panel-title') }),
    'the panel is gone',
  ).toBeNull()
  expect(document.activeElement).toBe(document.getElementById('page-heading'))
})

// ── 99.17: failed ───────────────────────────────────────────────────────

test('99.17: a failed row with no error reads prepare-failed-unknown and offers Discard', async () => {
  jobs = [row('failed', { error: null })]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-failed-unknown', NAME))
  expect(buttonIn(panel, en('prepare-discard'))).toBeDefined()
})

test('99.17: a failed row reads prepare-failed with the reason, then prepare-failed-next and Discard', async () => {
  jobs = [
    row('failed', {
      error: { key: 'download-failed', args: ['no space left on the device'] },
    }),
  ]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(
    en('prepare-failed', NAME, 'no space left on the device'),
  )
  expect(within(panel).getByText(en('prepare-failed-next'))).toBeDefined()
  expect(buttonIn(panel, en('prepare-discard'))).toBeDefined()
})

// ── 99.18: done ─────────────────────────────────────────────────────────

test('99.18: a done row reads prepare-done and one link to the new Strata profile, with no shadow line when shadow is null', async () => {
  const { panel } = await finished({ profile: PROFILE_NEW, shadow: null })
  expect(statusOf(panel).textContent).toBe(en('prepare-done', NAME))
  const link = within(panel).getByRole('link', {
    name: en('prepare-open-profile', NAME),
  })
  expect(link.getAttribute('href')).toBe(modelProfileHref(PROFILE_NEW))
  expect(within(panel).queryByText(/^Added to /), 'no shadow line').toBeNull()
})

test('99.18: a done row with a shadow names the configuration after the profile link, linked to its instance model', async () => {
  const { panel } = await finished({
    profile: PROFILE_NEW,
    shadow: `${SHADOW_PROFILE}/${SHADOW_MODEL}`,
  })
  // The model name is a link inside the sentence: the paragraph by its textContent.
  const shadow = within(panel).getByText(
    (_, el) =>
      el?.tagName === 'P' && el.textContent === 'Added to Strata as strata-a.', // 105.7: the instance profile's name, the model's name
  )
  expect(
    within(shadow)
      .getByRole('link', { name: SHADOW_MODEL })
      .getAttribute('href'),
  ).toBe(`#/profiles/instance/${SHADOW_PROFILE}/models/${SHADOW_MODEL}`)
  const open = within(panel).getByRole('link', {
    name: en('prepare-open-profile', NAME),
  })
  expect(before(open, shadow), 'the profile link first').toBe(true)
})

test('99.18: a done row reads the names and the model profiles again, and the focus does not move', async () => {
  const { bff, main } = await listPage()
  const panel = await panelOf(main)
  const names = bff.to('GET', '/api/profiles/names').length
  const models = bff.to('GET', '/api/profiles/model').length
  const focused = document.activeElement
  jobs = [row('done', { profile: PROFILE_NEW })]
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(en('prepare-done', NAME)),
  )
  expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(names)
  expect(bff.to('GET', '/api/profiles/model').length).toBeGreaterThan(models)
  expect(document.activeElement).toBe(focused)
})

// ── 99.19: the place kept for S8d8 is not drawn yet ─────────────────────

test('99.19 (107.9): a done row draws no button beside its links but Dismiss', async () => {
  const { panel } = await finished({ profile: PROFILE_NEW })
  expect(statusOf(panel).textContent, 'the row shows').toBe(
    en('prepare-done', NAME),
  )
  expect(
    within(panel)
      .queryAllByRole('button')
      .map((b) => b.textContent),
  ).toEqual([en('download-dismiss')])
})

// ── 99.20: gone ─────────────────────────────────────────────────────────

test('99.20: a Strata row this visit saw running and the list no longer carries reads prepare-gone and no button', async () => {
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-running', NAME))
  jobs = []
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(en('prepare-gone', NAME)),
  )
  expect(within(panel).queryAllByRole('button')).toHaveLength(0)
})

// ── 99.21: one job at a time, the entry points stay drawn ───────────────

test('99.21: while a Strata job runs the Add button stays drawn and enabled, below the panel', async () => {
  const { main } = await instancePage()
  const panel = await panelOf(main)
  const add = within(main).getByRole('button', {
    name: en('instance-profile-models-add'),
  })
  expect(add.hasAttribute('disabled'), 'enabled').toBe(false)
  expect(before(panel, add), 'the panel above the Add button').toBe(true)
})

// ── 99.22: polling is the panel's own, no second poll ───────────────────

test('99.22: the Strata instance profile page reads the downloads once per 2 s while a job runs', async () => {
  const { bff, main } = await instancePage()
  await panelOf(main)
  const reads = bff.to('GET', DOWNLOADS).length
  await tick()
  expect(bff.to('GET', DOWNLOADS).length - reads, 'one poll').toBe(1)
})

// ── Only the Strata rows on the Strata pages ────────────────────────────

test('99.13: the instance profile page shows the Strata row and no llama.cpp row', async () => {
  jobs = [LLAMA_ROW, row('running')]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-running', NAME))
  expect(main.textContent).not.toContain(LLAMA_NAME_ROW)
})

test('99.13: the llama.cpp model page shows the Strata panel for a Strata row', async () => {
  const { main } = await modelPage({
    downloads: () => reply(200, { jobs }),
  })
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-running', NAME))
})

test('99.13: the llama.cpp model page shows the Strata row and no llama.cpp row', async () => {
  jobs = [LLAMA_ROW, row('running')]
  const { main } = await modelPage({
    downloads: () => reply(200, { jobs }),
  })
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-running', NAME))
  expect(main.textContent).not.toContain(LLAMA_NAME_ROW)
})

test('99.13: the Models list shows a Strata row in the Strata panel', async () => {
  const { main } = await listPage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-running', NAME))
})

// ── 99.23: the strings of section B are in the strings file ─────────────

test('99.23: every section-B key of brief 99 is in en_US.json with the brief English', () => {
  const table: Record<string, string> = strings
  const keys = [
    'prepare-running',
    'prepare-phase',
    'prepare-starting-line',
    'prepare-cancel',
    'prepare-cancelling',
    'prepare-cancelled',
    'prepare-discard',
    'prepare-discarding',
    'prepare-discarded',
    'prepare-failed',
    'prepare-failed-unknown',
    'prepare-failed-next',
    'prepare-done',
    'prepare-open-profile',
    'prepare-done-shadow',
    'prepare-gone',
    'api-strata-discard-unsafe',
    'prepare-panel-title',
  ]
  expect(
    keys.filter((k) => table[k] !== en(k)),
    'keys missing or with other text',
  ).toEqual([])
})

// ── Reviewer pins: the Strata page's own status line, the instance re-read, the
// unmapped error keys ─────────────────────────────────────────────────────

test('99.16: a 204 on Discard on the Strata instance profile page says prepare-discarded on its status line and moves the focus to the page heading', async () => {
  jobs = [row('cancelled')]
  const { main } = await instancePage({ downloadDiscard: () => reply(204) })
  const panel = await panelOf(main)
  press(buttonIn(panel, en('prepare-discard')))
  jobs = []
  await waitFor(() =>
    expect(
      Array.from(main.querySelectorAll('p[role="status"]')).some(
        (p) => p.textContent === en('prepare-discarded', NAME),
      ),
      'the page status line',
    ).toBe(true),
  )
  expect(document.activeElement).toBe(document.getElementById('page-heading'))
})

test('99.18: a done row on the Strata instance profile page re-reads the names and the instance profile (its Configurations table)', async () => {
  const { bff, main } = await instancePage()
  const panel = await panelOf(main)
  const names = bff.to('GET', '/api/profiles/names').length
  const instance = bff.to('GET', `/api/profiles/instance/${PROFILE}`).length
  jobs = [row('done', { profile: PROFILE_NEW })]
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(en('prepare-done', NAME)),
  )
  expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(names)
  expect(
    bff.to('GET', `/api/profiles/instance/${PROFILE}`).length,
    'the instance profile read again',
  ).toBeGreaterThan(instance)
})

test('99.17: a failed Strata row with an unmapped error key and args[0] reads prepare-failed with the manager text', async () => {
  jobs = [
    row('failed', {
      error: { key: 'strata-unmapped-reason', args: ['the manager words'] },
    }),
  ]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(
    en('prepare-failed', NAME, 'the manager words'),
  )
})

test('99.17: a failed Strata row with an unmapped error key and no args reads prepare-failed-unknown', async () => {
  jobs = [row('failed', { error: { key: 'strata-unmapped-reason', args: [] } })]
  const { main } = await instancePage()
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('prepare-failed-unknown', NAME))
})

test('99.17: a failed llama.cpp row with an unmapped error key keeps the generic 48.15 sentence (guard)', async () => {
  jobs = [
    row('failed', {
      engine: 'llama.cpp',
      phase: null,
      error: { key: 'strata-unmapped-reason', args: ['the manager words'] },
    }),
  ]
  const { main } = await listPage()
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  const panel = heading.closest('section') as HTMLElement
  expect(statusOf(panel).textContent).toBe(en('download-failed-unknown', NAME))
})
