// Brief 99 (S8d6a, fe/briefs/99-strata-prepare.md) criteria 99.10 to 99.12 and 99.23
// (the strings), 99.24 (Escape): the start of a prepare, each refusal of the start
// and of the scan. The card itself is in StrataPrepareCard99.test.tsx. Names: `99 99.n:`.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import strings from './strings/en_US.json'
import {
  EN,
  MODEL_PROFILE_ID,
  deferred,
  en,
  quiet,
  reply,
  stubDialog,
} from './test/bff.ts'
import {
  LLAMA,
  LLAMA_NAME,
  LLAMA_RAW,
  addCard,
  build,
  modelPage,
  scanBody,
} from './test/prepare99.tsx'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
})

const PREPARE = '/api/strata/prepare'
const SCANNED = en('prepare-scanned', 'Qwen 3 27B')
/** One refused start or scan, as its status and keyed body. */
type Refusal = { status: number; key: string; args?: string[]; field?: string }
/** The Prepare button of the card. */
const prepareButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('prepare-start') })

// ── 99.10: the request ──────────────────────────────────────────────────

test('99 99.10: Prepare on a model page sends exactly profile, build, name, mtp and vision', async () => {
  const { bff, main } = await modelPage({
    strataScan: () => scanBody([build()]),
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-open') }),
  )
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  await waitFor(() => expect(bff.to('POST', PREPARE)).toHaveLength(1))
  expect(bff.to('POST', PREPARE)[0]!.body).toEqual({
    profile: MODEL_PROFILE_ID,
    build: 0,
    name: 'Qwen 27B',
    mtp: true,
    vision: false,
  })
})

test('99 99.10: from the Add form the request also names the instance profile', async () => {
  const { bff, main } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => reply(202, { job: 'pr00000001' }),
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  await waitFor(() => expect(bff.to('POST', PREPARE)).toHaveLength(1))
  expect(
    Object.keys(bff.to('POST', PREPARE)[0]!.body as object).sort(),
  ).toEqual(['build', 'instanceProfile', 'mtp', 'name', 'profile', 'vision'])
})

test('99 99.10: while the start runs the button reads Starting and the card controls are aria-disabled', async () => {
  const held = deferred()
  const { main } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => held.promise,
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  const starting = await within(main).findByRole('button', {
    name: en('prepare-starting'),
  })
  expect(starting.getAttribute('aria-disabled')).toBe('true')
  expect(
    within(main)
      .getByRole('textbox', { name: en('prepare-name') })
      .getAttribute('aria-disabled'),
  ).toBe('true')
  held.resolve(reply(202, { job: 'pr00000001' }))
})

test('99 99.10: a 202 closes the card, shows the new job in the Download panel and moves the focus to its heading', async () => {
  let started = false
  const job = {
    job: 'pr00000001',
    state: 'running',
    name: LLAMA_NAME,
    repo: '',
    done: 0,
    total: 0,
    profile: LLAMA,
    error: null,
    engine: 'strata',
    phase: null,
  }
  const { main } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => {
      started = true
      return reply(202, { job: 'pr00000001' })
    },
    downloads: () => reply(200, { jobs: started ? [job] : [] }),
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  await waitFor(() =>
    expect(
      within(main).queryByRole('button', { name: en('prepare-start') }),
    ).toBeNull(),
  )
  const heading = await within(main).findByRole('heading', {
    name: en('prepare-panel-title'),
  })
  await waitFor(() => expect(document.activeElement).toBe(heading))
})

test('99 99.10: a 504 client-timeout shows the unconfirmed text in the card and reads the jobs at once', async () => {
  const { bff, main } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  await within(main).findByText(SCANNED)
  await quiet(bff)
  const reads = bff.to('GET', '/api/downloads').length
  fireEvent.click(prepareButton(main))
  await within(main).findByText(en('prepare-start-unknown'))
  await waitFor(() =>
    expect(bff.to('GET', '/api/downloads').length).toBeGreaterThan(reads),
  )
})

test.each<[string, () => Promise<Response>]>([
  ['an answer that is not a job', async () => reply(202, {})],
  ['a network failure', () => Promise.reject(new TypeError('network down'))],
])('99 99.10: %s shows request-failed in the card', async (_label, answer) => {
  const { main } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: answer,
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  await within(main).findByText(en('request-failed'))
})

// ── 99.11: the refusals of the start ────────────────────────────────────

const START_REFUSALS: Array<[string, Refusal, string, boolean]> = [
  [
    '409 name taken, under the name field',
    {
      status: 409,
      key: 'model-profile-name-taken',
      args: [LLAMA_NAME],
      field: 'name',
    },
    en('api-model-profile-name-taken', LLAMA_NAME),
    false,
  ],
  [
    '422 bad name, under the name field',
    {
      status: 422,
      key: 'invalid-model-profile-id',
      args: ['bad name'],
      field: 'name',
    },
    en('api-invalid-model-profile-id', 'bad name'),
    false,
  ],
  [
    '409 download busy',
    { status: 409, key: 'download-busy' },
    en('api-download-busy'),
    false,
  ],
  [
    '422 build unknown, with Scan again',
    { status: 422, key: 'strata-build-unknown' },
    en('api-strata-build-unknown'),
    true,
  ],
  [
    '422 instance profile unknown',
    { status: 422, key: 'strata-instance-profile-unknown', args: ['gone'] },
    en('api-strata-instance-profile-unknown', 'gone'),
    false,
  ],
  [
    '422 files missing, with Scan again',
    { status: 422, key: 'strata-files-missing' },
    en('api-strata-files-missing'),
    true,
  ],
  [
    '422 no model profile named',
    { status: 422, key: 'no-model-profile-named', args: [LLAMA] },
    en('api-no-model-profile-named', LLAMA),
    false,
  ],
  [
    '422 profile names no model file',
    { status: 422, key: 'strata-profile-no-model', args: [LLAMA_NAME] },
    en('api-strata-profile-no-model', LLAMA_NAME),
    false,
  ],
  [
    '422 two backends',
    { status: 422, key: 'strata-backend-ambiguous', args: ['hip, cuda'] },
    en('api-strata-backend-ambiguous', 'hip, cuda'),
    false,
  ],
  [
    '422 model path not absolute',
    { status: 422, key: 'strata-model-path-bad', args: ['relative.gguf'] },
    en('api-strata-model-path-bad', 'relative.gguf'),
    false,
  ],
  [
    '422 unknown engine',
    { status: 422, key: 'unknown-engine', args: ['strata'] },
    en('api-unknown-engine', 'strata'),
    false,
  ],
  [
    '422 scan found nothing',
    {
      status: 422,
      key: 'strata-scan-nothing',
      args: ['strata-scan-why-answer'],
    },
    en('api-strata-scan-nothing', en('strata-scan-why-answer')),
    false,
  ],
  [
    '422 scan failed',
    {
      status: 422,
      key: 'strata-scan-failed',
      args: ['strata-scan-why-exit', '3'],
    },
    en('api-strata-scan-failed', en('strata-scan-why-exit', '3')),
    false,
  ],
  [
    '503 manager unavailable',
    { status: 503, key: 'client-unavailable' },
    en('api-client-unavailable'),
    false,
  ],
  [
    '401 session ended',
    { status: 401, key: 'session-required' },
    en('session-ended-retry'),
    false,
  ],
  [
    '403 not an administrator',
    { status: 403, key: 'session-not-administrator' },
    en('session-revoked'),
    false,
  ],
  [
    '502 manager error',
    { status: 502, key: 'client-other' },
    en('request-failed'),
    false,
  ],
  [
    '400 malformed body',
    { status: 400, key: 'downloads-malformed' },
    en('request-failed'),
    false,
  ],
]

test.each(START_REFUSALS)(
  '99 99.11: a refusal of the start (%s) shows its text in the card and keeps every choice',
  async (_label, refusal, text, retry) => {
    const { bff, main } = await addCard({
      strataScan: () => scanBody([build()]),
      strataPrepare: () =>
        reply(refusal.status, {
          key: refusal.key,
          args: refusal.args ?? [],
          ...(refusal.field ? { field: refusal.field } : {}),
        }),
    })
    await within(main).findByText(SCANNED)
    const name = within(main).getByRole('textbox', {
      name: en('prepare-name'),
    }) as HTMLInputElement
    fireEvent.click(prepareButton(main))
    await within(main).findByText(text)
    expect(bff.to('POST', PREPARE)).toHaveLength(1)
    expect(name.value, 'the typed name is kept').toBe(LLAMA_NAME)
    if (refusal.field) {
      expect(name.getAttribute('aria-invalid')).toBe('true')
      await waitFor(() => expect(document.activeElement).toBe(name))
    } else {
      await waitFor(() =>
        expect(document.activeElement).toBe(prepareButton(main)),
      )
    }
    expect(
      !!within(main).queryByRole('button', { name: en('prepare-scan-again') }),
      'Scan again only where the refusal asks for it',
    ).toBe(retry)
  },
)

// ── 99.12: the refusals of the scan ─────────────────────────────────────

const SCAN_REFUSALS: Array<[string, Refusal, string, boolean]> = [
  [
    '400 malformed profile',
    { status: 400, key: 'model-profiles-malformed' },
    en('request-failed'),
    false,
  ],
  [
    '422 no model profile named',
    { status: 422, key: 'no-model-profile-named', args: [LLAMA] },
    en('api-no-model-profile-named', LLAMA),
    false,
  ],
  [
    '422 profile names no model file',
    { status: 422, key: 'strata-profile-no-model', args: [LLAMA_NAME] },
    en('api-strata-profile-no-model', LLAMA_NAME),
    false,
  ],
  [
    '422 scan failed',
    {
      status: 422,
      key: 'strata-scan-failed',
      args: ['strata-scan-why-exit', '3'],
    },
    en('api-strata-scan-failed', en('strata-scan-why-exit', '3')),
    true,
  ],
  [
    '422 scan found nothing',
    {
      status: 422,
      key: 'strata-scan-nothing',
      args: ['strata-scan-why-answer'],
    },
    en('api-strata-scan-nothing', en('strata-scan-why-answer')),
    true,
  ],
  [
    '503 manager unavailable',
    { status: 503, key: 'client-unavailable' },
    en('api-client-unavailable'),
    true,
  ],
  [
    '401 session ended',
    { status: 401, key: 'session-required' },
    en('session-ended-retry'),
    false,
  ],
  [
    '403 not an administrator',
    { status: 403, key: 'session-not-administrator' },
    en('session-revoked'),
    false,
  ],
  [
    '502 manager error',
    { status: 502, key: 'client-other' },
    en('request-failed'),
    false,
  ],
  [
    '422 unknown engine',
    { status: 422, key: 'unknown-engine', args: ['strata'] },
    en('api-unknown-engine', 'strata'),
    false,
  ],
]

test.each(SCAN_REFUSALS)(
  '99 99.12: a refusal of the scan (%s) shows its text where the builds would be, with Scan again only when it is transient, and never Prepare',
  async (_label, refusal, text, retry) => {
    const { main } = await addCard({
      strataScan: () =>
        reply(refusal.status, { key: refusal.key, args: refusal.args ?? [] }),
    })
    const shown = await within(main).findByText(text)
    expect(shown.closest('[role="alert"]'), 'an alert').not.toBeNull()
    expect(
      !!within(main).queryByRole('button', { name: en('prepare-scan-again') }),
      'Scan again only where the refusal is transient',
    ).toBe(retry)
    expect(
      within(main).queryByRole('button', { name: en('prepare-start') }),
      'Prepare is never drawn on a refusal',
    ).toBeNull()
  },
)

test('99 99.12: a 200 with no build shows the nothing text and at most three problems', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([], ['first', 'second', 'third', 'fourth']),
  })
  await within(main).findByText(en('prepare-nothing'))
  within(main).getByText('third')
  expect(
    within(main).queryByText('fourth'),
    'the fourth is not drawn',
  ).toBeNull()
})

// ── 99.23: the strings are the brief's, in en_US.json ───────────────────

test('99 99.23: every text of brief 99 is a key of en_US.json with the English the brief gives, api-download-busy amended', () => {
  const keys = Object.keys(EN).filter(
    (k) =>
      k.startsWith('prepare-') ||
      k.startsWith('strata-scan-why-') ||
      [
        'api-download-busy',
        'api-strata-build-unknown',
        'api-strata-instance-profile-unknown',
        'api-strata-files-missing',
        'api-strata-profile-no-model',
        'api-strata-backend-ambiguous',
        'api-strata-model-path-bad',
        'api-strata-scan-nothing',
        'api-strata-scan-failed',
      ].includes(k),
  )
  expect(keys.length).toBeGreaterThan(40)
  // Every key that differs, named: the list is empty once the strings file has them all.
  const differs = keys.filter(
    (key) => (strings as Record<string, string>)[key] !== EN[key],
  )
  expect(differs, 'keys missing from en_US.json or with other words').toEqual(
    [],
  )
})

// ── 99.24: Escape ───────────────────────────────────────────────────────

test('99 99.24: Escape closes the Add form when no start runs', async () => {
  const { main, form } = await addCard({
    strataScan: () => scanBody([build()]),
  })
  await within(main).findByText(SCANNED)
  fireEvent.keyDown(form, { key: 'Escape' })
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-models-add-title'),
      }),
    ).toBeNull(),
  )
})

test('99 99.24: Escape does not close the Add form while the start runs', async () => {
  const held = deferred()
  const { main, form } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => held.promise,
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  await within(main).findByRole('button', { name: en('prepare-starting') })
  fireEvent.keyDown(form, { key: 'Escape' })
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-models-add-title'),
    }),
    'the form stays',
  ).not.toBeNull()
  held.resolve(reply(202, { job: 'pr00000001' }))
})

test('99 99.10: while the start is pending the form select cannot change the choice', async () => {
  const held = deferred()
  const { main, select } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => held.promise,
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  await within(main).findByRole('button', { name: en('prepare-starting') })
  const s = select!
  expect(
    s.disabled || s.getAttribute('aria-disabled') === 'true',
    'the select is disabled while the start runs',
  ).toBe(true)
  fireEvent.change(s, { target: { value: LLAMA_RAW } })
  expect(s.value, 'the choice stays').toBe(LLAMA)
  held.resolve(reply(202, { job: 'pr00000001' }))
})

test('99 99.11: after a 401 and a sign-in from the card, the focus goes back to Prepare', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => reply(401, { key: 'session-required', args: [] }),
    signIn: () => reply(200, { user: 'alice' }),
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(prepareButton(main))
  await within(main).findByText(en('session-ended-retry'))
  fireEvent.click(
    within(main).getByRole('button', { name: en('session-sign-in') }),
  )
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  fireEvent.change(
    within(d).getByRole('textbox', { name: en('signin-username') }),
    {
      target: { value: 'alice' },
    },
  )
  fireEvent.change(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    { target: { value: 'hunter2' } },
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(prepareButton(main)))
})
