// Brief 50 (fe/briefs/50-download-and-picker-polish.md), slice CM7f: the create
// form and the Download panel. "50.n" names the criterion here. The fake bff
// (mocked fetch) answers the contract of brief 48, section 4; the geometry of
// 50.2 and 50.4 is the UX check's, what jsdom can pin is the DOM and the ARIA.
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
  type HfFileRow,
} from './test/bff.ts'

const DOWNLOADS = '/api/downloads'
const NAME = 'my-gemma'
const DEFAULT_ROW = HF_FILES.find((f) => f.default)!
const DEFAULT_INDEX = HF_FILES.indexOf(DEFAULT_ROW)
const FOLLOWING = Node.DOCUMENT_POSITION_FOLLOWING

/** The default quant with both sidecars: a projector and the drafter `drafter`. */
function withSidecars(drafter: string): HfFileRow[] {
  return HF_FILES.map((f) =>
    f === DEFAULT_ROW
      ? {
          ...f,
          sidecars: {
            mmproj: 'mmproj-F16.gguf',
            drafter: { kind: 'MTP', file: drafter },
          },
        }
      : f,
  )
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/profiles/model')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The Models list loaded, the create form open on the Hugging Face choice. */
async function openHf(options: BffOptions = {}) {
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
  await waitFor(() => expect(quantRadios(form).length).toBeGreaterThan(0))
  return { bff, main, form }
}

/** The quants' fieldset: the open one whose legend is hf-quant-legend. */
function quantGroup(form: HTMLElement): HTMLElement {
  const open = [...form.querySelectorAll('fieldset')].filter(
    (f) =>
      (f.querySelector('legend')?.textContent ?? '').trim() ===
        en('hf-quant-legend') && !isHidden(f),
  )
  expect(open, 'one open quant fieldset').toHaveLength(1)
  return open[0]!
}

function quantRadios(form: HTMLElement): HTMLInputElement[] {
  const group = quantGroup(form)
  return within(form)
    .getAllByRole('radio')
    .filter((r) => r.closest('fieldset') === group) as HTMLInputElement[]
}

/** The form with one quant picked and the name typed (the trimmed name is sent). */
async function picked(options: BffOptions = {}) {
  const opened = await openHf(options)
  const { form } = opened
  press(quantRadios(form)[DEFAULT_INDEX]!)
  fireEvent.change(
    within(form).getByRole('textbox', { name: en('model-profile-name') }),
    { target: { value: `  ${NAME}  ` } },
  )
  return opened
}

/** The text of every element the `aria-describedby` of `el` names, in order. */
function describedTexts(el: Element): (string | undefined)[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent?.trim())
}

// ── 50.1: the panel shows the start at once ─────────────────────────────

test('50.1: on the 202 the panel shows its heading, the running status with the trimmed name and the repo, an indeterminate bar named by it, the starting line and Cancel, before the first read answers', async () => {
  const read = deferred()
  const { bff, main, form } = await picked({
    downloads: () => read.promise,
  })
  press(form.querySelector<HTMLElement>('#create-button')!)
  await waitFor(() =>
    expect(bff.to('GET', DOWNLOADS), 'the first read is sent').toHaveLength(1),
  )
  const heading = within(main).getByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  const panel = heading.closest('section') as HTMLElement
  // (amended by 63 SL.10: the stale-state region is a role=status too)
  const status = panel.querySelector<HTMLElement>('p[role="status"]')!
  expect(status.textContent, 'the running status').toBe(
    en('download-running', NAME, HF_REPO),
  )
  const bar = panel.querySelector('progress')!
  expect(bar, 'a native progress').not.toBeNull()
  expect(bar.hasAttribute('value'), 'no value: indeterminate').toBe(false)
  expect(bar.getAttribute('aria-labelledby'), 'named by the status').toBe(
    status.id,
  )
  expect(
    within(panel).getByText(en('download-progress-starting')),
    'the starting line',
  ).toBeTruthy()
  press(within(panel).getByRole('button', { name: en('download-cancel') }))
  await waitFor(() =>
    expect(
      bff.calls.filter(
        (c) => c.method === 'DELETE' && c.path === `${DOWNLOADS}/dl00000001`,
      ),
      'Cancel acts on the 202 job',
    ).toHaveLength(1),
  )
  read.resolve(reply(200, { jobs: [] }))
})

// ── 50.2: the sidecar lines sit in the quant group ──────────────────────

test('50.2: the projector and drafter lines sit inside the quants fieldset after its last radio, and the fieldset names them in aria-describedby, projector first', async () => {
  const { form } = await picked({
    hfFiles: withSidecars('mtp/gemma-3-1b-it-MTP-Q8_0.gguf'),
  })
  const group = quantGroup(form)
  const projector = within(group).getByText(
    en('download-with-mmproj', 'mmproj-F16.gguf'),
  )
  const drafter = within(group).getByText(
    en('download-with-drafter', 'MTP', 'gemma-3-1b-it-MTP-Q8_0.gguf'),
  )
  expect(projector.tagName, 'a paragraph').toBe('P')
  expect(drafter.tagName, 'a paragraph').toBe('P')
  const last = quantRadios(form).at(-1)!.closest('label')!
  expect(
    last.compareDocumentPosition(projector) & FOLLOWING,
    'the projector line follows the last quant',
  ).toBeTruthy()
  expect(
    projector.compareDocumentPosition(drafter) & FOLLOWING,
    'the drafter line follows the projector line',
  ).toBeTruthy()
  expect(describedTexts(group), 'the group describes both lines').toEqual([
    en('download-with-mmproj', 'mmproj-F16.gguf'),
    en('download-with-drafter', 'MTP', 'gemma-3-1b-it-MTP-Q8_0.gguf'),
  ])
})

// ── 50.3: the drafter line names the base name ──────────────────────────

test('50.3: the drafter line gives the drafter file base name, without its folder', async () => {
  const { form } = await picked({
    hfFiles: withSidecars('mtp/gemma-3-1b-it-MTP-Q8_0.gguf'),
  })
  const line = within(form).getByText(
    en('download-with-drafter', 'MTP', 'gemma-3-1b-it-MTP-Q8_0.gguf'),
  )
  expect(line.textContent, 'no folder in the line').not.toContain('mtp/')
})

// ── 50.4: the actions come before the status line ───────────────────────

test('50.4: in the New model profile form the Create and Cancel group comes before the status line, the alert and Sign in, in that order', async () => {
  const { form } = await picked({
    downloadStart: () => reply(401, { key: 'session-required', args: [] }),
  })
  press(form.querySelector<HTMLElement>('#create-button')!)
  await waitFor(() =>
    expect(
      form.querySelector('[role="alert"]'),
      'the alert is shown',
    ).not.toBeNull(),
  )
  // The form's own tail: its siblings of div.save-actions. The picker's status
  // line (ModelSource) sits before the actions and must not be matched.
  const actions = form.querySelector('.save-actions')!
  const tail = actions.parentElement!
  const status = tail.querySelector(':scope > p.save-status')!
  const alert = tail.querySelector(':scope > [role="alert"]')!
  const signIn = within(tail).getByRole('button', {
    name: en('session-sign-in'),
  })
  expect(status, 'the form tail has its status line').not.toBeNull()
  expect(
    actions.compareDocumentPosition(status) & FOLLOWING,
    'the status line follows the actions',
  ).toBeTruthy()
  expect(
    status.compareDocumentPosition(alert) & FOLLOWING,
    'the alert follows the status line',
  ).toBeTruthy()
  expect(
    alert.compareDocumentPosition(signIn) & FOLLOWING,
    'Sign in follows the alert',
  ).toBeTruthy()
})

// ── 50.1 review defects (DownloadPanel.tsx) ─────────────────────────────

/** A job of GET /api/downloads, as the bff answers it (api-contract.md). */
function listed(state: string, extra: Record<string, unknown> = {}) {
  return {
    job: 'dl00000001',
    state,
    name: NAME,
    repo: HF_REPO,
    done: 13207024435,
    total: 52613349376,
    profile: null,
    error: null,
    ...extra,
  }
}

/** The form on the Hugging Face choice with a quant picked and the name typed,
 *  opened again on a mounted app (the second start of D2). */
async function startAgain(main: HTMLElement) {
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
  await waitFor(() => expect(quantRadios(form).length).toBeGreaterThan(0))
  press(quantRadios(form)[DEFAULT_INDEX]!)
  fireEvent.change(
    within(form).getByRole('textbox', { name: en('model-profile-name') }),
    { target: { value: NAME } },
  )
  press(form.querySelector<HTMLElement>('#create-button')!)
}

async function panelText(main: HTMLElement): Promise<string> {
  const heading = within(main).getByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  return (heading.closest('section')?.textContent ?? '').replace(/\s+/g, ' ')
}

test('50.1 review D1: a first read that fails leaves the starting panel; the next read shows the job real state, found within a poll', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  try {
    // Only the reads after the 202 count: the page's own read on mount is empty.
    let started = false
    let reads = 0
    const { main } = await picked({
      downloadStart: () => {
        started = true
        return reply(202, { job: 'dl00000001' })
      },
      downloads: () => {
        if (!started) return reply(200, { jobs: [] })
        reads++
        return reads === 1
          ? reply(500, { key: 'client-unavailable', args: [] })
          : reply(200, { jobs: [listed('running')] })
      },
    })
    press(main.querySelector<HTMLElement>('#create-button')!)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10)
    })
    expect(reads, 'the first read after the 202 failed').toBe(1)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(4000)
    })
    expect(reads, 'the panel read again within a poll').toBeGreaterThan(1)
    expect(await panelText(main), 'the running state of the job').toContain(
      en('download-running', NAME, HF_REPO),
    )
  } finally {
    vi.useRealTimers()
  }
})

test('50.1 review D2: a second start whose first read lists its job failed shows that failure, not the starting line', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  try {
    let listing: unknown[] = [listed('running')]
    const { bff, main } = await picked({
      // Each start answers its own job, as the manager does (the second one is dl00000002).
      downloadStart: (_body, n) => reply(202, { job: `dl0000000${n}` }),
      downloads: () => reply(200, { jobs: listing }),
    })
    press(main.querySelector<HTMLElement>('#create-button')!)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10)
    })
    expect(await panelText(main)).toContain(
      en('download-running', NAME, HF_REPO),
    )
    // The first download ends: the list no longer carries its job (gone).
    listing = []
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2500)
    })
    // The second start: a new job, which its first read lists as failed.
    listing = [
      listed('failed', {
        job: 'dl00000002',
        error: { key: 'download-failed', args: ['disk full'] },
      }),
    ]
    await startAgain(main)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(500)
    })
    expect(bff.to('POST', DOWNLOADS), 'the second start was sent').toHaveLength(
      2,
    )
    const text = await panelText(main)
    expect(text, 'not the starting line').not.toContain(
      en('download-progress-starting'),
    )
    expect(text, 'the failure of the new job').toContain(
      en('download-failed', NAME, 'disk full'),
    )
  } finally {
    vi.useRealTimers()
  }
})
