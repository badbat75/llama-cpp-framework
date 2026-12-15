// Brief 86, slice 86e (fe/briefs/86-instance-profile-follow-ups.md, section 86e,
// criteria 86.28 to 86.37): "Copy settings from another entry" on the instance
// profile's model entry page at `#/profiles/instance/<p>/models/<m>`. The copy
// reads the chosen entry and puts its values in the form, unsaved until Save
// changes; Discard undoes it. Failure paths come first.
//
// The words are the brief's English, read from the EN mirror of fe/src/test/bff.ts.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  MODEL_PROFILE_ID,
  before,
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
  type InstanceProfileModelEntryDoc,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const SERVER = 'office-server'
const MODEL = MODEL_PROFILE_ID
// The other entries of the profile, in the file's order: a named one, a second
// named one, and one whose name is unread.
const FIRST = 'Gemma-3-12B'
const FIRST_NAME = 'Gemma 12B'
const OTHER = 'Qwen3-14B'
const OTHER_NAME = 'Qwen 14B'
const UNNAMED = 'Llama-3-8B'
const ALL = [MODEL, FIRST, OTHER, UNNAMED]
const WITHOUT_OTHER = [MODEL, FIRST, UNNAMED]

const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const SOURCE_PATH = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(OTHER)}`
const PROFILE_PATH = `/api/profiles/instance/${PROFILE}`
const CTX = 'model-profile-ctx-size-control'

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: ALL, usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [{ id: SERVER, tags: [], port: 8081 }]
const MODEL_POOL: ModelProfile[] = [
  modelRow(MODEL, MODEL),
  modelRow(FIRST, FIRST_NAME),
  modelRow(OTHER, OTHER_NAME),
  modelRow(UNNAMED, null),
]

function modelRow(id: string, name: string | null): ModelProfile {
  return {
    id,
    name,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: `/m/${id}.gguf`,
  }
}

beforeEach(() => {
  localStorage.clear()
})

afterEach(() => {
  cleanup()
  localStorage.clear()
  startAt('')
})

// ── Fixtures ────────────────────────────────────────────────────────────

/** The instance profile read: the entries it lists, in the file's order. */
function profileBody(models: string[]) {
  return reply(200, {
    id: PROFILE,
    server: SERVER,
    models: models.map((id) => ({ id, keys: 10 })),
    usedBy: ['default'],
    revision: 'r1',
  })
}

/** This entry: the device of the server profile, a context of 8192. Its
 * `cache-type-k` is the default f16, which the source does not hold. */
function ownDoc() {
  return instanceProfileModelEntryDoc(
    { device: 'CUDA0,ROCm0', 'ctx-size': '8192' },
    { profile: PROFILE, server: SERVER, revision: 'r-own' },
  )
}

/** The chosen entry: `ctx-size`, `device` and `n-gpu-layers` only, so the
 * copy clears `cache-type-k` (and every other key the source does not hold). */
function sourceDoc(): InstanceProfileModelEntryDoc {
  return {
    profile: PROFILE,
    server: SERVER,
    model: OTHER,
    values: { device: 'ROCm0', 'ctx-size': '4096', 'n-gpu-layers': '40' },
    revision: 'r-source',
  }
}

/** The entry route: this entry answers `ownDoc()`, the chosen one `source`. */
function entryRoute(
  source: () => Response | Promise<Response> = () => reply(200, sourceDoc()),
) {
  return (_profile: string, model: string) =>
    model === OTHER ? source() : reply(200, ownDoc())
}

/** The entry page with its reads in and the bff quiet, the h1 named by the
 * model. `models` is the profile's list; `options` replace the defaults. */
async function page(options: BffOptions = {}, models: string[] = ALL) {
  const { bff, main } = mount({
    instanceProfile: () => profileBody(models),
    instanceProfileModelEntry: entryRoute(),
    ...options,
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return { bff, main }
}

/** Renders the entry page without waiting for it to settle. */
function mount(options: BffOptions) {
  startAt(instanceProfileModelHref(PROFILE, MODEL))
  const bff = fakeBff({
    instanceProfiles: POOL,
    modelProfile: () => reply(200, modelProfileDoc({}, { usedBy: [PROFILE] })),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

// ── Helpers ─────────────────────────────────────────────────────────────

/** The copy button, by its brief text. */
function copyButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', {
    name: en('instance-profile-entry-copy-open'),
  })
}

/** The panel the button controls (`aria-controls`). */
function panelOf(button: HTMLElement): HTMLElement {
  const id = button.getAttribute('aria-controls')
  const panel = id ? document.getElementById(id) : null
  expect(panel, 'the panel the copy button controls').not.toBeNull()
  return panel!
}

/** Opens the panel and returns its parts, once the button reports it open. */
async function openPanel(main: HTMLElement) {
  const button = copyButton(main)
  fireEvent.click(button)
  await waitFor(() => expect(button.getAttribute('aria-expanded')).toBe('true'))
  const panel = panelOf(button)
  const select = within(panel).getByRole('combobox', {
    name: en('instance-profile-entry-copy-from'),
  }) as HTMLSelectElement
  return { button, panel, select }
}

/** Chooses the other entry in the panel's select, by its option's text. */
async function chooseOther(panel: HTMLElement) {
  const select = within(panel).getByRole('combobox', {
    name: en('instance-profile-entry-copy-from'),
  }) as HTMLSelectElement
  const option = Array.from(select.options).find(
    (o) => o.textContent === OTHER_NAME,
  )
  expect(option, 'the option of the other entry').toBeDefined()
  fireEvent.change(select, { target: { value: option!.value } })
  await waitFor(() =>
    expect(select.selectedOptions[0]?.textContent).toBe(OTHER_NAME),
  )
}

/** The Replace button inside the open panel. */
function replaceOf(panel: HTMLElement): HTMLElement {
  return within(panel).getByRole('button', {
    name: en('instance-profile-entry-copy-button'),
  })
}

/** The entry page's Save bar. */
function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector<HTMLElement>('.save-bar')
  expect(el, 'the sticky Save bar').not.toBeNull()
  return el!
}

/** The number box of the context, which the copy changes. */
function ctxValue(): string {
  const el = document.getElementById(CTX)
  expect(el, 'the ctx-size field').not.toBeNull()
  return (el as HTMLInputElement).value
}

/** True when a role=status line of the page carries `text`. */
function statusHas(main: HTMLElement, text: string): boolean {
  return within(main)
    .queryAllByRole('status')
    .some((el) => (el.textContent ?? '').includes(text))
}

/** The text of the elements the select is described by, whitespace folded. */
function describedText(select: HTMLElement): string {
  const ids = (select.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
  return ids
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim()
}

/** The option texts of a select, in order. */
function optionTexts(select: HTMLSelectElement): string[] {
  return Array.from(select.options).map((o) => o.textContent ?? '')
}

// ── 86.28: when the control is drawn ────────────────────────────────────

test('86.28: the control is not drawn when the entry is missing (404), and the page says so', async () => {
  // The positive control: the same profile with this entry present draws it.
  const drawn = await page()
  expect(copyButton(drawn.main)).toBeTruthy()
  cleanup()
  const { main } = mount({
    instanceProfile: () => profileBody(ALL),
    instanceProfileModelEntry: () =>
      reply(404, { key: 'no-instance-profile-model', args: [] }),
  })
  await waitFor(() =>
    expect(main.textContent).toContain(
      en('instance-profile-entry-missing', MODEL, PROFILE),
    ),
  )
  expect(
    within(main).queryByRole('button', {
      name: en('instance-profile-entry-copy-open'),
    }),
  ).toBeNull()
})

test('86.28: the control is not drawn when the profile read fails, and the form is still drawn', async () => {
  // The positive control: the same page with the profile read answering draws it.
  const drawn = await page()
  expect(copyButton(drawn.main)).toBeTruthy()
  cleanup()
  const { main } = await page({
    instanceProfile: () => reply(503, { key: 'manager-unreachable', args: [] }),
  })
  expect(
    within(main).queryByRole('button', {
      name: en('instance-profile-entry-copy-open'),
    }),
  ).toBeNull()
  expect(document.getElementById(CTX), 'the form is drawn').not.toBeNull()
})

test("86.28: the control is not drawn when this entry is the profile's only entry", async () => {
  // The positive control: the profile with another entry draws it.
  const drawn = await page()
  expect(copyButton(drawn.main)).toBeTruthy()
  cleanup()
  const { main } = await page({}, [MODEL])
  expect(
    within(main).queryByRole('button', {
      name: en('instance-profile-entry-copy-open'),
    }),
  ).toBeNull()
})

test('86.28: the control is drawn when the profile lists another entry besides this one', async () => {
  const { main } = await page()
  expect(copyButton(main)).toBeTruthy()
})

test('86.28: the profile is read once on arrival, and opening the panel reads nothing', async () => {
  const { bff, main } = await page()
  expect(bff.to('GET', PROFILE_PATH)).toHaveLength(1)
  await openPanel(main)
  await quiet(bff)
  expect(bff.to('GET', PROFILE_PATH)).toHaveLength(1)
})

// ── 86.29: the button ───────────────────────────────────────────────────

test('86.29: the button reads aria-expanded false while closed and true once the panel is open', async () => {
  const { main } = await page()
  const button = copyButton(main)
  expect(button.getAttribute('aria-expanded')).toBe('false')
  await openPanel(main)
  expect(button.getAttribute('aria-expanded')).toBe('true')
})

test('86e: the open button carries icon-button-gap, the class that gives its icon the gap of the other icon buttons (designer review)', async () => {
  const { main } = await page()
  expect(copyButton(main).classList.contains('icon-button-gap')).toBe(true)
})

test('86.29: the button aria-controls the panel that holds the select', async () => {
  const { main } = await page()
  const { button, select } = await openPanel(main)
  expect(button.getAttribute('aria-controls')).toBeTruthy()
  expect(panelOf(button).contains(select)).toBe(true)
})

// ── 86.30: the panel ────────────────────────────────────────────────────

test('86.30: the select offers one option per other entry, in the file order, this entry left out', async () => {
  const { main } = await page()
  const { select } = await openPanel(main)
  expect(optionTexts(select)).toEqual([
    FIRST_NAME,
    OTHER_NAME,
    en('name-unread'),
  ])
})

test('86.30: the first other entry is the one selected when the panel opens', async () => {
  const { main } = await page()
  const { select } = await openPanel(main)
  expect(select.selectedOptions[0]?.textContent).toBe(FIRST_NAME)
})

test('86.30: an other entry with no name reads as name-unread in the select', async () => {
  const { main } = await page()
  const { select } = await openPanel(main)
  const last = select.options[select.options.length - 1]
  expect(last?.textContent).toBe(en('name-unread'))
})

test('86.30: the panel is headed by an h3 that carries the button text', async () => {
  const { main } = await page()
  await openPanel(main)
  expect(
    within(main).getByRole('heading', {
      level: 3,
      name: en('instance-profile-entry-copy-open'),
    }),
  ).toBeTruthy()
})

test("86.30: the note is the select's description", async () => {
  const { main } = await page()
  const { select } = await openPanel(main)
  expect(describedText(select)).toContain(
    en('instance-profile-entry-copy-note'),
  )
})

test('86.30: the note adds the unsaved-edits sentence once the form has unsaved edits', async () => {
  const { main } = await page()
  const { select } = await openPanel(main)
  fireEvent.change(document.getElementById(CTX)!, {
    target: { value: '2048' },
  })
  await waitFor(() =>
    expect(describedText(select)).toContain(
      en('instance-profile-entry-copy-dirty'),
    ),
  )
})

test('86.30: the note has no unsaved-edits sentence while the form is clean', async () => {
  const { main } = await page()
  const { select } = await openPanel(main)
  expect(describedText(select)).toContain(
    en('instance-profile-entry-copy-note'),
  )
  expect(describedText(select)).not.toContain(
    en('instance-profile-entry-copy-dirty'),
  )
})

test('86.30: opening the panel moves the focus to its select', async () => {
  const { main } = await page()
  const { select } = await openPanel(main)
  await waitFor(() => expect(document.activeElement).toBe(select))
})

test('86.30: Cancel closes the panel and returns the focus to the button', async () => {
  const { main } = await page()
  const { button, panel } = await openPanel(main)
  fireEvent.click(
    within(panel).getByRole('button', { name: en('create-cancel') }),
  )
  await waitFor(() =>
    expect(button.getAttribute('aria-expanded')).toBe('false'),
  )
  expect(document.activeElement).toBe(button)
})

test('86.30: Escape inside the panel closes it and returns the focus to the button', async () => {
  const { main } = await page()
  const { button, select } = await openPanel(main)
  fireEvent.keyDown(select, { key: 'Escape' })
  await waitFor(() =>
    expect(button.getAttribute('aria-expanded')).toBe('false'),
  )
  expect(document.activeElement).toBe(button)
})

// ── 86.31: Replace ──────────────────────────────────────────────────────

test('86.31: Replace reads the chosen entry once, by its entry route', async () => {
  const { bff, main } = await page()
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(bff.to('GET', SOURCE_PATH)).toHaveLength(1))
})

test('86.31: while the chosen entry is read the status says Reading its name and Replace is aria-disabled', async () => {
  const held = deferred()
  const { main } = await page({
    instanceProfileModelEntry: entryRoute(() => held.promise),
  })
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() =>
    expect(
      statusHas(main, en('instance-profile-entry-copy-reading', OTHER_NAME)),
    ).toBe(true),
  )
  expect(replaceOf(panel).getAttribute('aria-disabled')).toBe('true')
  held.resolve(reply(200, sourceDoc()))
  await waitFor(() =>
    expect(
      statusHas(main, en('instance-profile-entry-copy-done', OTHER_NAME)),
    ).toBe(true),
  )
})

test('86.31: a second press of Replace while the entry is read sends no second read', async () => {
  const held = deferred()
  const { bff, main } = await page({
    instanceProfileModelEntry: entryRoute(() => held.promise),
  })
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  fireEvent.click(replaceOf(panel))
  await quiet(bff)
  expect(bff.to('GET', SOURCE_PATH)).toHaveLength(1)
  held.resolve(reply(200, sourceDoc()))
  await waitFor(() =>
    expect(
      statusHas(main, en('instance-profile-entry-copy-done', OTHER_NAME)),
    ).toBe(true),
  )
})

test("86.31: on 200 the form takes the chosen entry's values and the Save bar says you have unsaved changes", async () => {
  const { main } = await page()
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(ctxValue()).toBe('4096'))
  await waitFor(() =>
    expect(bar(main).textContent).toContain(en('save-unsaved')),
  )
})

test('86.31: after the copy the panel closes and the done line names the chosen entry', async () => {
  const { main } = await page()
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() =>
    expect(
      statusHas(main, en('instance-profile-entry-copy-done', OTHER_NAME)),
    ).toBe(true),
  )
  expect(
    within(main).queryByRole('combobox', {
      name: en('instance-profile-entry-copy-from'),
    }),
  ).toBeNull()
})

test('86.31: after the copy the focus returns to the button', async () => {
  const { main } = await page()
  const { button, panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(document.activeElement).toBe(button))
})

test('86.31: Save changes after the copy sends the chosen values, and a key the source lacks as null', async () => {
  const { bff, main } = await page()
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(ctxValue()).toBe('4096'))
  fireEvent.click(
    within(bar(main)).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(bff.to('PUT', ENTRY_PATH)).toHaveLength(1))
  const body = bff.to('PUT', ENTRY_PATH)[0]!.body as {
    values: Record<string, string | null>
    revision: string
  }
  expect(body.values['ctx-size']).toBe('4096')
  expect(body.values['n-gpu-layers']).toBe('40')
  expect(body.values['cache-type-k']).toBeNull()
  expect(body.revision).toBe('r-own')
})

// ── 86.32: refusals ─────────────────────────────────────────────────────

test('86.32: a 404 names the chosen entry as gone, reads the profile again so its option goes, and keeps the panel open', async () => {
  let reads = 0
  const { bff, main } = await page({
    instanceProfile: () => profileBody(reads++ === 0 ? ALL : WITHOUT_OTHER),
    instanceProfileModelEntry: entryRoute(() =>
      reply(404, { key: 'no-instance-profile-model', args: [OTHER] }),
    ),
  })
  const { panel, select } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() =>
    expect(
      statusHas(main, en('api-no-instance-profile-model', OTHER_NAME)),
    ).toBe(true),
  )
  await waitFor(() => expect(bff.to('GET', PROFILE_PATH)).toHaveLength(2))
  await waitFor(() => expect(optionTexts(select)).not.toContain(OTHER_NAME))
  expect(panelOf(copyButton(main)).contains(select)).toBe(true)
})

test('86.32: a 404 keeps the focus on Replace', async () => {
  const { main } = await page({
    instanceProfileModelEntry: entryRoute(() =>
      reply(404, { key: 'no-instance-profile-model', args: [OTHER] }),
    ),
  })
  const { panel } = await openPanel(main)
  const replace = replaceOf(panel)
  await chooseOther(panel)
  fireEvent.click(replace)
  await waitFor(() =>
    expect(
      statusHas(main, en('api-no-instance-profile-model', OTHER_NAME)),
    ).toBe(true),
  )
  expect(document.activeElement).toBe(replace)
})

test('86.32: a 401 says the session has ended and asks to sign in again', async () => {
  const { main } = await page({
    instanceProfileModelEntry: entryRoute(() =>
      reply(401, { key: 'session-required', args: [] }),
    ),
  })
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() =>
    expect(statusHas(main, en('session-ended-retry'))).toBe(true),
  )
})

test('86.32: a 403 says the account is no longer a member of the pai group', async () => {
  const { main } = await page({
    instanceProfileModelEntry: entryRoute(() =>
      reply(403, { key: 'session-not-administrator', args: [] }),
    ),
  })
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(statusHas(main, en('session-revoked'))).toBe(true))
})

test('86.32: a 503 says the request was refused, with its key', async () => {
  const { main } = await page({
    instanceProfileModelEntry: entryRoute(() =>
      reply(503, { key: 'manager-unreachable', args: [] }),
    ),
  })
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() =>
    expect(statusHas(main, en('api-other', 'manager-unreachable'))).toBe(true),
  )
})

test('86.32: a 504 says the request was refused, with its key', async () => {
  const { main } = await page({
    instanceProfileModelEntry: entryRoute(() =>
      reply(504, { key: 'manager-timed-out', args: [] }),
    ),
  })
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() =>
    expect(statusHas(main, en('api-other', 'manager-timed-out'))).toBe(true),
  )
})

test('86.32: a read with no reply says the request did not go through', async () => {
  const { main } = await page({
    instanceProfileModelEntry: entryRoute(() =>
      Promise.reject(new TypeError('network down')),
    ),
  })
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(statusHas(main, en('request-failed'))).toBe(true))
})

// ── 86.33: nothing is written until Save changes ────────────────────────

test('86.33: Replace sends no PUT: the copy is unsaved until Save changes', async () => {
  const { bff, main } = await page()
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(ctxValue()).toBe('4096'))
  await quiet(bff)
  expect(bff.to('PUT', ENTRY_PATH)).toHaveLength(0)
})

test("86.33: Discard after the copy puts the entry's own values back and sends no PUT", async () => {
  const { bff, main } = await page()
  const { panel } = await openPanel(main)
  await chooseOther(panel)
  fireEvent.click(replaceOf(panel))
  await waitFor(() => expect(ctxValue()).toBe('4096'))
  await waitFor(() =>
    expect(bar(main).textContent).toContain(en('save-unsaved')),
  )
  fireEvent.click(
    within(bar(main)).getByRole('button', { name: en('save-discard') }),
  )
  await waitFor(() => expect(ctxValue()).toBe('8192'))
  await waitFor(() =>
    expect(bar(main).textContent).not.toContain(en('save-unsaved')),
  )
  expect(bff.to('PUT', ENTRY_PATH)).toHaveLength(0)
})

// ── 86.34: keyboard order ───────────────────────────────────────────────

test('86.34: in the open panel the controls follow the button in order: select, Replace, Cancel', async () => {
  const { main } = await page()
  const { button, panel, select } = await openPanel(main)
  const replace = replaceOf(panel)
  const cancel = within(panel).getByRole('button', {
    name: en('create-cancel'),
  })
  expect(before(button, select)).toBe(true)
  expect(before(select, replace)).toBe(true)
  expect(before(replace, cancel)).toBe(true)
})
