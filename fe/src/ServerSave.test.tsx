// Editing and saving the Server form (fe/briefs/01-server.md, slice 1b:
// section 3, with sections 5.2 to 5.4 and 6): the controls an administrator
// may change, their dependencies, the save bar, the client checks, the PUT
// and every answer to it, and leaving with unsaved changes. The focus a
// confirmed Reload leaves on the page h1 is 2h.4b's 198c. The whole app
// renders at #/profiles/server/default against a fake bff (mocked fetch),
// where brief 16 slice 17a moved the form; "1b.31"
// is the brief's criterion 31. A user's read-only form is 1a's
// (InstancePage.test.tsx).
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, it, test, vi } from 'vitest'
import App from './App.tsx'
import {
  DEVICES,
  INSTANCES,
  before,
  deferred,
  en,
  fakeBff,
  instanceName,
  isHidden,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/profiles/server/default')
  dialogs = stubDialog()
})

afterEach(async () => {
  // A link click queues its hashchange as a task: let it land on this test's
  // page, not on the next test's.
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

/** What a save of serverDoc() sends when nothing was changed (5.4). */
const UNCHANGED = {
  Port: 8580,
  Hostname: 'localhost,10.0.0.9,192.168.1.20',
  OpencodeBaseUrl: null,
  OpencodeApiKey: 'sk-local-123',
  Threads: null,
  ThreadsBatch: 16,
  ModelsMax: null,
  ModelsMemoryMargin: 1024,
  Webui: true,
  WebuiMcpProxy: false,
  LogVerbosity: 3,
  SaveStateOnShutdown: true,
  StateDir: '/data/llama-state',
  RocblasUseHipblaslt: 'off',
  RocmHostMemoryGtt: true,
  RocprofAttach: false,
  CudaAllreduce: 'nccl',
  CudaDisableGraphs: false,
  AttnRotDisable: false,
  MoeCacheDirectIo: null,
}

const REVISION = 'r-1731628800-42'
const PUT = ['PUT', '/api/profiles/server/default'] as const

/** The page with the server form loaded for `options`; admin by default. */
async function loaded(options: BffOptions = {}) {
  const bff = fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  return { bff, main }
}

function group(main: HTMLElement, name: string) {
  return within(within(main).getByRole('group', { name }))
}

/** The text input of a field: in its group, or labelled (Models, Snapshot folder). */
function box(main: HTMLElement, label: string): HTMLInputElement {
  const g = within(main).queryByRole('group', { name: label })
  return (
    g
      ? within(g).getByRole('textbox', { name: label })
      : within(main).getByRole('textbox', { name: label })
  ) as HTMLInputElement
}

function check(main: HTMLElement, field: string, name: string) {
  return group(main, field).getByRole('checkbox', {
    name,
  }) as HTMLInputElement
}

function apiKey(main: HTMLElement): HTMLInputElement {
  return within(main).getByLabelText(en('server-api-key'), {
    selector: 'input',
  }) as HTMLInputElement
}

function show(main: HTMLElement): HTMLElement {
  return group(main, 'API key').getByRole('button', { name: en('field-show') })
}

function select(main: HTMLElement, name: string): HTMLSelectElement {
  return within(main).getByRole('combobox', { name }) as HTMLSelectElement
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

/** Expand all and Collapse all (23 K.14), in the Cards group. */
function controls(main: HTMLElement) {
  const g = within(main).getByRole('group', {
    name: en('cards-controls-label'),
  })
  return {
    expand: within(g).getByRole('button', { name: en('cards-expand-all') }),
    collapse: within(g).getByRole('button', { name: en('cards-collapse-all') }),
  }
}

function discardButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-discard') })
}

/**
 * The save bar's status line: the one live status of the Server section (the
 * header's run status comes before the section's h2, 1c.40).
 */
function status(main: HTMLElement): HTMLElement {
  const all = sectionStatuses(main)
  expect(all, 'one status line once the form is loaded').toHaveLength(1)
  return all[0]!
}

/** The devices read has answered (27 R5.4): its request went out and its loading line is gone. */
async function devicesSettled(
  bff: ReturnType<typeof fakeBff>,
  main: HTMLElement,
): Promise<void> {
  await waitFor(() =>
    expect(
      bff.calls.some(
        (c) => c.method === 'GET' && c.path === '/api/node/devices',
      ),
    ).toBe(true),
  )
  await waitFor(() =>
    expect(within(main).queryByText(en('server-devices-loading'))).toBeNull(),
  )
}

/** The role="status" elements after the Server section's h2. */
function sectionStatuses(main: HTMLElement): HTMLElement[] {
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('server-title'),
  })
  return (
    within(main)
      .queryAllByRole('status')
      // 23 K.14: the Cards group holds a status of its own (empty at rest,
      // CollapsibleCards2.test.tsx): the section's statuses here are the bar's.
      .filter(
        (s) =>
          before(h2, s) &&
          s.closest('[role="group"]')?.getAttribute('aria-label') !==
            en('cards-controls-label') &&
          s
            .closest('fieldset')
            ?.querySelector('legend')
            ?.textContent?.trim() !== en('server-devices'),
      )
  )
}

/** True when the control cannot be used: disabled, or aria-disabled. */
function inactive(el: HTMLElement): boolean {
  return (
    (el as HTMLButtonElement).disabled ||
    el.getAttribute('aria-disabled') === 'true'
  )
}

/** The texts of the elements the control's aria-describedby names. */
function described(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
}

/** Asserts `el` is marked invalid with the error `text` under it. */
function expectError(el: HTMLElement, text: string, what: string) {
  expect(el.getAttribute('aria-invalid'), `${what} aria-invalid`).toBe('true')
  expect(described(el), `${what} aria-describedby`).toContain(text)
  // The element named by aria-describedby that holds the text (two fields
  // can show the same text, so it is found by id, not by text).
  const error = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .find((e) => e !== null && e.textContent === text)
  expect(error, `${what}: the error is shown`).toBeDefined()
  expect(isHidden(error!), `${what}: the error is shown`).toBe(false)
  expect(before(el, error!), `${what}: the error comes after the control`).toBe(
    true,
  )
}

function expectNoError(el: HTMLElement, what: string) {
  expect(el.getAttribute('aria-invalid') ?? 'false', what).toBe('false')
}

/**
 * The bar's alert reads `text` (exact): a role="alert" of its own, after the
 * status line and before the buttons (30a), the status line not holding it.
 */
function expectAlert(main: HTMLElement, text: string, what = text) {
  const el = within(main).getByText(text)
  const alert = el.closest('[role="alert"]')
  expect(alert, `${what} is in role="alert"`).not.toBe(null)
  const line = status(main)
  expect(line.contains(alert), `${what}: not inside the status line`).toBe(
    false,
  )
  expect(
    alert!.contains(line),
    `${what}: the alert does not hold the status line`,
  ).toBe(false)
  expect(before(line, alert!), `${what}: after the status line`).toBe(true)
  expect(before(alert!, discardButton(main)), `${what}: before Discard`).toBe(
    true,
  )
}

/** The bar's alert is not rendered (30a: only while it has text). */
function expectNoAlert(main: HTMLElement, what: string) {
  expect(
    within(main)
      .queryAllByRole('alert')
      .map((a) => a.textContent),
    what,
  ).toEqual([])
}

/** Clicks Save and waits until the PUT was sent (or `n` of them). */
async function save(main: HTMLElement, bff: ReturnType<typeof fakeBff>, n = 1) {
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(n))
}

/** A dirty form: Batch threads changed from 16 to 17 (the Port left the form with 26.16). */
function editPort(main: HTMLElement) {
  type(box(main, 'Batch threads'), '17')
}

function dialog(name: string): HTMLElement {
  const d = screen.getByRole('dialog', { name })
  expect(d.tagName, 'a native <dialog>').toBe('DIALOG')
  expect(dialogs.opened, 'opened with showModal()').toContain(d)
  return d
}

// ── Failure paths first: client checks (1b.31) ──────────────────────────

test('1b.31: failing checks send nothing, mark each field, focus the first and alert in the bar', async () => {
  const { bff, main } = await loaded()
  type(box(main, 'Batch threads'), 'abc')
  type(box(main, 'Batch threads'), '33')
  toggle(main, 'Base URL', en('field-default'))
  type(box(main, 'Base URL'), 'http://gw.example/a;b')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-invalid'))
  expect(bff.to(...PUT)).toHaveLength(0)
  expectError(
    box(main, 'Batch threads'),
    en('field-error-number', '1', '32'),
    'Batch threads',
  )
  expectError(
    box(main, 'Batch threads'),
    en('field-error-number', '1', '32'),
    'Batch threads',
  )
  expectError(
    box(main, 'Base URL'),
    en('field-error-comment-markers'),
    'Base URL',
  )
  // The first marked control in the form's order: Base URL leads the form.
  expect(document.activeElement).toBe(box(main, 'Base URL'))
  expectAlert(main, en('save-invalid'))
  // The status line says only the form's state: still unsaved (30a).
  expect(status(main).textContent).toBe(en('save-unsaved'))
  // Fields that pass are not marked.
  expectNoError(box(main, 'Memory margin'), 'Memory margin')
})

test('1b.31: editing a field clears its error and leaves the others', async () => {
  const { main } = await loaded()
  type(box(main, 'Batch threads'), 'abc')
  toggle(main, 'Base URL', en('field-default'))
  type(box(main, 'Base URL'), 'http://gw.example/a;b')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-invalid'))
  type(box(main, 'Batch threads'), '17')
  expectNoError(box(main, 'Batch threads'), 'Port after the edit')
  expect(
    described(box(main, 'Batch threads')),
    'no error text named by Port any more',
  ).not.toContain(en('field-error-number', '1', '32'))
  expect(
    within(main).queryByText(en('field-error-number', '1', '32')),
  ).toBeNull()
  expectError(
    box(main, 'Base URL'),
    en('field-error-comment-markers'),
    'Base URL still',
  )
  // Editing clears only the field's error, not the bar's alert (30a).
  expectAlert(main, en('save-invalid'), 'the alert after an edit')
})

test('1b.31 (5.4): numbers must be whole and in limits; max 2147483647 says only the minimum', async () => {
  const { bff, main } = await loaded()
  // Max models starts on default: untick it to check its text.
  fireEvent.click(check(main, 'Max models', en('field-default')))
  type(box(main, 'Max models'), '1.5')
  type(box(main, 'Memory margin'), '-1')
  type(box(main, 'Batch threads'), '1e3')
  type(box(main, 'Batch threads'), '+4')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-invalid'))
  expect(bff.to(...PUT)).toHaveLength(0)
  expectError(
    box(main, 'Batch threads'),
    en('field-error-number', '1', '32'),
    'Batch threads',
  )
  expectError(
    box(main, 'Batch threads'),
    en('field-error-number', '1', '32'),
    'Batch threads',
  )
  expectError(
    box(main, 'Max models'),
    en('field-error-number-min', '0'),
    'Max models',
  )
  expectError(
    box(main, 'Memory margin'),
    en('field-error-number-min', '0'),
    'Memory margin',
  )
  expect(document.activeElement).toBe(box(main, 'Batch threads'))
})

test('1b.31 (5.2): an unticked auto leaves the thread box empty and focused, and empty fails the check', async () => {
  const { bff, main } = await loaded()
  fireEvent.click(check(main, 'CPU threads', en('field-auto')))
  const threads = box(main, 'CPU threads')
  expect(threads.disabled).toBe(false)
  expect(threads.value).toBe('')
  expect(document.activeElement).toBe(threads)
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-invalid'))
  expect(bff.to(...PUT)).toHaveLength(0)
  expectError(threads, en('field-error-number', '1', '32'), 'CPU threads')
  await waitFor(() => expect(document.activeElement).toBe(threads))
})

test('1b.31 (5.4): ; and # are refused in Base URL, API key and Snapshot folder; focus on the first', async () => {
  const { bff, main } = await loaded()
  type(box(main, 'Snapshot folder'), '/data/a#b')
  type(apiKey(main), 'sk;1')
  fireEvent.click(check(main, 'Base URL', en('field-default')))
  type(box(main, 'Base URL'), 'http://gw.example.net/#v1')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-invalid'))
  expect(bff.to(...PUT)).toHaveLength(0)
  const markers = en('field-error-comment-markers')
  expectError(box(main, 'Base URL'), markers, 'Base URL')
  expectError(apiKey(main), markers, 'API key')
  expectError(box(main, 'Snapshot folder'), markers, 'Snapshot folder')
  await waitFor(() =>
    expect(document.activeElement).toBe(box(main, 'Base URL')),
  )
})

test('1b.31 (5.4): a field on default, auto, No key or disabled by its switch is not checked', async () => {
  const { bff, main } = await loaded()
  type(box(main, 'Memory margin'), 'abc')
  fireEvent.click(check(main, 'Memory margin', en('field-default')))
  type(apiKey(main), 'sk;1')
  fireEvent.click(check(main, 'API key', en('field-no-key')))
  type(box(main, 'Batch threads'), 'many')
  fireEvent.click(check(main, 'Batch threads', en('field-auto')))
  type(box(main, 'Snapshot folder'), '/data/a#b')
  fireEvent.click(
    check(main, 'Save on shutdown', en('server-save-on-shutdown-toggle')),
  )
  await save(main, bff)
  expect(within(main).queryByText(en('save-invalid'))).toBeNull()
  expect(bff.to(...PUT)[0]!.body).toEqual({
    revision: REVISION,
    values: {
      ...UNCHANGED,
      ModelsMemoryMargin: null,
      OpencodeApiKey: null,
      ThreadsBatch: null,
      SaveStateOnShutdown: false,
      // Disabled by its switch: kept and sent as it is (5.3).
      StateDir: '/data/a#b',
    },
  })
})

// ── Failure paths: answers to the save (1b.34 to 1b.37) ─────────────────

test('1b.34: a 422 naming a field shows its text under that field, focuses it, and alerts in the bar', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['ThreadsBatch', '17', '1', '32'],
        field: 'ThreadsBatch',
      }),
  })
  editPort(main)
  await save(main, bff)
  const text = en(
    'api-not-whole-number-in-range',
    'ThreadsBatch',
    '17',
    '1',
    '32',
  )
  await within(main).findByText(en('save-refused', text))
  expectError(box(main, 'Batch threads'), text, 'Batch threads')
  await waitFor(() =>
    expect(document.activeElement).toBe(box(main, 'Batch threads')),
  )
  expectAlert(main, en('save-refused', text))
  // The edit stays, and the status line says so (30a).
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(status(main).textContent).toBe(en('save-unsaved'))
})

test('29 F3c.5: a 422 that names ModelsDir (an older manager) marks no field: its text goes to the Save bar alert', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, {
        key: 'comment-markers',
        args: ['ModelsDir'],
        field: 'ModelsDir',
      }),
  })
  type(box(main, 'Snapshot folder'), '/srv/state')
  await save(main, bff)
  const text = en('api-comment-markers', 'ModelsDir')
  await within(main).findByText(en('save-refused', text))
  expectAlert(main, en('save-refused', text))
  for (const el of within(main).queryAllByRole('textbox')) {
    expectNoError(el, el.getAttribute('aria-label') ?? 'a textbox')
  }
})

// A 422 with no `field`: the key, the control its fallback names, and the text.
const FALLBACK_CASES: [string, Record<string, unknown>, string, string][] = [
  [
    'not-whole-number-in-range: args[0]',
    {
      key: 'not-whole-number-in-range',
      args: ['ModelsMemoryMargin', '99999', '0', '2147483647'],
    },
    'Memory margin',
    en(
      'api-not-whole-number-in-range',
      'ModelsMemoryMargin',
      '99999',
      '0',
      '2147483647',
    ),
  ],
  [
    'comment-markers: args[0]',
    { key: 'comment-markers', args: ['StateDir'] },
    'Snapshot folder',
    en('api-comment-markers', 'StateDir'),
  ],
  [
    'load-on-startup-over-max: Max models',
    { key: 'load-on-startup-over-max', args: ['3', '2'] },
    'Max models',
    en('api-load-on-startup-over-max', '3', '2'),
  ],
  [
    'load-on-startup-unlimited: Max models',
    { key: 'load-on-startup-unlimited', args: ['2'] },
    'Max models',
    en('api-load-on-startup-unlimited', '2'),
  ],
  // The address refusals (client-address-in-use, client-unresolvable-host) had
  // a fallback to Port and Bind to; the server profile holds neither since
  // brief 26.16, so they are the bar-only answers of the test below.
]

test.each(FALLBACK_CASES)(
  '1b.34 (5.6): a 422 without field goes to the field of the fallback table: %s',
  async (what, body, field, text) => {
    const { bff, main } = await loaded({
      // Max models set, so its textbox is enabled and can take the focus.
      serverProfile: () => reply(200, serverDoc({ ModelsMax: 2 })),
      serverProfileSave: () => reply(422, body),
    })
    fireEvent.click(check(main, 'KV rotation', en('server-kv-rotation-toggle')))
    await save(main, bff)
    await within(main).findByText(en('save-refused', text))
    expectError(box(main, field), text, what)
    await waitFor(() =>
      expect(document.activeElement, what).toBe(box(main, field)),
    )
    expectAlert(main, en('save-refused', text), what)
  },
)

test('1b.34 (5.6, 26.16): the address refusals name no field of this form now, so their text shows only in the bar', async () => {
  const cases: [string, Record<string, unknown>, string][] = [
    [
      'client-unresolvable-host',
      { key: 'client-unresolvable-host', args: ['gpu-box.lan'] },
      en('api-client-unresolvable-host', 'gpu-box.lan'),
    ],
    [
      'client-address-in-use',
      { key: 'client-address-in-use', args: ['coder'] },
      en('api-client-address-in-use', 'coder'),
    ],
  ]
  for (const [what, body, text] of cases) {
    const { bff, main } = await loaded({
      serverProfileSave: () => reply(422, body),
    })
    editPort(main)
    await save(main, bff)
    await within(main).findByText(en('save-refused', text))
    expectAlert(main, en('save-refused', text), what)
    expect(
      main.querySelectorAll('[aria-invalid="true"]'),
      `${what}: no field is marked`,
    ).toHaveLength(0)
    expect(
      within(main).queryAllByRole('group', { name: 'Bind to' }),
      `${what}: no Bind to`,
    ).toHaveLength(0)
    cleanup()
  }
})

test('1b.34: a 422 on a field the form lacks, or with none and no fallback, shows only the bar', async () => {
  const cases: [string, Record<string, unknown>, string][] = [
    [
      'unknown field',
      { key: 'comment-markers', args: ['NoSuchKey'], field: 'NoSuchKey' },
      en('save-refused', en('api-comment-markers', 'NoSuchKey')),
    ],
    [
      'unknown key',
      { key: 'frobnicated', args: ['x'] },
      en('save-refused', en('api-other', 'frobnicated')),
    ],
  ]
  for (const [what, body, text] of cases) {
    const { bff, main } = await loaded({
      serverProfileSave: () => reply(422, body),
    })
    editPort(main)
    await save(main, bff)
    await within(main).findByText(text)
    expectAlert(main, text, what)
    const invalid = [...main.querySelectorAll('[aria-invalid="true"]')]
    expect(
      invalid.map((e) => e.outerHTML),
      `${what}: no field marked`,
    ).toEqual([])
    expect(document.body.textContent, what).not.toContain(en('api-other', 'x'))
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('1b.35: 409 shows server-changed-elsewhere with Reload; the edits stay until Reload is confirmed', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    serverProfile: () =>
      ++reads === 1
        ? reply(200, serverDoc())
        : reply(200, { ...serverDoc({ ThreadsBatch: 20 }), revision: 'r-9' }),
    serverProfileSave: (_body, n) =>
      n === 1
        ? reply(409, { key: 'server-changed-elsewhere', args: [] })
        : reply(200, { revision: 'r-10', running: false }),
  })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('api-server-changed-elsewhere'))
  expectAlert(main, en('api-server-changed-elsewhere'))
  expect(box(main, 'Batch threads').value).toBe('17')
  const reload = within(main).getByRole('button', { name: en('save-reload') })

  // Reload asks first; Keep editing leaves everything as it is.
  fireEvent.click(reload)
  let ask = dialog(en('discard-title'))
  fireEvent.click(within(ask).getByRole('button', { name: en('discard-keep') }))
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(1)
  expect(box(main, 'Batch threads').value).toBe('17')

  // Discard changes reads the file again and shows it, clean.
  fireEvent.click(within(main).getByRole('button', { name: en('save-reload') }))
  ask = dialog(en('discard-title'))
  fireEvent.click(
    within(ask).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(2),
  )
  await waitFor(() => expect(box(main, 'Batch threads').value).toBe('20'))
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  // A confirmed Reload ends the alert; the form is clean (30a).
  expectNoAlert(main, 'after Reload')
  expect(status(main).textContent).toBe('')
  // The next save carries the new revision.
  editPort(main)
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body).toMatchObject({ revision: 'r-9' })
})

test('1b.36: a 401 on save offers Sign in in a dialog; after it the edits are intact and nothing is resent', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: (_body, n) =>
      n === 1
        ? reply(401, { key: 'session-required', args: [] })
        : reply(200, { revision: 'r-2', running: false }),
  })
  editPort(main)
  fireEvent.click(check(main, 'Web UI', en('server-web-ui-toggle')))
  await save(main, bff)
  const ended = await within(main).findByText(en('session-ended'))
  expect(ended.closest('[role="alert"]')).not.toBeNull()
  // The page and its edits stay: no sign-in form in place of the page.
  expect(
    within(main).getByRole('heading', { level: 1, name: 'default' }),
  ).toBeTruthy()
  expect(box(main, 'Batch threads').value).toBe('17')
  const signIn = within(main).getByRole('button', {
    name: en('session-sign-in'),
  })
  fireEvent.click(signIn)

  const d = dialog(en('signin-title'))
  expect(
    within(d).getByRole('heading', { level: 2, name: en('signin-title') }),
  ).toBeTruthy()
  expect(within(d).queryByRole('heading', { level: 1 })).toBeNull()
  // The page's h1 is still the one h1.
  expect(screen.getAllByRole('heading', { level: 1 })).toHaveLength(1)
  type(within(d).getByRole('textbox', { name: en('signin-username') }), 'alice')
  type(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    'hunter2',
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(bff.to('POST', '/api/session')[0]!.body).toEqual({
    username: 'alice',
    password: 'hunter2',
  })
  expect(document.activeElement).toBe(saveButton(main))
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(check(main, 'Web UI', en('server-web-ui-toggle')).checked).toBe(false)
  expect(bff.to(...PUT)).toHaveLength(1)
  expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(1)
  // The sign-in ends the alert; the edits are still unsaved (30a).
  expectNoAlert(main, 'after the sign-in')
  expect(status(main).textContent).toBe(en('save-unsaved'))
  expect(within(main).queryByText(en('server-edits-dropped'))).toBeNull()
  // Saving again is the user's choice, and sends the same revision and edits.
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body).toEqual({
    revision: REVISION,
    values: { ...UNCHANGED, ThreadsBatch: 17, Webui: false },
  })
})

test('1b.36: a failed sign-in in the dialog keeps it open with its alert and the edits', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () => reply(401, { key: 'session-required', args: [] }),
    signIn: () => reply(401, { key: 'session-bad-credentials', args: [] }),
  })
  editPort(main)
  await save(main, bff)
  fireEvent.click(
    await within(main).findByRole('button', { name: en('session-sign-in') }),
  )
  const d = dialog(en('signin-title'))
  type(within(d).getByRole('textbox', { name: en('signin-username') }), 'alice')
  type(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    'wrong',
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  const alert = await within(d).findByText(en('api-session-bad-credentials'))
  expect(alert.closest('[role="alert"]')).not.toBeNull()
  expect(screen.getByRole('dialog', { name: en('signin-title') })).toBe(d)
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(bff.to(...PUT)).toHaveLength(1)
})

/** 1b.37: one test per row, one mount each (as 2h.139 in
 * ModelProfileSave2.test.tsx: the cleanup between rows is the file's afterEach). */
const ANSWERS_37: [string, () => Response | Promise<Response>, string][] = [
  [
    '403',
    () => reply(403, { key: 'client-not-authorized', args: [] }),
    en('api-client-not-authorized'),
  ],
  [
    '503',
    () => reply(503, { key: 'client-unavailable', args: [] }),
    en('api-client-unavailable'),
  ],
  // By key: the status only says it is an error.
  [
    '403 carrying client-unavailable',
    () => reply(403, { key: 'client-unavailable', args: [] }),
    en('api-client-unavailable'),
  ],
  [
    '503 carrying client-not-authorized',
    () => reply(503, { key: 'client-not-authorized', args: [] }),
    en('api-client-not-authorized'),
  ],
  [
    '409 carrying client-unavailable',
    () => reply(409, { key: 'client-unavailable', args: [] }),
    en('api-client-unavailable'),
  ],
  [
    '409 with an unknown key',
    () => reply(409, { key: 'frobnicated', args: [] }),
    en('save-failed'),
  ],
  [
    '200 without running',
    () => reply(200, { revision: 'r-2' }),
    en('save-failed'),
  ],
  ['204', () => reply(204), en('save-failed')],
  [
    '200 with a revision that is not a string',
    () => reply(200, { revision: 2, running: false }),
    en('save-failed'),
  ],
  [
    '500 with a key',
    () => reply(500, { key: 'secret-detail', args: [] }),
    en('save-failed'),
  ],
  [
    'network',
    () => Promise.reject(new TypeError('Failed to fetch')),
    en('save-failed'),
  ],
  ['422 not json', () => reply(422, 'secret-detail'), en('save-failed')],
  ['422 without key', () => reply(422, {}), en('save-failed')],
  ['200 not json', () => reply(200, 'secret-detail'), en('save-failed')],
]

it.each(ANSWERS_37)(
  '1b.37: %s: the key picks the message, not the status; every failure keeps the edits, never the body',
  async (what, answer, text) => {
    const { bff, main } = await loaded({ serverProfileSave: answer })
    editPort(main)
    await save(main, bff)
    await within(main).findByText(text)
    expectAlert(main, text, what)
    expect(document.body.textContent, what).not.toContain('secret-detail')
    expect(box(main, 'Batch threads').value, what).toBe('17')
    expect(
      saveButton(main).getAttribute('aria-disabled') ?? 'false',
      `${what}: still dirty, Save enabled`,
    ).toBe('false')
    expect(within(main).queryByText(en('save-saved')), what).toBeNull()
    expect(status(main).textContent, `${what}: status (30a)`).toBe(
      en('save-unsaved'),
    )
    expect(
      within(main).queryByRole('button', { name: en('save-reload') }),
      `${what}: no Reload`,
    ).toBeNull()
    // Still signed in: the banner keeps Sign out.
    expect(
      within(screen.getByRole('banner')).getByRole('button', {
        name: en('session-sign-out'),
      }),
      what,
    ).toBeTruthy()
  },
)

test('1b reading order of a reply: 401 first, then server-changed-elsewhere, the client-* keys, a check key', async () => {
  const markers = en('api-comment-markers', 'OpencodeBaseUrl')
  const cases: [
    string,
    () => Response,
    string,
    { reload: boolean; field?: string },
  ][] = [
    [
      '401 carrying server-changed-elsewhere',
      () => reply(401, { key: 'server-changed-elsewhere', args: [] }),
      en('session-ended'),
      { reload: false },
    ],
    [
      '409 carrying client-not-authorized',
      () => reply(409, { key: 'client-not-authorized', args: [] }),
      en('api-client-not-authorized'),
      { reload: false },
    ],
    [
      '422 carrying server-changed-elsewhere',
      () => reply(422, { key: 'server-changed-elsewhere', args: [] }),
      en('api-server-changed-elsewhere'),
      { reload: true },
    ],
    [
      '500 carrying client-no-instance',
      () => reply(500, { key: 'client-no-instance', args: [] }),
      en('instance-gone'),
      { reload: false },
    ],
    [
      '400 carrying a check key',
      () =>
        reply(400, {
          key: 'comment-markers',
          args: ['OpencodeBaseUrl'],
          field: 'OpencodeBaseUrl',
        }),
      en('save-refused', markers),
      { reload: false, field: 'Base URL' },
    ],
  ]
  for (const [what, answer, text, { reload, field }] of cases) {
    const { bff, main } = await loaded({ serverProfileSave: answer })
    toggle(main, 'Base URL', en('field-default'))
    type(box(main, 'Base URL'), 'https://gw.example.net')
    await save(main, bff)
    await within(main).findByText(text)
    expectAlert(main, text, what)
    expect(
      within(main).queryByRole('button', { name: en('save-reload') }) !== null,
      `${what}: Reload`,
    ).toBe(reload)
    if (field !== undefined) expectError(box(main, field), markers, what)
    expect(box(main, 'Base URL').value, what).toBe('https://gw.example.net')
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('16 17a.7: client-no-server-profile on the PUT says server-profile-not-found with the id in the bar; the form and its edits stay, dirty', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(404, { key: 'client-no-server-profile', args: ['default'] }),
  })
  editPort(main)
  await save(main, bff)
  const text = en('server-profile-gone')
  await within(main).findByText(text)
  expectAlert(main, text)
  // The page is not replaced: header, section and form stay.
  expect(
    within(main).getByRole('heading', { level: 1, name: 'default' }),
  ).toBeTruthy()
  expect(
    within(main).getByRole('heading', { level: 2, name: en('server-title') }),
  ).toBeTruthy()
  expect(
    within(main).queryByRole('link', { name: en('not-found-home') }),
  ).toBeNull()
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(status(main).textContent).toBe(en('save-unsaved'))
  expect(saveButton(main).getAttribute('aria-disabled') ?? 'false').toBe(
    'false',
  )
  // A new Save asks again.
  await save(main, bff, 2)
})

test('1b.34b: a refusal on Max models with default ticked marks its enabled Default box, not the disabled input, and focuses it', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, { key: 'load-on-startup-over-max', args: ['5', '4'] }),
  })
  editPort(main)
  await save(main, bff)
  const text = en('api-load-on-startup-over-max', '5', '4')
  await within(main).findByText(en('save-refused', text))
  const max = box(main, 'Max models')
  expect(max.disabled).toBe(true)
  // DESIGN 5.2 (ruled 2026-12-11): the Default box is ticked and enabled, so
  // the marks go on it, and the disabled input carries none.
  const def = check(main, 'Max models', en('field-default'))
  expect(def.disabled, 'the Default box is enabled').toBe(false)
  expect(def.checked, 'the Default box is ticked').toBe(true)
  expectError(def, text, 'Max models (Default box, ticked and enabled)')
  expect(max.hasAttribute('aria-invalid'), 'not on the disabled input').toBe(
    false,
  )
  expect(document.activeElement).toBe(def)
})

test('1b.34b: a refusal on a field disabled by its switch marks it and focuses the switch', async () => {
  const cases: [string, Record<string, unknown>, string, string, string][] = [
    [
      'Snapshot folder',
      { SaveStateOnShutdown: false },
      'StateDir',
      'Save on shutdown',
      en('server-save-on-shutdown-toggle'),
    ],
    [
      'Web UI MCP proxy',
      { Webui: false },
      'WebuiMcpProxy',
      'Web UI',
      en('server-web-ui-toggle'),
    ],
  ]
  for (const [field, values, key, switchField, switchName] of cases) {
    const { bff, main } = await loaded({
      serverProfile: () => reply(200, serverDoc(values)),
      serverProfileSave: () =>
        reply(422, { key: 'comment-markers', args: [key], field: key }),
    })
    editPort(main)
    await save(main, bff)
    const text = en('api-comment-markers', key)
    await within(main).findByText(en('save-refused', text))
    const control =
      field === 'Snapshot folder'
        ? box(main, field)
        : check(main, field, en('server-mcp-proxy-toggle'))
    expect((control as HTMLInputElement).disabled, field).toBe(true)
    expectError(control, text, field)
    const toggle = check(main, switchField, switchName)
    await waitFor(() =>
      expect(document.activeElement, `${field}: focus on its switch`).toBe(
        toggle,
      ),
    )
    expect(toggle.checked, `${field}: the switch is not turned on`).toBe(false)
    expect((control as HTMLInputElement).disabled, field).toBe(true)
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('1b.36a: after a 401 the banner and the nav stay; Sign out still asks first', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () => reply(401, { key: 'session-required', args: [] }),
  })
  const nav = screen.getByRole('navigation', { name: en('nav-label') })
  await within(nav).findByRole('link', { name: 'coder' })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('session-ended'))
  const banner = screen.getByRole('banner')
  expect(banner.textContent).toContain(en('session-signed-in-as', 'alice'))
  const signOut = within(banner).getByRole('button', {
    name: en('session-sign-out'),
  })
  expect(
    within(banner).queryByRole('link', { name: en('session-sign-in') }),
  ).toBeNull()
  expect(within(nav).getByRole('link', { name: 'coder' })).toBeTruthy()
  expect(within(nav).getByRole('link', { name: 'default' })).toBeTruthy()
  // Sign out with the edits: the discard dialog first (15, 38).
  signOut.focus()
  fireEvent.click(signOut)
  const d = dialog(en('discard-title'))
  fireEvent.click(within(d).getByRole('button', { name: en('discard-keep') }))
  await act(async () => {})
  expect(bff.to('DELETE', '/api/session')).toHaveLength(0)
  expect(box(main, 'Batch threads').value).toBe('17')
})

test('1b.36a: Escape in the sign-in dialog closes it, focus on the bar Sign in, alert and edits kept, nothing sent', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () => reply(401, { key: 'session-required', args: [] }),
  })
  editPort(main)
  await save(main, bff)
  const signIn = await within(main).findByRole('button', {
    name: en('session-sign-in'),
  })
  fireEvent.click(signIn)
  const d = dialog(en('signin-title'))
  const user = within(d).getByRole('textbox', { name: en('signin-username') })
  type(user, 'alice')
  fireEvent.keyDown(user, { key: 'Escape', code: 'Escape' })
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(document.activeElement).toBe(
    within(main).getByRole('button', { name: en('session-sign-in') }),
  )
  expectAlert(main, en('session-ended'))
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(status(main).textContent).toBe(en('save-unsaved'))
  expect(bff.to('POST', '/api/session')).toHaveLength(0)
  expect(bff.to(...PUT)).toHaveLength(1)
})

test('1b.36a, 1c.43b: a save 401 shows session-ended and the bar Sign in; a sign-in as the same administrator ends them, edits intact, nothing resent', async () => {
  // 17a.10: the run controls stay on the instance page, so the pairing of a
  // run 401 and a save is tested there (1c.43b in Boot.test.tsx); on this
  // page the bar's own Sign in is the only one.
  const { bff, main } = await loaded({
    serverProfileSave: () => reply(401, { key: 'session-required', args: [] }),
    signIn: () => reply(200, { user: 'alice' }),
  })
  editPort(main)
  await save(main, bff)
  expectAlert(main, en('session-ended'))
  const signIns = within(main).getAllByRole('button', {
    name: en('session-sign-in'),
  })
  expect(signIns, "one Sign in: the bar's").toHaveLength(1)
  expect(before(status(main), signIns[0]!), 'in the save bar').toBe(true)
  // The same administrator signs in again from the bar's Sign in.
  fireEvent.click(signIns[0]!)
  const d = dialog(en('signin-title'))
  type(within(d).getByRole('textbox', { name: en('signin-username') }), 'alice')
  type(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    'hunter2',
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(screen.getByRole('banner').textContent, 'the same user').toContain(
    en('session-signed-in-as', 'alice'),
  )
  await waitFor(() =>
    expect(
      within(main).queryAllByRole('button', { name: en('session-sign-in') }),
      'the Sign in went with the sign-in',
    ).toEqual([]),
  )
  expect(
    within(main).queryByText(en('session-ended')),
    'the alert went too',
  ).toBeNull()
  expect(box(main, 'Batch threads').value, 'the edits are intact').toBe('17')
  expect(bff.to(...PUT), 'nothing resent').toHaveLength(1)
})

/** Saves into a 401 and signs in, in the dialog, with the reply `session`. */
async function signInAs(
  session: { user: string },
  serverAnswer: () => Response | Promise<Response> = () =>
    reply(200, serverDoc()),
) {
  let reads = 0
  const { bff, main } = await loaded({
    serverProfile: () =>
      ++reads === 1 ? reply(200, serverDoc()) : serverAnswer(),
    serverProfileSave: () => reply(401, { key: 'session-required', args: [] }),
    signIn: () => reply(200, session),
  })
  editPort(main)
  fireEvent.click(check(main, 'Web UI', en('server-web-ui-toggle')))
  await save(main, bff)
  fireEvent.click(
    await within(main).findByRole('button', { name: en('session-sign-in') }),
  )
  const d = dialog(en('signin-title'))
  type(
    within(d).getByRole('textbox', { name: en('signin-username') }),
    session.user,
  )
  type(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    'hunter2',
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  return { bff, main }
}

/** The role="alert" with `server-edits-dropped`, above the first card. */
function expectDropped(main: HTMLElement) {
  const el = within(main).getByText(en('server-edits-dropped'))
  expect(el.closest('[role="alert"]'), 'role="alert"').not.toBeNull()
  const firstCard = within(main).getByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  expect(before(el, firstCard), 'above the first card').toBe(true)
}

test('1b.36b: a sign-in as another administrator drops the edits, reads the file once and says so', async () => {
  const { bff, main } = await signInAs({ user: 'carol' }, () =>
    reply(200, { ...serverDoc({ ThreadsBatch: 20 }), revision: 'r-9' }),
  )
  const banner = screen.getByRole('banner')
  await waitFor(() =>
    expect(banner.textContent).toContain(en('session-signed-in-as', 'carol')),
  )
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(2),
  )
  await waitFor(() => expect(box(main, 'Batch threads').value).toBe('20'))
  // Clean, editable, the edits gone.
  expect(check(main, 'Web UI', en('server-web-ui-toggle')).checked).toBe(true)
  expect(box(main, 'Batch threads').disabled).toBe(false)
  expect(status(main).textContent).toBe('')
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  expect(within(main).queryByText(en('session-ended'))).toBeNull()
  expectDropped(main)
  expect(document.activeElement).toBe(
    within(main).getByRole('heading', { level: 1, name: 'default' }),
  )
  // Nothing is sent but the read.
  expect(bff.to(...PUT)).toHaveLength(1)
  expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(2)
  // The next save carries the new revision.
  editPort(main)
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body).toMatchObject({ revision: 'r-9' })
})

// "Administrators only" (R3): 43b compares by `user` only, so the sign-in that
// drops the edits is one as another user, and the file it brings shows in the
// editable form, clean, with the save bar (28). The alert is 36b's: above the
// first card, focus on the h1.
test('1b.36b (amended by 108a): a sign-in as another user drops the edits and shows the editable form, the alert above the first card', async () => {
  const { bff, main } = await signInAs({ user: 'bob' })
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(2),
  )
  await waitFor(() => expect(box(main, 'Batch threads').value).toBe('16'))
  const controls = [
    ...main.querySelectorAll<HTMLInputElement>('input, select, textarea'),
  ]
  // The editable form: only the boxes on default or auto are disabled (5.3);
  // amended by 108a: the unset MoE select is disabled by its ticked box too.
  expect(
    controls.filter((c) => c.disabled),
    'editable',
  ).toEqual([
    box(main, 'Base URL'),
    box(main, 'CPU threads'),
    box(main, 'Max models'),
    select(main, en('server-moe-direct-io')),
  ])
  expect(
    within(main).getByRole('button', { name: en('save-button') }),
  ).toBeTruthy()
  expect(main.querySelector('.notice'), 'no read-only Notice').toBeNull()
  expectDropped(main)
  expect(document.activeElement).toBe(
    within(main).getByRole('heading', { level: 1, name: 'default' }),
  )
  expect(bff.to(...PUT)).toHaveLength(1)
})

// 5.6: the sentence says the changes were dropped and the form shows the saved
// settings. Its role clause is gone: every signed-in session configures.
test('1b.36b, 5.6: after a sign-in as another user with dirty edits, the alert reads the new server-edits-dropped sentence', async () => {
  const { main } = await signInAs({ user: 'carol' })
  const dropped = await within(main).findByText(en('server-edits-dropped'))
  expect(dropped.closest('[role="alert"]'), 'role="alert"').not.toBeNull()
  expect(dropped.textContent).toBe(
    'Your unsaved changes were dropped: you signed in with a different account. The form shows the saved settings.',
  )
})

test('1b.36b: the edits-dropped alert stays until the page is left', async () => {
  const { main } = await signInAs({ user: 'carol' })
  await waitFor(() => expectDropped(main))
  fireEvent.click(
    await within(
      screen.getByRole('navigation', { name: en('nav-label') }),
    ).findByRole('link', { name: 'coder' }),
  )
  await within(main).findByRole('heading', { level: 1, name: 'coder' })
  expect(within(main).queryByText(en('server-edits-dropped'))).toBeNull()
  // Back to the profile's page through its list (the nav links go to the
  // instance pages, not to profiles).
  fireEvent.click(navLink(en('nav-server-profiles')))
  await within(main).findByRole('heading', {
    level: 1,
    name: en('server-profiles-title'),
  })
  // The pool's rows arrive with GET /api/profiles/server: the h1 is there
  // while the read is open, so the row is found once the reply landed.
  fireEvent.click(await within(main).findByRole('link', { name: 'default' }))
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  expect(within(main).queryByText(en('server-edits-dropped'))).toBeNull()
})

test('1b.36b (3.1): the edits-dropped alert shows while the file is read again', async () => {
  const gate = deferred()
  const { main } = await signInAs({ user: 'carol' }, () => gate.promise)
  const loading = await within(main).findByText(en('server-loading'))
  // No card yet: the alert is there, above the loading line.
  const dropped = within(main).getByText(en('server-edits-dropped'))
  expect(dropped.closest('[role="alert"]'), 'role="alert"').not.toBeNull()
  expect(before(dropped, loading), 'above the loading line').toBe(true)
  await act(async () => {
    gate.resolve(reply(200, serverDoc()))
  })
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  expectDropped(main)
})

test('1b.36a: the sign-in dialog has a Cancel button after Sign in that closes it and changes nothing', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () => reply(401, { key: 'session-required', args: [] }),
  })
  editPort(main)
  await save(main, bff)
  fireEvent.click(
    await within(main).findByRole('button', { name: en('session-sign-in') }),
  )
  const d = dialog(en('signin-title'))
  const submit = within(d).getByRole('button', { name: en('signin-submit') })
  const cancel = within(d).getByRole('button', {
    name: en('signin-cancel'),
  }) as HTMLButtonElement
  expect(cancel.type, 'type="button": it never submits').toBe('button')
  expect(before(submit, cancel), 'after the Sign in button').toBe(true)
  type(within(d).getByRole('textbox', { name: en('signin-username') }), 'alice')
  fireEvent.click(cancel)
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(document.activeElement).toBe(
    within(main).getByRole('button', { name: en('session-sign-in') }),
  )
  expectAlert(main, en('session-ended'))
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(bff.to('POST', '/api/session')).toHaveLength(0)
  expect(bff.to(...PUT)).toHaveLength(1)
})

test('1b.36a: Cancel is shown only in the dialog, not on the sign-in page', async () => {
  startAt('#/sign-in')
  fakeBff({ session: 'signed-out' })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  expect(
    within(main).queryByRole('button', { name: en('signin-cancel') }),
  ).toBeNull()
})

// ── The save bar (1b.28 to 1b.30) ───────────────────────────────────────

// "Administrators only" (R2): the save bar and the editable form are every signed-in
// session's, not the administrator's alone: the same clean form, the same save bar.
test('1b.28 (amended by 108a; 22 D2.5 as 22 L2.B1 amends it): a signed-in session gets enabled controls (under 5.3) and the save bar at the end of the form, clean', async () => {
  const { bff, main } = await loaded()
  const controls = [
    ...main.querySelectorAll<HTMLInputElement>('input, select, textarea'),
  ]
  expect(controls.length).toBeGreaterThan(20)
  // On load only the boxes on default or auto are disabled (5.3); amended by
  // 108a: the unset MoE select is disabled by its ticked box too.
  expect(controls.filter((c) => c.disabled)).toEqual([
    box(main, 'Base URL'),
    box(main, 'CPU threads'),
    box(main, 'Max models'),
    select(main, en('server-moe-direct-io')),
  ])
  expect(inactive(show(main))).toBe(false)
  // "Administrators only" (5.5): the read-only Notice is gone with its string, so
  // the form holds no Notice of any kind.
  expect(main.querySelector('.notice'), 'no Notice').toBeNull()

  const save = saveButton(main)
  const discard = discardButton(main)
  const line = status(main)
  // The bar closes the form, below the last field (22 L2.B1 moved it to the
  // end of the form, where 1b.28 had it; 22 D2.5 had put it above the first
  // one): status, then Discard, then Save changes.
  const firstField = box(main, 'Batch threads')
  expect(before(firstField, line), 'the bar is below the fields').toBe(true)
  expect(before(line, discard), 'status, then Discard').toBe(true)
  expect(before(discard, save), 'Discard, then Save changes').toBe(true)
  expect(line.textContent).toBe('')
  for (const b of [save, discard]) {
    expect(b.getAttribute('aria-disabled'), b.textContent ?? '').toBe('true')
    // aria-disabled, not disabled: focus never drops (D5.2).
    expect((b as HTMLButtonElement).disabled, b.textContent ?? '').toBe(false)
  }
  // While clean a click does nothing.
  fireEvent.click(save)
  fireEvent.click(discard)
  await act(async () => {})
  expect(bff.to(...PUT)).toHaveLength(0)
  expect(line.textContent).toBe('')
})

// Show is not an edit (5.4), for every session: it arms no beforeunload, and leaving
// the page after it asks nothing.
test('1b.28 (1a, 5.4): Show is not an edit: no beforeunload, leaving asks nothing', async () => {
  const { main } = await loaded()
  const e = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(e)
  expect(e.defaultPrevented, 'beforeunload not armed').toBe(false)
  fireEvent.click(show(main))
  expect(show(main).getAttribute('aria-pressed')).toBe('true')
  expect(apiKey(main).type).toBe('text')
  const link = await within(
    screen.getByRole('navigation', { name: en('nav-label') }),
  ).findByRole('link', { name: 'coder' })
  fireEvent.click(link)
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(
    await within(main).findByRole('heading', { level: 1, name: 'coder' }),
  ).toBeTruthy()
  expect(dialogs.opened, 'no dialog opened').toEqual([])
})

test('1b.29: a changed value makes the form dirty; changing it back makes it clean', async () => {
  const { main } = await loaded()
  const line = status(main)
  editPort(main)
  expect(line.textContent).toBe(en('save-unsaved'))
  for (const b of [saveButton(main), discardButton(main)]) {
    expect(
      b.getAttribute('aria-disabled') ?? 'false',
      b.textContent ?? '',
    ).toBe('false')
  }
  type(box(main, 'Batch threads'), '16')
  expect(line.textContent).toBe('')
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  expect(discardButton(main).getAttribute('aria-disabled')).toBe('true')
  // A switch, a select: the same.
  const webui = check(main, 'Web UI', en('server-web-ui-toggle'))
  fireEvent.click(webui)
  expect(line.textContent).toBe(en('save-unsaved'))
  fireEvent.click(webui)
  expect(line.textContent).toBe('')
  type(select(main, 'Log level'), '5')
  expect(line.textContent).toBe(en('save-unsaved'))
  type(select(main, 'Log level'), '3')
  expect(line.textContent).toBe('')
})

test('1b.29 (5.4): dirty compares the values a save would send, not the raw text', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverDoc({ StateDir: null })),
  })
  const line = status(main)
  // A loaded file with unset switches (RocprofAttach, AttnRotDisable) is clean.
  expect(line.textContent).toBe('')
  // The same number with spaces sends the same value.
  type(box(main, 'Batch threads'), ' 16 ')
  expect(line.textContent).toBe('')
  // Spaces in an unset folder still send null.
  type(box(main, 'Snapshot folder'), '   ')
  expect(line.textContent).toBe('')
  // Text that is not a number differs.
  type(box(main, 'Batch threads'), 'abc')
  expect(line.textContent).toBe(en('save-unsaved'))
})

test('1b.30: Discard puts every control back, keeps the focus on it, empties the status and sends nothing', async () => {
  const { bff, main } = await loaded()
  editPort(main)
  fireEvent.click(check(main, 'Web UI', en('server-web-ui-toggle')))
  type(select(main, 'Log level'), '5')
  fireEvent.click(check(main, 'CPU threads', en('field-auto')))
  type(box(main, 'CPU threads'), '8')
  const discard = discardButton(main)
  discard.focus()
  fireEvent.click(discard)
  expect(box(main, 'Batch threads').value).toBe('16')
  expect(check(main, 'Web UI', en('server-web-ui-toggle')).checked).toBe(true)
  expect(select(main, 'Log level').value).toBe('3')
  expect(check(main, 'CPU threads', en('field-auto')).checked).toBe(true)
  expect(box(main, 'CPU threads').value).toBe('')
  expect(box(main, 'CPU threads').disabled).toBe(true)
  expect(document.activeElement).toBe(discard)
  expect(status(main).textContent).toBe('')
  expect(discard.getAttribute('aria-disabled')).toBe('true')
  expect(bff.calls.filter((c) => c.method !== 'GET')).toEqual([])
})

/** Focuses the box `name` of `field` and clicks it, as a keyboard user does. */
function toggle(main: HTMLElement, field: string, name: string) {
  const c = check(main, field, name)
  c.focus()
  fireEvent.click(c)
  return c
}

test('1b.28a: unticking brings back the text held before the tick; focus stays on the box', async () => {
  const { main } = await loaded()
  // Max models, loaded on default: first the default shown, then the typed text.
  let c = toggle(main, 'Max models', en('field-default'))
  expect(box(main, 'Max models').value).toBe('4')
  expect(document.activeElement, 'Max models: focus stays').toBe(c)
  type(box(main, 'Max models'), '6')
  toggle(main, 'Max models', en('field-default'))
  expect(box(main, 'Max models').value).toBe('4')
  toggle(main, 'Max models', en('field-default'))
  expect(box(main, 'Max models').value).toBe('6')

  // Base URL, loaded on default.
  toggle(main, 'Base URL', en('field-default'))
  type(box(main, 'Base URL'), 'https://gw.example.net')
  toggle(main, 'Base URL', en('field-default'))
  expect(box(main, 'Base URL').value).toBe('http://127.0.0.1:8580/v1')
  c = toggle(main, 'Base URL', en('field-default'))
  expect(box(main, 'Base URL').value).toBe('https://gw.example.net')
  expect(document.activeElement, 'Base URL: focus stays').toBe(c)

  // Memory margin, loaded 1024.
  toggle(main, 'Memory margin', en('field-default'))
  expect(box(main, 'Memory margin').value).toBe('0')
  toggle(main, 'Memory margin', en('field-default'))
  expect(box(main, 'Memory margin').value).toBe('1024')

  // API key: No key empties it; unticking brings the key back.
  type(apiKey(main), 'sk-typed-9')
  toggle(main, 'API key', en('field-no-key'))
  expect(apiKey(main).value).toBe('')
  c = toggle(main, 'API key', en('field-no-key'))
  expect(apiKey(main).value).toBe('sk-typed-9')
  expect(document.activeElement, 'API key: focus stays').toBe(c)

  // CPU threads, loaded on auto: empty, focused; then the typed text.
  toggle(main, 'CPU threads', en('field-auto'))
  expect(box(main, 'CPU threads').value).toBe('')
  expect(document.activeElement).toBe(box(main, 'CPU threads'))
  type(box(main, 'CPU threads'), '8')
  toggle(main, 'CPU threads', en('field-auto'))
  expect(box(main, 'CPU threads').value).toBe('')
  toggle(main, 'CPU threads', en('field-auto'))
  expect(box(main, 'CPU threads').value).toBe('8')

  // Batch threads, loaded 16.
  toggle(main, 'Batch threads', en('field-auto'))
  expect(box(main, 'Batch threads').value).toBe('')
  toggle(main, 'Batch threads', en('field-auto'))
  expect(box(main, 'Batch threads').value).toBe('16')
})

test('1b.28a (5.2): unticking a threads box whose text comes back non-empty focuses it too', async () => {
  const { main } = await loaded()
  // Batch threads, loaded 16: the tick empties it, the untick puts 16 back
  // and moves the focus into the box.
  toggle(main, 'Batch threads', en('field-auto'))
  expect(box(main, 'Batch threads').value).toBe('')
  toggle(main, 'Batch threads', en('field-auto'))
  expect(box(main, 'Batch threads').value).toBe('16')
  expect(document.activeElement, 'Batch threads: focus follows the text').toBe(
    box(main, 'Batch threads'),
  )

  // CPU threads, loaded on auto: unticked to type, then ticked, then unticked.
  if (check(main, 'CPU threads', en('field-auto')).checked) {
    toggle(main, 'CPU threads', en('field-auto'))
  }
  type(box(main, 'CPU threads'), '8')
  toggle(main, 'CPU threads', en('field-auto'))
  expect(box(main, 'CPU threads').value).toBe('')
  toggle(main, 'CPU threads', en('field-auto'))
  expect(box(main, 'CPU threads').value).toBe('8')
  expect(document.activeElement, 'CPU threads: focus follows the text').toBe(
    box(main, 'CPU threads'),
  )
})

test('1b.28a: a field loaded on No key comes back empty', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverDoc({ OpencodeApiKey: null })),
  })
  toggle(main, 'API key', en('field-no-key'))
  expect(apiKey(main).disabled).toBe(false)
  expect(apiKey(main).value).toBe('')
})

test('1b.28a: Discard and a successful save reset the memory to the loaded values', async () => {
  const { bff, main } = await loaded()
  type(box(main, 'Memory margin'), '1025')
  toggle(main, 'Memory margin', en('field-default'))
  fireEvent.click(discardButton(main))
  expect(box(main, 'Memory margin').value).toBe('1024')
  toggle(main, 'Memory margin', en('field-default'))
  toggle(main, 'Memory margin', en('field-default'))
  expect(box(main, 'Memory margin').value, 'after Discard').toBe('1024')

  // Saved on default: the loaded value is now unset, so the default shown.
  type(box(main, 'Memory margin'), '1025')
  toggle(main, 'Memory margin', en('field-default'))
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toMatchObject({
    values: { ModelsMemoryMargin: null },
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  toggle(main, 'Memory margin', en('field-default'))
  expect(box(main, 'Memory margin').value, 'after the save').toBe('0')
})

test('1b.30a: no alert while there is nothing to say; Discard ends one', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(503, { key: 'client-unavailable', args: [] }),
  })
  expectNoAlert(main, 'on load')
  editPort(main)
  expectNoAlert(main, 'dirty')
  await save(main, bff)
  await within(main).findByText(en('api-client-unavailable'))
  // Editing a field does not end it.
  type(box(main, 'Batch threads'), '18')
  expectAlert(main, en('api-client-unavailable'), 'after an edit')
  fireEvent.click(discardButton(main))
  expectNoAlert(main, 'after Discard')
  expect(status(main).textContent).toBe('')
})

test('1b.30a: the next save replaces the alert with its own answer; a successful one ends it', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: (_body, n) =>
      n === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : n === 2
          ? reply(403, { key: 'client-not-authorized', args: [] })
          : reply(200, { revision: 'r-2', running: false }),
  })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('api-client-unavailable'))
  await save(main, bff, 2)
  await within(main).findByText(en('api-client-not-authorized'))
  expect(within(main).queryByText(en('api-client-unavailable'))).toBeNull()
  expectAlert(main, en('api-client-not-authorized'))
  await save(main, bff, 3)
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  expectNoAlert(main, 'after a successful save')
})

test('1b.30a: a Save click that passes the checks clears the alert at once, before the answer', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    serverProfileSave: (_body, n) =>
      n === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : gate.promise,
  })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('api-client-unavailable'))
  await save(main, bff, 2)
  expectNoAlert(main, 'while the second PUT runs')
  expect(status(main).textContent).toBe(en('save-saving'))
  await act(async () => {
    gate.resolve(reply(403, { key: 'client-not-authorized', args: [] }))
  })
  await within(main).findByText(en('api-client-not-authorized'))
})

test('1b.30a: a Save click that fails the client checks replaces the older alert with save-invalid', async () => {
  // Ruling given to the coder: every Save click replaces the previous alert.
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(409, { key: 'server-changed-elsewhere', args: [] }),
  })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('api-server-changed-elsewhere'))
  type(box(main, 'Batch threads'), 'abc')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-invalid'))
  expectAlert(main, en('save-invalid'))
  expect(
    within(main)
      .queryAllByRole('alert')
      .map((a) => a.textContent),
    'only the new alert',
  ).toEqual([en('save-invalid')])
  expect(bff.to(...PUT)).toHaveLength(1)
})

// ── Saving (1b.32, 1b.33) ───────────────────────────────────────────────

test('1b.32: Save sends PUT with the loaded revision and every value, unset ones as null', async () => {
  const { bff, main } = await loaded()
  editPort(main)
  await save(main, bff)
  const [put] = bff.to(...PUT)
  expect(put!.body).toEqual({
    revision: REVISION,
    values: { ...UNCHANGED, ThreadsBatch: 17 },
  })
  // JSON in (api-contract.md): the bff reads a body only as application/json.
  const init = bff.fetch.mock.calls.find(([, i]) => i?.method === 'PUT')![1]!
  expect(new Headers(init.headers).get('content-type') ?? '').toMatch(
    /^application\/json\b/i,
  )
})

test('1b.32: while the PUT runs Save reads save-saving, is aria-disabled and a second click sends nothing', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({ serverProfileSave: () => gate.promise })
  editPort(main)
  const button = saveButton(main)
  fireEvent.click(button)
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
  expect(button.textContent).toBe(en('save-saving'))
  expect(button.getAttribute('aria-disabled')).toBe('true')
  expect((button as HTMLButtonElement).disabled).toBe(false)
  // The status line reads it too (30a).
  expect(status(main).textContent).toBe(en('save-saving'))
  fireEvent.click(button)
  await act(async () => {})
  expect(bff.to(...PUT)).toHaveLength(1)
  await act(async () => {
    gate.resolve(reply(200, { revision: 'r-2', running: false }))
  })
  await waitFor(() => expect(button.textContent).toBe(en('save-button')))
})

test('1b.32: Discard is aria-disabled while the PUT runs and a click does nothing', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({ serverProfileSave: () => gate.promise })
  editPort(main)
  await save(main, bff)
  const discard = discardButton(main)
  expect(discard.getAttribute('aria-disabled')).toBe('true')
  expect((discard as HTMLButtonElement).disabled).toBe(false)
  fireEvent.click(discard)
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(status(main).textContent).toBe(en('save-saving'))
  await act(async () => {
    gate.resolve(reply(200, { revision: 'r-2', running: false }))
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  expect(box(main, 'Batch threads').value).toBe('17')
})

test('1b.33b: edits made while the PUT runs are kept, and the form is dirty against the saved values', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    serverProfileSave: (_body, n) =>
      n === 1 ? gate.promise : reply(200, { revision: 'r-3', running: false }),
  })
  editPort(main)
  await save(main, bff)
  // The fields stay editable while it runs.
  expect(box(main, 'Batch threads').disabled).toBe(false)
  type(box(main, 'Batch threads'), '18')
  await act(async () => {
    gate.resolve(reply(200, { revision: 'r-2', running: false }))
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-unsaved')))
  expect(box(main, 'Batch threads').value, 'what the user typed stays').toBe(
    '18',
  )
  // Back to what was sent is clean: the sent values are the loaded ones.
  type(box(main, 'Batch threads'), '17')
  expect(status(main).textContent).toBe('')
  type(box(main, 'Batch threads'), '18')
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body).toEqual({
    revision: 'r-2',
    values: { ...UNCHANGED, ThreadsBatch: 18 },
  })
})

test('1b.32 (5.4): each field is sent in its typed form', async () => {
  const { bff, main } = await loaded()
  fireEvent.click(check(main, 'Base URL', en('field-default')))
  type(box(main, 'Base URL'), '  https://gw.example.net/v1/  ')
  type(apiKey(main), '')
  fireEvent.click(check(main, 'CPU threads', en('field-auto')))
  type(box(main, 'CPU threads'), ' 8 ')
  fireEvent.click(check(main, 'Batch threads', en('field-auto')))
  // Unticking default keeps the shown default (4) as the value (5.2).
  fireEvent.click(check(main, 'Max models', en('field-default')))
  fireEvent.click(check(main, 'Memory margin', en('field-default')))
  fireEvent.click(check(main, 'Web UI', en('server-web-ui-toggle')))
  type(select(main, 'Log level'), '5')
  type(box(main, 'Snapshot folder'), '  /srv/state  ')
  fireEvent.click(check(main, 'hipBLASLt', en('field-default')))
  fireEvent.click(
    check(main, 'Profiler attach', en('server-profiler-attach-toggle')),
  )
  type(select(main, 'Tensor-split AllReduce'), 'internal')
  fireEvent.click(
    check(main, 'Disable GPU graphs', en('server-gpu-graphs-toggle')),
  )
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toEqual({
    revision: REVISION,
    values: {
      // The address is the instance's (26.14): the form sends what it read.
      Port: 8580,
      Hostname: 'localhost,10.0.0.9,192.168.1.20',
      OpencodeBaseUrl: 'https://gw.example.net',
      OpencodeApiKey: null,
      Threads: 8,
      ThreadsBatch: null,
      ModelsMax: 4,
      ModelsMemoryMargin: null,
      Webui: false,
      WebuiMcpProxy: false,
      LogVerbosity: 5,
      SaveStateOnShutdown: true,
      StateDir: '/srv/state',
      RocblasUseHipblaslt: null,
      // 25 GT2.4: the box shows checked for an unset key, so the save writes true.
      RocmHostMemoryGtt: true,
      RocprofAttach: true,
      CudaAllreduce: 'internal',
      CudaDisableGraphs: true,
      AttnRotDisable: false,
      // 97: the select's default is unset, the key still goes out.
      MoeCacheDirectIo: null,
    },
  })
})

test('1b.32 (5.4): a blank Snapshot folder is sent as null (unset)', async () => {
  const { bff, main } = await loaded()
  type(box(main, 'Snapshot folder'), '  ')
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toEqual({
    revision: REVISION,
    values: { ...UNCHANGED, StateDir: null },
  })
})

test('1b.32 (5.4): No key ticked sends null', async () => {
  const { bff, main } = await loaded()
  fireEvent.click(check(main, 'API key', en('field-no-key')))
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toEqual({
    revision: REVISION,
    values: { ...UNCHANGED, OpencodeApiKey: null },
  })
})

test('1b.33 (26.16, IP6f ruling 2026-11-29): 200 makes the sent values and the new revision the loaded ones; a non-empty running list shows the 26.12 offer in the bar, one Restart per instance by name, and an empty one shows none', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: (_body, n) =>
      n === 1
        ? reply(200, { revision: 'r-2', running: [], notConverged: [] })
        : reply(200, {
            revision: 'r-3',
            running: ['default', 'coder'],
            notConverged: [],
          }),
  })
  const line = status(main)
  editPort(main)
  await save(main, bff)
  await waitFor(() => expect(line.textContent).toBe(en('save-saved')))
  expect(
    within(main).queryAllByRole('button', {
      name: new RegExp(`^${en('restart-offer-button', '').trim()}`),
    }),
    'an empty running list shows no offer',
  ).toHaveLength(0)
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  expect(discardButton(main).getAttribute('aria-disabled')).toBe('true')
  // 17 is now the loaded value: 16 is a change.
  type(box(main, 'Batch threads'), '16')
  expect(line.textContent).toBe(en('save-unsaved'))
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body).toEqual({
    revision: 'r-2',
    values: { ...UNCHANGED, ThreadsBatch: 16 },
  })
  const names = INSTANCES.map((one) => instanceName(one))
  const offers = await waitFor(() => {
    const found = names.map((name) =>
      within(main).getByRole('button', {
        name: en('restart-offer-button', name),
      }),
    )
    return found
  })
  expect(line.textContent, 'the status is not the plain save').not.toBe(
    en('save-saved'),
  )
  const actions = main.querySelector('.save-actions')
  expect(actions, 'the bar has its buttons').not.toBeNull()
  for (const offer of offers) {
    expect(offer.closest('.save-bar'), 'a row of the sticky bar').not.toBeNull()
    expect(before(actions!, offer), 'under the buttons').toBe(true)
  }
  // A save never restarts the server, and the file is not read again.
  expect(bff.calls.filter((c) => c.method === 'POST')).toEqual([])
  expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(1)
})

test('1b.33 (26.16, IP6f ruling): the Restart of the offer restarts that instance', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(200, { revision: 'r-2', running: ['coder'], notConverged: [] }),
  })
  editPort(main)
  await save(main, bff)
  const offer = await within(main).findByRole('button', {
    name: en('restart-offer-button', instanceName(INSTANCES[1]!)),
  })
  fireEvent.click(offer)
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/coder/restart')).toHaveLength(1),
  )
})

test('1b.33: Discard after a save goes back to the saved values', async () => {
  const { bff, main } = await loaded()
  editPort(main)
  await save(main, bff)
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  type(box(main, 'Batch threads'), '20')
  fireEvent.click(discardButton(main))
  expect(box(main, 'Batch threads').value).toBe('17')
})

test('1b.33a: after a 200 the controls show the values sent, focus stays on Save changes, defaults are not read again', async () => {
  const { bff, main } = await loaded()
  type(box(main, 'Batch threads'), '017')
  toggle(main, 'Base URL', en('field-default'))
  type(box(main, 'Base URL'), '  https://gw.example.net/v1/  ')
  type(apiKey(main), '')
  toggle(main, 'CPU threads', en('field-auto'))
  type(box(main, 'CPU threads'), ' 8 ')
  type(box(main, 'Snapshot folder'), '   ')
  const button = saveButton(main)
  button.focus()
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toEqual({
    revision: REVISION,
    values: {
      ...UNCHANGED,
      ThreadsBatch: 17,
      OpencodeBaseUrl: 'https://gw.example.net',
      OpencodeApiKey: null,
      Threads: 8,
      StateDir: null,
    },
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(check(main, 'Base URL', en('field-default')).checked).toBe(false)
  expect(box(main, 'Base URL').value).toBe('https://gw.example.net')
  expect(check(main, 'API key', en('field-no-key')).checked).toBe(true)
  expect(apiKey(main).disabled).toBe(true)
  expect(apiKey(main).value).toBe('')
  expect(box(main, 'CPU threads').value).toBe('8')
  const state = box(main, 'Snapshot folder')
  // Amended by 108a: the saved null is the ticked box, the input shows the default.
  expect(check(main, 'Snapshot folder', en('field-default')).checked).toBe(true)
  expect(state.value).toBe('/var/lib/llama.cpp/state')
  expect(document.activeElement, 'focus stays on Save changes').toBe(
    saveButton(main),
  )
  // The defaults read with the page stay; the file is not read again.
  expect(box(main, 'Max models').value).toBe('4')
  toggle(main, 'Memory margin', en('field-default'))
  expect(box(main, 'Memory margin').value).toBe('0')
  expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(1)
})

test('1b.32 (5.4, 3.1): Base URL loses every trailing / around /v1; a blank one is null and shows the default after the 200', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: (_body, n) =>
      reply(200, { revision: `r-${n + 1}`, running: false }),
  })
  toggle(main, 'Base URL', en('field-default'))
  type(box(main, 'Base URL'), 'https://gw.example.net/v1//')
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toMatchObject({
    values: { OpencodeBaseUrl: 'https://gw.example.net' },
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  type(box(main, 'Base URL'), '   ')
  editPort(main)
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body).toMatchObject({
    values: { OpencodeBaseUrl: null },
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  expect(check(main, 'Base URL', en('field-default')).checked).toBe(true)
  expect(box(main, 'Base URL').value).toBe('http://127.0.0.1:8580/v1')
})

test('1b.32 (5.4, 3.1): the API key is sent as typed; a blank one (only spaces) is null', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: (_body, n) =>
      reply(200, { revision: `r-${n + 1}`, running: false }),
  })
  type(apiKey(main), '  sk-spaced  ')
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toMatchObject({
    values: { OpencodeApiKey: '  sk-spaced  ' },
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  type(apiKey(main), '   ')
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body).toMatchObject({
    values: { OpencodeApiKey: null },
  })
})

test('1b.31 (5.4, 3.1): a number with no limits pair for its key skips the client check', async () => {
  const doc = serverDoc()
  const limits: Record<string, unknown> = { ...doc.limits }
  delete limits.ThreadsBatch
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, { ...doc, limits }),
  })
  type(box(main, 'Batch threads'), '70000')
  await save(main, bff)
  expect(within(main).queryByText(en('save-invalid'))).toBeNull()
  expectNoError(box(main, 'Batch threads'), 'Batch threads')
  expect(bff.to(...PUT)[0]!.body).toMatchObject({
    values: { ThreadsBatch: 70000 },
  })
})

// ── Dependencies (5.3) ──────────────────────────────────────────────────

test('1b 5.3: a default or auto box enables its textbox only while clear', async () => {
  const { main } = await loaded()
  // Ticking default shows the default the API gave, disabled (D5.2).
  fireEvent.click(check(main, 'Memory margin', en('field-default')))
  expect(box(main, 'Memory margin').disabled).toBe(true)
  expect(box(main, 'Memory margin').value).toBe('0')
  // Unticking keeps the shown text as the starting value (5.2).
  fireEvent.click(check(main, 'Max models', en('field-default')))
  expect(box(main, 'Max models').disabled).toBe(false)
  expect(box(main, 'Max models').value).toBe('4')
  fireEvent.click(check(main, 'Base URL', en('field-default')))
  expect(box(main, 'Base URL').disabled).toBe(false)
  expect(box(main, 'Base URL').value).toBe('http://127.0.0.1:8580/v1')
  fireEvent.click(check(main, 'Memory margin', en('field-default')))
  expect(box(main, 'Memory margin').disabled).toBe(false)
  // Unticking brings back the text held before the tick (28a).
  expect(box(main, 'Memory margin').value).toBe('1024')
  fireEvent.click(check(main, 'Batch threads', en('field-auto')))
  expect(box(main, 'Batch threads').disabled).toBe(true)
})

test('1b 5.3: No key disables the API key and Show while ticked', async () => {
  const { main } = await loaded()
  const noKey = check(main, 'API key', en('field-no-key'))
  fireEvent.click(noKey)
  expect(apiKey(main).disabled).toBe(true)
  expect(inactive(show(main))).toBe(true)
  fireEvent.click(noKey)
  expect(apiKey(main).disabled).toBe(false)
  expect(inactive(show(main))).toBe(false)
})

test('1b 5.3: a file with no key loads with the API key and Show disabled for an administrator', async () => {
  const { main } = await loaded({
    serverProfile: () =>
      reply(
        200,
        serverDoc({
          OpencodeApiKey: null,
          Webui: false,
          SaveStateOnShutdown: false,
        }),
      ),
  })
  expect(apiKey(main).disabled).toBe(true)
  expect(inactive(show(main))).toBe(true)
  expect(
    check(main, 'Web UI MCP proxy', en('server-mcp-proxy-toggle')).disabled,
  ).toBe(true)
  expect(box(main, 'Snapshot folder').disabled).toBe(true)
})

test('1b 5.3: MCP proxy follows Web UI and Snapshot folder follows Save on shutdown; values kept and sent', async () => {
  const { bff, main } = await loaded()
  const proxy = check(main, 'Web UI MCP proxy', en('server-mcp-proxy-toggle'))
  fireEvent.click(proxy)
  expect(proxy.checked).toBe(true)
  fireEvent.click(check(main, 'Web UI', en('server-web-ui-toggle')))
  expect(proxy.disabled).toBe(true)
  expect(proxy.checked).toBe(true)
  fireEvent.click(
    check(main, 'Save on shutdown', en('server-save-on-shutdown-toggle')),
  )
  expect(box(main, 'Snapshot folder').disabled).toBe(true)
  expect(box(main, 'Snapshot folder').value).toBe('/data/llama-state')
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toEqual({
    revision: REVISION,
    values: {
      ...UNCHANGED,
      Webui: false,
      WebuiMcpProxy: true,
      SaveStateOnShutdown: false,
      StateDir: '/data/llama-state',
    },
  })
})

// ── An unset switch shows the configurator's default (5.2) ──────────────

/**
 * The switches as the shipped server@default.ini leaves them: no line for
 * any of them, so every one is null in the document.
 */
const SWITCHES_UNSET = {
  Webui: null,
  WebuiMcpProxy: null,
  SaveStateOnShutdown: null,
  RocmHostMemoryGtt: null,
  RocprofAttach: null,
  CudaDisableGraphs: null,
  AttnRotDisable: null,
}

test('1b 5.2: a file with every switch unset loads clean for an administrator', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverDoc(SWITCHES_UNSET)),
  })
  expect(check(main, 'Web UI', en('server-web-ui-toggle')).checked).toBe(true)
  expect(status(main).textContent).toBe('')
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  expect(discardButton(main).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(saveButton(main))
  await act(async () => {})
  expect(bff.to(...PUT)).toHaveLength(0)
})

test('1b 5.2: a save after an unrelated edit sends Webui true for an unset Web UI, the unset Host memory as GTT true (25 GT2.3), the other unset switches false', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverDoc(SWITCHES_UNSET)),
  })
  editPort(main)
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body).toEqual({
    revision: REVISION,
    values: {
      ...UNCHANGED,
      ThreadsBatch: 17,
      Webui: true,
      WebuiMcpProxy: false,
      SaveStateOnShutdown: false,
      // 25 GT2.3: an unset Host memory as GTT is on, so its save is true.
      RocmHostMemoryGtt: true,
      RocprofAttach: false,
      CudaDisableGraphs: false,
      AttnRotDisable: false,
    },
  })
})

test('1b 5.3: with Web UI unset (ticked) the MCP proxy is enabled for an administrator, and follows Web UI', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverDoc(SWITCHES_UNSET)),
  })
  const proxy = check(main, 'Web UI MCP proxy', en('server-mcp-proxy-toggle'))
  expect(proxy.disabled).toBe(false)
  expect(proxy.checked).toBe(false)
  fireEvent.click(check(main, 'Web UI', en('server-web-ui-toggle')))
  expect(proxy.disabled).toBe(true)
})

// ── Leaving with unsaved changes (1b.38) ────────────────────────────────

/** Edits, then follows `link` (focused first, as a keyboard user does). */
function leaveBy(main: HTMLElement, link: HTMLElement) {
  editPort(main)
  link.focus()
  fireEvent.click(link)
}

function navLink(name: string): HTMLElement {
  return within(
    screen.getByRole('navigation', { name: en('nav-label') }),
  ).getByRole('link', { name })
}

function productLink(): HTMLElement {
  return within(screen.getByRole('banner')).getByRole('link', {
    name: en('app-name'),
  })
}

test('1b.38: following a nav link while dirty asks first; Keep editing stays, focus back on the link', async () => {
  const { main } = await loaded()
  await within(
    screen.getByRole('navigation', { name: en('nav-label') }),
  ).findByRole('link', { name: 'coder' })
  const link = navLink(en('nav-overview'))
  leaveBy(main, link)
  const d = dialog(en('discard-title'))
  expect(within(d).getByText(en('discard-description'))).toBeTruthy()
  const keep = within(d).getByRole('button', { name: en('discard-keep') })
  const confirm = within(d).getByRole('button', {
    name: en('discard-confirm'),
  })
  expect(before(keep, confirm)).toBe(true)
  expect(document.activeElement).toBe(keep)
  expect(window.location.hash).toBe('#/profiles/server/default')
  fireEvent.click(keep)
  expect(screen.queryByRole('dialog')).toBeNull()
  // A link click navigates in a task of its own: let it land if it was not held.
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(window.location.hash).toBe('#/profiles/server/default')
  expect(
    within(main).getByRole('heading', { level: 1, name: 'default' }),
  ).toBeTruthy()
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(document.activeElement).toBe(link)
})

test('1b.38: Discard changes goes on to the link', async () => {
  const { main } = await loaded()
  const link = await within(
    screen.getByRole('navigation', { name: en('nav-label') }),
  ).findByRole('link', { name: 'coder' })
  leaveBy(main, link)
  const d = dialog(en('discard-title'))
  fireEvent.click(
    within(d).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() => expect(window.location.hash).toBe('#/instances/coder'))
  expect(
    await within(main).findByRole('heading', { level: 1, name: 'coder' }),
  ).toBeTruthy()
  expect(screen.queryByRole('dialog')).toBeNull()
  // The dropped edits leave nothing behind: the next page is clean. (17a.10:
  // the instance page shows the Server profile section, not the form.)
  await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-title'),
  })
  fireEvent.click(navLink(en('nav-overview')))
  expect(screen.queryByRole('dialog'), 'the next link asks nothing').toBeNull()
  expect(
    await within(main).findByRole('heading', {
      level: 1,
      name: en('overview-title'),
    }),
  ).toBeTruthy()
})

test('1b.38: the product link asks too, and Discard changes lands on the Overview', async () => {
  const { main } = await loaded()
  leaveBy(main, productLink())
  const d = dialog(en('discard-title'))
  expect(window.location.hash).toBe('#/profiles/server/default')
  fireEvent.click(
    within(d).getByRole('button', { name: en('discard-confirm') }),
  )
  expect(
    await within(main).findByRole('heading', {
      level: 1,
      name: en('overview-title'),
    }),
  ).toBeTruthy()
})

test('1b.38 (1a.15): Sign out while dirty asks first; Keep sends nothing, Discard signs out', async () => {
  const { bff, main } = await loaded()
  const signOut = within(screen.getByRole('banner')).getByRole('button', {
    name: en('session-sign-out'),
  })
  leaveBy(main, signOut)
  let d = dialog(en('discard-title'))
  fireEvent.click(within(d).getByRole('button', { name: en('discard-keep') }))
  await act(async () => {})
  expect(bff.to('DELETE', '/api/session')).toHaveLength(0)
  expect(document.activeElement).toBe(signOut)
  fireEvent.click(signOut)
  d = dialog(en('discard-title'))
  fireEvent.click(
    within(d).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() => expect(bff.to('DELETE', '/api/session')).toHaveLength(1))
  // 09 S1a.11: Discard signs out and lands on the sign-in page; 09 S1a.4: the
  // banner offers no Sign in signed out.
  const banner = screen.getByRole('banner')
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  expect(
    within(banner).queryByRole('link', { name: en('session-sign-in') }),
    'no Sign in in the banner',
  ).toBeNull()
})

test('1b.38a: Escape in the dialog opened by a link is Keep editing, focus back on the link', async () => {
  const { main } = await loaded()
  const link = navLink(en('nav-overview'))
  leaveBy(main, link)
  const d = dialog(en('discard-title'))
  fireEvent.keyDown(
    within(d).getByRole('button', { name: en('discard-keep') }),
    { key: 'Escape', code: 'Escape' },
  )
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(window.location.hash).toBe('#/profiles/server/default')
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(document.activeElement).toBe(link)
  // The dialog opens again on the next try.
  fireEvent.click(link)
  expect(dialog(en('discard-title'))).toBeTruthy()
})

test('1b.38a: Escape in the dialog opened by Sign out or Reload changes nothing, focus back on that control', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(409, { key: 'server-changed-elsewhere', args: [] }),
  })
  const escape = (d: HTMLElement) =>
    fireEvent.keyDown(
      within(d).getByRole('button', { name: en('discard-keep') }),
      { key: 'Escape', code: 'Escape' },
    )
  const signOut = within(screen.getByRole('banner')).getByRole('button', {
    name: en('session-sign-out'),
  })
  leaveBy(main, signOut)
  escape(dialog(en('discard-title')))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(document.activeElement, 'back on Sign out').toBe(signOut)
  expect(bff.to('DELETE', '/api/session')).toHaveLength(0)

  await save(main, bff)
  const reload = await within(main).findByRole('button', {
    name: en('save-reload'),
  })
  reload.focus()
  fireEvent.click(reload)
  escape(dialog(en('discard-title')))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(document.activeElement, 'back on Reload').toBe(
    within(main).getByRole('button', { name: en('save-reload') }),
  )
  expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(1)
  expect(box(main, 'Batch threads').value).toBe('17')
  expectAlert(main, en('api-server-changed-elsewhere'))
  expect(window.location.hash).toBe('#/profiles/server/default')
})

test('1b.38: the beforeunload handler also sets returnValue to true', async () => {
  const { main } = await loaded()
  editPort(main)
  const e = new Event('beforeunload', { cancelable: true })
  let returned: unknown = undefined
  Object.defineProperty(e, 'returnValue', {
    get: () => returned,
    set: (v: unknown) => {
      returned = v
    },
  })
  window.dispatchEvent(e)
  expect(e.defaultPrevented).toBe(true)
  expect(returned).toBe(true)
})

test('1b.38: leaving a clean form asks nothing', async () => {
  const { main } = await loaded()
  fireEvent.click(navLink(en('nav-overview')))
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(
    await within(main).findByRole('heading', {
      level: 1,
      name: en('overview-title'),
    }),
  ).toBeTruthy()
})

test('1b.38: beforeunload is armed only while the form is dirty', async () => {
  const unloadBlocked = () => {
    const e = new Event('beforeunload', { cancelable: true })
    window.dispatchEvent(e)
    return e.defaultPrevented
  }
  const { bff, main } = await loaded()
  expect(unloadBlocked(), 'clean on load').toBe(false)
  editPort(main)
  expect(unloadBlocked(), 'dirty').toBe(true)
  fireEvent.click(discardButton(main))
  expect(unloadBlocked(), 'after Discard').toBe(false)
  editPort(main)
  await save(main, bff)
  await waitFor(() => expect(status(main).textContent).toBe(en('save-saved')))
  expect(unloadBlocked(), 'after a save').toBe(false)
  editPort(main)
  type(box(main, 'Batch threads'), '20')
  cleanup()
  expect(unloadBlocked(), 'after the page is gone').toBe(false)
})

// 1b.39 (Ctrl+S and Cmd+S left to the browser) went with brief 24 A8.1: the
// bar's Save is pressed by them now, pinned for every page with the bar in
// SaveShortcut24.test.tsx.

// ── Keyboard, focus and live regions (section 6) ────────────────────────

test('1b 6: the save bar status is one live region, present before its text changes', async () => {
  const { bff, main } = await loaded()
  const line = status(main)
  expect(line.textContent).toBe('')
  editPort(main)
  expect(status(main)).toBe(line)
  expect(line.textContent).toBe(en('save-unsaved'))
  await save(main, bff)
  await waitFor(() => expect(line.textContent).toBe(en('save-saved')))
  expect(status(main)).toBe(line)
})

test('1b 6 (amended by 108a; 22 D2.5 as 22 L2.B1 amends it, 22 D4.10, 22 D4.30): Tab reaches the back link and the Used by link, then the enabled controls field by field, and the bar’s Discard, Save changes and Delete last', async () => {
  const { bff, main } = await loaded({
    devices: DEVICES,
    // 28 V2b.3: the Used by link says the instance profile's name.
    profileNames: {
      server: {},
      instance: { default: 'Main profile' },
      model: {},
    },
  })
  await devicesSettled(bff, main)
  const nav = screen.getByRole('navigation', { name: en('nav-label') })
  await within(nav).findByRole('link', { name: 'coder' })
  const about = (label: string) =>
    within(main).getByRole('button', { name: `${en('field-about')} ${label}` })
  // 23 K.1, K.14: the Cards group, then each card's toggle before its fields.
  const toggle = (titleKey: string) =>
    within(main).getByRole('button', { name: en(titleKey) })
  const expected: [string, HTMLElement][] = [
    // 17a.5: on this page the stops open with the back link and the Used by
    // row; the run buttons and Start at boot stayed on the instance page.
    [
      'All server profiles',
      within(main).getByRole('link', { name: en('server-profile-back') }),
    ],
    // 28 V2d: the h1's Edit name pencil stands right after the back link.
    [
      'Edit name',
      within(main).getByRole('button', { name: en('profile-name-edit') }),
    ],
    ['Used by link', within(main).getByRole('link', { name: 'Main profile' })],
    // 26.16: no Port and no Bind to, the address is the instance's.
    ['Expand all', controls(main).expand],
    ['Collapse all', controls(main).collapse],
    ['Network toggle', toggle('server-network')],
    ['About Base URL', about('Base URL')],
    ['Base URL default', check(main, 'Base URL', en('field-default'))],
    ['About API key', about('API key')],
    ['No key', check(main, 'API key', en('field-no-key'))],
    ['API key', apiKey(main)],
    ['Show', show(main)],
    ['Resources toggle', toggle('server-resources')],
    // 27 R5.10: the checked GPUs radio is the card's first stop; an unset
    // Devices reads as Every GPU, so the other two radios are not stops.
    [
      'GPUs: Every GPU',
      within(main).getByRole('radio', { name: en('server-devices-all') }),
    ],
    ['About CPU threads', about('CPU threads')],
    ['CPU threads auto', check(main, 'CPU threads', en('field-auto'))],
    ['About Batch threads', about('Batch threads')],
    ['Batch threads auto', check(main, 'Batch threads', en('field-auto'))],
    ['Batch threads', box(main, 'Batch threads')],
    ['About Max models', about('Max models')],
    ['Max models default', check(main, 'Max models', en('field-default'))],
    ['About Memory margin', about('Memory margin')],
    [
      'Memory margin default',
      check(main, 'Memory margin', en('field-default')),
    ],
    ['Memory margin', box(main, 'Memory margin')],
    // 97: the last row of the Resources card.
    ['About MoE cache direct I/O', about(en('server-moe-direct-io'))],
    // Amended by 108a: unset, the box is ticked and the select disabled: no select stop.
    [
      'MoE cache direct I/O default',
      check(main, en('server-moe-direct-io'), en('field-default')),
    ],
    ['Advanced toggle', toggle('server-advanced')],
    ['About Web UI', about('Web UI')],
    ['Web UI', check(main, 'Web UI', en('server-web-ui-toggle'))],
    ['About Web UI MCP proxy', about('Web UI MCP proxy')],
    [
      'MCP proxy',
      check(main, 'Web UI MCP proxy', en('server-mcp-proxy-toggle')),
    ],
    ['About Log level', about('Log level')],
    ['Log level', select(main, 'Log level')],
    ['Snapshots toggle', toggle('server-snapshots')],
    ['About Save on shutdown', about('Save on shutdown')],
    [
      'Save on shutdown',
      check(main, 'Save on shutdown', en('server-save-on-shutdown-toggle')),
    ],
    ['About Snapshot folder', about('Snapshot folder')],
    [
      'Snapshot folder default',
      check(main, 'Snapshot folder', en('field-default')),
    ],
    ['Snapshot folder', box(main, 'Snapshot folder')],
    ['SDK toggle', toggle('server-sdk')],
    ['About hipBLASLt', about('hipBLASLt')],
    ['hipBLASLt default', check(main, 'hipBLASLt', en('field-default'))],
    ['hipBLASLt', select(main, 'hipBLASLt')],
    // 25 GT2.5: the new checkbox sits between hipBLASLt and Profiler attach.
    ['About Host memory as GTT', about(en('server-rocm-gtt'))],
    [
      'Host memory as GTT',
      check(main, en('server-rocm-gtt'), en('server-rocm-gtt-toggle')),
    ],
    ['About Profiler attach', about('Profiler attach')],
    [
      'Profiler attach',
      check(main, 'Profiler attach', en('server-profiler-attach-toggle')),
    ],
    ['About Tensor-split AllReduce', about('Tensor-split AllReduce')],
    [
      'Tensor-split AllReduce default',
      check(main, 'Tensor-split AllReduce', en('field-default')),
    ],
    ['Tensor-split AllReduce', select(main, 'Tensor-split AllReduce')],
    ['About Disable GPU graphs', about('Disable GPU graphs')],
    [
      'Disable GPU graphs',
      check(main, 'Disable GPU graphs', en('server-gpu-graphs-toggle')),
    ],
    ['About KV rotation', about('KV rotation')],
    [
      'KV rotation',
      check(main, 'KV rotation', en('server-kv-rotation-toggle')),
    ],
    // 22 D2.5 moved the bar to the top of the form; 22 L2.B1 (the user's
    // ruling of 2026-11-26) moved it to the end of the form, so its stops
    // close the page again (1b 6 had them after the last field). 22 D4.30
    // puts the bar's Delete last in its group, after Discard and Save
    // changes; a profile in use keeps it aria-disabled, so it stays focusable
    // (22 D4.2) and the tab order carries it.
    ['Discard', discardButton(main)],
    ['Save changes', saveButton(main)],
    [
      'Delete server profile',
      within(main).getByRole('button', { name: en('server-profile-delete') }),
    ],
  ]
  const names = new Map(expected.map(([n, el]) => [el as Element, n]))
  const reached = [
    ...main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ]
    .filter(
      (el) =>
        !(el as HTMLButtonElement).disabled &&
        el.getAttribute('tabindex') !== '-1' &&
        !isHidden(el),
    )
    .map((el) => names.get(el) ?? el.outerHTML)
  expect(reached).toEqual(expected.map(([n]) => n))
})

// ── Answers that land after edits made during the PUT (33b) ─────────────

test('1b.33b, 33: Discard right after a 200 with kept edits goes back to the values just saved', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({ serverProfileSave: () => gate.promise })
  editPort(main)
  await save(main, bff)
  type(box(main, 'Memory margin'), '2048')
  await act(async () => {
    gate.resolve(reply(200, { revision: 'r-2', running: false }))
  })
  await waitFor(() => expect(status(main).textContent).toBe(en('save-unsaved')))
  fireEvent.click(discardButton(main))
  expect(box(main, 'Batch threads').value, 'the value saved').toBe('17')
  expect(box(main, 'Memory margin').value, 'the value loaded').toBe('1024')
  expect(status(main).textContent).toBe('')
  expect(bff.to(...PUT)).toHaveLength(1)
})

test('1b.33b, 34: a 422 landing after an edit made during the PUT keeps the edit and marks the field', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({ serverProfileSave: () => gate.promise })
  editPort(main)
  await save(main, bff)
  type(box(main, 'Memory margin'), '2048')
  await act(async () => {
    gate.resolve(
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['ThreadsBatch', '17', '1', '32'],
        field: 'ThreadsBatch',
      }),
    )
  })
  const text = en(
    'api-not-whole-number-in-range',
    'ThreadsBatch',
    '17',
    '1',
    '32',
  )
  await within(main).findByText(en('save-refused', text))
  expectError(box(main, 'Batch threads'), text, 'Batch threads')
  await waitFor(() =>
    expect(document.activeElement).toBe(box(main, 'Batch threads')),
  )
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(box(main, 'Memory margin').value, 'the edit made during the PUT').toBe(
    '2048',
  )
  expect(status(main).textContent).toBe(en('save-unsaved'))
})

test('1b.33b, 35: a 409 landing after an edit made during the PUT keeps the edit', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({ serverProfileSave: () => gate.promise })
  editPort(main)
  await save(main, bff)
  type(box(main, 'Memory margin'), '2048')
  await act(async () => {
    gate.resolve(reply(409, { key: 'server-changed-elsewhere', args: [] }))
  })
  await within(main).findByText(en('api-server-changed-elsewhere'))
  expect(box(main, 'Batch threads').value).toBe('17')
  expect(box(main, 'Memory margin').value).toBe('2048')
  expect(status(main).textContent).toBe(en('save-unsaved'))
})

// ── Review additions (3.1, 30, 30a) ─────────────────────────────────────

/**
 * Records, at each focusin, the target's aria-invalid and the texts its
 * aria-describedby names: what a screen reader announces at the focus move.
 */
function recordFocus() {
  const seen: {
    target: EventTarget | null
    invalid: string | null
    described: string[]
  }[] = []
  const listener = (e: FocusEvent) => {
    const el = e.target as HTMLElement
    seen.push({
      target: el,
      invalid: el.getAttribute?.('aria-invalid') ?? null,
      described: described(el),
    })
  }
  document.addEventListener('focusin', listener)
  return {
    seen,
    stop: () => document.removeEventListener('focusin', listener),
  }
}

test('1b 3.1: after failing client checks the error is rendered when focus reaches the control', async () => {
  const { main } = await loaded()
  type(box(main, 'Batch threads'), 'abc')
  const focus = recordFocus()
  try {
    fireEvent.click(saveButton(main))
    await within(main).findByText(en('save-invalid'))
  } finally {
    focus.stop()
  }
  const port = box(main, 'Batch threads')
  const at = focus.seen.find((s) => s.target === port)
  expect(at, 'focus reached Batch threads').toBeDefined()
  expect(at!.invalid, 'aria-invalid at the focus move').toBe('true')
  expect(at!.described, 'the error at the focus move').toContain(
    en('field-error-number', '1', '32'),
  )
})

test('1b 3.1: after a 422 the error is rendered when focus reaches the field', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['ThreadsBatch', '17', '1', '32'],
        field: 'ThreadsBatch',
      }),
  })
  editPort(main)
  const focus = recordFocus()
  try {
    await save(main, bff)
    await within(main).findByText(
      en(
        'save-refused',
        en('api-not-whole-number-in-range', 'ThreadsBatch', '17', '1', '32'),
      ),
    )
  } finally {
    focus.stop()
  }
  const port = box(main, 'Batch threads')
  const at = focus.seen.find((s) => s.target === port)
  expect(at, 'focus reached Batch threads').toBeDefined()
  expect(at!.invalid, 'aria-invalid at the focus move').toBe('true')
  expect(at!.described, 'the error at the focus move').toContain(
    en('api-not-whole-number-in-range', 'ThreadsBatch', '17', '1', '32'),
  )
})

test('1b.30, 30a: Discard clears the field errors of a refusal as well as the alert', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['ThreadsBatch', '17', '1', '32'],
        field: 'ThreadsBatch',
      }),
  })
  editPort(main)
  await save(main, bff)
  const text = en(
    'api-not-whole-number-in-range',
    'ThreadsBatch',
    '17',
    '1',
    '32',
  )
  await within(main).findByText(en('save-refused', text))
  fireEvent.click(discardButton(main))
  expectNoError(box(main, 'Batch threads'), 'Batch threads after Discard')
  expect(within(main).queryByText(text)).toBeNull()
  expectNoAlert(main, 'after Discard')
})

test('1b.30, 31: Discard clears the errors of failed client checks as well as the alert', async () => {
  const { main } = await loaded()
  type(box(main, 'Batch threads'), 'abc')
  type(box(main, 'Batch threads'), '33')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-invalid'))
  fireEvent.click(discardButton(main))
  expectNoError(box(main, 'Batch threads'), 'Batch threads after Discard')
  expectNoError(box(main, 'Batch threads'), 'Batch threads after Discard')
  expect(
    within(main).queryByText(en('field-error-number', '1', '32')),
  ).toBeNull()
  expect(
    within(main).queryByText(en('field-error-number', '1', '32')),
  ).toBeNull()
  expectNoAlert(main, 'after Discard')
})

// ── Slice S3: the save's answers as the bff will send them (4e) ─────────

/** A hand-edited file binding 0.0.0.0 with another address (4e). */
const BIND_ALL = { Hostname: '0.0.0.0,10.0.0.9' }
/** The refusal's text, the en_US.toml line (S3.7). */
const BIND_TEXT = en('api-bind-all-with-others')
/** The answer a bff with the check sends: 422, no args, naming Bind to. */
const BIND_REFUSAL = {
  key: 'bind-all-with-others',
  args: [],
  field: 'Hostname',
}

test('S3.1: a 422 bind-all-with-others fills save-refused with api-bind-all-with-others', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverDoc(BIND_ALL)),
    serverProfileSave: () => reply(422, BIND_REFUSAL),
  })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('save-refused', BIND_TEXT))
  expectAlert(main, en('save-refused', BIND_TEXT), 'the bar reads the new text')
  expect(
    main.textContent,
    'not the unknown-key sentence of an answer the fe does not know',
  ).not.toContain(en('api-other', 'bind-all-with-others'))
})

test('S3.4: a 409 server-changed-elsewhere shows the new text with Reload; the edits and the reload flow are unchanged', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    serverProfile: () =>
      ++reads === 1
        ? reply(200, serverDoc())
        : reply(200, { ...serverDoc({ ThreadsBatch: 20 }), revision: 'r-9' }),
    serverProfileSave: () =>
      reply(409, { key: 'server-changed-elsewhere', args: [] }),
  })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('api-server-changed-elsewhere'))
  expectAlert(
    main,
    en('api-server-changed-elsewhere'),
    'the bar reads the new text',
  )
  expect(
    main.textContent,
    'the old sentence is gone: it named no web service restart',
  ).not.toContain(
    'These settings were changed elsewhere after you opened them.',
  )
  expect(box(main, 'Batch threads').value, 'the edit is kept').toBe('17')
  expect(
    within(main).queryByRole('button', { name: en('session-sign-in') }),
    'no Sign in',
  ).toBeNull()
  // Reload asks first, then reads the file again: unchanged (35).
  fireEvent.click(within(main).getByRole('button', { name: en('save-reload') }))
  const ask = dialog(en('discard-title'))
  fireEvent.click(
    within(ask).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(2),
  )
  await waitFor(() => expect(box(main, 'Batch threads').value).toBe('20'))
  expectNoAlert(main, 'after Reload')
})

test('S3.6: a 504 client-timeout reads as the fe save time-out: save-timeout, no button, edits kept, the held revision unchanged', async () => {
  const { bff, main } = await loaded({
    // The 502 that follows pins that the reading is keyed on the key:
    // client-other keeps save-failed (4e, out of S3).
    serverProfileSave: (_body, n) =>
      n === 1
        ? reply(504, { key: 'client-timeout', args: [] })
        : reply(502, { key: 'client-other', args: [] }),
  })
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('save-timeout'))
  expectAlert(main, en('save-timeout'), 'the bar reads save-timeout')
  expect(within(main).queryByText(en('save-failed')), 'not "Not saved"').toBe(
    null,
  )
  expect(
    within(main)
      .queryAllByRole('alert')
      .flatMap((a) => [...a.querySelectorAll('button')]),
    'no Reload and no Sign in in the alert',
  ).toEqual([])
  // The bar's answer buttons are siblings of the role="alert" paragraph, so
  // the check above cannot see them: pin them by role too.
  for (const name of [en('save-reload'), en('session-sign-in')])
    expect(
      within(main).queryByRole('button', { name }),
      `no ${name} in the bar`,
    ).toBeNull()
  expect(box(main, 'Batch threads').value, 'the edit is kept').toBe('17')
  expect(status(main).textContent, 'the form stays dirty').toBe(
    en('save-unsaved'),
  )
  expect(
    [...main.querySelectorAll('[aria-invalid="true"]')].map((e) => e.outerHTML),
    'no field marked',
  ).toEqual([])
  // The revision the page holds did not move: the next Save sends it again.
  await save(main, bff, 2)
  expect(bff.to(...PUT)[1]!.body, 'the same revision').toMatchObject({
    revision: REVISION,
    values: { ThreadsBatch: 17 },
  })
  await within(main).findByText(en('save-failed'))
  expect(
    within(main).queryByText(en('save-timeout')),
    'the 504 sentence is replaced',
  ).toBeNull()
})

test('S3.6: the time-out reading is keyed on client-timeout, not on the 504: another key keeps its own message', async () => {
  // 4e S3.6 names 504 client-timeout only; the contract (api-contract.md, the
  // save's answers) sends client-unavailable at 503 and client-other at 502,
  // and 1b.37 pins that the key picks the message. So a 504 carrying another
  // key is read by that key: never the time-out sentence.
  const answers: [string, () => Response, string][] = [
    [
      '504 carrying client-unavailable',
      () => reply(504, { key: 'client-unavailable', args: [] }),
      en('api-client-unavailable'),
    ],
    [
      '504 carrying client-other',
      () => reply(504, { key: 'client-other', args: [] }),
      en('save-failed'),
    ],
    [
      '504 with a key the fe does not know',
      () => reply(504, { key: 'manager-fizzed', args: [] }),
      en('save-failed'),
    ],
  ]
  for (const [what, answer, text] of answers) {
    const { bff, main } = await loaded({ serverProfileSave: answer })
    editPort(main)
    await save(main, bff)
    await within(main).findByText(text)
    expectAlert(main, text, what)
    expect(
      main.textContent,
      `${what}: not read as the save time-out`,
    ).not.toContain(en('save-timeout'))
    expect(box(main, 'Batch threads').value, `${what}: the edit is kept`).toBe(
      '17',
    )
    expect(
      [...main.querySelectorAll('[aria-invalid="true"]')].map((e) => e.id),
      `${what}: no field marked`,
    ).toEqual([])
    expect(status(main).textContent, `${what}: still dirty`).toBe(
      en('save-unsaved'),
    )
    cleanup()
    vi.unstubAllGlobals()
  }
})

// ── 2h.4b's 198c: where the focus goes when a Reload reads again ─────────

/** The page's h1: the instance's name (it carries the tabindex -1 that lets
 * the page hand it the focus, 2.3). */
function pageH1(main: HTMLElement): HTMLElement {
  return within(main).getByRole('heading', { level: 1, name: 'default' })
}

/** The form read as loaded, every Save answered 409, and the read a Reload
 * asks for answering with Port 9000 on a new revision (35). */
function conflictPage() {
  let reads = 0
  return loaded({
    serverProfile: () =>
      ++reads === 1
        ? reply(200, serverDoc())
        : reply(200, { ...serverDoc({ ThreadsBatch: 20 }), revision: 'r-9' }),
    serverProfileSave: () =>
      reply(409, { key: 'server-changed-elsewhere', args: [] }),
  })
}

/** Batch threads typed to 17, Save, and the 409 alert up. */
async function conflictAlert(
  main: HTMLElement,
  bff: ReturnType<typeof fakeBff>,
) {
  editPort(main)
  await save(main, bff)
  await within(main).findByText(en('api-server-changed-elsewhere'))
  expectAlert(main, en('api-server-changed-elsewhere'))
}

test('198c: a 409 on a form the user made clean again, Reload reading at once with no dialog: after the read the focus is on the page h1', async () => {
  const { bff, main } = await conflictPage()
  await conflictAlert(main, bff)
  // Port typed back onto its loaded number: the form is clean, the alert and
  // its Reload stay (198c), and a clean form has nothing to lose.
  type(box(main, 'Batch threads'), '16')
  expect(status(main).textContent, 'the form is clean').toBe('')
  fireEvent.click(within(main).getByRole('button', { name: en('save-reload') }))
  expect(screen.queryByRole('dialog'), 'no dialog on a clean form').toBeNull()
  expect(dialogs.opened, 'no dialog opened').toEqual([])
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(2),
  )
  await waitFor(() => expect(box(main, 'Batch threads').value).toBe('20'))
  expectNoAlert(main, 'the read ends the 409 alert')
  expect(status(main).textContent, 'the form is clean after the read').toBe('')
  // The read answers the page like a first visit, and the focus goes to the
  // h1, as 145 sets for the model profile page (WCAG 2.4.3).
  await waitFor(() =>
    expect(document.activeElement, 'focus on the page h1').toBe(pageH1(main)),
  )
})

test('198c: a 409, Reload on a dirty form confirmed: the read lands clean, then the focus is on the page h1', async () => {
  const { bff, main } = await conflictPage()
  await conflictAlert(main, bff)
  expect(
    box(main, 'Batch threads').value,
    'the edit is kept while the answer stands',
  ).toBe('17')
  fireEvent.click(within(main).getByRole('button', { name: en('save-reload') }))
  const ask = dialog(en('discard-title'))
  fireEvent.click(
    within(ask).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/server/default')).toHaveLength(2),
  )
  await waitFor(() => expect(box(main, 'Batch threads').value).toBe('20'))
  expectNoAlert(main, 'the read ends the 409 alert')
  expect(
    saveButton(main).getAttribute('aria-disabled'),
    'the form is clean after the read',
  ).toBe('true')
  await waitFor(() =>
    expect(document.activeElement, 'focus on the page h1').toBe(pageH1(main)),
  )
})

test('198c: a 409, Reload on a dirty form, Keep editing: the dialog rule is unchanged, focus back on Reload and not on the h1', async () => {
  const { bff, main } = await conflictPage()
  await conflictAlert(main, bff)
  const reload = within(main).getByRole('button', { name: en('save-reload') })
  reload.focus()
  fireEvent.click(reload)
  const ask = dialog(en('discard-title'))
  const keep = within(ask).getByRole('button', { name: en('discard-keep') })
  expect(document.activeElement, 'the dialog focuses Keep editing').toBe(keep)
  fireEvent.click(keep)
  expect(screen.queryByRole('dialog'), 'the dialog is closed').toBeNull()
  expect(
    bff.to('GET', '/api/profiles/server/default'),
    'nothing read while the answer stands',
  ).toHaveLength(1)
  expect(document.activeElement, 'focus back on Reload').toBe(
    within(main).getByRole('button', { name: en('save-reload') }),
  )
  expect(
    document.activeElement,
    'the kept dialog gives the h1 nothing: the focus rule of 38 stands',
  ).not.toBe(pageH1(main))
  expect(box(main, 'Batch threads').value, 'the edit is kept').toBe('17')
  expectAlert(main, en('api-server-changed-elsewhere'), 'the alert stays')
})

// ── Brief 25 slice GT2: Host memory as GTT ──────────────────────────────
// fe/briefs/25-rocm-host-memory.md: the server profile key
// `RocmHostMemoryGtt` (the bff serves it since GT1, 074b1a5) as a checkbox of
// the SDK tuning card's ROCm subgroup, following the Web UI field: checked when
// the key is unset or true, saved as true or false.

/** The Host memory as GTT checkbox: its field's label names the group. */
function gtt(main: HTMLElement): HTMLInputElement {
  return check(main, en('server-rocm-gtt'), en('server-rocm-gtt-toggle'))
}

test('25 GT2.1: Host memory as GTT is a field of the SDK tuning card, in the ROCm subgroup, after hipBLASLt and before Profiler attach', async () => {
  const { main } = await loaded()
  const field = gtt(main)
  const subgroup = field.closest('.subgroup')
  expect(subgroup, 'the field sits in a subgroup').not.toBe(null)
  expect(
    [...subgroup!.querySelectorAll('h4')].map((h) => h.textContent),
    'the ROCm subgroup, and no other heading in it',
  ).toEqual(['ROCm'])
  const card = subgroup!.closest('section.card')
  expect(card, 'the subgroup is inside a card').not.toBe(null)
  expect(card!.querySelector('h3')?.textContent, 'the SDK tuning card').toBe(
    en('server-sdk'),
  )
  const hip = select(main, 'hipBLASLt')
  const profiler = check(
    main,
    'Profiler attach',
    en('server-profiler-attach-toggle'),
  )
  expect(before(hip, field), 'after hipBLASLt').toBe(true)
  expect(before(field, profiler), 'before Profiler attach').toBe(true)
})

test('25 GT2.3: an unset, a missing and a true RocmHostMemoryGtt show the box checked, a false shows it unchecked', async () => {
  const cases: [string, Record<string, unknown>, boolean][] = [
    ['the key null', { RocmHostMemoryGtt: null }, true],
    // JSON drops a member whose value is undefined: the key is absent.
    ['the key missing', { RocmHostMemoryGtt: undefined }, true],
    ['the key true', { RocmHostMemoryGtt: true }, true],
    ['the key false', { RocmHostMemoryGtt: false }, false],
  ]
  for (const [what, values, want] of cases) {
    const { main } = await loaded({
      serverProfile: () => reply(200, serverDoc(values)),
    })
    expect(gtt(main).checked, what).toBe(want)
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('25 GT2.4: unchecking Host memory as GTT marks the form dirty, and Discard puts the box back', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverDoc({ RocmHostMemoryGtt: true })),
  })
  const line = status(main)
  expect(gtt(main).checked, 'a true key shows the box checked').toBe(true)
  fireEvent.click(gtt(main))
  expect(gtt(main).checked).toBe(false)
  expect(line.textContent).toBe(en('save-unsaved'))
  fireEvent.click(discardButton(main))
  expect(gtt(main).checked, 'Discard puts the box back').toBe(true)
  expect(line.textContent).toBe('')
  expect(bff.to(...PUT), 'Discard sends nothing').toHaveLength(0)
})

test('25 GT2.4: a 422 not-one-of with field RocmHostMemoryGtt shows its text under the checkbox, marks it and takes the focus', async () => {
  const { bff, main } = await loaded({
    // The manager's refusal of a value that is no bool (checks.rs
    // `bool_value`): the key names the key in args[0], and the bff's
    // `field_of` marks it.
    serverProfileSave: () =>
      reply(422, {
        key: 'not-one-of',
        args: ['RocmHostMemoryGtt', 'yes', 'true, false'],
        field: 'RocmHostMemoryGtt',
      }),
  })
  fireEvent.click(gtt(main))
  await save(main, bff)
  const text = en('api-not-one-of', 'RocmHostMemoryGtt', 'yes', 'true, false')
  await within(main).findByText(en('save-refused', text))
  expectError(gtt(main), text, 'Host memory as GTT')
  await waitFor(() =>
    expect(document.activeElement, 'the first error takes the focus').toBe(
      gtt(main),
    ),
  )
  expectAlert(main, en('save-refused', text))
})

test('25 GT2.5: the field is a native checkbox named by its label and its own text, with the hint behind About, as the card’s other checkboxes', async () => {
  const { main } = await loaded()
  const field = gtt(main)
  // The name: the group is named by the field's label, the box by its text
  // (both found by role and name, which is what `gtt` does).
  const gttField = field.closest('fieldset.field') as HTMLElement | null
  expect(gttField, 'the field is a field of the form').not.toBe(null)
  expect(
    within(main).getByRole('group', { name: en('server-rocm-gtt') }),
    'the group is named by the label',
  ).toBe(gttField!)
  // A native input, so Space toggles it. The harness fires no activation for
  // a key (jsdom sends no click), so the press itself is open for the UX
  // pass, as the other native controls' (HearthTheme's OPEN).
  expect(field.type, 'a native checkbox').toBe('checkbox')
  expect(field.getAttribute('aria-invalid') ?? 'false', 'clean').toBe('false')
  // The hint: the About button of the field, hidden until opened, its text
  // broken at each \n into a paragraph (fe/DESIGN.md, Hint).
  const about = within(main).getByRole('button', {
    name: `${en('field-about')} ${en('server-rocm-gtt')}`,
  })
  const hintId = about.getAttribute('aria-controls') ?? ''
  expect(hintId, 'About names its hint').toMatch(/-hint$/)
  const hint = document.getElementById(hintId)
  expect(hint, 'the hint element').not.toBe(null)
  expect(isHidden(hint!), 'the hint starts hidden').toBe(true)
  fireEvent.click(about)
  expect(about.getAttribute('aria-expanded')).toBe('true')
  expect(isHidden(hint!), 'About shows the hint').toBe(false)
  expect(
    [...hint!.querySelectorAll('p')].map((p) => p.textContent),
    'each paragraph of the brief is a paragraph',
  ).toEqual(en('server-rocm-gtt-hint').split('\n'))
  // No new component, token or style: the field is built of the classes the
  // ROCm subgroup's other checkbox already uses, in the same subgroup.
  const profiler = check(
    main,
    'Profiler attach',
    en('server-profiler-attach-toggle'),
  ).closest('fieldset.field') as HTMLElement | null
  expect(profiler, 'Profiler attach is a field too').not.toBe(null)
  const tokens = (el: HTMLElement) =>
    new Set(
      [el, ...el.querySelectorAll<HTMLElement>('*')].flatMap((e) => [
        ...e.classList,
      ]),
    )
  const other = tokens(profiler!)
  expect(
    [...tokens(gttField!)].filter((c) => !other.has(c)),
    'the field uses no class the card’s checkbox does not',
  ).toEqual([])
  expect(
    gttField!.parentElement!.className,
    'the same subgroup as hipBLASLt and Profiler attach',
  ).toBe(profiler!.parentElement!.className)
})

// ── Brief 97 slice 36c: MoE cache direct I/O ───────────────────────────
// fe/briefs/97-moe-cache-direct-io.md: the server profile key
// `MoeCacheDirectIo` as a Default / On / Off select (the SelectField of
// hipBLASLt), the last row of the Resources card, after the memory margin.
// The wire is null / true / false; an absent key reads as default and a save
// always sends the key.

/** The MoE cache direct I/O select, by its label. */
function moe(main: HTMLElement): HTMLSelectElement {
  return select(main, en('server-moe-direct-io'))
}

/** Picks the option whose text is `text` (the option value is the form's). */
function pick(sel: HTMLSelectElement, text: string) {
  // Amended by 108a: a select with a ticked Default box is disabled; picking
  // an option unticks the box first, as a user does.
  if (sel.disabled) {
    const box = within(sel.closest('fieldset') as HTMLElement).getByRole(
      'checkbox',
      { name: en('field-default') },
    )
    fireEvent.click(box)
  }
  const option = [...sel.options].find((o) => o.textContent === text)
  expect(option, `an option named ${text}`).toBeDefined()
  fireEvent.change(sel, { target: { value: option!.value } })
}

/** The text of the option the select holds. */
function held(sel: HTMLSelectElement): string | undefined {
  return sel.options[sel.selectedIndex]?.textContent ?? undefined
}

/** A field's hint: behind its About toggle, which names it by aria-controls (HintToggle). */
function hintOf(main: HTMLElement, label: string): HTMLElement {
  const toggle = within(main).getByRole('button', {
    name: `${en('field-about')} ${label}`,
  })
  const hint = document.getElementById(
    toggle.getAttribute('aria-controls') ?? '',
  )
  expect(hint, `${label}: About names its hint`).not.toBe(null)
  return hint!
}

/** A server document whose MoeCacheDirectIo member is absent (an older bff). */
function docWithoutMoe() {
  const doc = serverDoc()
  const values: Record<string, unknown> = { ...doc.values }
  delete values.MoeCacheDirectIo
  return { ...doc, values }
}

test('97 97.1 (amended by 108a): an On / Off select with a Default box, labelled MoE cache direct I/O, is the last row of the Resources card, after the memory margin', async () => {
  const { main } = await loaded()
  const card = within(main)
    .getByRole('heading', { level: 3, name: en('server-resources') })
    .closest('section.card') as HTMLElement | null
  expect(card, 'the Resources card').not.toBe(null)
  const sel = moe(main)
  expect(card!.contains(sel), 'the select is in the Resources card').toBe(true)
  expect(
    [...sel.options].map((o) => o.textContent).filter((t) => t !== ''),
    'the two options, in order, none named default',
  ).toEqual([en('option-on'), en('option-off')])
  const controls = [...card!.querySelectorAll('input, select, textarea')]
  expect(controls.at(-1), 'the last control of the card').toBe(sel)
  expect(
    before(box(main, en('server-memory-margin')), sel),
    'after the memory margin',
  ).toBe(true)
  // The hint sits behind the select's About toggle, as hipBLASLt's does.
  const hint = hintOf(main, en('server-moe-direct-io'))
  for (const line of en('server-moe-direct-io-hint').split('\n')) {
    expect(hint.textContent, 'the hint, line by line').toContain(line)
  }
})

test('97 97.2 (amended by 108a): a null or an absent MoeCacheDirectIo reads as the ticked Default box over the empty option, true as on, false as off', async () => {
  const cases: [string, unknown, string][] = [
    ['the key null', serverDoc({ MoeCacheDirectIo: null }), ''],
    ['the key absent', docWithoutMoe(), ''],
    ['the key true', serverDoc({ MoeCacheDirectIo: true }), en('option-on')],
    ['the key false', serverDoc({ MoeCacheDirectIo: false }), en('option-off')],
  ]
  for (const [what, doc, want] of cases) {
    const { main } = await loaded({ serverProfile: () => reply(200, doc) })
    expect(held(moe(main)), what).toBe(want)
    expect(
      within(main)
        .getAllByRole('checkbox', { name: en('field-default') })
        .some((c) => (c as HTMLInputElement).checked && moe(main).disabled),
      `${what}: the box`,
    ).toBe(want === '')
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('97 97.3 (amended by 108a): the ticked Default box sends MoeCacheDirectIo null, on true, off false, and nothing else in the document changes', async () => {
  // Each case starts from a value the choice differs from: a save of an
  // unchanged form is not sent.
  const cases: [string, boolean | null, boolean | null][] = [
    [en('field-default'), true, null],
    [en('option-on'), null, true],
    [en('option-off'), null, false],
  ]
  for (const [text, start, want] of cases) {
    const { bff, main } = await loaded({
      serverProfile: () => reply(200, serverDoc({ MoeCacheDirectIo: start })),
    })
    if (text === en('field-default')) {
      fireEvent.click(
        within(moe(main).closest('fieldset') as HTMLElement).getByRole(
          'checkbox',
          { name: text },
        ),
      )
    } else pick(moe(main), text)
    await save(main, bff)
    expect(bff.to(...PUT)[0]!.body, `${text} sent`).toEqual({
      revision: REVISION,
      values: { ...UNCHANGED, MoeCacheDirectIo: want },
    })
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('97 97.4: changing the select marks the row changed and enables Save; changing it back un-marks it and sends nothing', async () => {
  const { bff, main } = await loaded()
  const sel = moe(main)
  pick(sel, en('option-on'))
  expect(described(sel), 'the row is marked changed').toContain(
    en('field-changed'),
  )
  expect(status(main).textContent).toBe(en('save-unsaved'))
  expect(saveButton(main).getAttribute('aria-disabled')).not.toBe('true')
  fireEvent.click(
    within(sel.closest('fieldset') as HTMLElement).getByRole('checkbox', {
      name: en('field-default'),
    }),
  )
  expect(described(sel), 'back at the read value: not marked').not.toContain(
    en('field-changed'),
  )
  expect(status(main).textContent).toBe('')
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  expect(bff.to(...PUT)).toHaveLength(0)
})

test('97 97.5: the select is enabled whatever the other fields hold', async () => {
  const { main } = await loaded({
    serverProfile: () =>
      reply(
        200,
        serverDoc({
          Webui: false,
          SaveStateOnShutdown: false,
          MoeCacheDirectIo: true,
        }),
      ),
  })
  expect(moe(main).disabled, 'not disabled by the other switches').toBe(false)
})

test('97 97.7: a saved On is kept in the row, and the save is answered as hipBLASLt is', async () => {
  // The same save of a hipBLASLt change and of this one: the status line and
  // the restart offers must be the same.
  const savedWith = async (label: string) => {
    const { bff, main } = await loaded({
      serverProfileSave: () =>
        reply(200, { revision: 'r-2', running: ['default'], notConverged: [] }),
    })
    pick(select(main, label), en('option-on'))
    await save(main, bff)
    // With a running instance the bar shows the offers beside the status, so
    // the status line is the first section status, not the only one.
    const line = () => sectionStatuses(main)[0]!
    await waitFor(() => expect(line().textContent).not.toBe(en('save-unsaved')))
    const offers = within(main).queryAllByRole('button', {
      name: new RegExp(`^${en('restart-offer-button', '').trim()}`),
    })
    const result = {
      status: line().textContent,
      offers: offers.length,
      held: held(select(main, label)),
    }
    cleanup()
    vi.unstubAllGlobals()
    return result
  }
  const hip = await savedWith('hipBLASLt')
  const moeSaved = await savedWith(en('server-moe-direct-io'))
  expect(moeSaved.held, 'the row keeps the chosen word').toBe(en('option-on'))
  expect(moeSaved.status, 'the status as hipBLASLt').toBe(hip.status)
  expect(moeSaved.offers, 'the restart offers as hipBLASLt').toBe(hip.offers)
})

test('97 97.8: a 422 not-one-of naming MoeCacheDirectIo shows its text under the select, marks it, takes the focus and alerts in the bar', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, {
        key: 'not-one-of',
        args: ['MoeCacheDirectIo', 'yes', 'true, false'],
        field: 'MoeCacheDirectIo',
      }),
  })
  pick(moe(main), en('option-on'))
  await save(main, bff)
  const text = en('api-not-one-of', 'MoeCacheDirectIo', 'yes', 'true, false')
  await within(main).findByText(en('save-refused', text))
  expectError(moe(main), text, 'MoE cache direct I/O')
  await waitFor(() =>
    expect(document.activeElement, 'the first error takes the focus').toBe(
      moe(main),
    ),
  )
  expectAlert(main, en('save-refused', text))
  // The draft is kept.
  expect(held(moe(main)), 'the chosen word stays').toBe(en('option-on'))
})

test('97 97.8 (b): a 422 naming another field leaves the MoE select unmarked and its draft as it was', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['ThreadsBatch', '17', '1', '32'],
        field: 'ThreadsBatch',
      }),
  })
  pick(moe(main), en('option-off'))
  type(box(main, 'Batch threads'), '17')
  await save(main, bff)
  const text = en(
    'api-not-whole-number-in-range',
    'ThreadsBatch',
    '17',
    '1',
    '32',
  )
  await within(main).findByText(en('save-refused', text))
  expectNoError(moe(main), 'the MoE select')
  expect(held(moe(main)), 'the draft kept').toBe(en('option-off'))
})

test('97 97.9: a document without the key (an older bff) reads as default and a save sends MoeCacheDirectIo null', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, docWithoutMoe()),
  })
  expect(held(moe(main)), 'reads as the ticked box').toBe('')
  expect(moe(main).disabled).toBe(true)
  editPort(main)
  await save(main, bff)
  expect(bff.to(...PUT)[0]!.body, 'the key is sent as null').toEqual({
    revision: REVISION,
    values: { ...UNCHANGED, ThreadsBatch: 17 },
  })
  expectNoAlert(main, 'no refusal')
})

test('97 97.10: a change is a draft: nothing is written until Save, and the control is a native select', async () => {
  const { bff, main } = await loaded()
  const sel = moe(main)
  expect(sel.tagName, 'a native select').toBe('SELECT')
  pick(sel, en('option-on'))
  await act(async () => {})
  expect(bff.to(...PUT), 'no write before Save').toHaveLength(0)
  expect(status(main).textContent).toBe(en('save-unsaved'))
  await save(main, bff)
  expect(bff.to(...PUT)).toHaveLength(1)
})

test('97 97.11: the select is named by its label, described by its hint, and announces the chosen word', async () => {
  const { main } = await loaded()
  const sel = within(main).getByRole('combobox', {
    name: en('server-moe-direct-io'),
  })
  expect(sel).toBe(moe(main))
  expect(hintOf(main, en('server-moe-direct-io')).textContent).toContain(
    en('server-moe-direct-io-hint').split('\n')[0]!,
  )
  pick(sel as HTMLSelectElement, en('option-off'))
  expect(held(sel as HTMLSelectElement), 'the chosen word').toBe(
    en('option-off'),
  )
})

test('97 97.13: the select uses the same classes as the hipBLASLt select: no class or token of its own', async () => {
  const { main } = await loaded()
  expect(moe(main).className, 'the select class').toBe(
    select(main, 'hipBLASLt').className,
  )
})
