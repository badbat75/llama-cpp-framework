// Brief 41 (slice 19d-F1, fe/briefs/41-rebase-after-conflict.md): a save that
// met a change elsewhere reads the page again and keeps the user's edits. The
// model profile page (F1.1 to F1.12 on `#/profiles/model/<id>`) and the entry
// page (`#/profiles/instance/<p>/models/<m>`) answer the same conflict. Each
// test names its criterion ("41 F1.n"). The bff side is built (B1, B2): these
// tests drive the web UI through the fake bff only.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { fieldId } from './ModelProfileCards.tsx'
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  MODEL_PROFILE_ID,
  DEVICES,
  MODELS_DIR,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── The model profile page ─────────────────────────────────────────────

const ID = MODEL_PROFILE_ID
const HASH = `#/profiles/model/${ID}`
const GET = `/api/profiles/model/${ID}`

/** The page as read first: temp 0.7, top-k 40, at revision r1. */
const BASE = { temp: '0.7', 'top-k': '40' }
/** The model profile as the file holds it after `values`, at `revision`. */
const doc = (values: Record<string, string>, revision: string) =>
  reply(200, modelProfileDoc(values, { revision }))
/** The Temperature label, which the clash text names. */
const TEMP_LABEL = en('model-sampling-temperature')

/** The 409 of a save whose section changed elsewhere since the read. */
const CONFLICT = () =>
  reply(409, { key: 'model-profile-changed-elsewhere', args: [] })

/** GET answers in order, the last one repeated: the n-th read gets the n-th. */
function reads(...answers: Array<() => Response | Promise<Response>>) {
  let n = 0
  return () => {
    const answer = answers[Math.min(n, answers.length - 1)]!
    n += 1
    return answer()
  }
}

beforeEach(() => {
  startAt(HASH)
})

afterEach(() => {
  cleanup()
  startAt('')
})

/** Opens the model profile page with `options` and waits for its h1 and Assets card. */
async function openModel(options: BffOptions) {
  const bff = fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await within(main).findByRole('heading', {
    level: 3,
    name: en('model-profile-assets'),
  })
  return { bff, main }
}

/** The control of a field of the page, by its key (`ModelProfileCards.tsx`). */
/** A fixture key's row id: the two llama.cpp spellings the shared card
 * renames (brief 121, MP121.7). */
function idOf(key: string): string {
  if (key === 'temp') return fieldId('temperature')
  if (key === 'repeat-penalty') return fieldId('repetition-penalty')
  return fieldId(key)
}

function controlOf(key: string): HTMLInputElement {
  const el = document.getElementById(`${idOf(key)}-control`)
  expect(el, `#${idOf(key)}-control`).not.toBeNull()
  return el as HTMLInputElement
}

function typeIn(el: HTMLInputElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

/** The sticky Save bar of the page. */
function barOf(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the sticky Save bar').toBeTruthy()
  return el as HTMLElement
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(barOf(main)).getByRole('button', {
    name: en('save-button'),
  })
}

function discardButton(main: HTMLElement): HTMLElement {
  return within(barOf(main)).getByRole('button', {
    name: en('save-discard'),
  })
}

/** The bar's status line: its text is the page's one-line state. */
function statusText(main: HTMLElement): string {
  return within(barOf(main)).getByRole('status').textContent ?? ''
}

/** The texts of the bar's alerts, in order. */
function barAlerts(main: HTMLElement): string[] {
  return within(barOf(main))
    .queryAllByRole('alert')
    .map((a) => (a.textContent ?? '').trim())
    .filter((t) => t !== '')
}

/** The model page's PUT bodies, the n-th from 1. */
function sentSave(
  bff: ReturnType<typeof fakeBff>,
  n: number,
): { revision: string; values: Record<string, unknown> } {
  const calls = bff.to('PUT', GET)
  expect(calls.length, `the page sent ${n} save`).toBeGreaterThanOrEqual(n)
  return calls[n - 1]!.body as {
    revision: string
    values: Record<string, unknown>
  }
}

// ── F1.1 to F1.12: the model profile page ──────────────────────────────

test('41 F1.1: a 409 reads the model profile again once, keeps every field as it is, and holds Save and Discard until the read lands', async () => {
  const fresh = deferred()
  const { bff, main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => fresh.promise,
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(statusText(main)).toBe(en('save-rebasing')))
  expect(saveButton(main).getAttribute('aria-disabled'), 'Save held').toBe(
    'true',
  )
  expect(
    discardButton(main).getAttribute('aria-disabled'),
    'Discard held',
  ).toBe('true')
  expect(controlOf('temp').disabled, 'the field stays editable').toBe(false)
  expect(controlOf('temp').value, 'the edit is kept').toBe('0.5')
  expect(controlOf('top-k').value, 'the other field is kept').toBe('40')
  fresh.resolve(doc(BASE, 'r2'))
  await waitFor(() =>
    expect(statusText(main), 'the read landed').not.toBe(en('save-rebasing')),
  )
  await quiet(bff)
  expect(bff.to('GET', GET), 'one read after the PUT').toHaveLength(2)
  expect(bff.to('PUT', GET), 'the page saved nothing on its own').toHaveLength(
    1,
  )
})

test('41 F1.2: after the read again an unedited key shows its fresh value and an edited key keeps the user value', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, 'top-k': '64' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(controlOf('top-k').value).toBe('64'))
  expect(controlOf('temp').value, 'the edit stays').toBe('0.5')
})

test('41 F1.2: an edit equal to the fresh value is no edit, and the next Save does not send it', async () => {
  const { bff, main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, 'top-k': '64' }, 'r2'),
    ),
    modelProfileSave: reads(
      () => CONFLICT(),
      () => reply(200, { revision: 'r3', running: [] }),
    ),
  })
  typeIn(controlOf('temp'), '0.5')
  typeIn(controlOf('top-k'), '64')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(controlOf('top-k').value).toBe('64'))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', GET)).toHaveLength(2))
  expect(Object.keys(sentSave(bff, 2).values)).toEqual(['temp'])
})

test('41 F1.3: the next Save sends the fresh revision and only the keys still edited against the fresh values', async () => {
  const { bff, main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, 'top-k': '64' }, 'r-fresh'),
    ),
    modelProfileSave: reads(
      () => CONFLICT(),
      () => reply(200, { revision: 'r3', running: [] }),
    ),
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(controlOf('top-k').value).toBe('64'))
  expect(bff.to('PUT', GET), 'no save on its own').toHaveLength(1)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', GET)).toHaveLength(2))
  expect(sentSave(bff, 2)).toEqual({
    revision: 'r-fresh',
    values: { temp: '0.5' },
  })
})

test('41 F1.5: no clash: the alert says save-rebased and the status says save-unsaved while the edit remains', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, 'top-k': '64' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(barAlerts(main)).toEqual([en('save-rebased')]))
  expect(statusText(main)).toBe(en('save-unsaved'))
})

test('41 F1.5: a clash: the alert says save-rebased-clash with the clashing field label', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, temp: '0.6' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('save-rebased-clash', TEMP_LABEL)]),
  )
})

test('41 F1.6: a clashing field shows its fresh value under it with a Use this value button, and the control describes it', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, temp: '0.6' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  const line = await clashLine(main, en('field-changed-elsewhere', '0.6'))
  expect(line.tagName, 'a paragraph').toBe('P')
  expect(line.className, 'the field-elsewhere line').toContain(
    'field-elsewhere',
  )
  const use = within(main).getByRole('button', {
    name: en('field-use-elsewhere-for', TEMP_LABEL),
  })
  expect(use.className, 'a secondary button').toContain('secondary')
  expect(
    line.compareDocumentPosition(use) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the button follows the line',
  ).not.toBe(0)
  expect(
    controlOf('temp').getAttribute('aria-invalid'),
    'not an error',
  ).toBeNull()
  const described = (controlOf('temp').getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
  expect(described, 'the line is described on the control').toContain(
    en('field-changed-elsewhere', '0.6'),
  )
  expect(described).toContain(en('field-changed'))
})

test('41 F1.6: a key removed elsewhere, with an edit on it, shows field-changed-elsewhere-unset', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () =>
        reply(
          200,
          modelProfileDoc(
            { 'top-k': '40', temp: undefined as unknown as string },
            { revision: 'r2' },
          ),
        ),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await clashLine(main, en('field-changed-elsewhere-unset'))
})

test('41 F1.7: Use this value sets the fresh value, removes the line and the alert, and moves the focus to the control', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, temp: '0.6' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  const use = await within(main).findByRole('button', {
    name: en('field-use-elsewhere-for', TEMP_LABEL),
  })
  fireEvent.click(use)
  expect(controlOf('temp').value, 'the fresh value').toBe('0.6')
  expect(
    clashLines(main, en('field-changed-elsewhere', '0.6')),
    'the line is gone',
  ).toEqual([])
  expect(barAlerts(main), 'the alert went with the clean form').toEqual([])
  expect(document.activeElement, 'focus on the field').toBe(controlOf('temp'))
})

test('41 F1.8: no clash: the focus stays on Save while and after the read again lands', async () => {
  const fresh = deferred()
  const { bff, main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => fresh.promise,
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  const save = saveButton(main)
  save.focus()
  fireEvent.click(save)
  await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(2))
  fresh.resolve(doc({ ...BASE, 'top-k': '64' }, 'r2'))
  await waitFor(() => expect(barAlerts(main)).toEqual([en('save-rebased')]))
  expect(document.activeElement, 'focus stays on Save').toBe(save)
})

test('41 F1.8: a clash: the first clashing field in page order takes the focus, after its line and the alert', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ temp: '0.6', 'top-k': '64' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  typeIn(controlOf('top-k'), '20')
  fireEvent.click(saveButton(main))
  await clashLine(main, en('field-changed-elsewhere', '0.6'))
  const topK = controlOf('top-k')
  const temp = controlOf('temp')
  const first =
    temp.compareDocumentPosition(topK) & Node.DOCUMENT_POSITION_FOLLOWING
      ? temp
      : topK
  await waitFor(() => expect(document.activeElement).toBe(first))
})

test('41 F1.9: when every edit equals its fresh value the form is clean: save-rebased-clean, no alert, Save disabled', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, temp: '0.5' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(statusText(main)).toBe(en('save-rebased-clean')))
  expect(barAlerts(main), 'no alert').toEqual([])
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
})

test('41 F1.10: a 401 on the read again keeps the page, the edits and the old base, and shows the session alert with Sign in', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => reply(401, { key: 'session-required', args: [] }),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(barAlerts(main)).toEqual([en('session-ended')]))
  expect(
    within(barOf(main)).getByRole('button', { name: en('session-sign-in') }),
    'Sign in in the bar',
  ).toBeTruthy()
  expect(
    within(main).getByRole('heading', { level: 1, name: ID }),
    'the page stays',
  ).toBeTruthy()
  expect(controlOf('temp').value, 'the edit is kept').toBe('0.5')
})

test('41 F1.11: a 404 on the read again keeps the form and shows api-no-model-profile-named, with no button and no rebase', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => reply(404, { key: 'no-model-profile-named', args: [ID] }),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('api-no-model-profile-named')]),
  )
  expect(
    within(barOf(main)).queryByRole('button', { name: en('save-reload') }),
    'no Reload',
  ).toBeNull()
  expect(controlOf('temp').value, 'the edit is kept').toBe('0.5')
  expect(controlOf('top-k').value, 'the old base is kept').toBe('40')
})

test('41 F1.12: a 503 on the read again shows save-rebase-failed with Reload, keeps Save enabled, and Save resends the old revision', async () => {
  const { bff, main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => reply(503, { key: 'client-unavailable', args: [] }),
      () => doc({ ...BASE, 'top-k': '64' }, 'r2'),
    ),
    modelProfileSave: reads(
      () => CONFLICT(),
      () => CONFLICT(),
      () => reply(200, { revision: 'r3', running: [] }),
    ),
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('save-rebase-failed')]),
  )
  expect(
    within(barOf(main)).getByRole('button', { name: en('save-reload') }),
    'Reload in the bar',
  ).toBeTruthy()
  expect(
    saveButton(main).getAttribute('aria-disabled'),
    'Save enabled',
  ).not.toBe('true')
  expect(controlOf('temp').value, 'the edit is kept').toBe('0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', GET)).toHaveLength(2))
  expect(sentSave(bff, 2).revision, 'the old revision is resent').toBe('r1')
  await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(3))
})

test('41 F1.12: a network failure on the read again shows save-rebase-failed and keeps the form', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => Promise.reject(new TypeError('Failed to fetch')),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('save-rebase-failed')]),
  )
  expect(controlOf('temp').value, 'the edit is kept').toBe('0.5')
})

// ── F1.4 to F1.11: the entry page ──────────────────────────────────────

const PROFILE = 'office'
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(ID)}`

/** The entry's read, over `values`, at `revision`. A value `undefined` drops the key. */
function entry(
  values: Record<string, string | null | undefined>,
  revision: string,
) {
  return reply(
    200,
    instanceProfileModelEntryDoc(values as Record<string, string | null>, {
      profile: PROFILE,
      server: SERVER,
      revision,
    }),
  )
}

const ENTRY_BASE = { device: 'CUDA0', 'n-cpu-moe': '10' }

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [ID], usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: ID,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

/** Opens the entry page with `options`, waiting for its h1 (the model id). */
async function openEntry(options: BffOptions) {
  startAt(instanceProfileModelHref(PROFILE, ID))
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: ID, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    modelProfile: () => reply(200, modelProfileDoc({}, { enabled: undefined })),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'CUDA1'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    devices: DEVICES,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  return { bff, main }
}

/** The entry's number box of a key (the same `-control` input as the page). */
const entryBox = (key: string): HTMLInputElement => controlOf(key)

/** The entry's Save button. */
const entrySave = (main: HTMLElement): HTMLElement =>
  within(barOf(main)).getByRole('button', { name: en('save-button') })

/** The entry page's PUT bodies, the n-th from 1. */
function sentEntry(
  bff: ReturnType<typeof fakeBff>,
  n: number,
): { revision: string; values: Record<string, unknown> } {
  const calls = bff.to('PUT', ENTRY)
  expect(calls.length, `the page sent ${n} save`).toBeGreaterThanOrEqual(n)
  return calls[n - 1]!.body as {
    revision: string
    values: Record<string, unknown>
  }
}

test('41 F1.1 (entry page): a 409 stale-revision reads the entry again once, keeps the field, and holds Save and Discard until the read lands', async () => {
  const fresh = deferred()
  const { bff, main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => fresh.promise,
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  typeIn(entryBox('n-cpu-moe'), '12')
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(statusText(main)).toBe(en('save-rebasing')))
  expect(entrySave(main).getAttribute('aria-disabled')).toBe('true')
  expect(
    within(barOf(main))
      .getByRole('button', { name: en('save-discard') })
      .getAttribute('aria-disabled'),
  ).toBe('true')
  expect(entryBox('n-cpu-moe').disabled, 'the field stays editable').toBe(false)
  expect(entryBox('n-cpu-moe').value, 'the edit is kept').toBe('12')
  fresh.resolve(entry(ENTRY_BASE, 'r2'))
  await waitFor(() => expect(statusText(main)).not.toBe(en('save-rebasing')))
  await quiet(bff)
  expect(bff.to('GET', ENTRY), 'one read after the PUT').toHaveLength(2)
  expect(bff.to('PUT', ENTRY), 'no save on its own').toHaveLength(1)
})

test('41 F1.4 (entry page): the next Save sends the fresh revision and the fresh values, with only the edited key replaced', async () => {
  const { bff, main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => entry({ ...ENTRY_BASE, device: 'CUDA0,CUDA1' }, 'r-fresh'),
    ),
    instanceProfileModelSave: (_b, _p, _m, n) =>
      n === 1
        ? reply(409, { key: 'stale-revision', args: [] })
        : reply(200, { revision: 'r-entry-2', running: [], notConverged: [] }),
  })
  typeIn(entryBox('n-cpu-moe'), '12')
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('GET', ENTRY)).toHaveLength(2))
  await quiet(bff)
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(2))
  const body = sentEntry(bff, 2)
  expect(body.revision, 'the fresh revision').toBe('r-fresh')
  expect(body.values['device'], 'the fresh device').toBe('CUDA0,CUDA1')
  expect(body.values['n-cpu-moe'], 'the user edit').toBe('12')
})

test('41 F1.4 (entry page): a key removed elsewhere and not edited is absent from the body', async () => {
  const { bff, main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => entry({ ...ENTRY_BASE, 'load-on-startup': undefined }, 'r-fresh'),
    ),
    instanceProfileModelSave: (_b, _p, _m, n) =>
      n === 1
        ? reply(409, { key: 'stale-revision', args: [] })
        : reply(200, { revision: 'r-entry-2', running: [], notConverged: [] }),
  })
  typeIn(entryBox('n-cpu-moe'), '12')
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('GET', ENTRY)).toHaveLength(2))
  await quiet(bff)
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(2))
  expect(
    Object.keys(sentEntry(bff, 2).values),
    'the removed key is not sent',
  ).not.toContain('load-on-startup')
})

test('41 F1.5 (entry page): a clash names the clashing field label with save-rebased-clash, and no clash gives save-rebased', async () => {
  const { main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => entry({ ...ENTRY_BASE, 'n-cpu-moe': '14' }, 'r2'),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  typeIn(entryBox('n-cpu-moe'), '12')
  fireEvent.click(entrySave(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([
      en('save-rebased-clash', en('model-profile-moe-cpu-layers')),
    ]),
  )
})

test('41 F1.10 (entry page): a 401 on the read again keeps the form and shows session-ended-retry with Sign in', async () => {
  const { main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => reply(401, { key: 'session-required', args: [] }),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  typeIn(entryBox('n-cpu-moe'), '12')
  fireEvent.click(entrySave(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('session-ended-retry')]),
  )
  expect(entryBox('n-cpu-moe').value, 'the edit is kept').toBe('12')
})

test('41 F1.11 (entry page): a 404 on the read again keeps the form and shows api-no-instance-profile-model with the model name', async () => {
  const { main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => reply(404, { key: 'no-instance-profile-model', args: [ID] }),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  typeIn(entryBox('n-cpu-moe'), '12')
  fireEvent.click(entrySave(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('api-no-instance-profile-model', ID)]),
  )
  expect(entryBox('n-cpu-moe').value, 'the edit is kept').toBe('12')
})

test('41 F1.11 (entry page): a 404 no-instance-profile-named on Save shows api-no-instance-profile-named, not request-failed', async () => {
  const { main } = await openEntry({
    instanceProfileModelEntry: () => entry(ENTRY_BASE, 'r1'),
    instanceProfileModelSave: () =>
      reply(404, { key: 'no-instance-profile-named', args: [PROFILE] }),
  })
  typeIn(entryBox('n-cpu-moe'), '12')
  fireEvent.click(entrySave(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('api-no-instance-profile-named')]),
  )
})

test('41 F1.4 (entry page): a key the user cleared is sent as null', async () => {
  const { bff, main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => entry(ENTRY_BASE, 'r-fresh'),
    ),
    instanceProfileModelSave: (_b, _p, _m, n) =>
      n === 1
        ? reply(409, { key: 'stale-revision', args: [] })
        : reply(200, { revision: 'r-entry-2', running: [], notConverged: [] }),
  })
  // The Default box of n-cpu-moe ticked: the user clears the key.
  const box = document.getElementById(`${fieldId('n-cpu-moe')}-box`)
  expect(box, 'the Default box of n-cpu-moe').not.toBeNull()
  fireEvent.click(box!)
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('GET', ENTRY)).toHaveLength(2))
  await quiet(bff)
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(2))
  expect(sentEntry(bff, 2).values['n-cpu-moe'], 'the cleared key').toBeNull()
})

test('41 F1.7: typing the fresh value back removes the clash line', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, temp: '0.6' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await clashLine(main, en('field-changed-elsewhere', '0.6'))
  typeIn(controlOf('temp'), '0.6')
  expect(controlOf('temp').value, 'the typed fresh value').toBe('0.6')
  expect(
    clashLines(main, en('field-changed-elsewhere', '0.6')),
    'the line is gone',
  ).toEqual([])
})

// ── D1 (review): the pickers, the GPUs and the Rules get the clash line ──

/** The file the user picks in the folder list, and the folder's row for it. */
const MINE = `${MODELS_DIR}/mine.gguf`
const MINE_ROW = { path: MINE, size: 1000, shards: 1, category: null }

/** Picks MINE by its option in the folder list, as a click does (22 P.3: typed text is no pick).
 * The field's text filters the list, so it is cleared first: the list then holds every row. */
async function pickMine(main: HTMLElement) {
  const box = await within(main).findByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  fireEvent.change(box, { target: { value: '' } })
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  fireEvent.click(
    await within(main).findByRole('option', { name: /mine\.gguf/ }),
  )
}

/** The clash lines whose whole text is `sentence`: the value sits in a span.mono,
 * so the sentence is the line's text, not one of its own text nodes. */
function clashLines(main: HTMLElement, sentence: string): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('p.field-elsewhere')].filter(
    (p) => (p.textContent ?? '') === sentence,
  )
}

/** The clash line of `sentence`, once it is on the page. */
async function clashLine(
  main: HTMLElement,
  sentence: string,
): Promise<HTMLElement> {
  return waitFor(() => {
    const [line] = clashLines(main, sentence)
    expect(line, `the clash line: ${sentence}`).toBeDefined()
    return line as HTMLElement
  })
}

/** Opens every collapsed card of the page, as a visitor does to reach its fields. */
function openCards(main: HTMLElement) {
  const closed = [
    ...main.querySelectorAll<HTMLElement>(
      '.card h3 button[aria-expanded="false"]',
    ),
  ]
  for (const b of closed) fireEvent.click(b)
}

/** The GPU box of one device on the entry page (`GpuSplit.tsx`). */
const gpuBox = (id: string): HTMLInputElement => {
  const el = document.getElementById(`model-profile-gpu-box-${id}`)
  expect(el, `the GPU box ${id}`).not.toBeNull()
  return el as HTMLInputElement
}

/** The ids a control says it is described by, as their texts. */
function describedTexts(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
}

test('41 F1.6 (D1, entry page): a clash on the GPUs shows the line on the GPU fieldset, and Use this value applies the fresh device and removes the line', async () => {
  const { bff, main } = await openEntry({
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => entry({ ...ENTRY_BASE, device: 'ROCm0' }, 'r2'),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  openCards(main)
  openCards(main)
  await waitFor(() => expect(gpuBox('ROCm0')).toBeDefined())
  fireEvent.click(gpuBox('ROCm0'))
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('GET', ENTRY)).toHaveLength(2))
  const line = await clashLine(main, en('field-changed-elsewhere', 'ROCm0'))
  const fieldset = gpuBox('ROCm0').closest('fieldset')
  expect(fieldset, 'the GPUs fieldset').not.toBeNull()
  expect(
    describedTexts(fieldset as HTMLElement),
    'the fieldset is described by the line',
  ).toContain(en('field-changed-elsewhere', 'ROCm0'))
  const use = within(main).getByRole('button', { name: /^Use this value/ })
  fireEvent.click(use)
  expect(gpuBox('ROCm0').checked, 'ROCm0 now the fresh device').toBe(true)
  expect(gpuBox('CUDA0').checked, 'CUDA0 gone, as fresh').toBe(false)
  expect(line.isConnected, 'the line is gone').toBe(false)
})

test('41 F1.6 (D1, entry page): a clash on Rules as text shows the line on the Rules fieldset, and Use this value applies the fresh rules', async () => {
  const BASE_OT = 'blk\\.0\\.=CUDA0'
  const { bff, main } = await openEntry({
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    instanceProfileModelEntry: reads(
      () => entry({ ...ENTRY_BASE, 'override-tensor': BASE_OT }, 'r1'),
      () =>
        entry({ ...ENTRY_BASE, 'override-tensor': 'blk\\.2\\.=CUDA0' }, 'r2'),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  openCards(main)
  await waitFor(() =>
    expect(
      document.getElementById('model-profile-ot-text-control'),
    ).not.toBeNull(),
  )
  const rules = document.getElementById('model-profile-ot-text-control')
  expect(rules, 'the Rules as text control').not.toBeNull()
  fireEvent.change(rules as HTMLInputElement, {
    target: { value: 'blk\\.1\\.=CUDA0' },
  })
  fireEvent.blur(rules as HTMLInputElement)
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('GET', ENTRY)).toHaveLength(2))
  const fresh = en('field-changed-elsewhere', 'blk\\.2\\.=CUDA0')
  const line = await clashLine(main, fresh)
  const fieldset = document.getElementById('model-profile-ot-rules')
  expect(fieldset, 'the Rules fieldset').not.toBeNull()
  expect(
    describedTexts(fieldset as HTMLElement),
    'the Rules fieldset is described by the line',
  ).toContain(fresh)
  fireEvent.click(within(main).getByRole('button', { name: /^Use this value/ }))
  expect((rules as HTMLInputElement).value, 'the fresh rules').toBe(
    'blk\\.2\\.=CUDA0',
  )
  expect(line.isConnected, 'the line is gone').toBe(false)
})

test('41 F1.6 (D1, model page): a clash on the model file picker shows the line on the picker, and Use this value resets the pick so the next Save does not send it', async () => {
  const FRESH_MODEL = '/models/theirs.gguf'
  const { bff, main } = await openModel({
    modelFiles: [MINE_ROW],
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () =>
        reply(
          200,
          modelProfileDoc(
            { ...BASE },
            { revision: 'r2', values: { ...BASE, model: FRESH_MODEL } },
          ),
        ),
    ),
    modelProfileSave: reads(
      () => CONFLICT(),
      () => reply(200, { revision: 'r3', running: [] }),
    ),
  })
  openCards(main)
  await pickMine(main)
  const picker = await within(main).findByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  const line = await clashLine(main, en('field-changed-elsewhere', FRESH_MODEL))
  expect(
    describedTexts(picker),
    'the picker is described by the line',
  ).toContain(en('field-changed-elsewhere', FRESH_MODEL))
  expect(barAlerts(main), 'the alert names the picker').toEqual([
    en('save-rebased-clash', en('model-profile-model-file')),
  ])
  fireEvent.click(within(main).getByRole('button', { name: /^Use this value/ }))
  expect(
    (picker as HTMLInputElement).value,
    'the pick reset to the fresh file',
  ).toBe(FRESH_MODEL)
  expect(line.isConnected, 'the line is gone').toBe(false)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', GET)).toHaveLength(2))
  expect(Object.keys(sentSave(bff, 2).values), 'the pick is not sent').toEqual([
    'temp',
  ])
})

test('41 F1.5 (D1, model page): a picker-only clash gives save-rebased-clash, not save-rebased', async () => {
  const { main } = await openModel({
    modelFiles: [MINE_ROW],
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () =>
        reply(
          200,
          modelProfileDoc(
            { ...BASE },
            {
              revision: 'r2',
              values: { ...BASE, model: '/models/theirs.gguf' },
            },
          ),
        ),
    ),
    modelProfileSave: CONFLICT,
  })
  openCards(main)
  await pickMine(main)
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([
      en('save-rebased-clash', en('model-profile-model-file')),
    ]),
  )
})

// ── R3 (designer review): the clash value's span, the GPUs clash, the alert style ──

test('41 F1.6 (R3): the clash line holds its value in its own span.mono, the rest of the sentence around it', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, temp: '0.6' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  const line = await clashLine(main, en('field-changed-elsewhere', '0.6'))
  expect(line.tagName, 'a paragraph').toBe('P')
  const mono = line.querySelector('span.mono')
  expect(mono, 'the value in a span.mono').not.toBeNull()
  expect(mono?.textContent, 'the value alone in it').toBe('0.6')
  expect(line.textContent, 'the whole sentence').toBe(
    en('field-changed-elsewhere', '0.6'),
  )
})

test('41 F1.6 (R3, entry page): a clash on tensor-split alone, device unchanged on both sides: the alert names the GPUs, focus goes to the GPUs fieldset, and Use this value restores device and tensor-split together', async () => {
  const { bff, main } = await openEntry({
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    instanceProfileModelEntry: reads(
      () => entry({ device: 'CUDA0,ROCm0', 'tensor-split': '1,1' }, 'r1'),
      () => entry({ device: 'CUDA0,ROCm0', 'tensor-split': '3,1' }, 'r2'),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  openCards(main)
  await waitFor(() =>
    expect(
      document.getElementById('model-profile-gpu-weight-CUDA0'),
    ).not.toBeNull(),
  )
  fireEvent.change(
    document.getElementById(
      'model-profile-gpu-weight-CUDA0',
    ) as HTMLInputElement,
    { target: { value: '2' } },
  )
  fireEvent.click(entrySave(main))
  await waitFor(() => expect(bff.to('GET', ENTRY)).toHaveLength(2))
  const gpus = en('model-profile-gpus')
  await waitFor(() =>
    expect(barAlerts(main)).toEqual([en('save-rebased-clash', gpus)]),
  )
  const fieldset = document.getElementById('model-profile-gpu-devices')
  expect(fieldset, 'the GPUs fieldset').not.toBeNull()
  const first = fieldset!.querySelector<HTMLElement>(
    'input:not([disabled]), select:not([disabled]), button:not([disabled])',
  )
  await waitFor(() => expect(document.activeElement).toBe(first))
  fireEvent.click(
    within(fieldset as HTMLElement).getByRole('button', {
      name: /^Use this value/,
    }),
  )
  expect(gpuBox('CUDA0').checked, 'CUDA0 in the fresh device').toBe(true)
  expect(gpuBox('ROCm0').checked, 'ROCm0 in the fresh device').toBe(true)
  const weight = (id: string) =>
    (
      document.getElementById(
        `model-profile-gpu-weight-${id}`,
      ) as HTMLInputElement
    ).value
  expect(weight('CUDA0'), "the fresh weight, not the user's old one").toBe('3')
  expect(weight('ROCm0'), 'the fresh weight of ROCm0').toBe('1')
})

test('41 F1.5 (R3): the rebase alert is not in the danger style: no save-alert and no danger class', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, 'top-k': '64' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(barAlerts(main)).toEqual([en('save-rebased')]))
  const alert = within(barOf(main)).getByRole('alert')
  expect(alert.className, 'not the danger style').not.toMatch(
    /save-alert|danger/,
  )
})

// ── F1.13: the strings ─────────────────────────────────────────────────

/** The brief's table (section 3) and the two texts it removes. */
const TABLE: Record<string, string> = {
  'save-rebasing': 'Changed elsewhere: reading it again…',
  'save-rebased': 'Changed elsewhere: read again, your edits kept.',
  'save-rebased-clash':
    'Changed elsewhere: read again, your edits kept. Also changed there: {0}.',
  'save-rebased-clean':
    'These settings changed elsewhere to the values you had set: nothing left to save.',
  'save-rebase-failed':
    'Not saved: these settings changed elsewhere after you opened them, and reading them again failed. Save again to retry, or Reload to drop your edits.',
  'field-changed-elsewhere': 'Changed elsewhere to {0}.',
  'field-changed-elsewhere-unset':
    'Changed elsewhere: removed, so the default applies.',
  'field-use-elsewhere': 'Use this value',
  'field-use-elsewhere-for': 'Use this value for {0}',
}

test('41 F1.13: strings/en_US.json holds the nine texts of the brief table and no longer the two old texts', () => {
  const file = strings as Record<string, string | undefined>
  for (const [key, text] of Object.entries(TABLE)) {
    expect(file[key], `strings/en_US.json ${key}`).toBe(text)
  }
  expect(file['api-model-profile-changed-elsewhere'], 'removed').toBeUndefined()
  expect(file['api-stale-revision-reread'], 'removed').toBeUndefined()
})

/** A DOMRect with the given top and bottom (jsdom draws no boxes). */
function rect(top: number, bottom: number): DOMRect {
  return {
    top,
    bottom,
    left: 0,
    right: 100,
    width: 100,
    height: bottom - top,
    x: 0,
    y: top,
    toJSON() {},
  } as DOMRect
}

test('CM7g (page, rebase): a clash on the model file picker focuses the picker through the Save-bar measure, so the page scrolls by the overlap', async () => {
  // jsdom applies no sheet: --space-3 is set inline, as the Save-bar measure reads it.
  document.documentElement.style.setProperty('--space-3', '12px')
  const FRESH_MODEL = '/models/theirs.gguf'
  const { main } = await openModel({
    modelFiles: [MINE_ROW],
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () =>
        reply(
          200,
          modelProfileDoc(
            { ...BASE },
            { revision: 'r2', values: { ...BASE, model: FRESH_MODEL } },
          ),
        ),
    ),
    modelProfileSave: reads(
      () => CONFLICT(),
      () => reply(200, { revision: 'r3', running: [] }),
    ),
  })
  openCards(main)
  await pickMine(main)
  const picker = await within(main).findByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  const scrollBy = vi.fn()
  window.scrollBy = scrollBy as unknown as typeof window.scrollBy
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      if (this.classList.contains('save-bar')) return rect(500, 560)
      if (this.classList.contains('field') && this.contains(picker))
        return rect(472, 560)
      if (this === picker) return rect(480, 500)
      return rect(0, 0)
    },
  )
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(document.activeElement).toBe(picker))
  expect(
    scrollBy.mock.calls.map(
      (args: unknown[]) => (args[0] as ScrollToOptions).top,
    ),
    'scrolled by the overlap above the bar',
  ).toEqual([72])
  vi.restoreAllMocks()
  document.documentElement.style.removeProperty('--space-3')
})
