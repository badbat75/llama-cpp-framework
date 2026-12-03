// Brief 17, slice U17e E1 (fe/briefs/17-ux-pass.md, section "U17e. Mark the
// changed fields", criteria 17 U17e.1 to .11): the server profile page marks
// every field its form changed, until it is saved or discarded. The shared
// parts (Field, Card, the label column) are here too; the model profile page
// and the entry page are E2, not this file. The CSS criteria (U17e.8, U17e.9)
// are in Reflow.test.ts, where the sheet is read as text; U17e.10 is nothing
// to build (no test). The UX check state of U17e.11 is pinned as text below.
//
// Test names cite the brief, `17 U17e.n`. The behaviour is read through the
// page: the field's `.field` class, its aria-describedby, the card toggles'
// accessible names and the save bar.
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
import strings from './strings/en_US.json'
import {
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const PUT = ['PUT', '/api/profiles/server/default'] as const

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  // The card layout is remembered in localStorage (CardControls): every test
  // starts with all cards open, as a first arrival does.
  localStorage.clear()
  startAt('#/profiles/server/default')
  dialogs = stubDialog()
})

afterEach(async () => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  localStorage.clear()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page, with its Server form loaded for `options`. */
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

/** The GPUs' node probe has answered (27 R5.4): its request went out and its loading line is gone. */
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

/** The fieldset or div of a field, by the name of its group or label. */
function fieldNamed(main: HTMLElement, label: string): HTMLElement {
  const g = within(main).queryByRole('group', { name: label })
  if (g) return g
  return within(main)
    .getByRole('combobox', { name: label })
    .closest('.field') as HTMLElement
}

/** The text input of a DefaultBoxField (its group names it). */
function textOf(main: HTMLElement, label: string): HTMLInputElement {
  return within(within(main).getByRole('group', { name: label })).getByRole(
    'textbox',
    { name: label },
  ) as HTMLInputElement
}

/** The default box of a DefaultBoxField, ticked or not. */
function defaultBox(main: HTMLElement, label: string): HTMLInputElement {
  return within(within(main).getByRole('group', { name: label })).getByRole(
    'checkbox',
    { name: en('field-default') },
  ) as HTMLInputElement
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** Max models: its default box unticked, then 2 typed (saved: default). */
function editMaxModels(main: HTMLElement) {
  fireEvent.click(defaultBox(main, en('server-max-models')))
  type(textOf(main, en('server-max-models')), '2')
}

/** Memory margin: 2048 typed (saved: 1024). */
function editMemoryMargin(main: HTMLElement) {
  type(textOf(main, en('server-memory-margin')), '2048')
}

/** The fields the page marks as changed (`.field.changed`). */
function marks(main: HTMLElement): Element[] {
  return [...main.querySelectorAll('.field.changed')]
}

/** The last element aria-describedby names: where the description goes. */
function lastDescribed(el: HTMLElement): HTMLElement | null {
  const ids = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
  const last = ids[ids.length - 1]
  return last === undefined ? null : document.getElementById(last)
}

/** `el` ends its description with the visually hidden changed text. */
function expectMarked(el: HTMLElement, what: string) {
  const mark = lastDescribed(el)
  expect(
    mark?.textContent,
    `${what}: the description ends with the changed text`,
  ).toBe(en('field-changed'))
  expect(
    mark?.classList.contains('visually-hidden'),
    `${what}: the changed text is visually hidden`,
  ).toBe(true)
}

/** No element names the changed text in its description, anywhere on the page. */
function expectNoMark(main: HTMLElement, what: string) {
  expect(
    [...main.querySelectorAll('[aria-describedby]')].filter(
      (el) =>
        lastDescribed(el as HTMLElement)?.textContent === en('field-changed'),
    ),
    `${what}: nothing names the changed text`,
  ).toEqual([])
}

/** The card toggle with this accessible name. */
function toggle(main: HTMLElement, name: string): HTMLElement {
  return within(main).getByRole('button', { name })
}

/** The Cards group's Collapse all (23 K.14). */
function collapseAll(main: HTMLElement) {
  const g = within(main).getByRole('group', {
    name: en('cards-controls-label'),
  })
  fireEvent.click(
    within(g).getByRole('button', { name: en('cards-collapse-all') }),
  )
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

function discardButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-discard') })
}

async function save(main: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(1))
}

// ── 17 U17e.1: the strings ──────────────────────────────────────────────

test('17 U17e.1: en_US.json holds field-changed and card-changed with the brief’s English', () => {
  // Typed as a map of keys: the file has no such keys yet, which is the red.
  const keys: Record<string, string> = strings
  expect(keys['field-changed']).toBe('Changed, not saved.')
  expect(keys['card-changed']).toBe('{0} changed')
})

// ── 17 U17e.2: a changed field is marked ────────────────────────────────

test('17 U17e.2: editing Max models marks its field, and no other field', async () => {
  const { main } = await loaded()
  editMaxModels(main)
  expect(
    fieldNamed(main, en('server-max-models')).classList.contains('changed'),
    'Max models is marked',
  ).toBe(true)
  expect(marks(main), 'the only marked field').toHaveLength(1)
})

test('17 U17e.2: the text input and the box describe themselves with the changed text last', async () => {
  const { main } = await loaded()
  editMaxModels(main)
  expectMarked(textOf(main, en('server-max-models')), 'the text input')
  expectMarked(defaultBox(main, en('server-max-models')), 'the box')
})

test('17 U17e.2: the mark is read on focus only: the changed text is in no live region', async () => {
  const { main } = await loaded()
  editMaxModels(main)
  // The text exists (the description), and no status or alert carries it.
  expectMarked(textOf(main, en('server-max-models')), 'the text input')
  const text = lastDescribed(textOf(main, en('server-max-models')))!
  expect(
    text.closest('[role="status"], [role="alert"], [aria-live]'),
    'not announced while typing',
  ).toBeNull()
})

// ── 17 U17e.3: the saved value back removes both ────────────────────────

test('17 U17e.3: typing the saved value back removes the mark and its description', async () => {
  const { main } = await loaded()
  editMemoryMargin(main)
  expect(marks(main), 'marked by the edit').toHaveLength(1)
  type(textOf(main, en('server-memory-margin')), '1024')
  expect(marks(main), 'the saved value clears the mark').toHaveLength(0)
  expectNoMark(main, 'after the saved value is typed back')
})

test('17 U17e.3: ticking the Max models box back removes the mark and its description', async () => {
  const { main } = await loaded()
  fireEvent.click(defaultBox(main, en('server-max-models')))
  expect(marks(main), 'unticked: marked').toHaveLength(1)
  fireEvent.click(defaultBox(main, en('server-max-models')))
  expect(marks(main), 'ticked back: no mark').toHaveLength(0)
  expectNoMark(main, 'after the box is ticked back')
})

// ── 17 U17e.4: checkboxes, selects and the secret ───────────────────────

test('17 U17e.4: a checkbox (Web UI) is marked, its checkbox describing itself with the changed text last', async () => {
  const { main } = await loaded()
  const webUi = within(
    within(main).getByRole('group', { name: en('server-web-ui') }),
  )
  fireEvent.click(
    webUi.getByRole('checkbox', { name: en('server-web-ui-toggle') }),
  )
  expect(
    fieldNamed(main, en('server-web-ui')).classList.contains('changed'),
  ).toBe(true)
  expectMarked(
    webUi.getByRole('checkbox', { name: en('server-web-ui-toggle') }),
    'the Web UI checkbox',
  )
})

test('17 U17e.4: a select (Log level) is marked, its select describing itself with the changed text last', async () => {
  const { main } = await loaded()
  const log = within(main).getByRole('combobox', {
    name: en('server-log-level'),
  })
  fireEvent.change(log, { target: { value: '5' } })
  expect(
    log.closest('.field')?.classList.contains('changed'),
    'Log level is marked',
  ).toBe(true)
  expectMarked(log, 'the Log level select')
})

test('17 U17e.4: the secret (API key) is marked, its input describing itself with the changed text last', async () => {
  const { main } = await loaded()
  const key = within(main).getByLabelText(en('server-api-key'), {
    selector: 'input',
  }) as HTMLInputElement
  type(key, 'sk-changed')
  expect(
    fieldNamed(main, en('server-api-key')).classList.contains('changed'),
    'API key is marked',
  ).toBe(true)
  expectMarked(key, 'the API key input')
})

test('17 U17e.4: with an error too, the error comes before the changed text in the description', async () => {
  const refusal = en(
    'api-not-whole-number-in-range',
    'ModelsMax',
    '2',
    '0',
    '1',
  )
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['ModelsMax', '2', '0', '1'],
        field: 'ModelsMax',
      }),
  })
  editMaxModels(main)
  await save(main, bff)
  await within(main).findByText(refusal)
  const input = textOf(main, en('server-max-models'))
  const ids = (input.getAttribute('aria-describedby') ?? '').split(/\s+/)
  const changed = lastDescribed(input)
  expect(changed?.textContent, 'the changed text is named').toBe(
    en('field-changed'),
  )
  const error = ids.find(
    (id) => document.getElementById(id)?.textContent === refusal,
  )
  expect(error, 'the error is named').toBeDefined()
  expect(
    ids.indexOf(error!),
    'the error comes before the changed text',
  ).toBeLessThan(ids.indexOf(changed!.id))
})

// ── 17 U17e.5: the GPUs radio ───────────────────────────────────────────

test('17 U17e.5: choosing another GPU radio marks the GPUs fieldset, its description ending with the changed text', async () => {
  const { bff, main } = await loaded()
  await devicesSettled(bff, main)
  const none = within(main).getByRole('radio', {
    name: en('server-devices-none'),
  })
  fireEvent.click(none)
  const fieldset = none.closest('fieldset') as HTMLElement
  expect(
    fieldset.classList.contains('field'),
    'the GPUs fieldset is a .field',
  ).toBe(true)
  expect(fieldset.classList.contains('changed'), 'GPUs is marked').toBe(true)
  expectMarked(fieldset, 'the GPUs fieldset')
})

test('17 U17e.5: choosing the saved GPU radio back removes the mark and its description', async () => {
  const { bff, main } = await loaded()
  await devicesSettled(bff, main)
  const all = within(main).getByRole('radio', {
    name: en('server-devices-all'),
  })
  const none = within(main).getByRole('radio', {
    name: en('server-devices-none'),
  })
  fireEvent.click(none)
  expect(
    (none.closest('fieldset') as HTMLElement).classList.contains('changed'),
    'marked first',
  ).toBe(true)
  fireEvent.click(all)
  const fieldset = all.closest('fieldset') as HTMLElement
  expect(
    fieldset.classList.contains('changed'),
    'saved radio back: no mark',
  ).toBe(false)
  expectNoMark(main, 'after the saved radio is chosen back')
})

// ── 17 U17e.6: Discard and the save clear the marks; refusals keep them ──

test('17 U17e.6: Discard removes every mark', async () => {
  const { main } = await loaded()
  editMaxModels(main)
  editMemoryMargin(main)
  expect(marks(main), 'two marks before Discard').toHaveLength(2)
  fireEvent.click(discardButton(main))
  expect(marks(main), 'Discard clears them all').toHaveLength(0)
  expectNoMark(main, 'after Discard')
})

test.each([['a 200', () => reply(200, { revision: 'r-10', running: false })]])(
  '17 U17e.6: %s save removes every mark',
  async (_name, answer) => {
    const { bff, main } = await loaded({ serverProfileSave: answer })
    editMaxModels(main)
    editMemoryMargin(main)
    expect(marks(main), 'two marks before the save').toHaveLength(2)
    await save(main, bff)
    await waitFor(() => expect(marks(main)).toHaveLength(0))
    expectNoMark(main, 'after the save')
  },
)

test.each([
  [
    'a 422',
    () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['ModelsMax', '2', '0', '1'],
        field: 'ModelsMax',
      }),
    en('api-not-whole-number-in-range', 'ModelsMax', '2', '0', '1'),
  ],
  [
    'a 409',
    () => reply(409, { key: 'server-changed-elsewhere', args: [] }),
    en('api-server-changed-elsewhere'),
  ],
  [
    'a failed save',
    () => Promise.reject(new TypeError('Failed to fetch')),
    en('save-failed'),
  ],
])('17 U17e.6: %s keeps every mark', async (_name, answer, settled) => {
  const { bff, main } = await loaded({ serverProfileSave: answer })
  editMaxModels(main)
  editMemoryMargin(main)
  expect(marks(main), 'two marks before the save').toHaveLength(2)
  await save(main, bff)
  await within(main).findByText(settled)
  expect(marks(main), 'the refused edits stay marked').toHaveLength(2)
})

test('17 U17e.6: an edit typed while a save runs stays marked; the saved fields clear', async () => {
  const put = deferred()
  const { bff, main } = await loaded({ serverProfileSave: () => put.promise })
  editMemoryMargin(main)
  expect(marks(main), 'marked before the save').toHaveLength(1)
  await save(main, bff)
  editMaxModels(main)
  put.resolve(reply(200, { revision: 'r-10', running: false }))
  await waitFor(() =>
    expect(
      fieldNamed(main, en('server-memory-margin')).classList.contains(
        'changed',
      ),
    ).toBe(false),
  )
  expect(
    fieldNamed(main, en('server-max-models')).classList.contains('changed'),
    'the edit made during the save stays marked',
  ).toBe(true)
  expect(marks(main), 'only that one').toHaveLength(1)
})

// ── 17 U17e.7: the card toggles carry the count ─────────────────────────

test('17 U17e.7: Resources with two changed fields reads "Resources" open and "Resources 2 changed" closed', async () => {
  const { main } = await loaded()
  editMaxModels(main)
  editMemoryMargin(main)
  expect(marks(main), 'two marks, Resources open').toHaveLength(2)
  expect(
    toggle(main, en('server-resources')),
    'open: its plain name',
  ).toBeTruthy()
  fireEvent.click(toggle(main, en('server-resources')))
  expect(
    toggle(main, `${en('server-resources')} ${en('card-changed', '2')}`),
    'closed: the count',
  ).toBeTruthy()
})

test('17 U17e.7: Collapse all shows the counts; a card with none reads its plain name', async () => {
  const { main } = await loaded()
  editMaxModels(main)
  editMemoryMargin(main)
  expect(marks(main), 'two marks first').toHaveLength(2)
  collapseAll(main)
  expect(
    within(main).getByRole('button', {
      name: `${en('server-resources')} ${en('card-changed', '2')}`,
    }),
    'Resources shows its count',
  ).toBeDefined()
  expect(
    within(main).getByRole('button', { name: en('server-network') }),
    'Network, with none, reads its plain name',
  ).toBeDefined()
})

test('17 U17e.7: Discard while Resources is closed removes its count; the toggle keeps the focus', async () => {
  const { main } = await loaded()
  editMaxModels(main)
  editMemoryMargin(main)
  expect(marks(main), 'two marks first').toHaveLength(2)
  const open = toggle(main, en('server-resources'))
  open.focus()
  fireEvent.click(open)
  const closed = toggle(
    main,
    `${en('server-resources')} ${en('card-changed', '2')}`,
  )
  expect(closed, 'the same toggle, closed, keeps the focus').toBe(open)
  expect(document.activeElement, 'focus stays on the toggle').toBe(closed)
  fireEvent.click(discardButton(main))
  expect(
    toggle(main, en('server-resources')),
    'Discard: no count',
  ).toBeDefined()
})

// ── 17 U17e.11: the UX check's state ────────────────────────────────────

test('17 U17e.11: ux/check.js has the server-profile-changed state: a changed field, a closed card with the count 1', () => {
  const checkJs = readFileSync(
    join(import.meta.dirname, '..', 'ux', 'check.js'),
    'utf8',
  )
  const at = checkJs.indexOf("name: 'server-profile-changed'")
  expect(at, 'the state is in the check').toBeGreaterThan(-1)
  const next = checkJs.indexOf("name: '", at + 1)
  const block = checkJs.slice(at, next === -1 ? undefined : next)
  expect(block, 'it expects a marked field').toContain('.field.changed')
  expect(block, 'it expects the toggle text "1 changed"').toMatch(
    /S\['card-changed'\]\.replace\('\{0\}',\s*'1'\)|'1 changed'/,
  )
})

// ── 17 U17e.4 (the E1 gap): a disabled control names no changed text ─────

test('17 U17e.4: a changed field a rule disables keeps its class, and its disabled checkbox names no changed text', async () => {
  // MCP proxy is disabled while Web UI is unticked (its `disabled={!v.Webui}`):
  // ticked, it is changed; Web UI unticked, the draft still differs, so the
  // field stays marked, while its disabled checkbox describes nothing as changed.
  const { main } = await loaded()
  const proxy = within(
    within(main).getByRole('group', { name: en('server-mcp-proxy') }),
  ).getByRole('checkbox', {
    name: en('server-mcp-proxy-toggle'),
  }) as HTMLInputElement
  fireEvent.click(proxy)
  expect(
    fieldNamed(main, en('server-mcp-proxy')).classList.contains('changed'),
    'marked by the tick',
  ).toBe(true)
  fireEvent.click(
    within(
      within(main).getByRole('group', { name: en('server-web-ui') }),
    ).getByRole('checkbox', {
      name: en('server-web-ui-toggle'),
    }),
  )
  expect(proxy.disabled, 'Web UI unticked disables the proxy box').toBe(true)
  expect(
    fieldNamed(main, en('server-mcp-proxy')).classList.contains('changed'),
    'still marked',
  ).toBe(true)
  expect(
    lastDescribed(proxy)?.textContent,
    'the disabled box names no changed text',
  ).not.toBe(en('field-changed'))
})
