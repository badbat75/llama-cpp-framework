// fe/src/SettingsSessionTimeout133a.test.tsx
// Brief 133 (fe/briefs/133-switching-figures-and-session-timeout.md), slice
// 133a: Settings > System saves the session's idle limit (`web.session-idle`,
// the last row of GET /api/settings). "133.n" is the brief's criterion n.
// 133.11's geometry (320 and 1280 px) is the UX check's (fe/ux/check.js).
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
  before,
  en,
  fakeBff,
  findText,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const SYSTEM = '#/settings/system'
const GET = '/api/settings'
const PUT = '/api/settings/web.session-idle'
const FOLDER = '/var/lib/private-ai/models'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  dialogs.restore()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The row as the bff sends it: no line, unless `row` says otherwise. */
const sessionRow = (row: Record<string, unknown> = {}) => ({
  value: null,
  effective: '30',
  reason: null,
  default: '30',
  ...row,
})

/** A row whose line is `minutes`. */
const line = (minutes: string) => ({ value: minutes, effective: minutes })

/** The settings body with the session row; `null`: an older manager's. */
function body(row: Record<string, unknown> | null = {}) {
  return {
    ...SETTINGS,
    settings: {
      ...SETTINGS.settings,
      'node.models-dir': {
        value: null,
        effective: FOLDER,
        reason: null,
        default: FOLDER,
      },
      ...(row === null ? {} : { 'web.session-idle': sessionRow(row) }),
    },
  }
}

/** The settings reads in turn: `first`, then `then` for every later one. */
function reads(
  first: Record<string, unknown>,
  then: Record<string, unknown>,
): BffOptions['settings'] {
  let n = 0
  return () => reply(200, body((n += 1) === 1 ? first : then))
}

async function open(
  options: BffOptions = {},
  row: Record<string, unknown> | null = {},
) {
  const bff = fakeBff({
    settings: body(row),
    modelProfiles: [],
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(SYSTEM)
  return { bff, main: screen.getByRole('main') }
}

/** The page once its read landed, with the session section there. */
async function loaded(
  options: BffOptions = {},
  row: Record<string, unknown> | null = {},
) {
  const r = await open(options, row)
  await within(r.main).findByRole('heading', {
    level: 2,
    name: en('settings-session-title'),
  })
  return r
}

function byId<T extends HTMLElement = HTMLElement>(id: string): T {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no element #${id}`)
  return el as T
}

const box = () => byId<HTMLInputElement>('settings-session-box')
const input = () => byId<HTMLInputElement>('settings-session-control')
const errorLine = () => document.getElementById('settings-session-error')
const fieldOf = (main: HTMLElement) =>
  within(main).getByRole('group', { name: en('settings-session-label') })
const saveOf = (main: HTMLElement) =>
  within(fieldOf(main)).getByRole('button', {
    name: en('settings-session-save'),
  })
const describedBy = (el: HTMLElement) =>
  el.getAttribute('aria-describedby')?.split(' ') ?? []

const folderBox = () => byId<HTMLInputElement>('settings-models-dir-box')
const folderInput = () => byId<HTMLInputElement>('settings-models-dir-control')
const folderField = (main: HTMLElement) =>
  within(main).getByRole('group', { name: en('settings-folder') })
const folderSaveOf = (main: HTMLElement) =>
  within(folderField(main)).getByRole('button', {
    name: en('settings-models-dir-save'),
  })

const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })

/** Unticks the session box and types. */
function give(value: string) {
  if (box().checked) fireEvent.click(box())
  type(input(), value)
}

function press(button: HTMLElement) {
  button.focus()
  fireEvent.click(button)
}

const puts = (bff: ReturnType<typeof fakeBff>) => bff.to('PUT', PUT)

/** The long-session Notice, null when it does not show. */
const longNotice = (main: HTMLElement) =>
  Array.from(main.querySelectorAll<HTMLElement>('.notice')).find(
    (el) => el.textContent?.trim() === en('settings-session-long'),
  ) ?? null

/** True when leaving the tab would ask. */
function guarded() {
  const e = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(e)
  return e.defaultPrevented
}

// ── 133.1: the section ──────────────────────────────────────────────────

test('133.1: the section stands after the models folder and its outside line, before Logs: h2, intro, one field', async () => {
  const { main } = await loaded({
    modelProfiles: [
      {
        id: 'a1',
        name: 'Far',
        model: '/elsewhere/far.gguf',
        tags: [],
        engine: 'llama.cpp',
        engineAvailable: true,
      },
    ],
  })
  const outside = await waitFor(() => byId('settings-models-dir-outside'))
  expect(Array.from(main.querySelectorAll('h2'), (h) => h.textContent)).toEqual(
    [
      en('settings-models-dir-title'),
      en('settings-session-title'),
      en('settings-logs-title'),
    ],
  )
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('settings-session-title'),
  })
  expect(before(outside, h2), 'after the outside line').toBe(true)
  const intro = h2.nextElementSibling as HTMLElement
  expect(intro.textContent?.trim()).toBe(en('settings-session-intro'))
  expect(intro.classList.contains('intro')).toBe(true)
  expect(intro.nextElementSibling).toBe(fieldOf(main))
  expect(main.querySelectorAll('fieldset')).toHaveLength(2)
})

test('133.1: the field: box "default (30 min)", numeric input, the unit min, Save session timeout; no line ticks the box and shows the default', async () => {
  const { main } = await loaded()
  const field = fieldOf(main)
  expect(
    within(field).getByRole('checkbox', {
      name: en('settings-default-is', '30 min'),
    }),
  ).toBe(box())
  expect(box().checked).toBe(true)
  expect(input().disabled).toBe(true)
  expect(input().value).toBe('30')
  expect(input().getAttribute('inputmode')).toBe('numeric')
  const unit = byId('settings-session-unit')
  expect(unit.textContent).toBe('min')
  expect(describedBy(input())).toContain('settings-session-unit')
  expect(before(box(), input()) && before(input(), unit)).toBe(true)
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
})

test("133.1: a line unticks the box and the input holds the line's number", async () => {
  await loaded({}, line('45'))
  expect(box().checked).toBe(false)
  expect(input().disabled).toBe(false)
  expect(input().value).toBe('45')
})

test("133.1: the field's About hint says the range, the default and the pai command", async () => {
  const { main } = await loaded()
  const about = within(fieldOf(main)).getByRole('button', {
    name: `${en('field-about')} ${en('settings-session-label')}`,
  })
  fireEvent.click(about)
  const hint = byId('settings-session-hint')
  expect(hint.hidden).toBe(false)
  expect(Array.from(hint.querySelectorAll('p'), (p) => p.textContent)).toEqual(
    en('settings-session-hint').split('\n'),
  )
})

// ── 133.2: the row absent or malformed ──────────────────────────────────

// Day-one guard: green before the code.
test('133.2: no row (an older manager): no section and no word about it', async () => {
  const { main } = await open({}, null)
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-models-dir-title'),
  })
  expect(Array.from(main.querySelectorAll('h2'), (h) => h.textContent)).toEqual(
    [en('settings-models-dir-title'), en('settings-logs-title')],
  )
  expect(main.querySelectorAll('fieldset')).toHaveLength(1)
  expect(main.textContent).not.toContain(en('settings-session-title'))
})

test.each([
  ['a number as value', { value: 30 }],
  ['no effective', { effective: undefined }],
  ['a number as default', { default: 30 }],
  ['a reason that is a word', { reason: 'bad' }],
])('133.2: a row with %s fails the read', async (_name, row) => {
  const { main } = await open({}, row)
  expect(await within(main).findByText(en('settings-failed'))).toBeTruthy()
})

// ── 133.3: the page's check ─────────────────────────────────────────────

test.each([
  ['', 'settings-error-empty'],
  ['   ', 'settings-error-empty'],
  ['14', 'field-error-number'],
  ['1441', 'field-error-number'],
  ['0', 'field-error-number'],
  ['-30', 'field-error-number'],
  ['30.5', 'field-error-number'],
  ['4e2', 'field-error-number'],
  ['abc', 'field-error-number'],
  ['45 min', 'field-error-number'],
])(
  '133.3: "%s" is refused under the field, focus on the input, nothing sent',
  async (text, key) => {
    const { bff, main } = await loaded({ settingsPut: () => reply(204) })
    give(text)
    press(saveOf(main))
    const error = await waitFor(() => byId('settings-session-error'))
    expect(error.textContent?.trim()).toBe(en(key, '15', '1440'))
    await waitFor(() => expect(document.activeElement).toBe(input()))
    expect(input().getAttribute('aria-invalid')).toBe('true')
    await quiet(bff)
    expect(puts(bff)).toHaveLength(0)
  },
)

// ── 133.4: the write ────────────────────────────────────────────────────

test.each(['15', '1440'])(
  '133.3, 133.4: the bound %s is sent, with "" as expected when the file has no line',
  async (minutes) => {
    const { bff, main } = await loaded({ settingsPut: () => reply(204) })
    give(minutes)
    press(saveOf(main))
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    expect(puts(bff)[0]!.body).toEqual({ value: minutes, expected: '' })
    expect(errorLine()).toBeNull()
  },
)

test('133.4: a changed line is sent trimmed, the line as expected', async () => {
  const { bff, main } = await loaded(
    { settingsPut: () => reply(204) },
    line('45'),
  )
  give(' 60 ')
  press(saveOf(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({ value: '60', expected: '45' })
})

test('133.4: a ticked box over a line sends ""', async () => {
  const { bff, main } = await loaded(
    { settingsPut: () => reply(204) },
    line('45'),
  )
  fireEvent.click(box())
  expect(input().value).toBe('30')
  press(saveOf(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({ value: '', expected: '45' })
})

// ── 133.5: saved ────────────────────────────────────────────────────────

test('133.5: on 204 the status says the fresh effective and the page stays signed in', async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(204),
    // Not what was typed: the status says the read's figure.
    settings: reads({}, line('50')),
  })
  give('45')
  press(saveOf(main))
  await findText(fieldOf(main), en('settings-session-saved', '50'))
  expect(bff.to('GET', GET)).toHaveLength(2)
  expect(input().value).toBe('45')
  expect(
    screen.getByRole('button', { name: en('session-sign-out') }),
  ).toBeTruthy()
  expect(screen.queryByRole('dialog')).toBeNull()
})

// ── 133.6: refused and failed writes ────────────────────────────────────

const refused = () =>
  reply(422, {
    key: 'session-idle-invalid',
    args: ['45', '15', '1440'],
    field: 'web.session-idle',
  })

test('133.6: a 422 says api-session-idle-invalid under the field, focus on the input, the typed value kept', async () => {
  const { main } = await loaded({ settingsPut: refused })
  give('45')
  press(saveOf(main))
  const error = await waitFor(() => byId('settings-session-error'))
  expect(error.textContent?.trim()).toBe(
    en('api-session-idle-invalid', '45', '15', '1440'),
  )
  await waitFor(() => expect(document.activeElement).toBe(input()))
  expect(input().value).toBe('45')
})

test('133.6: a 422 while the box is ticked puts the focus and the marks on the box', async () => {
  const { main } = await loaded({ settingsPut: refused }, line('45'))
  fireEvent.click(box())
  press(saveOf(main))
  await waitFor(() => byId('settings-session-error'))
  await waitFor(() => expect(document.activeElement).toBe(box()))
  expect(box().getAttribute('aria-invalid')).toBe('true')
})

test('133.6: a 503 is the section alert, the typed value kept, Save still enabled', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  give('45')
  press(saveOf(main))
  await within(fieldOf(main)).findByText(en('api-client-unavailable'))
  expect(input().value).toBe('45')
  expect(saveOf(main).getAttribute('aria-disabled')).not.toBe('true')
  expect(errorLine()).toBeNull()
})

test('133.6: a 409 reads again and shows the line changed elsewhere under this field', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: reads({}, line('120')),
  })
  give('45')
  press(saveOf(main))
  const clash = await waitFor(() => byId('settings-session-elsewhere'))
  expect(clash.querySelector('.mono')?.textContent).toBe('120')
  await within(fieldOf(main)).findByText(en('settings-rebased'))
  expect(input().value).toBe('45')
})

// ── 133.7: a refused line in the file ───────────────────────────────────

test('133.7: a refused line shows settings-session-refused inside the field, the input holding the line', async () => {
  const { main } = await loaded(
    {},
    {
      value: '5',
      effective: '30',
      reason: { key: 'session-idle-invalid', args: ['5', '15', '1440'] },
    },
  )
  const notice = within(fieldOf(main)).getByText(
    en('settings-session-refused', '5', '15', '1440'),
  )
  expect(notice.closest('.notice')).not.toBeNull()
  expect(box().checked).toBe(false)
  expect(input().value).toBe('5')
})

// ── 133.8: above 60 ─────────────────────────────────────────────────────

test('133.8: the Notice follows typing: shown above 60 only, for a valid number', async () => {
  const { main } = await loaded()
  expect(longNotice(main), 'ticked, at the default').toBeNull()
  give('61')
  expect(longNotice(main), '61').not.toBeNull()
  type(input(), '60')
  expect(longNotice(main), '60').toBeNull()
  type(input(), '1440')
  expect(longNotice(main), '1440').not.toBeNull()
  for (const bad of ['1441', '90.5', '480 min', '']) {
    type(input(), bad)
    expect(longNotice(main), `"${bad}"`).toBeNull()
  }
  type(input(), '480')
  fireEvent.click(box())
  expect(longNotice(main), 'ticked again').toBeNull()
})

test('133.8, 133.11: a loaded 480 shows the Notice with its icon, a full line of the field that describes the input and is no live region', async () => {
  const { main } = await loaded({}, line('480'))
  const notice = longNotice(main)
  expect(notice).not.toBeNull()
  expect(fieldOf(main).contains(notice)).toBe(true)
  expect(notice!.closest('.field-control'), 'not beside the input').toBeNull()
  expect(before(input(), notice!)).toBe(true)
  expect(notice!.querySelector('svg.icon')).not.toBeNull()
  expect(notice!.closest('[role="status"], [role="alert"], [aria-live]')).toBe(
    null,
  )
  expect(notice!.id).not.toBe('')
  expect(describedBy(input())).toContain(notice!.id)
  const id = notice!.id
  type(input(), '30')
  expect(describedBy(input())).not.toContain(id)
})

test('133.8: the Notice blocks nothing', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  give('480')
  expect(longNotice(main)).not.toBeNull()
  press(saveOf(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({ value: '480', expected: '' })
})

// ── 133.9: one guard for two sections ───────────────────────────────────

test('133.9: the session section alone arms the leave guard, and the app asks on leaving', async () => {
  await loaded()
  expect(guarded()).toBe(false)
  give('45')
  expect(guarded()).toBe(true)
  navigate('#/about')
  const d = await screen.findByRole('dialog', { name: en('discard-title') })
  expect(dialogs.opened).toContain(d)
})

test('133.9: the guard stays on while either section is dirty', async () => {
  await loaded()
  give('45')
  fireEvent.click(folderBox())
  type(folderInput(), '/srv/models')
  fireEvent.click(folderBox())
  expect(guarded(), 'the folder clean again, the session dirty').toBe(true)
  type(folderInput(), '/srv/models')
  fireEvent.click(box())
  expect(guarded(), 'the session clean again, the folder dirty').toBe(true)
  fireEvent.click(folderBox())
  expect(guarded(), 'both clean').toBe(false)
})

test('133.9: a sign-in as another user resets both sections', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
    signIn: () => reply(200, { user: 'bob' }),
  })
  fireEvent.click(folderBox())
  type(folderInput(), '/srv/models')
  give('45')
  press(saveOf(main))
  press(
    await within(fieldOf(main)).findByRole('button', {
      name: en('session-sign-in'),
    }),
  )
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  type(within(d).getByRole('textbox', { name: en('signin-username') }), 'bob')
  type(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    'hunter2',
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(box().checked).toBe(true))
  await waitFor(() => expect(folderBox().checked).toBe(true))
  expect(guarded()).toBe(false)
})

// ── 133.10: each Save leaves the other section alone ────────────────────

test("133.10: the session's Save leaves the folder's typed text and error", async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(204),
    settings: reads({}, line('45')),
  })
  fireEvent.click(folderBox())
  type(folderInput(), '')
  press(folderSaveOf(main))
  await waitFor(() => byId('settings-models-dir-error'))
  give('45')
  press(saveOf(main))
  await findText(fieldOf(main), en('settings-session-saved', '45'))
  expect(folderBox().checked).toBe(false)
  expect(folderInput().value).toBe('')
  expect(byId('settings-models-dir-error').textContent?.trim()).toBe(
    en('settings-error-empty'),
  )
  expect(within(folderField(main)).getByRole('status').textContent).toBe('')
  expect(puts(bff)).toHaveLength(1)
  expect(bff.to('PUT', '/api/settings/node.models-dir')).toHaveLength(0)
})

test("133.10: the folder's Save leaves the session's typed text, error and status", async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  give('5')
  press(saveOf(main))
  await waitFor(() => byId('settings-session-error'))
  fireEvent.click(folderBox())
  type(folderInput(), '/srv/models')
  press(folderSaveOf(main))
  await waitFor(() =>
    expect(bff.to('PUT', '/api/settings/node.models-dir')).toHaveLength(1),
  )
  await quiet(bff)
  expect(input().value).toBe('5')
  expect(errorLine()).not.toBeNull()
  expect(within(fieldOf(main)).getByRole('status').textContent).toBe('')
  expect(puts(bff)).toHaveLength(0)
})
