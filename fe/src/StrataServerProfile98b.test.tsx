// Brief 98b (S7wb, fe/briefs/98b-strata-server-profile.md) criteria 98b.1 to
// 98b.7: the Strata server profile page at #/profiles/server/<id>, drawn by the
// Strata form when the document's engine is strata. Criterion 98b.8 (320 px,
// 200 % text, dark and forced colours) is geometry and contrast: the UX check's
// (fe/ux/check.js STRATA_STATES), not pinned here. A llama.cpp server profile
// keeps its page (the guard at the end). Names: `98 98b.n:`.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
  waitFor,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  before,
  en,
  fakeBff,
  reply,
  serverProfileDoc,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/profiles/server/default'
const PUT = '/api/profiles/server/default'
/** The names the page reads (28 V2b): the server profile and its instance. */
const NAMES = {
  server: { default: 'default' },
  instance: { default: 'Main profile' },
  model: {},
}
/** The six rows, in the table's order (brief 98b section 2). */
const ROWS = [
  'strata-server-backend',
  'strata-server-parallel',
  'strata-server-shutdown',
  'strata-server-hosts',
  'strata-server-answer-room',
  'strata-server-close-retry',
] as const
/** The llama.cpp cards a Strata page draws none of (98b.1). */
const LLAMA_CARDS = [
  'server-network',
  'server-resources',
  'server-advanced',
  'server-snapshots',
  'server-sdk',
] as const

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt(HASH)
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** A Strata server profile's document as GET /api/profiles/server/default
 * reads it (brief 98b section 1). `values` holds the keys the file has. */
function strataDoc(
  values: Record<string, string> = { Parallel: '4' },
  extra: Record<string, unknown> = {},
) {
  return {
    id: 'default',
    name: 'default',
    engine: 'strata',
    engineAvailable: true,
    values,
    defaults: {
      ShutdownTimeout: '30',
      AnswerRoom: 'on',
      ReasoningCloseRetry: 'off',
    },
    backends: ['hip'],
    tags: [],
    revision: 'r-strata-1',
    usedBy: ['default'],
    instance: 'default',
    ...extra,
  }
}

/** The Strata page, with its Server card drawn. */
async function strata(
  doc: Record<string, unknown> = strataDoc(),
  options: BffOptions = {},
) {
  const bff = fakeBff({
    profileNames: NAMES,
    serverProfile: () => reply(200, doc),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'group',
    { name: en(ROWS[1]) },
    { timeout: 1500 },
  )
  return { bff, main }
}

/** A row's fieldset, named by its label. */
function row(main: HTMLElement, key: (typeof ROWS)[number]) {
  return within(main).getByRole('group', { name: en(key) })
}

/** A row's text input (Parallel, Allowed host names, the Stop wait box). */
function textOf(main: HTMLElement, key: (typeof ROWS)[number]) {
  return within(row(main, key)).getByRole('textbox', {
    name: en(key),
  }) as HTMLInputElement
}

/** A row's select (Backend, Keep room, Close an unfinished thinking). */
function selectOf(main: HTMLElement, key: (typeof ROWS)[number]) {
  return within(row(main, key)).getByRole('combobox', {
    name: en(key),
  }) as HTMLSelectElement
}

/** A DefaultBox row's box: ticked = the default. */
function boxOf(main: HTMLElement, key: (typeof ROWS)[number]) {
  return within(row(main, key)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** Ticks a DefaultBox row off, the way a user does before typing (its input is
 * disabled while the box is ticked). */
function untickRow(main: HTMLElement, key: (typeof ROWS)[number]) {
  const box = boxOf(main, key)
  if (box.checked) fireEvent.click(box)
}

/** Chooses the option of a select whose text is the words of `key`. */
function choose(select: HTMLSelectElement, key: string) {
  // Amended by 108a: a ticked Default box disables the select; a user unticks first.
  if (select.disabled) {
    fireEvent.click(
      within(select.closest('fieldset') as HTMLElement).getByRole('checkbox', {
        name: en('field-default'),
      }),
    )
  }
  const option = [...select.options].find((o) => o.textContent === en(key))
  expect(option, `the option ${key}`).toBeDefined()
  fireEvent.change(select, { target: { value: option!.value } })
}

/** The text of a select's selected option. */
function selectedText(select: HTMLSelectElement): string {
  return select.options[select.selectedIndex]?.textContent ?? ''
}

/** A refusal shown under a control: aria-invalid, and an error the
 * aria-describedby names that holds `text`, after the control. */
function errorUnder(el: HTMLElement, text: string) {
  expect(el.getAttribute('aria-invalid'), 'aria-invalid').toBe('true')
  const error = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .find((e) => e !== null && e.textContent === text)
  expect(error, `the error ${text} is linked`).toBeDefined()
  expect(before(el, error!), 'the error follows the control').toBe(true)
}

/** Whether an element is hidden from the reader (closed hint). */
function hidden(el: Element): boolean {
  return (
    el.closest('[hidden]') !== null || getComputedStyle(el).display === 'none'
  )
}

/** The About toggle of a row: its name is "About" and the label. */
function about(main: HTMLElement, key: (typeof ROWS)[number]) {
  return within(main).getByRole('button', {
    name: `${en('field-about')} ${en(key)}`,
  })
}

// ── 98b.1: the page's parts ─────────────────────────────────────────────

test('98 98b.1: the page draws its six rows in the table order, each in its own field', async () => {
  const { main } = await strata()
  for (let i = 1; i < ROWS.length; i++) {
    expect(
      before(row(main, ROWS[i - 1]!), row(main, ROWS[i]!)),
      `${ROWS[i - 1]} comes before ${ROWS[i]}`,
    ).toBe(true)
  }
})

test('98 98b.1: the page draws the engine line under its heading', async () => {
  const { main } = await strata()
  const h1 = within(main).getByRole('heading', { level: 1 })
  const line = within(main).getByText(
    en('server-profile-engine', en('engine-name-strata')),
  )
  expect(before(h1, line), 'the engine line follows the h1').toBe(true)
})

test('98 98b.1: a Strata page draws none of the llama.cpp cards', async () => {
  const { main } = await strata()
  for (const card of LLAMA_CARDS) {
    expect(
      within(main).queryByRole('heading', { level: 3, name: en(card) }),
      `no ${card} card`,
    ).toBeNull()
  }
})

test('98 98b.1: a Strata page keeps its name pencil, Delete and Save bar', async () => {
  const { main } = await strata()
  expect(
    within(main).getByRole('button', { name: en('profile-name-edit') }),
  ).toBeTruthy()
  expect(
    within(main).getByRole('button', { name: en('server-profile-delete') }),
  ).toBeTruthy()
  expect(saveButton(main)).toBeTruthy()
})

// ── 98b.2: the read and the save ────────────────────────────────────────

test('98 98b.2: a row shows the value the file has, as the file spells it', async () => {
  const { main } = await strata(strataDoc({ Parallel: '6', AnswerRoom: 'off' }))
  expect(textOf(main, 'strata-server-parallel').value).toBe('6')
  expect(selectedText(selectOf(main, 'strata-server-answer-room'))).toBe(
    en('option-off'),
  )
})

test('98 98b.2: an absent ShutdownTimeout reads as the default: its box ticked', async () => {
  const { main } = await strata(strataDoc({}))
  expect(boxOf(main, 'strata-server-shutdown').checked).toBe(true)
})

test('98 98b.2 (amended by 108a): an absent AnswerRoom reads as its ticked box over the default on', async () => {
  const { main } = await strata(strataDoc({}))
  expect(boxOf(main, 'strata-server-answer-room').checked).toBe(true)
  expect(selectedText(selectOf(main, 'strata-server-answer-room'))).toBe(
    en('option-on'),
  )
})

test('98 98b.2 (amended by 108a, 120 FU120.4): an absent Backend with one build installed shows that build as text, with no select', async () => {
  const { main } = await strata(strataDoc({}))
  const group = row(main, 'strata-server-backend')
  expect(within(group).queryByRole('combobox')).toBeNull()
  expect(within(group).getByText(en('strata-backend-hip'))).toBeTruthy()
})

test('98 98b.2: the Backend options are the installed builds by their names, and "choose" is selected with two and none chosen', async () => {
  const { main } = await strata(strataDoc({}, { backends: ['hip', 'cuda'] }))
  const select = selectOf(main, 'strata-server-backend')
  expect([...select.options].map((o) => o.textContent)).toEqual([
    en('option-choose'),
    en('strata-backend-hip'),
    en('strata-backend-cuda'),
  ])
  expect(selectedText(select)).toBe(en('option-choose'))
})

test('98 98b.2: Save sends only the row that changed', async () => {
  const { bff, main } = await strata()
  type(textOf(main, 'strata-server-parallel'), '6')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const saves = bff.to('PUT', PUT)
  expect(saves, 'one save, to the profile').toHaveLength(1)
  expect(saves[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { Parallel: '6' },
  })
})

test('98 98b.2: a row put back to its default sends null for its key', async () => {
  const { bff, main } = await strata(strataDoc({ ShutdownTimeout: '60' }))
  fireEvent.click(boxOf(main, 'strata-server-shutdown'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = bff.to('PUT', PUT)[0]!.body as {
    values: Record<string, unknown>
  }
  expect(body.values).toEqual({ ShutdownTimeout: null })
})

test('98 98b.2: a changed row is marked and Save is enabled; changing it back unmarks it', async () => {
  const { main } = await strata()
  const parallel = textOf(main, 'strata-server-parallel')
  type(parallel, '6')
  expect(
    within(row(main, 'strata-server-parallel')).queryByText(
      en('field-changed'),
    ),
    'the row is marked',
  ).not.toBeNull()
  expect(saveButton(main).hasAttribute('disabled'), 'Save is enabled').toBe(
    false,
  )
  type(parallel, '4')
  expect(
    within(row(main, 'strata-server-parallel')).queryByText(
      en('field-changed'),
    ),
    'the mark is gone',
  ).toBeNull()
})

// ── 98b.3: Backend unset with two builds ────────────────────────────────

test('98 98b.3: with two builds and none chosen, Save is refused on the client: the choose error under Backend, focus there, nothing sent', async () => {
  const { bff, main } = await strata(
    strataDoc({}, { backends: ['hip', 'cuda'] }),
  )
  untickRow(main, 'strata-server-parallel')
  type(textOf(main, 'strata-server-parallel'), '6')
  fireEvent.click(saveButton(main))
  const backend = selectOf(main, 'strata-server-backend')
  await within(row(main, 'strata-server-backend')).findByText(
    en('field-error-choose'),
  )
  errorUnder(backend, en('field-error-choose'))
  await waitFor(() => expect(document.activeElement).toBe(backend))
  expect(bff.to('PUT', PUT), 'nothing sent').toHaveLength(0)
})

test('98 98b.3: the manager strata-backend-unset shows under the Backend select', async () => {
  const { main } = await strata(
    strataDoc({ Backend: 'hip' }, { backends: ['hip', 'cuda'] }),
    {
      serverProfileSave: () =>
        reply(422, {
          key: 'strata-backend-unset',
          args: ['hip', 'cuda'],
          field: 'Backend',
        }),
    },
  )
  untickRow(main, 'strata-server-parallel')
  type(textOf(main, 'strata-server-parallel'), '6')
  fireEvent.click(saveButton(main))
  const text = en('api-strata-backend-unset', 'hip', 'cuda')
  await within(row(main, 'strata-server-backend')).findByText(text)
  errorUnder(selectOf(main, 'strata-server-backend'), text)
  await waitFor(() =>
    expect(document.activeElement).toBe(
      selectOf(main, 'strata-server-backend'),
    ),
  )
})

// ── 98b.4: a manager refusal on a row ───────────────────────────────────

test('98 98b.4: a 422 naming a row shows its text under the row, aria-invalid, and focuses the control', async () => {
  const { main } = await strata(strataDoc(), {
    serverProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['Parallel', '6', '1', '4'],
        field: 'Parallel',
      }),
  })
  const parallel = textOf(main, 'strata-server-parallel')
  type(parallel, '6')
  fireEvent.click(saveButton(main))
  const text = en('api-not-whole-number-in-range', 'Parallel', '6', '1', '4')
  await within(row(main, 'strata-server-parallel')).findByText(text)
  errorUnder(parallel, text)
  await waitFor(() => expect(document.activeElement).toBe(parallel))
})

test('98 98b.4: after a refusal the draft stays, and the other rows are untouched', async () => {
  const { main } = await strata(strataDoc(), {
    serverProfileSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['Parallel', '6', '1', '4'],
        field: 'Parallel',
      }),
  })
  type(textOf(main, 'strata-server-parallel'), '6')
  untickRow(main, 'strata-server-hosts') // 108a: a ticked box disables the input
  type(textOf(main, 'strata-server-hosts'), 'nas.local')
  fireEvent.click(saveButton(main))
  await within(row(main, 'strata-server-parallel')).findByText(
    en('api-not-whole-number-in-range', 'Parallel', '6', '1', '4'),
  )
  expect(textOf(main, 'strata-server-parallel').value).toBe('6')
  expect(textOf(main, 'strata-server-hosts').value).toBe('nas.local')
})

test('98 98b.4: a 422 with no field and a key the page has no text for shows api-other under the Save bar', async () => {
  const { main } = await strata(strataDoc(), {
    serverProfileSave: () => reply(422, { key: 'no-such-key', args: [] }),
  })
  type(textOf(main, 'strata-server-parallel'), '6')
  fireEvent.click(saveButton(main))
  await within(main).findByText(
    en('save-refused', en('api-other', 'no-such-key')),
  )
})

// ── 98b.5: a save that touches a running instance ───────────────────────

test('98 98b.5: a save answering a running instance reads the existing restart status', async () => {
  const { main } = await strata(strataDoc(), {
    serverProfileSave: () =>
      reply(200, {
        revision: 'r-strata-2',
        running: ['default'],
        notConverged: [],
      }),
  })
  type(textOf(main, 'strata-server-parallel'), '6')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved-restart-ids', 'default'))
})

// ── 98b.7: keyboard and screen reader ───────────────────────────────────

test('98 98b.7: each row has a closed About toggle named by its label', async () => {
  const { main } = await strata()
  for (const key of ROWS) {
    expect(about(main, key).getAttribute('aria-expanded'), key).toBe('false')
  }
})

test('98 98b.7: About opens its row hint, which its aria-controls names', async () => {
  const { main } = await strata()
  const toggle = about(main, 'strata-server-parallel')
  fireEvent.click(toggle)
  expect(toggle.getAttribute('aria-expanded')).toBe('true')
  const hint = en('strata-server-parallel-hint').split('\n')[0]!
  const region = document.getElementById(
    toggle.getAttribute('aria-controls') ?? '',
  )
  expect(region?.textContent, 'the hint is the controlled region').toContain(
    hint,
  )
})

test('98 98b.7: the hint of a row is closed at first', async () => {
  const { main } = await strata()
  const hint = within(main).queryByText(
    en('strata-server-parallel-hint').split('\n')[0]!,
  )
  expect(hint === null || hidden(hint), 'no open hint').toBe(true)
})

test('98 98b.7: the row controls follow the table order, each About before its control', async () => {
  const { main } = await strata(
    strataDoc(undefined, { backends: ['hip', 'cuda'] }),
  )
  const controls = ROWS.map((key) =>
    key === 'strata-server-parallel' ||
    key === 'strata-server-shutdown' ||
    key === 'strata-server-hosts'
      ? // 108e.4b: a ticked words default draws a span, no input: the box then.
        (within(row(main, key)).queryByRole('textbox') ?? boxOf(main, key))
      : selectOf(main, key),
  )
  for (let i = 0; i < ROWS.length; i++) {
    expect(
      before(about(main, ROWS[i]!), controls[i]!),
      `the About of ${ROWS[i]} is before its control`,
    ).toBe(true)
    if (i > 0) {
      expect(
        before(controls[i - 1]!, controls[i]!),
        `${ROWS[i - 1]} comes before ${ROWS[i]}`,
      ).toBe(true)
    }
  }
})

test('98 98b.7: a change writes nothing until Save', async () => {
  const { bff, main } = await strata()
  type(textOf(main, 'strata-server-parallel'), '6')
  expect(bff.to('PUT', PUT), 'no write before Save').toHaveLength(0)
})

// ── 98b.2: what Save sends, row by row ──────────────────────────────────

test('98 98b.2: a save with several changed rows sends exactly those keys', async () => {
  const { bff, main } = await strata()
  type(textOf(main, 'strata-server-parallel'), '6')
  untickRow(main, 'strata-server-hosts') // 108a: a ticked box disables the input
  type(textOf(main, 'strata-server-hosts'), 'nas.local')
  choose(selectOf(main, 'strata-server-answer-room'), 'option-off')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { Parallel: '6', AllowedHosts: 'nas.local', AnswerRoom: 'off' },
  })
})

test('98 98b.2: a Backend chosen sends its build name', async () => {
  const { bff, main } = await strata(
    strataDoc({}, { backends: ['hip', 'cuda'] }),
  )
  choose(selectOf(main, 'strata-server-backend'), 'strata-backend-hip')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { Backend: 'hip' },
  })
})

test('98 98b.2: AnswerRoom "off" sends off', async () => {
  const { bff, main } = await strata()
  choose(selectOf(main, 'strata-server-answer-room'), 'option-off')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { AnswerRoom: 'off' },
  })
})

test('98 98b.2 (amended by 108a): AnswerRoom put back to its ticked box sends null', async () => {
  const { bff, main } = await strata(strataDoc({ AnswerRoom: 'off' }))
  fireEvent.click(boxOf(main, 'strata-server-answer-room'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { AnswerRoom: null },
  })
})

test('98 98b.2: ReasoningCloseRetry "off" sends off', async () => {
  const { bff, main } = await strata()
  choose(selectOf(main, 'strata-server-close-retry'), 'option-off')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { ReasoningCloseRetry: 'off' },
  })
})

test('98 98b.2 (amended by 108a): ReasoningCloseRetry put back to its ticked box sends null', async () => {
  const { bff, main } = await strata(strataDoc({ ReasoningCloseRetry: 'on' }))
  fireEvent.click(boxOf(main, 'strata-server-close-retry'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { ReasoningCloseRetry: null },
  })
})

test('98 98b.2: a cleared Allowed host names box sends null for its key', async () => {
  const { bff, main } = await strata(strataDoc({ AllowedHosts: 'nas.local' }))
  type(textOf(main, 'strata-server-hosts'), '')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({
    revision: 'r-strata-1',
    values: { AllowedHosts: null },
  })
})

test('98 98b.2: unticking an absent ShutdownTimeout shows its default 30 in the input, as the llama.cpp form does', async () => {
  const { main } = await strata(strataDoc({}))
  fireEvent.click(boxOf(main, 'strata-server-shutdown'))
  expect(textOf(main, 'strata-server-shutdown').value).toBe('30')
})

// ── 98b.1 and 98b.4: the frozen page, and a refusal on AnswerRoom ───────

test('98 98b.1: an unavailable engine disables every row, draws no Save button and keeps Delete', async () => {
  const { main } = await strata(
    strataDoc({}, { engineAvailable: false, backends: ['hip', 'cuda'] }),
  )
  for (const key of ROWS) {
    const controls = [...row(main, key).querySelectorAll('input, select')]
    expect(controls.length, `${key} has controls`).toBeGreaterThan(0)
    expect(
      controls.every((c) => (c as HTMLInputElement).disabled),
      `${key} is disabled`,
    ).toBe(true)
  }
  expect(
    within(main).queryByRole('button', { name: en('save-button') }),
    'no Save button',
  ).toBeNull()
  expect(
    within(main).getByRole('button', { name: en('server-profile-delete') }),
  ).toBeTruthy()
})

test('98 98b.4: a 422 not-one-of on AnswerRoom shows under that row, aria-invalid, focus on the select', async () => {
  const { main } = await strata(strataDoc(), {
    serverProfileSave: () =>
      reply(422, {
        key: 'not-one-of',
        args: ['AnswerRoom', 'maybe', 'on, off'],
        field: 'AnswerRoom',
      }),
  })
  const select = selectOf(main, 'strata-server-answer-room')
  choose(select, 'option-off')
  fireEvent.click(saveButton(main))
  const text = en('api-not-one-of', 'AnswerRoom', 'maybe', 'on, off')
  await within(row(main, 'strata-server-answer-room')).findByText(text)
  errorUnder(select, text)
  await waitFor(() => expect(document.activeElement).toBe(select))
})

// ── 98b.9: the section heading, the card title and the intro ───────────

test('98 98b.9: the Strata page keeps the section heading "Server" and draws its card without a second title', async () => {
  const { main } = await strata()
  expect(
    within(main).getByRole('heading', { level: 2, name: en('server-title') }),
    'the section heading',
  ).toBeTruthy()
  expect(
    within(main).queryByRole('heading', { level: 3, name: en('server-title') }),
    'no card title repeats it',
  ).toBeNull()
})

test('98 98b.9: the Strata page intro is the Strata key, not the llama-server one', async () => {
  const { main } = await strata()
  expect(
    within(main).getByText(en('server-profile-intro-strata')),
    'the Strata intro',
  ).toBeTruthy()
  expect(
    within(main).queryByText(en('server-profile-intro')),
    'no llama-server intro',
  ).toBeNull()
})

// ── Guard: a llama.cpp server profile keeps its page ────────────────────

test('98 98b (guard): a llama.cpp server profile draws its Network card and no Strata row', async () => {
  startAt(HASH)
  fakeBff({
    profileNames: NAMES,
    serverProfile: () => reply(200, serverProfileDoc()),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  expect(
    within(main).queryByRole('group', { name: en('strata-server-backend') }),
    'no Backend row on a llama.cpp profile',
  ).toBeNull()
  expect(
    within(main).getByText(en('server-profile-intro')),
    'the llama-server intro stays',
  ).toBeTruthy()
})

// ── 120 FU120.4: the Backend is text with one build, a select otherwise ─

test('120 FU120.4: with one build the Backend control is a p with the control id showing the build name, and label, hint and About stay', async () => {
  const { main } = await strata(strataDoc({}))
  const group = row(main, 'strata-server-backend')
  const shown = within(group).getByText(en('strata-backend-hip'))
  expect(shown.tagName).toBe('P')
  expect(shown.id, 'it carries the control id').not.toBe('')
  expect(group.querySelector('select')).toBeNull()
  for (const line of en('strata-server-backend-hint').split('\n'))
    if (line.trim() !== '')
      expect(within(group).getByText(line.trim())).toBeTruthy()
})

test('120 FU120.4: with two builds the select stays: choose, then the two builds', async () => {
  const { main } = await strata(strataDoc({}, { backends: ['hip', 'cuda'] }))
  const select = selectOf(main, 'strata-server-backend')
  expect([...select.options].map((o) => o.textContent)).toEqual([
    en('option-choose'),
    en('strata-backend-hip'),
    en('strata-backend-cuda'),
  ])
})

test('120 FU120.4: one build installed but the file names another (cuda) keeps the select, with the not-installed answer to fix', async () => {
  const { main } = await strata(strataDoc({ Backend: 'cuda' }))
  const group = row(main, 'strata-server-backend')
  expect(within(group).getByRole('combobox')).toBeTruthy()
})

test.each([
  ['empty', {}],
  ['hip', { Backend: 'hip' }],
])(
  '120 FU120.4: one build with Backend %s in the file shows as text, and a save carries no Backend key, as before (only the row that changed)',
  async (_name, values) => {
    const { bff, main } = await strata(strataDoc({ Parallel: '4', ...values }))
    const group = row(main, 'strata-server-backend')
    expect(group.querySelector('select')).toBeNull()
    expect(within(group).getByText(en('strata-backend-hip')).tagName).toBe('P')
    type(textOf(main, 'strata-server-parallel'), '6')
    fireEvent.click(saveButton(main))
    await within(main).findByText(en('save-saved'))
    expect((bff.to('PUT', PUT)[0]!.body as { values: unknown }).values).toEqual(
      { Parallel: '6' },
    )
  },
)

test('98 13c: a Strata build that is not installed has a line under Backend that the select names', async () => {
  const { main } = await strata(strataDoc({ Backend: 'cuda' }))
  const line = within(row(main, 'strata-server-backend')).getByText(
    en('strata-server-backend-missing'),
  )
  expect(
    selectOf(main, 'strata-server-backend')
      .getAttribute('aria-describedby')
      ?.split(' '),
  ).toContain(line.id)
})

test('98 13c: an installed build has no such line', async () => {
  const { main } = await strata(
    strataDoc({ Backend: 'cuda' }, { backends: ['hip', 'cuda'] }),
  )
  expect(
    within(main).queryByText(en('strata-server-backend-missing')),
  ).toBeNull()
})
