// Brief 48 (fe/briefs/48-downloads-and-file-delete.md), slice CM7b: the Download
// panel on the Models list. "48.n" names the criterion here: one test per
// behaviour, the failure answers first. The whole app renders against the fake
// bff (mocked fetch); GET, DELETE /api/downloads are the contract of brief 48,
// section 4. The polls run on fake timers (2 s, brief 48 section B).
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  HF_FILES,
  HF_REPO,
  deferred,
  en,
  fakeBff,
  isHidden,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import { beats, declOf, parts, rulesOf } from './test/css.ts'

const DOWNLOADS = '/api/downloads'
const JOB = 'dl00000001'
const JOB_NAME = 'qwen4-35b'
const JOB_REPO = 'ggml-org/Qwen4-35B-A3B-GGUF'
/** The second job, started after the first one ended (the switch tests). */
const JOB2 = 'dl00000002'
const JOB2_NAME = 'gemma-second'
const JOB2_REPO = 'ggml-org/gemma-second-GGUF'
const FORM_NAME = 'my-gemma'
const DONE = 13207024435
const TOTAL = 52613349376
/** The figures line of DONE of TOTAL: fileSize's GiB and the whole percent. */
const FIGURES = '12.3 GiB of 49.0 GiB (25 %)'

/** The fixture's default quant (llama.cpp's default, with a projector). */
const DEFAULT_INDEX = HF_FILES.indexOf(HF_FILES.find((f) => f.default)!)

/** One job of GET /api/downloads, as the bff answers it (api-contract.md). */
function job(
  state: string,
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    job: JOB,
    state,
    name: JOB_NAME,
    repo: JOB_REPO,
    done: DONE,
    total: TOTAL,
    profile: null,
    error: null,
    ...extra,
  }
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  startAt('#/profiles/model')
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

/** The app at #/profiles/model, the table loaded. */
async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({
    modelProfiles: [
      {
        id: 'Qwen3-27B',
        engine: 'llama.cpp',
        engineAvailable: true,
        enabled: true,
        model: '/var/lib/llama.cpp/models/qwen/Qwen3-27B-Q8_0.gguf',
      },
    ],
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  return { bff, main }
}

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

/** The Download panel: the section of the h2 `downloads-title`. */
async function panelOf(main: HTMLElement): Promise<HTMLElement> {
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  const panel = heading.closest('section')
  expect(panel, 'the h2 sits in a section').not.toBeNull()
  return panel as HTMLElement
}

/** The panel's status paragraph (`role="status"`). (amended by 63 SL.10: the
 * stale-state region is a role=status too, so the paragraph is found by its tag.) */
function statusOf(panel: HTMLElement): HTMLElement {
  return panel.querySelector<HTMLElement>('p[role="status"]') as HTMLElement
}

/** The panel's figures line: the one paragraph with " of " that is not the status. */
function figuresOf(panel: HTMLElement): HTMLElement | undefined {
  const status = statusOf(panel)
  return [...panel.querySelectorAll('p')].find(
    (p) => p !== status && (p.textContent ?? '').includes(' of '),
  )
}

/** The panel's Cancel button, by its text, which changes while it runs. */
function buttonIn(panel: HTMLElement, text: string): HTMLElement {
  return within(panel).getByRole('button', { name: text })
}

/** Opens the form on the Hugging Face choice, picks the default quant, names
 * it and presses the submit (the create that starts a download, CM7a). */
async function startDownload(main: HTMLElement) {
  press(within(main).getByRole('button', { name: en('model-profiles-new') }))
  const form = await within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
  press(
    within(form).getByRole('radio', {
      name: en('model-source-hf'),
    }) as HTMLInputElement,
  )
  const repo = await within(form).findByRole('textbox', {
    name: en('model-profile-hf-repo'),
  })
  fireEvent.change(repo, { target: { value: HF_REPO } })
  press(within(form).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() =>
    expect(quantRadios(form).length, 'the quants are listed').toBeGreaterThan(
      0,
    ),
  )
  press(quantRadios(form)[DEFAULT_INDEX]!)
  fireEvent.change(
    within(form).getByRole('textbox', { name: en('model-profile-name') }),
    { target: { value: FORM_NAME } },
  )
  press(form.querySelector<HTMLElement>('#create-button')!)
}

/** The quants' radios of the open quant fieldset. */
function quantRadios(form: HTMLElement): HTMLInputElement[] {
  const groups = [...form.querySelectorAll('fieldset')].filter(
    (f) =>
      (f.querySelector('legend')?.textContent ?? '').trim() ===
        en('hf-quant-legend') && !isHidden(f),
  )
  expect(groups, 'one open quant fieldset').toHaveLength(1)
  return within(groups[0]!)
    .getAllByRole('radio')
    .map((r) => r as HTMLInputElement)
}

// ── 48.10: running ──────────────────────────────────────────────────────

test('48.10: a running job shows the h2, a status naming it, a progress with its done and total, the figures and Cancel', async () => {
  const { main } = await loaded({ downloads: { jobs: [job('running')] } })
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  const panel = heading.closest('section') as HTMLElement
  expect(panel.classList.contains('download-panel'), 'the panel class').toBe(
    true,
  )
  expect(panel.getAttribute('aria-labelledby'), 'named by its h2').toBe(
    heading.id,
  )
  const status = statusOf(panel)
  expect(status.textContent).toBe(en('download-running', JOB_NAME, JOB_REPO))
  const bar = panel.querySelector('progress')!
  expect(bar, 'a native progress').not.toBeNull()
  expect(bar.getAttribute('aria-labelledby'), 'named by the status').toBe(
    status.id,
  )
  expect(bar.max, 'max is the total').toBe(TOTAL)
  expect(bar.value, 'value is the done').toBe(DONE)
  expect(within(panel).getByText(FIGURES), 'the figures line').toBeTruthy()
  expect(
    buttonIn(panel, en('download-cancel')).classList.contains('secondary'),
    'Cancel is secondary',
  ).toBe(true)
})

// ── 48.11: starting ─────────────────────────────────────────────────────

test('48.11: a running job of total 0 has an indeterminate progress and the starting line', async () => {
  const { main } = await loaded({
    downloads: { jobs: [job('running', { done: 0, total: 0 })] },
  })
  const panel = await panelOf(main)
  const bar = panel.querySelector('progress')!
  expect(bar.hasAttribute('value'), 'no value: indeterminate').toBe(false)
  expect(
    within(panel).getByText(en('download-progress-starting')),
    'the starting line',
  ).toBeTruthy()
})

// ── 48.12: quiet progress ───────────────────────────────────────────────

test('48.12: a poll that moves only the bytes changes the figures and not the status; neither the bar nor the figures are live', async () => {
  let reads = 0
  const { main } = await loaded({
    downloads: () => {
      reads += 1
      return reply(200, {
        jobs: [job('running', { done: DONE + reads * 200000000 })],
      })
    },
  })
  const panel = await panelOf(main)
  const bar = panel.querySelector('progress')!
  const figures = figuresOf(panel)!
  const live = '[aria-live], [role="status"], [role="alert"], [role="log"]'
  expect(bar.closest(live), 'the bar is not live').toBeNull()
  expect(figures.closest(live), 'the figures line is not live').toBeNull()
  const statusBefore = statusOf(panel).textContent
  const figuresBefore = figures.textContent
  await tick()
  await waitFor(() =>
    expect(figuresOf(panel)?.textContent, 'the figures moved').not.toBe(
      figuresBefore,
    ),
  )
  expect(statusOf(panel).textContent, 'the status did not change').toBe(
    statusBefore,
  )
})

// ── 48.13: cancel ───────────────────────────────────────────────────────

test('48.13: Cancel sends DELETE with no query, reads Cancelling and aria-disabled while it runs, then reads the jobs at once', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    downloads: { jobs: [job('running')] },
    downloadCancel: () => gate.promise,
  })
  const panel = await panelOf(main)
  const reads = bff.to('GET', DOWNLOADS).length
  press(buttonIn(panel, en('download-cancel')))
  await waitFor(() =>
    expect(bff.to('DELETE', `${DOWNLOADS}/${JOB}`).length, 'sent').toBe(1),
  )
  const cancelling = buttonIn(panel, en('download-cancelling'))
  expect(cancelling.getAttribute('aria-disabled'), 'aria-disabled').toBe('true')
  await act(async () => {
    gate.resolve(reply(204))
  })
  await waitFor(() =>
    expect(
      bff.to('GET', DOWNLOADS).length,
      'read at once after the 204',
    ).toBeGreaterThan(reads),
  )
})

test('48.13 (focus): the focus stays on Cancel until the state changes, then goes to Discard', async () => {
  let state = 'running'
  const { main } = await loaded({
    downloads: () => reply(200, { jobs: [job(state)] }),
    downloadCancel: () => reply(204),
  })
  const panel = await panelOf(main)
  const cancel = buttonIn(panel, en('download-cancel'))
  press(cancel)
  await tick(100)
  expect(document.activeElement, 'focus on Cancel while running').toBe(
    buttonIn(panel, en('download-cancelling')),
  )
  state = 'cancelled'
  await tick()
  const discard = await within(panel).findByRole('button', {
    name: en('download-discard'),
  })
  await waitFor(() =>
    expect(document.activeElement, 'focus on Discard').toBe(discard),
  )
})

// ── 48.14: cancelled ────────────────────────────────────────────────────

test('48.14: a cancelled job reads its cancelled sentence, with no bar, no figures, and Discard', async () => {
  const { main } = await loaded({ downloads: { jobs: [job('cancelled')] } })
  const panel = await panelOf(main)
  expect(statusOf(panel).textContent).toBe(en('download-cancelled', JOB_NAME))
  expect(panel.querySelector('progress'), 'no bar').toBeNull()
  expect(figuresOf(panel), 'no figures').toBeUndefined()
  expect(
    buttonIn(panel, en('download-discard')).classList.contains('secondary'),
    'Discard is secondary',
  ).toBe(true)
})

// ── 48.15: failed ───────────────────────────────────────────────────────

const FAILURES: Array<[string, Record<string, unknown> | null, string]> = [
  [
    'download-failed takes its one argument as the reason',
    { key: 'download-failed', args: ['a reason from the manager'] },
    en('download-failed', JOB_NAME, 'a reason from the manager'),
  ],
  [
    'models-dir-not-writable',
    { key: 'models-dir-not-writable', args: [] },
    en('download-failed', JOB_NAME, en('download-error-not-writable')),
  ],
  [
    'download-placed-path-refused',
    { key: 'download-placed-path-refused', args: ['/x/y.gguf'] },
    en('download-failed', JOB_NAME, en('download-error-placed', '/x/y.gguf')),
  ],
  [
    'download-account-unusable',
    { key: 'download-account-unusable', args: [] },
    en('download-failed', JOB_NAME, en('download-error-account')),
  ],
  [
    'model-profile-name-taken',
    { key: 'model-profile-name-taken', args: ['qwen4-35b'] },
    en(
      'download-failed',
      JOB_NAME,
      en('download-error-name-taken', 'qwen4-35b'),
    ),
  ],
  [
    'profile-name-taken',
    { key: 'profile-name-taken', args: ['qwen4-35b'] },
    en(
      'download-failed',
      JOB_NAME,
      en('download-error-name-taken', 'qwen4-35b'),
    ),
  ],
  [
    'an unknown key',
    { key: 'something-new', args: [] },
    en('download-failed-unknown', JOB_NAME),
  ],
  ['no error at all', null, en('download-failed-unknown', JOB_NAME)],
]

test.each(FAILURES)(
  '48.15: a failed job reads its sentence for %s, then the next line and Discard',
  async (_label, error, text) => {
    const { main } = await loaded({
      downloads: { jobs: [job('failed', { error })] },
    })
    const panel = await panelOf(main)
    expect(statusOf(panel).textContent).toBe(text)
    expect(
      within(panel).getByText(en('download-failed-next')),
      'the next line',
    ).toBeTruthy()
    expect(
      within(panel).getByRole('button', { name: en('download-discard') }),
    ).toBeTruthy()
  },
)

// ── 48.16: discard ──────────────────────────────────────────────────────

test('48.16: Discard sends discard=1, reads Discarding while it runs, then the panel goes, the list line says so and the focus goes to the page heading', async () => {
  const gate = deferred()
  let discarded = false
  const { bff, main } = await loaded({
    downloads: () => reply(200, { jobs: discarded ? [] : [job('cancelled')] }),
    downloadDiscard: () => gate.promise,
  })
  const panel = await panelOf(main)
  // The panel's effects from the commit that showed the job run before the
  // press (DP1's gap), or a loaded run drops it.
  await act(async () => {})
  press(buttonIn(panel, en('download-discard')))
  await waitFor(() =>
    expect(
      bff.to('DELETE', `${DOWNLOADS}/${JOB}?discard=1`).length,
      'sent with discard=1',
    ).toBe(1),
  )
  await waitFor(() =>
    expect(
      buttonIn(panel, en('download-discarding')).getAttribute('aria-disabled'),
      'aria-disabled',
    ).toBe('true'),
  )
  await act(async () => {
    discarded = true
    gate.resolve(reply(204))
  })
  await waitFor(() =>
    expect(
      within(main).queryByRole('heading', {
        level: 2,
        name: en('downloads-title'),
      }),
      'the panel goes',
    ).toBeNull(),
  )
  const line = await within(main).findByText(en('download-discarded', JOB_NAME))
  expect(line.closest('[role="status"]'), 'the list status line').not.toBeNull()
  await waitFor(() =>
    expect(document.activeElement, 'focus on the page heading').toBe(
      document.getElementById('page-heading'),
    ),
  )
})

// ── 48.17: done ─────────────────────────────────────────────────────────

test('48.17: a job this visit saw running turns done: its sentence, the link to its profile, the names read again, the focus unmoved', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    downloads: () => {
      reads += 1
      return reply(200, {
        jobs: [
          reads === 1
            ? job('running')
            : job('done', { profile: '1ffa699d', done: TOTAL }),
        ],
      })
    },
  })
  const panel = await panelOf(main)
  const rowReads = bff.to('GET', '/api/profiles/model').length
  const before = document.activeElement
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent, 'the done sentence').toBe(
      en('download-done', JOB_NAME),
    ),
  )
  const link = within(panel).getByRole('link', {
    name: en('download-open', JOB_NAME),
  })
  expect(link.getAttribute('href'), 'to the new profile').toBe(
    '#/profiles/model/1ffa699d',
  )
  expect(
    bff.to('GET', '/api/profiles/model').length,
    'names read again',
  ).toBeGreaterThan(rowReads)
  expect(document.activeElement, 'the focus does not move').toBe(before)
  expect(panel.isConnected, 'the panel stays').toBe(true)
})

test('48.17 (the job it shows): a done job this visit did not see running is not shown', async () => {
  const { main } = await loaded({
    downloads: { jobs: [job('done', { profile: '1ffa699d', done: TOTAL })] },
  })
  await tick()
  expect(
    within(main).queryByRole('heading', {
      level: 2,
      name: en('downloads-title'),
    }),
    'no panel for a finished job the visit did not see',
  ).toBeNull()
})

test('48.17 (switch): after done, a running job the next read lists takes the panel: its status, Cancel and polling', async () => {
  let listed: Record<string, unknown>[] = [job('running')]
  const { bff, main } = await loaded({
    downloads: () => reply(200, { jobs: listed }),
    downloadStart: (_body, n) => reply(202, { job: `dl0000000${n + 1}` }),
  })
  const first = await panelOf(main)
  listed = [job('done', { profile: '1ffa699d', done: TOTAL })]
  await tick()
  await waitFor(() =>
    expect(statusOf(first).textContent).toBe(en('download-done', JOB_NAME)),
  )
  listed = [
    job('done', { profile: '1ffa699d', done: TOTAL }),
    job('running', { job: JOB2, name: JOB2_NAME, repo: JOB2_REPO }),
  ]
  await startDownload(main)
  const panel = await panelOf(main)
  await waitFor(() =>
    expect(statusOf(panel).textContent, 'the new job runs').toBe(
      en('download-running', JOB2_NAME, JOB2_REPO),
    ),
  )
  expect(
    within(panel).getByRole('button', { name: en('download-cancel') }),
    'Cancel of the new job',
  ).toBeTruthy()
  const reads = bff.to('GET', DOWNLOADS).length
  await tick()
  expect(
    bff.to('GET', DOWNLOADS).length,
    'the new job is polled',
  ).toBeGreaterThan(reads)
})

// ── 48.18: gone ─────────────────────────────────────────────────────────

test('48.18: a job this visit saw running and no longer listed reads the gone sentence, with no button', async () => {
  let reads = 0
  const { main } = await loaded({
    downloads: () => {
      reads += 1
      return reply(200, { jobs: reads === 1 ? [job('running')] : [] })
    },
  })
  const panel = await panelOf(main)
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(en('download-gone', JOB_NAME)),
  )
  expect(
    within(panel).queryByRole('button', { name: en('download-cancel') }),
    'no Cancel',
  ).toBeNull()
  expect(
    within(panel).queryByRole('button', { name: en('download-discard') }),
    'no Discard',
  ).toBeNull()
})

test('48.18 (switch): after gone, a running job the next read lists takes the panel: its status and Cancel', async () => {
  let listed: Record<string, unknown>[] = [job('running')]
  const { main } = await loaded({
    downloads: () => reply(200, { jobs: listed }),
    downloadStart: (_body, n) => reply(202, { job: `dl0000000${n + 1}` }),
  })
  const first = await panelOf(main)
  listed = []
  await tick()
  await waitFor(() =>
    expect(statusOf(first).textContent).toBe(en('download-gone', JOB_NAME)),
  )
  listed = [job('running', { job: JOB2, name: JOB2_NAME, repo: JOB2_REPO })]
  await startDownload(main)
  const panel = await panelOf(main)
  await waitFor(() =>
    expect(statusOf(panel).textContent, 'the new job runs').toBe(
      en('download-running', JOB2_NAME, JOB2_REPO),
    ),
  )
  expect(
    within(panel).getByRole('button', { name: en('download-cancel') }),
    'Cancel of the new job',
  ).toBeTruthy()
})

// ── 48.19: the answers of the panel's own actions ───────────────────────

test('48.19: a 404 on Cancel shows download-gone in the panel alert and reads the jobs at once', async () => {
  const { bff, main } = await loaded({
    downloads: { jobs: [job('running')] },
    downloadCancel: () => reply(404, { key: 'download-unknown', args: [JOB] }),
  })
  const panel = await panelOf(main)
  const reads = bff.to('GET', DOWNLOADS).length
  press(buttonIn(panel, en('download-cancel')))
  await waitFor(() =>
    expect(within(panel).getByRole('alert').textContent).toBe(
      en('download-gone', JOB_NAME),
    ),
  )
  expect(bff.to('GET', DOWNLOADS).length, 'read at once').toBeGreaterThan(reads)
  expect(
    buttonIn(panel, en('download-cancel')).getAttribute('aria-disabled'),
    'the button active again',
  ).not.toBe('true')
})

test('48.19: a 409 on Discard shows api-download-running in the panel alert and reads the jobs at once', async () => {
  const { bff, main } = await loaded({
    downloads: { jobs: [job('cancelled')] },
    downloadDiscard: () => reply(409, { key: 'download-running', args: [] }),
  })
  const panel = await panelOf(main)
  const reads = bff.to('GET', DOWNLOADS).length
  press(buttonIn(panel, en('download-discard')))
  await waitFor(() =>
    expect(within(panel).getByRole('alert').textContent).toBe(
      en('api-download-running'),
    ),
  )
  expect(bff.to('GET', DOWNLOADS).length, 'read at once').toBeGreaterThan(reads)
})

test('48.19: a 503 on Cancel shows api-client-unavailable in the panel alert and keeps the button active', async () => {
  const { main } = await loaded({
    downloads: { jobs: [job('running')] },
    downloadCancel: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  const panel = await panelOf(main)
  press(buttonIn(panel, en('download-cancel')))
  await waitFor(() =>
    expect(within(panel).getByRole('alert').textContent).toBe(
      en('api-client-unavailable'),
    ),
  )
  expect(
    buttonIn(panel, en('download-cancel')).getAttribute('aria-disabled'),
    'active again',
  ).not.toBe('true')
})

test('48.19: a 504 on Cancel shows request-failed in the panel alert and reads the jobs at once', async () => {
  const { bff, main } = await loaded({
    downloads: { jobs: [job('running')] },
    downloadCancel: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  const panel = await panelOf(main)
  const reads = bff.to('GET', DOWNLOADS).length
  press(buttonIn(panel, en('download-cancel')))
  await waitFor(() =>
    expect(within(panel).getByRole('alert').textContent).toBe(
      en('request-failed'),
    ),
  )
  expect(bff.to('GET', DOWNLOADS).length, 'read at once').toBeGreaterThan(reads)
})

test('48.19: a 403 on Cancel shows session-revoked in the panel alert', async () => {
  const { main } = await loaded({
    downloads: { jobs: [job('running')] },
    downloadCancel: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  const panel = await panelOf(main)
  press(buttonIn(panel, en('download-cancel')))
  await waitFor(() =>
    expect(within(panel).getByRole('alert').textContent).toBe(
      en('session-revoked'),
    ),
  )
})

test('48.19: a 401 on Cancel shows session-ended-retry with a Sign in, and after the dialog closes the focus returns to Cancel', async () => {
  const { main } = await loaded({
    downloads: { jobs: [job('running')] },
    downloadCancel: () => reply(401, { key: 'session-required', args: [] }),
  })
  const panel = await panelOf(main)
  const cancel = buttonIn(panel, en('download-cancel'))
  press(cancel)
  await waitFor(() =>
    expect(within(panel).getByRole('alert').textContent).toContain(
      en('session-ended-retry'),
    ),
  )
  press(within(panel).getByRole('button', { name: en('session-sign-in') }))
  const dialog = await screen.findByRole('dialog', {
    name: en('signin-title'),
  })
  fireEvent.click(
    within(dialog).getByRole('button', { name: en('signin-cancel') }),
  )
  await waitFor(() =>
    expect(screen.queryByRole('dialog'), 'the dialog closed').toBeNull(),
  )
  expect(document.activeElement, 'focus back on Cancel').toBe(cancel)
})

// ── 48.20: poll answers ─────────────────────────────────────────────────

test('48.20: a failed poll keeps the panel as it was, silently, and polling goes on', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    downloads: () => {
      reads += 1
      return reply(
        reads === 2 ? 503 : 200,
        reads === 2
          ? { key: 'client-unavailable', args: [] }
          : { jobs: [job('running')] },
      )
    },
  })
  const panel = await panelOf(main)
  const before = statusOf(panel).textContent
  await tick()
  await waitFor(() =>
    expect(reads, 'the failed poll').toBeGreaterThanOrEqual(2),
  )
  expect(statusOf(panel).textContent, 'the panel as it was').toBe(before)
  expect(within(panel).queryByRole('alert'), 'no alert').toBeNull()
  const after = bff.to('GET', DOWNLOADS).length
  await tick()
  await waitFor(() =>
    expect(bff.to('GET', DOWNLOADS).length, 'polling goes on').toBeGreaterThan(
      after,
    ),
  )
})

test('48.20: a 401 poll stops polling, adds download-poll-stopped with a Sign in, and signs nothing out', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    downloads: () => {
      reads += 1
      return reply(
        reads === 2 ? 401 : 200,
        reads === 2
          ? { key: 'session-required', args: [] }
          : { jobs: [job('running')] },
      )
    },
  })
  const panel = await panelOf(main)
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(en('download-poll-stopped')),
  )
  expect(
    within(panel).getByRole('button', { name: en('session-sign-in') }),
    'a Sign in',
  ).toBeTruthy()
  const stopped = bff.to('GET', DOWNLOADS).length
  await tick(6000)
  expect(bff.to('GET', DOWNLOADS).length, 'no more polls').toBe(stopped)
  expect(bff.to('DELETE', '/api/session').length, 'not signed out').toBe(0)
  expect(panel.isConnected, 'the page stays').toBe(true)
})

test('48.20: after a sign-in from the stopped poll, polling resumes', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    downloads: () => {
      reads += 1
      return reply(
        reads === 2 ? 401 : 200,
        reads === 2
          ? { key: 'session-required', args: [] }
          : { jobs: [job('running')] },
      )
    },
  })
  const panel = await panelOf(main)
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(en('download-poll-stopped')),
  )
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
  await waitFor(() =>
    expect(bff.to('POST', '/api/session').length, 'signed in').toBe(1),
  )
  const stopped = bff.to('GET', DOWNLOADS).length
  await tick()
  await waitFor(() =>
    expect(bff.to('GET', DOWNLOADS).length, 'polling resumes').toBeGreaterThan(
      stopped,
    ),
  )
})

// ── 48.21: layout (CSS as text, the rest is the UX check) ───────────────

test("48.21: the panel keeps the --space-4 padding and margin, and its bar is full width, 0.75rem high, (its surface is 50.5, the bar's track and fill 50.6)", () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const box = css.match(/\.download-panel\s*\{([^}]*)\}/)
  expect(box, 'a .download-panel rule').not.toBeNull()
  const boxBody = box![1]!
  expect(boxBody, 'the --space-4 padding').toMatch(
    /padding:\s*var\(--space-4\)/,
  )
  expect(boxBody, 'the --space-4 margin').toMatch(
    /margin-bottom:\s*var\(--space-4\)/,
  )
  const bar = css.match(/\.download-panel\s+progress\s*\{([^}]*)\}/)
  expect(bar, 'a .download-panel progress rule').not.toBeNull()
  const barBody = bar![1]!
  expect(barBody, 'full width').toMatch(/width:\s*100%/)
  expect(barBody, '0.75rem high').toMatch(/height:\s*0\.75rem/)
})

// ── CM7a review pins ────────────────────────────────────────────────────

test('48.4 (CM7a review): a second 202 in the same visit moves the focus to the Download heading again', async () => {
  const { bff, main } = await loaded({
    downloadStart: (_body, n) => reply(202, { job: `dl0000000${n}` }),
  })
  await startDownload(main)
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  await waitFor(() => expect(document.activeElement).toBe(heading))
  await startDownload(main)
  await waitFor(() =>
    expect(bff.to('POST', DOWNLOADS).length, 'the second start').toBe(2),
  )
  await waitFor(() =>
    expect(document.activeElement, 'focus on the heading again').toBe(heading),
  )
})

test('48.8 (CM7a review): after a 504 the Download panel shows the running job from the jobs read', async () => {
  let reads = 0
  const { main } = await loaded({
    downloads: () => {
      reads += 1
      return reply(200, { jobs: reads > 1 ? [job('running')] : [] })
    },
    downloadStart: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  await startDownload(main)
  const panel = await panelOf(main)
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(
      en('download-running', JOB_NAME, JOB_REPO),
    ),
  )
})

// ── Brief 48 designer review D2, D5, D6, D7 ─────────────────────────────

test('48.16 (brief 48 designer review D2): after a Cancel answered 204 in this visit, Discard of the cancelled job still sends DELETE with discard=1', async () => {
  let state = 'running'
  const { bff, main } = await loaded({
    downloads: () => reply(200, { jobs: [job(state)] }),
    downloadCancel: () => {
      state = 'cancelled'
      return reply(204)
    },
  })
  const panel = await panelOf(main)
  press(buttonIn(panel, en('download-cancel')))
  const discard = await within(panel).findByRole('button', {
    name: en('download-discard'),
  })
  // The Discard button renders with the re-read cancelled state, but the
  // panel clears its Cancelling busy in an effect after that commit; a click
  // before the effect ran is refused. Flush the effects, then press.
  await act(async () => {})
  press(discard)
  await waitFor(
    () =>
      expect(
        bff.to('DELETE', `${DOWNLOADS}/${JOB}?discard=1`).length,
        'sent with discard=1',
      ).toBe(1),
    { timeout: 5000 },
  )
})

test('48.16 (DP1): a Discard pressed in the commit it appears, before the effects ran, is never dropped silently: it sends DELETE discard=1 or the button is aria-disabled', async () => {
  let state = 'running'
  const { bff, main } = await loaded({
    downloads: () => reply(200, { jobs: [job(state)] }),
    downloadCancel: () => {
      state = 'cancelled'
      return reply(204)
    },
  })
  const panel = await panelOf(main)
  // A MutationObserver callback runs as a microtask right after the commit
  // that adds the button, before React's passive effects (which clear busy).
  let pressed: { disabled: string | null } | null = null
  const observer = new MutationObserver(() => {
    const button = within(panel).queryByRole('button', {
      name: en('download-discard'),
    })
    if (button && !pressed) {
      pressed = { disabled: button.getAttribute('aria-disabled') }
      fireEvent.click(button)
    }
  })
  observer.observe(panel, { childList: true, subtree: true })
  press(buttonIn(panel, en('download-cancel')))
  await waitFor(() => expect(pressed, 'Discard appeared').not.toBeNull(), {
    timeout: 5000,
  })
  observer.disconnect()
  await act(async () => {})
  await tick()
  const sent = bff.to('DELETE', `${DOWNLOADS}/${JOB}?discard=1`).length
  expect(
    sent === 1 || pressed!.disabled === 'true',
    `the press sent ${sent} DELETE and the button had aria-disabled=${pressed!.disabled}`,
  ).toBe(true)
})

test('48.8 (brief 48 designer review D5): after a 504 whose jobs read finds no job, no Download panel shows and the focus stays in the form', async () => {
  const { main } = await loaded({
    downloads: { jobs: [] },
    downloadStart: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  await startDownload(main)
  const form = within(main).getByRole('form', {
    name: en('model-profiles-new-title'),
  })
  await within(form).findByText(en('download-start-unknown'))
  await tick()
  expect(
    within(main).queryByRole('heading', {
      level: 2,
      name: en('downloads-title'),
    }),
    'no Download panel',
  ).toBeNull()
  expect(form.contains(document.activeElement), 'the focus in the form').toBe(
    true,
  )
})

test('48.10 (brief 48 designer review D6): the status is one p role="status" that stays mounted: the same node reads the running sentence and then the cancelled one', async () => {
  let state = 'running'
  const { main } = await loaded({
    downloads: () => reply(200, { jobs: [job(state)] }),
  })
  const panel = await panelOf(main)
  const before = statusOf(panel)
  expect(before.tagName, 'a p').toBe('P')
  state = 'cancelled'
  await tick()
  await waitFor(() =>
    expect(statusOf(panel).textContent).toBe(
      en('download-cancelled', JOB_NAME),
    ),
  )
  expect(statusOf(panel), 'the same node').toBe(before)
})

/** The rules of index.css at the top level (outside every at-rule). */
const TOP = rulesOf(
  readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
).filter((r) => !r.inAt)

test('48.21 (brief 48 designer review D7): .download-panel > h2 sets margin-top 0, and wins over the sheet rule that spaces the panel children', () => {
  const heading = TOP.find((r) =>
    parts(r.selector).includes('.download-panel > h2'),
  )
  expect(heading, 'a .download-panel > h2 rule').toBeDefined()
  expect(declOf(heading!.body, 'margin-top'), 'no top margin').toBe('0')
  const spacing = TOP.find((r) =>
    parts(r.selector).includes('.download-panel > * + *'),
  )
  expect(spacing, 'the spacing rule').toBeDefined()
  expect(
    beats('.download-panel > h2', '.download-panel > * + *'),
    'the h2 rule is the more specific',
  ).toBe(true)
})
