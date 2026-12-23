// Brief 28, slice V2e (create forms by name), the New model profile form: its
// Name box keeps its mono class and autocapitalize off (a client types it), its
// hint reads the edit hint's words, a 201 goes to the id it answers, a create
// whose answer is unknown says so, and a name refusal marks Name with no field
// in the reply (28 V2e.1 to V2e.4). Fixtures are model ids of the list page.
// Test names cite the criterion first.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
import {
  MODELS_DIR,
  before,
  en,
  fakeBff,
  held,
  quiet,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelProfile,
  type ProfileNamesBody,
} from './test/bff.ts'

const LIST = '/api/profiles/model'
const QWEN = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`

const ROWS: ModelProfile[] = [
  {
    id: 'a1b2c3d4',
    name: 'Coder box',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    model: QWEN,
  },
  {
    id: '5e6f7a8b',
    name: 'Chat box',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    model: QWEN,
  },
]

const NAMES: ProfileNamesBody = {
  server: {},
  instance: {},
  model: { a1b2c3d4: 'Coder box', '5e6f7a8b': 'Chat box' },
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app at the model list, with the table loaded. */
async function loaded(options: BffOptions = {}) {
  startAt('#/profiles/model')
  const bff = fakeBff({ modelProfiles: ROWS, profileNames: NAMES, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  return { bff, main }
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

function key(el: HTMLElement, k: string) {
  fireEvent.keyDown(el, { key: k, code: k })
}

async function openForm(main: HTMLElement): Promise<HTMLElement> {
  press(within(main).getByRole('button', { name: en('model-profiles-new') }))
  return within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
}

function boxIn(form: HTMLElement, label: string): HTMLInputElement {
  return within(form).getByRole('textbox', { name: label }) as HTMLInputElement
}

function buttonIn(form: HTMLElement, keyName: string): HTMLElement {
  return within(form).getByRole('button', { name: en(keyName) })
}

function fileBox(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('combobox', {
    name: en('model-profile-model-file'),
  }) as HTMLInputElement
}

function described(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? '')
}

function creates(bff: ReturnType<typeof fakeBff>) {
  return bff.to('POST', LIST)
}

function listReads(bff: ReturnType<typeof fakeBff>) {
  return bff.to('GET', LIST)
}

/** The first file of the folder, picked with the keys (the form's default). */
async function pickFirst(form: HTMLElement) {
  const box = fileBox(form)
  await waitFor(() =>
    expect(
      form.querySelectorAll('[role="option"]').length,
      'the folder lists a file',
    ).toBeGreaterThan(0),
  )
  key(box, 'ArrowDown')
  key(box, 'Enter')
}

/** The strings file, read as text (the brief's wording is pinned literally). */
const table: Record<string, string> = JSON.parse(
  readFileSync(join(import.meta.dirname, 'strings', 'en_US.json'), 'utf8'),
)

// ── New model profile (28 V2e.1 to V2e.4) ───────────────────────────────

test('28 V2e.1: the model Name keeps its mono class and autocapitalize off, a client types it', async () => {
  const { main } = await loaded()
  const form = await openForm(main)
  const box = boxIn(form, en('model-profile-name'))
  expect(box.classList.contains('mono'), 'mono class').toBe(true)
  expect(box.getAttribute('autocapitalize'), 'autocapitalize off').toBe('off')
})

test("28 V2e.1 (amended by 91.10): the model Name hint says the name lists the model profile, and that a configuration's name is asked when one is added", () => {
  expect(table['model-profile-name-hint']).toBe(
    "Letters, digits, '.', '-' and '_'. This names the model profile in lists. Clients select the name of a configuration of it, asked when one is added.",
  )
})

test('28 V2e.2: the copy source lists each model profile by its name, its id the value', async () => {
  const { main } = await loaded()
  const form = await openForm(main)
  press(within(form).getByRole('radio', { name: en('model-source-copy') }))
  const select = within(form).getByRole('combobox', {
    name: en('model-profile-copy-from'),
  }) as HTMLSelectElement
  const option = [...select.querySelectorAll('option')].find(
    (o) => o.value === '5e6f7a8b',
  )
  expect(option?.textContent, 'the option text is the name').toBe('Chat box')
})

test('28 V2e.3: a 201 goes to the id the reply names, not to the typed name', async () => {
  const { bff, main } = await loaded({
    modelProfileCreate: () => reply(201, { id: 'qwen-chat-2' }),
  })
  const form = await openForm(main)
  type(boxIn(form, en('model-profile-name')), 'Qwen-Chat')
  await pickFirst(form)
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(window.location.hash).toBe('#/profiles/model/qwen-chat-2'),
  )
  expect(creates(bff), 'one create').toHaveLength(1)
})

test('28 V2e.3: a 503 says create-unknown and reads the list again', async () => {
  const { bff, main } = await loaded({
    modelProfileCreate: () =>
      reply(503, { key: 'client-unavailable', args: [] }),
  })
  const form = await openForm(main)
  const reads = listReads(bff).length
  type(boxIn(form, en('model-profile-name')), 'Qwen-Chat')
  await pickFirst(form)
  press(buttonIn(form, 'create-button'))
  await within(form).findByText(en('create-unknown'))
  await waitFor(() =>
    expect(listReads(bff).length, 'the list is read again').toBeGreaterThan(
      reads,
    ),
  )
})

test('28 V2e.4: an invalid-model-profile-id refusal with no field puts its text under Name, marks it and focuses it', async () => {
  const { main } = await loaded({
    modelProfileCreate: () =>
      reply(422, { key: 'invalid-model-profile-id', args: ['Qwen 27B'] }),
  })
  const form = await openForm(main)
  const name = boxIn(form, en('model-profile-name'))
  type(name, 'Qwen 27B')
  await pickFirst(form)
  press(buttonIn(form, 'create-button'))
  const text = en('api-invalid-model-profile-id', 'Qwen 27B')
  const error = await within(form).findByText(text)
  expect(before(name, error), 'the text is under Name').toBe(true)
  expect(name.getAttribute('aria-invalid'), 'Name is marked').toBe('true')
  expect(described(name), 'Name is described by it').toContain(text)
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on Name').toBe(name),
  )
  expect(within(form).queryAllByRole('alert'), 'not the alert').toHaveLength(0)
})

// ── The names are read before the page moves (28 V2e.3) ─────────────────

/** The names read after a create: `gate.names` while the gate is off; held
 * until `hold.resolve` while `gate.on`; refused 503 when `gate.on` and `gate.fail`. */
function namesGate() {
  const gate = { on: false, fail: false, names: NAMES }
  const hold = held()
  const profileNames = (init?: RequestInit) => {
    if (!gate.on) return reply(200, gate.names)
    if (gate.fail) return reply(503, { key: 'client-unavailable', args: [] })
    return hold.answer(init)
  }
  return { gate, hold, profileNames }
}

/** Every moment the page shows Name not read, from now until `stop()`. */
function watchUnread() {
  let hits = 0
  const observer = new MutationObserver(() => {
    if ((document.body.textContent ?? '').includes(en('name-unread'))) hits += 1
  })
  observer.observe(document.body, {
    childList: true,
    subtree: true,
    characterData: true,
  })
  return { hits: () => hits, stop: () => observer.disconnect() }
}

/** The names with one more profile of `pool` named `name`. */
function named(
  pool: keyof ProfileNamesBody,
  id: string,
  name: string,
): ProfileNamesBody {
  return { ...NAMES, [pool]: { ...NAMES[pool], [id]: name } }
}

test('28 V2e.3: with the names read held after the 201, the model page does not move yet', async () => {
  const names = namesGate()
  const { main } = await loaded({
    profileNames: names.profileNames,
    modelProfileCreate: () => reply(201, { id: 'qwen-chat-2' }),
  })
  const form = await openForm(main)
  type(boxIn(form, en('model-profile-name')), 'Qwen-Chat')
  await pickFirst(form)
  names.gate.on = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(names.hold.signals.length, 'the names are read').toBeGreaterThan(0),
  )
  expect(window.location.hash, 'the page has not moved').toBe(
    '#/profiles/model',
  )
})

test('28 V2e.3: released, the model page goes to the new id and never shows Name not read', async () => {
  const names = namesGate()
  const { bff, main } = await loaded({
    profileNames: names.profileNames,
    modelProfileCreate: () => reply(201, { id: 'qwen-chat-2' }),
  })
  const form = await openForm(main)
  type(boxIn(form, en('model-profile-name')), 'Qwen-Chat')
  await pickFirst(form)
  const unread = watchUnread()
  names.gate.on = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(names.hold.signals.length, 'the names are read').toBeGreaterThan(0),
  )
  names.gate.on = false
  names.gate.names = named('model', 'qwen-chat-2', 'Qwen-Chat')
  names.hold.resolve(reply(200, names.gate.names))
  await waitFor(() =>
    expect(window.location.hash).toBe('#/profiles/model/qwen-chat-2'),
  )
  await quiet(bff)
  unread.stop()
  expect(unread.hits(), 'Name not read was never on screen').toBe(0)
})

test('28 V2e.3: a failed model names read (503) still goes to the new id, the profile was created', async () => {
  const names = namesGate()
  const { main } = await loaded({
    profileNames: names.profileNames,
    modelProfileCreate: () => reply(201, { id: 'qwen-chat-2' }),
  })
  const form = await openForm(main)
  type(boxIn(form, en('model-profile-name')), 'Qwen-Chat')
  await pickFirst(form)
  names.gate.on = true
  names.gate.fail = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(window.location.hash).toBe('#/profiles/model/qwen-chat-2'),
  )
})

// ── Designer round for V2e (B1): a comment-markers refusal stays in the alert ──

test('28 V2e.4 (designer B1): a model comment-markers refusal keeps its text in the form alert and does not mark Name', async () => {
  const { main } = await loaded({
    modelProfileCreate: () =>
      reply(422, { key: 'comment-markers', args: ['Name'] }),
  })
  const form = await openForm(main)
  const name = boxIn(form, en('model-profile-name'))
  type(name, 'qwen;chat')
  await pickFirst(form)
  press(buttonIn(form, 'create-button'))
  const alert = await within(form).findByRole('alert')
  expect(alert.textContent, 'the alert says it').toContain(
    en('api-comment-markers', 'Name'),
  )
  expect(name.getAttribute('aria-invalid'), 'Name is not marked').not.toBe(
    'true',
  )
})

test('28 V2e (designer 4): the model new-profile note and copy hint read the designer wording', () => {
  expect(table['model-profiles-new-note']).toBe(
    'A new model profile is listed by no instance profile until you add it to one.',
  )
  expect(table['model-profile-copy-hint']).toBe(
    'Every setting of that profile is copied, comments included. No instance profile lists the copy until you add it to one.',
  )
})
