// Brief 48 (fe/briefs/48-downloads-and-file-delete.md), slice CM7a: the New model
// profile form's Hugging Face pick starts a manager download instead of a create.
// "48.n" names the criterion here: one test per behaviour, the failure answers
// first. The whole app renders against the fake bff (mocked fetch), whose
// POST and GET /api/downloads are the contract of brief 48, section 4.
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
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type HfFileRow,
  type ModelProfile,
} from './test/bff.ts'
import { cardHeadings } from './test/modelProfileCards.ts'

const CREATE = '/api/profiles/model'
const DOWNLOADS = '/api/downloads'
const NAME = 'my-gemma'
const MODEL = 'Qwen3-27B'
const MODEL_HASH = `#/profiles/model/${MODEL}`
const MODEL_PUT = `/api/profiles/model/${MODEL}`
const QWEN = '/var/lib/llama.cpp/models/qwen/Qwen3-27B-Q8_0.gguf'
const LIST_ROWS: ModelProfile[] = [
  {
    id: 'Qwen3-27B',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    model: QWEN,
  },
  {
    id: 'Old-Coder',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: false,
    model: '',
  },
]

/** The fixture's default quant: llama.cpp's default, with a vision projector. */
const DEFAULT_ROW = HF_FILES.find((f) => f.default)!
const DEFAULT_INDEX = HF_FILES.indexOf(DEFAULT_ROW)

/** The default quant with a drafter beside its projector (both sidecars). */
function withSidecars(
  row: HfFileRow,
  drafter: { kind: string; file: string } | null,
): HfFileRow[] {
  return HF_FILES.map((f) =>
    f === row ? { ...f, sidecars: { mmproj: 'mmproj-F16.gguf', drafter } } : f,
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

// ── Helpers ─────────────────────────────────────────────────────────────

/** Lets jsdom's queued tasks (a hashchange, a dialog closing) run. */
async function flushTasks(n = 2) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** The app at #/profiles/model, the table loaded. */
async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({ modelProfiles: LIST_ROWS, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  await flushTasks()
  return { bff, main }
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The create form, opened by the +. */
async function openForm(main: HTMLElement): Promise<HTMLElement> {
  press(within(main).getByRole('button', { name: en('model-profiles-new') }))
  return within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
}

/** The create form, on the Hugging Face choice. */
async function openHf(main: HTMLElement): Promise<HTMLElement> {
  const form = await openForm(main)
  press(
    within(form).getByRole('radio', {
      name: en('model-source-hf'),
    }) as HTMLInputElement,
  )
  await within(form).findByRole('textbox', {
    name: en('model-profile-hf-repo'),
  })
  return form
}

function boxIn(form: HTMLElement, label: string): HTMLInputElement {
  return within(form).getByRole('textbox', { name: label }) as HTMLInputElement
}

function buttonIn(form: HTMLElement, keyName: string): HTMLElement {
  return within(form).getByRole('button', { name: en(keyName) })
}

/** The repo input. */
function hfBox(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en('model-profile-hf-repo'),
  }) as HTMLInputElement
}

/** The quants' fieldset, the one whose legend is hf-quant-legend. */
function quantGroup(form: HTMLElement): HTMLElement {
  const open = [...form.querySelectorAll('fieldset')].filter(
    (f) =>
      (f.querySelector('legend')?.textContent ?? '').trim() ===
        en('hf-quant-legend') && !isHidden(f),
  )
  expect(open, 'one open fieldset legend hf-quant-legend').toHaveLength(1)
  return open[0]!
}

/** The quants' radios, in the document's order. */
function quantRadios(form: HTMLElement): HTMLInputElement[] {
  const group = quantGroup(form)
  return within(form)
    .getAllByRole('radio')
    .filter((r) => r.closest('fieldset') === group) as HTMLInputElement[]
}

/** The form on the Hugging Face choice with `files` listed and one quant
 * picked (the default unless `index` says), the name typed. */
async function picked(options: BffOptions = {}, index: number = DEFAULT_INDEX) {
  const { bff, main } = await loaded(options)
  const form = await openHf(main)
  type(hfBox(form), HF_REPO)
  press(buttonIn(form, 'hf-show-quants'))
  await waitFor(() =>
    expect(quantRadios(form).length, 'the quants are listed').toBeGreaterThan(
      0,
    ),
  )
  press(quantRadios(form)[index]!)
  type(boxIn(form, en('model-profile-name')), `  ${NAME}  `)
  return { bff, main, form }
}

/** The submit button, by its id: the create keeps it whatever it reads (48.2). */
function submitOf(form: HTMLElement): HTMLElement {
  return form.querySelector<HTMLElement>('#create-button')!
}

/** Presses the submit and waits until the bff was asked to start a download. */
async function submitDownload(
  bff: ReturnType<typeof fakeBff>,
  form: HTMLElement,
) {
  press(submitOf(form))
  await waitFor(() =>
    expect(
      starts(bff),
      'the start is sent to POST /api/downloads',
    ).toHaveLength(1),
  )
}

/** The bodies the bff was asked to start a download with, in order. */
function starts(bff: ReturnType<typeof fakeBff>) {
  return bff.to('POST', DOWNLOADS)
}

/** The profile creates the bff was asked for, in order. */
function creates(bff: ReturnType<typeof fakeBff>) {
  return bff.to('POST', CREATE)
}

/** The text of every alert inside `root`, whitespace collapsed. */
function alertTexts(root: HTMLElement): string[] {
  return [...root.querySelectorAll<HTMLElement>('[role="alert"]')].map((el) =>
    (el.textContent ?? '').replace(/\s+/g, ' ').trim(),
  )
}

/** Waits until an alert of `form` holds `text`. */
async function expectAlert(form: HTMLElement, text: string) {
  await waitFor(() =>
    expect(
      alertTexts(form).some((a) => a.includes(text)),
      `an alert of the form reads ${text}`,
    ).toBe(true),
  )
}

/** The form is open with what was typed kept: the name, the repo, the quant. */
function expectKept(form: HTMLElement, main: HTMLElement) {
  expect(
    within(main).queryByRole('form', { name: en('model-profiles-new-title') }),
    'the form is still open',
  ).not.toBeNull()
  expect(boxIn(form, en('model-profile-name')).value, 'the name is kept').toBe(
    NAME,
  )
  expect(hfBox(form).value, 'the repo is kept, tag included (22 C.7, A3)').toBe(
    DEFAULT_ROW.value['hf-repo'],
  )
  expect(quantRadios(form)[DEFAULT_INDEX]!.checked, 'the quant is kept').toBe(
    true,
  )
}

// ── 48.1: the request ────────────────────────────────────────────────────

test('48.1: Download and create with a quant picked sends POST /api/downloads with repo, file, sidecars and the trimmed name, and sends no profile create', async () => {
  const { bff, form } = await picked()
  await submitDownload(bff, form)
  await waitFor(() => expect(starts(bff)).toHaveLength(1))
  expect(starts(bff)[0]!.body, 'the body of 48.1').toEqual({
    repo: HF_REPO,
    file: DEFAULT_ROW.file,
    sidecars: ['mmproj'],
    name: NAME,
  })
  expect(creates(bff), 'no profile is created for this choice').toHaveLength(0)
})

test('48.1: a drafter of kind MTP joins the sidecars after mmproj, the repo keeps only what precedes the last colon', async () => {
  const { bff, form } = await picked({
    hfFiles: withSidecars(DEFAULT_ROW, {
      kind: 'MTP',
      file: 'gemma-3-1b-it-mtp.gguf',
    }),
  })
  await submitDownload(bff, form)
  await waitFor(() => expect(starts(bff)).toHaveLength(1))
  expect(starts(bff)[0]!.body).toEqual({
    repo: HF_REPO,
    file: DEFAULT_ROW.file,
    sidecars: ['mmproj', 'MTP'],
    name: NAME,
  })
})

test('48.1: a drafter of kind Eagle3 is left out of the sidecars, the job cannot fetch it', async () => {
  const { bff, form } = await picked({
    hfFiles: withSidecars(DEFAULT_ROW, {
      kind: 'Eagle3',
      file: 'gemma-3-1b-it-eagle3.gguf',
    }),
  })
  await submitDownload(bff, form)
  await waitFor(() => expect(starts(bff)).toHaveLength(1))
  expect(starts(bff)[0]!.body).toEqual({
    repo: HF_REPO,
    file: DEFAULT_ROW.file,
    sidecars: ['mmproj'],
    name: NAME,
  })
})

// ── 48.2: the button names what it does ──────────────────────────────────

test('48.2: the submit button reads Download and create on the Hugging Face choice, and Create on the file choice; it keeps id create-button', async () => {
  const { main } = await loaded()
  const form = await openHf(main)
  const submit = form.querySelector<HTMLElement>('#create-button')!
  expect(submit, 'the submit keeps its id').not.toBeNull()
  expect(submit.textContent?.trim(), 'the Hugging Face name').toBe(
    en('create-download'),
  )
  press(
    within(form).getByRole('radio', {
      name: en('model-source-file'),
    }) as HTMLInputElement,
  )
  expect(submit.textContent?.trim(), 'the file choice keeps Create').toBe(
    en('create-button'),
  )
})

test('48.2: while the request runs the status line reads Starting the download and both buttons are aria-disabled', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({ downloadStart: () => gate.promise })
  const form = await openHf(main)
  type(hfBox(form), HF_REPO)
  press(buttonIn(form, 'hf-show-quants'))
  await waitFor(() => expect(quantRadios(form).length).toBeGreaterThan(0))
  press(quantRadios(form)[DEFAULT_INDEX]!)
  type(boxIn(form, en('model-profile-name')), NAME)
  await submitDownload(bff, form)
  await waitFor(() =>
    expect(
      within(form).getByRole('status').textContent?.trim(),
      'the status line',
    ).toBe(en('create-download-starting')),
  )
  expect(starts(bff)).toHaveLength(1)
  expect(
    buttonIn(form, 'create-download').getAttribute('aria-disabled'),
    'the submit is disabled',
  ).toBe('true')
  expect(
    buttonIn(form, 'create-cancel').getAttribute('aria-disabled'),
    'Cancel is disabled',
  ).toBe('true')
  gate.resolve(reply(202, { job: 'dl00000001' }))
  await flushTasks()
})

// ── 48.3: the hint and the sidecars ──────────────────────────────────────

test('48.3: the repo field About text is the download hint', async () => {
  const { main } = await loaded()
  const form = await openHf(main)
  const field = hfBox(form).closest('.field') as HTMLElement
  expect(field, 'the input is in its field').not.toBeNull()
  press(
    within(field).getByRole('button', {
      name: `${en('field-about')} ${en('model-profile-hf-repo')}`,
    }),
  )
  expect(
    within(field).getByText(en('model-profile-hf-download-hint')),
    'the download hint',
  ).toBeDefined()
})

test('48.3: under the quants a picked quant shows its projector line, then its drafter line, as plain muted paragraphs; a quant with no sidecars shows neither', async () => {
  const { main } = await loaded({
    hfFiles: withSidecars(DEFAULT_ROW, {
      kind: 'MTP',
      file: 'gemma-3-1b-it-mtp.gguf',
    }),
  })
  const form = await openHf(main)
  type(hfBox(form), HF_REPO)
  press(buttonIn(form, 'hf-show-quants'))
  await waitFor(() => expect(quantRadios(form).length).toBeGreaterThan(0))
  press(quantRadios(form)[DEFAULT_INDEX]!)
  const projector = within(form).getByText(
    en('download-with-mmproj', 'mmproj-F16.gguf'),
  )
  const drafter = within(form).getByText(
    en('download-with-drafter', 'MTP', 'gemma-3-1b-it-mtp.gguf'),
  )
  expect(projector.tagName, 'a paragraph').toBe('P')
  expect(projector.classList.contains('muted'), 'muted').toBe(true)
  expect(drafter.tagName, 'a paragraph').toBe('P')
  expect(drafter.classList.contains('muted'), 'muted').toBe(true)
  expect(
    quantGroup(form).contains(projector),
    'the projector line is in the quants group (50.2)',
  ).toBe(true)
  expect(
    quantGroup(form).contains(drafter),
    'the drafter line is in the quants group (50.2)',
  ).toBe(true)
  expect(
    projector.compareDocumentPosition(drafter) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'the drafter line follows the projector line',
  ).toBeTruthy()
  press(quantRadios(form)[0]!)
  expect(
    within(form).queryByText(en('download-with-mmproj', 'mmproj-F16.gguf')),
    'a quant with no projector shows no projector line',
  ).toBeNull()
})

// ── 48.4: started ────────────────────────────────────────────────────────

test('48.4: a 202 closes the form as Cancel does, moves the focus to the Download heading while the first read is held (50.1), and does not navigate', async () => {
  const read = deferred()
  const { bff, main, form } = await picked({ downloads: () => read.promise })
  const hash = window.location.hash
  await submitDownload(bff, form)
  await waitFor(() =>
    expect(
      within(main).queryByRole('form', {
        name: en('model-profiles-new-title'),
      }),
      'the form closes',
    ).toBeNull(),
  )
  expect(
    within(main)
      .getByRole('button', { name: en('model-profiles-new') })
      .getAttribute('aria-expanded'),
    'the + is collapsed',
  ).toBe('false')
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  expect(heading.getAttribute('tabindex'), 'the heading takes the focus').toBe(
    '-1',
  )
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the panel heading').toBe(
      heading,
    ),
  )
  expect(window.location.hash, 'the page does not navigate').toBe(hash)
  expect(creates(bff), 'no profile create').toHaveLength(0)
  read.resolve(reply(200, { jobs: [] }))
})

// ── 48.5: the name refusals ──────────────────────────────────────────────

test('48.5: 409 model-profile-name-taken marks the Name field with its words, focuses it, and keeps the typed name', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () =>
      reply(409, {
        key: 'model-profile-name-taken',
        args: [NAME],
        field: 'name',
      }),
  })
  await submitDownload(bff, form)
  const nameBox = boxIn(form, en('model-profile-name'))
  await within(form).findByText(en('api-model-profile-name-taken', NAME))
  expect(nameBox.getAttribute('aria-invalid'), 'marked invalid').toBe('true')
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on Name').toBe(nameBox),
  )
  expect(nameBox.value, 'the typed name is kept').toBe(NAME)
  expect(
    within(main).queryByRole('form', { name: en('model-profiles-new-title') }),
    'the form stays open',
  ).not.toBeNull()
})

test('48.5: 422 invalid-model-profile-id marks the Name field with its words and focuses it', async () => {
  const { bff, form } = await picked({
    downloadStart: () =>
      reply(422, {
        key: 'invalid-model-profile-id',
        args: [NAME],
        field: 'name',
      }),
  })
  await submitDownload(bff, form)
  const nameBox = boxIn(form, en('model-profile-name'))
  await within(form).findByText(en('api-invalid-model-profile-id', NAME))
  expect(nameBox.getAttribute('aria-invalid'), 'marked invalid').toBe('true')
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on Name').toBe(nameBox),
  )
})

// ── 48.6: busy ───────────────────────────────────────────────────────────

test('48.6: 409 download-busy shows its words in the form alert, keeps name, repo and quant, and leaves the focus on the submit button', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(409, { key: 'download-busy', args: [] }),
  })
  await submitDownload(bff, form)
  const submit = submitOf(form)
  await expectAlert(form, en('api-download-busy'))
  expectKept(form, main)
  expect(document.activeElement, 'the focus stays on the submit').toBe(submit)
})

// ── 48.7: the other answers ──────────────────────────────────────────────

test('48.7: 422 not-on-this-os shows its words in the form alert and keeps the form', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(422, { key: 'not-on-this-os', args: [] }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('api-not-on-this-os'))
  expectKept(form, main)
})

test('48.7: 503 client-unavailable shows api-client-unavailable in the form alert and keeps the form', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('api-client-unavailable'))
  expectKept(form, main)
})

test('48.7: 401 shows session-ended-retry with a Sign in button in the form', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(401, { key: 'session-required', args: [] }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('session-ended-retry'))
  expect(
    within(form).getByRole('button', { name: en('session-sign-in') }),
    'a Sign in button',
  ).toBeDefined()
  expectKept(form, main)
})

test('48.7: 403 session-not-administrator shows session-revoked in the form alert', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('session-revoked'))
  expectKept(form, main)
})

test('48.7: 400 downloads-malformed shows request-failed in the form alert and keeps the form', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(400, { key: 'downloads-malformed', args: [] }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('request-failed'))
  expectKept(form, main)
})

test('48.7: a 202 without a string job shows request-failed in the form alert', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(202, { job: 7 }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('request-failed'))
  expectKept(form, main)
})

test('48.7: a network failure shows request-failed in the form alert and keeps the form', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('request-failed'))
  expectKept(form, main)
})

test('48.7: a 422 with another key shows api-other with that key in the form alert', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(422, { key: 'some-new-key', args: [] }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('api-other', 'some-new-key'))
  expectKept(form, main)
})

// ── 48.8: not known ──────────────────────────────────────────────────────

test('48.8: 504 client-timeout shows download-start-unknown in the form alert, keeps the form, and reads the jobs at once', async () => {
  const { bff, main, form } = await picked({
    downloadStart: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  await submitDownload(bff, form)
  await expectAlert(form, en('download-start-unknown'))
  expectKept(form, main)
  await waitFor(() =>
    expect(
      bff.to('GET', DOWNLOADS).length,
      'the jobs are read after the timeout',
    ).toBeGreaterThan(0),
  )
})

// ── 48.9: the page's refusal ─────────────────────────────────────────────

test('48.9: a model profile save the manager answers 422 model-profile-download-key shows its words in the Save bar alert', async () => {
  startAt(MODEL_HASH)
  const bff = fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {},
          {
            id: MODEL,
            revision: 'r1',
            values: {
              'ctx-size': '172032',
              'moe-cache-mib': '512',
              'n-cpu-moe': '20',
              'split-mode': 'tensor',
              fit: 'off',
              'spec-type': 'none',
              embeddings: 'true',
              pooling: 'mean',
            },
          },
        ),
      ),
    modelProfileSave: () =>
      reply(422, { key: 'model-profile-download-key', args: [] }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await within(main).findByRole('heading', {
    level: 3,
    name: cardHeadings()[0]!,
  })
  fireEvent.change(
    within(main).getByRole('combobox', { name: en('model-profile-pooling') }),
    { target: { value: 'rank' } },
  )
  press(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(
      alertTexts(main).some((a) =>
        a.includes(en('api-model-profile-download-key')),
      ),
      'the Save bar alert reads the words',
    ).toBe(true),
  )
  expect(bff.to('PUT', MODEL_PUT).length, 'the save was sent').toBeGreaterThan(
    0,
  )
})
