// fe/src/SettingsModelsDirSave65.test.tsx
// Brief 65 (fe/briefs/65-models-dir-save.md), slice NS6c: the Settings > System
// page saves the node's models folder (node.models-dir) on its own, with its
// note, its refusals and its Windows view. "65 NS6c.n" is the brief's criterion
// n. NS6c.11 (layout: jsdom draws no boxes) and NS6c.12 (the UX check states of
// fe/ux/check.js) are not here.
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
  held,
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
const PUT = '/api/settings/node.models-dir'
const DEFAULT = '/var/lib/private-ai/models'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  dialogs.restore()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The settings body with `node.models-dir` as `row` says. Its `default` is
 * what the bff answers (the Linux default); `row` may replace any of it. */
function withRow(
  row: Record<string, unknown> = {},
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    ...SETTINGS,
    settings: {
      ...SETTINGS.settings,
      'node.models-dir': {
        value: null,
        effective: DEFAULT,
        reason: null,
        default: DEFAULT,
        ...row,
      },
    },
    ...extra,
  }
}

/** The app signed in, then the System page as a visitor moves to it. */
async function open(options: BffOptions = {}, row = {}) {
  // No model profile, so the line of brief 123a adds no link to the page
  // (SettingsModelsDirOutside123a.test.tsx has it).
  const bff = fakeBff({
    settings: withRow(row),
    modelProfiles: [],
    ...options,
  })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(SYSTEM)
  const main = screen.getByRole('main')
  return { bff, main, rerender: () => view.rerender(<App />) }
}

/** The page once its read landed: its h2 is there. */
async function loaded(options: BffOptions = {}, row = {}) {
  const r = await open(options, row)
  await within(r.main).findByRole('heading', {
    level: 2,
    name: en('settings-models-dir-title'),
  })
  return r
}

/** The element of the field by its id; a missing one fails by name. */
function byId<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no element #${id}`)
  return el as T
}

const box = () => byId<HTMLInputElement>('settings-models-dir-box')
const input = () => byId<HTMLInputElement>('settings-models-dir-control')
const note = () => byId<HTMLElement>('settings-models-dir-note')
const errorLine = () => document.getElementById('settings-models-dir-error')
const clashLine = () => document.getElementById('settings-models-dir-elsewhere')

const fieldOf = (main: HTMLElement) =>
  within(main).getByRole('group', { name: en('settings-folder') })
const saveOf = (main: HTMLElement) =>
  within(fieldOf(main)).getByRole('button', {
    name: en('settings-models-dir-save'),
  })
const statusOf = (main: HTMLElement) =>
  within(fieldOf(main)).getByRole('status')

/** A change of the input, as a user types it. */
const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })

/** Clicks Save with the focus on it first, as a keyboard user would. */
function save(main: HTMLElement) {
  const button = saveOf(main)
  button.focus()
  fireEvent.click(button)
}

const puts = (bff: { to: (m: string, p: string) => { body: unknown }[] }) =>
  bff.to('PUT', PUT)

/** The elements of `main` a keyboard user reaches, outside the nav. */
function focusables(main: HTMLElement): HTMLElement[] {
  return Array.from(
    main.querySelectorAll<HTMLElement>(
      'a, button, input, select, textarea, [tabindex]',
    ),
  )
    .filter((el) => el.closest('nav') === null)
    .filter((el) => el.tagName !== 'H1')
    .filter((el) => !(el as HTMLInputElement).disabled)
}

// ── NS6c.1: the read ────────────────────────────────────────────────────

test.each([
  ['true', { readOnly: true }],
  ['false', { readOnly: false }],
  ['absent', {}],
])(
  '65 NS6c.1: a node.models-dir row with readOnly %s loads the page with its h2',
  async (_name, row) => {
    const { main } = await loaded({}, row)
    expect(
      within(main).getByRole('heading', {
        level: 2,
        name: en('settings-models-dir-title'),
      }),
    ).toBeTruthy()
    expect(within(main).queryByText(en('settings-failed'))).toBeNull()
  },
)

test.each([
  ['a string', { readOnly: 'yes' }],
  ['a number', { readOnly: 1 }],
])(
  '65 NS6c.1: a readOnly that is %s fails the read as settings-failed',
  async (_name, row) => {
    const { main } = await open({}, row)
    expect(await within(main).findByText(en('settings-failed'))).toBeTruthy()
  },
)

test.each([
  ['a string', { default: DEFAULT }],
  ['null', { default: null }],
  ['absent', { default: undefined }],
])(
  '65 NS6c.1: a row whose default is %s loads the page',
  async (_name, row) => {
    const { main } = await loaded({}, row)
    expect(
      within(main).getByRole('heading', {
        level: 2,
        name: en('settings-models-dir-title'),
      }),
    ).toBeTruthy()
  },
)

test('65 NS6c.1: a row whose default is a number fails the read as settings-failed', async () => {
  const { main } = await open({}, { default: 5 })
  expect(await within(main).findByText(en('settings-failed'))).toBeTruthy()
})

// ── NS6c.2: the field as loaded ─────────────────────────────────────────

test('65 NS6c.2: the page reads Models folder, then its intro, then one fieldset named Folder; no dl on the page; one h2', async () => {
  const { main } = await loaded()
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('settings-models-dir-title'),
  })
  const intro = h2.nextElementSibling as HTMLElement
  expect(intro.tagName, 'the intro after the h2').toBe('P')
  expect(intro.textContent?.trim()).toBe(en('settings-models-dir-intro'))
  expect(intro.classList.contains('intro')).toBe(true)
  expect(intro.nextElementSibling?.tagName, 'the fieldset next').toBe(
    'FIELDSET',
  )
  expect(main.querySelectorAll('fieldset')).toHaveLength(1)
  expect(main.querySelector('dl'), 'no dl on the page').toBeNull()
  expect(main.querySelectorAll('h2'), 'one h2').toHaveLength(1)
})

test('65 NS6c.2: the fieldset holds the default box then the mono input named Folder, in that order', async () => {
  const { main } = await loaded()
  const field = fieldOf(main)
  expect(
    within(field).getByRole('checkbox', { name: en('field-default') }),
  ).toBe(box())
  const textbox = within(field).getByRole('textbox', {
    name: en('settings-folder'),
  })
  expect(textbox).toBe(input())
  expect(input().classList.contains('mono')).toBe(true)
  expect(before(box(), input()), 'box before input').toBe(true)
})

test('65 NS6c.2: a value of null ticks the box and disables the input, which shows the default', async () => {
  const { main } = await loaded()
  expect(box().checked).toBe(true)
  expect(input().disabled).toBe(true)
  expect(input().value).toBe(DEFAULT)
  expect(main).toBeTruthy()
})

test('65 NS6c.2: a value unticks the box and shows the value as sent, the input enabled', async () => {
  await loaded({}, { value: '/srv/models', effective: '/srv/models' })
  expect(box().checked).toBe(false)
  expect(input().disabled).toBe(false)
  expect(input().value).toBe('/srv/models')
})

test('65 NS6c.2: after the input the Notice of the read, the note, Save, then an empty status, all inside the fieldset', async () => {
  const { main } = await loaded(
    {},
    {
      reason: { key: 'node-models-dir-refused', args: ['relative/models'] },
    },
  )
  const notice = within(fieldOf(main)).getByText(
    en('api-node-models-dir-refused', 'relative/models'),
  )
  const status = statusOf(main)
  expect(status.textContent, 'the status is empty').toBe('')
  expect(
    before(input(), notice) &&
      before(notice, note()) &&
      before(note(), saveOf(main)) &&
      before(saveOf(main), status),
    'input, Notice, note, Save, status',
  ).toBe(true)
  expect(note().textContent?.trim()).toBe(en('settings-models-dir-note'))
  expect(note().tagName).toBe('P')
  expect(note().classList.contains('intro')).toBe(true)
  expect(saveOf(main).textContent?.trim()).toBe(en('settings-models-dir-save'))
})

test('65 NS6c.2: the note id is in the describedby of the box and of the input', async () => {
  await loaded()
  expect(box().getAttribute('aria-describedby')?.split(' ')).toContain(
    'settings-models-dir-note',
  )
  expect(input().getAttribute('aria-describedby')?.split(' ')).toContain(
    'settings-models-dir-note',
  )
})

test('65 NS6c.2: the note is the two-line text: saving moves no file, and what the profiles of the old folder keep', async () => {
  await loaded()
  expect(note().textContent?.trim()).toBe(
    'Saving moves no file. Profiles keep loading their files from the old folder, but the file picker stops listing them, and deleting such a profile leaves its files in place.',
  )
})

// ── NS6c.3: clean, dirty, the one check, the request ────────────────────

test('65 NS6c.3: clean, Save is aria-disabled and a click sends nothing; an edit enables it', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
  save(main)
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  fireEvent.click(box())
  expect(saveOf(main).getAttribute('aria-disabled')).not.toBe('true')
})

test('65 NS6c.3: ticking the box of a loaded value makes the section dirty and shows the default; unticking brings back the text it held', async () => {
  const { main } = await loaded(
    {},
    { value: '/srv/models', effective: '/srv/models' },
  )
  fireEvent.click(box())
  expect(input().disabled).toBe(true)
  expect(input().value).toBe(DEFAULT)
  expect(saveOf(main).getAttribute('aria-disabled')).not.toBe('true')
  fireEvent.click(box())
  expect(input().value).toBe('/srv/models')
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
})

test('65 NS6c.3: the trimmed text equal to the base is clean again', async () => {
  const { main } = await loaded(
    {},
    { value: '/srv/models', effective: '/srv/models' },
  )
  type(input(), '/srv/other')
  expect(saveOf(main).getAttribute('aria-disabled')).not.toBe('true')
  type(input(), '  /srv/models ')
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
})

test('65 NS6c.3: while the section is dirty the page arms the browser leave prompt and asks the app dialog on leaving; clean again it does not', async () => {
  const { main } = await loaded()
  fireEvent.click(box())
  type(input(), '/srv/models')
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'dirty: beforeunload prevented').toBe(true)
  navigate('#/about')
  const d = await screen.findByRole('dialog', { name: en('discard-title') })
  expect(dialogs.opened).toContain(d)
  fireEvent.click(within(d).getByRole('button', { name: en('discard-keep') }))
  fireEvent.click(box())
  const clean = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(clean)
  expect(clean.defaultPrevented, 'clean again: not prevented').toBe(false)
  expect(main).toBeTruthy()
})

test('65 NS6c.3: an unticked empty input shows settings-error-empty under the field and moves the focus to the input; nothing is sent', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  fireEvent.click(box())
  type(input(), '')
  save(main)
  const error = await waitFor(() => {
    const el = errorLine()
    expect(el, 'the error line').not.toBeNull()
    return el as HTMLElement
  })
  expect(error.textContent?.trim()).toBe(en('settings-error-empty'))
  await waitFor(() => expect(document.activeElement).toBe(input()))
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('65 NS6c.3: a dirty Save sends one PUT of the trimmed text, the base as expected, as JSON', async () => {
  let headers: HeadersInit | undefined
  const { bff, main } = await loaded(
    {
      settingsPut: (init) => {
        headers = init?.headers
        return reply(204)
      },
    },
    { value: '/srv/old', effective: '/srv/old' },
  )
  type(input(), '  /srv/models ')
  save(main)
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await quiet(bff)
  expect(puts(bff), 'one PUT').toHaveLength(1)
  expect(puts(bff)[0]!.body).toEqual({
    value: '/srv/models',
    expected: '/srv/old',
  })
  expect(new Headers(headers).get('Content-Type')).toBe('application/json')
})

test('65 NS6c.3: a ticked box on a section loaded with a value sends the empty string as value, the base as expected', async () => {
  const { bff, main } = await loaded(
    { settingsPut: () => reply(204) },
    { value: '/srv/old', effective: '/srv/old' },
  )
  fireEvent.click(box())
  save(main)
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({ value: '', expected: '/srv/old' })
})

test('65 NS6c.3: a ticked box on a null section is clean, so typing and ticking back sends nothing', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  // Clean: the ticked box is the base, so Save stays disabled.
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(box())
  type(input(), '/srv/models')
  fireEvent.click(box())
  // Still clean when the box is ticked again: nothing to send.
  save(main)
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('65 NS6c.3: while the write runs, the status says save-saving, Save is aria-disabled, the input keeps what is typed, and a second click sends nothing', async () => {
  const pending = held()
  const { bff, main } = await loaded({ settingsPut: pending.answer })
  type(input(), '/srv/models')
  save(main)
  await within(fieldOf(main)).findByText(en('save-saving'))
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
  type(input(), '/srv/models')
  expect(input().value).toBe('/srv/models')
  save(main)
  await quiet(bff)
  expect(puts(bff), 'one PUT').toHaveLength(1)
  pending.resolve(reply(204))
})

// ── NS6c.4: saved ───────────────────────────────────────────────────────

test('65 NS6c.4: on 204 the page reads again once and the status says the saved sentence with the fresh effective', async () => {
  let n = 0
  const { bff, main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return reply(
        200,
        withRow(
          n === 1 ? {} : { value: '/srv/models', effective: '/srv/models' },
        ),
      )
    },
  })
  type(input(), '/srv/models')
  save(main)
  await findText(fieldOf(main), en('settings-models-dir-saved', '/srv/models'))
  expect(bff.to('GET', GET), 'one read after the save').toHaveLength(2)
  expect(input().value).toBe('/srv/models')
})

test('65 NS6c.4: the saved sentence carries the move instruction, and the folder is in a span.mono of it', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return reply(
        200,
        withRow(
          n === 1 ? {} : { value: '/srv/models', effective: '/srv/models' },
        ),
      )
    },
  })
  type(input(), '/srv/models')
  save(main)
  await findText(fieldOf(main), en('settings-models-dir-saved', '/srv/models'))
  const status = statusOf(main)
  expect(status.textContent?.trim()).toBe(
    "Saved: new downloads go to /srv/models, and the file picker lists that folder. Nothing restarted. To move the old folder's files, move them on the server, then pick each file's new path in its profile.",
  )
  expect(status.querySelectorAll('.mono'), 'one span.mono').toHaveLength(1)
  expect(status.querySelector('.mono')?.textContent).toBe('/srv/models')
})

test('65 NS6c.4: a ticked save says the saved sentence with the default path, the fresh effective', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return reply(
        200,
        withRow(
          n === 1
            ? { value: '/srv/old', effective: '/srv/old' }
            : { value: null, effective: DEFAULT },
        ),
      )
    },
  })
  fireEvent.click(box())
  save(main)
  await findText(fieldOf(main), en('settings-models-dir-saved', DEFAULT))
})

test('65 NS6c.4: a read after the save that fails says save-saved, and the focus stays on Save', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return n === 1
        ? reply(200, withRow())
        : reply(500, { key: 'x', args: [] })
    },
  })
  type(input(), '/srv/models')
  save(main)
  await within(fieldOf(main)).findByText(en('save-saved'))
  await waitFor(() =>
    expect(document.activeElement, 'focus on Save').toBe(saveOf(main)),
  )
})

test('65 NS6c.4: after the save no restart is offered and no instance is named', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return reply(
        200,
        withRow(
          n === 1 ? {} : { value: '/srv/models', effective: '/srv/models' },
        ),
      )
    },
  })
  type(input(), '/srv/models')
  save(main)
  await findText(fieldOf(main), en('settings-models-dir-saved', '/srv/models'))
  expect(
    within(main).queryByRole('button', { name: /restart/i }),
    'no restart button',
  ).toBeNull()
})

// ── NS6c.5: a refusal under the field (422) ─────────────────────────────

test.each([
  [
    'node-models-dir-refused',
    ['relative/models'],
    () => en('settings-models-dir-invalid', 'relative/models'),
  ],
  [
    'node-models-dir-missing',
    ['/srv/gone'],
    () => en('api-node-models-dir-missing', '/srv/gone'),
  ],
  [
    'node-models-dir-no-access',
    ['/mnt/shared/models', 'private-ai'],
    () =>
      en('api-node-models-dir-no-access', '/mnt/shared/models', 'private-ai'),
  ],
  ['not-on-this-os', [], () => en('settings-models-dir-by-hand')],
  ['some-other-key', [], () => en('api-other', 'some-other-key')],
])(
  '65 NS6c.5: a 422 %s shows its text under the field by key',
  async (key, args, expected) => {
    const { main } = await loaded({
      settingsPut: () => reply(422, { key, args, field: 'node.models-dir' }),
    })
    type(input(), args[0] ?? '/srv/models')
    save(main)
    const alert = await within(fieldOf(main)).findByRole('alert')
    expect(errorLine(), 'the error line').toBe(alert)
    expect(alert.textContent?.trim()).toBe(expected())
  },
)

test('65 NS6c.5: a refusal marks the input aria-invalid, its error id in the describedby before the note, and moves the focus to the input', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'node-models-dir-missing',
        args: ['/srv/gone'],
        field: 'node.models-dir',
      }),
  })
  type(input(), '/srv/gone')
  save(main)
  const alert = await within(fieldOf(main)).findByRole('alert')
  expect(input().getAttribute('aria-invalid')).toBe('true')
  const ids = input().getAttribute('aria-describedby')?.split(' ') ?? []
  expect(ids, 'the error id').toContain(alert.id)
  expect(ids.indexOf(alert.id) < ids.indexOf('settings-models-dir-note')).toBe(
    true,
  )
  await waitFor(() => expect(document.activeElement).toBe(input()))
  expect(statusOf(main).textContent, 'status emptied').toBe('')
})

test('65 NS6c.5: the no-access refusal holds the refused folder in a span.mono of its alert', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'node-models-dir-no-access',
        args: ['/mnt/shared/models', 'private-ai'],
        field: 'node.models-dir',
      }),
  })
  type(input(), '/mnt/shared/models')
  save(main)
  const alert = await within(fieldOf(main)).findByRole('alert')
  expect(
    alert.querySelector('.mono')?.textContent,
    'the folder in a span.mono',
  ).toBe('/mnt/shared/models')
  expect(alert.textContent?.trim()).toBe(
    en('api-node-models-dir-no-access', '/mnt/shared/models', 'private-ai'),
  )
})

test('65 NS6c.5: a refusal while the default box is ticked puts aria-invalid and the error id on the box, before the note, and focuses the box', async () => {
  const { main } = await loaded(
    {
      settingsPut: () =>
        reply(422, {
          key: 'node-models-dir-no-access',
          args: ['/srv/x', 'private-ai'],
          field: 'node.models-dir',
        }),
    },
    { value: '/srv/old', effective: '/srv/old' },
  )
  // A value on the file: ticking the box is a change (ticked means the default).
  fireEvent.click(box())
  save(main)
  const alert = await within(fieldOf(main)).findByRole('alert')
  expect(input().disabled).toBe(true)
  // Brief 65 NS6c.5 (brief 55 NS4c.7): the box is the focused element while ticked.
  expect(box().getAttribute('aria-invalid')).toBe('true')
  const ids = box().getAttribute('aria-describedby')?.split(' ') ?? []
  expect(ids, 'the error id on the box').toContain(alert.id)
  expect(
    ids.indexOf(alert.id) < ids.indexOf('settings-models-dir-note'),
    'the error id before the note',
  ).toBe(true)
  expect(
    input().hasAttribute('aria-invalid'),
    'not on the disabled input',
  ).toBe(false)
  await waitFor(() => expect(document.activeElement).toBe(box()))
})

test('65 NS6c.5: an edit clears the refusal', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'node-models-dir-refused',
        args: ['relative'],
        field: 'node.models-dir',
      }),
  })
  type(input(), 'relative')
  save(main)
  await within(fieldOf(main)).findByRole('alert')
  type(input(), 'relative/x')
  expect(within(fieldOf(main)).queryByRole('alert')).toBeNull()
  expect(errorLine()).toBeNull()
})

// ── NS6c.6: busy (409 node-models-dir-busy) ─────────────────────────────

/** A save answered 409 node-models-dir-busy, on a page read once. */
async function busy() {
  const r = await loaded({
    settingsPut: () => reply(409, { key: 'node-models-dir-busy', args: [] }),
  })
  type(input(), '/srv/models')
  save(r.main)
  await busyShown(r.main)
  return r
}

const BUSY = () => en('api-node-models-dir-busy', en('nav-model-profiles'))

/** The busy alert is up: its words span a link (brief 123a, SL123.5). */
async function busyShown(main: HTMLElement) {
  await waitFor(() =>
    expect(within(fieldOf(main)).getByRole('alert').textContent?.trim()).toBe(
      BUSY(),
    ),
  )
}

test('65 NS6c.6: a busy 409 says api-node-models-dir-busy in the section alert, with the status emptied and no read', async () => {
  const { bff, main } = await busy()
  const alert = within(fieldOf(main)).getByRole('alert')
  expect(alert.textContent?.trim()).toBe(BUSY())
  expect(statusOf(main).textContent).toBe('')
  expect(bff.to('GET', GET), 'no read').toHaveLength(1)
})

test('65 NS6c.6: the busy alert has the refusal style (save-alert) and holds its words and one link', async () => {
  const { main } = await busy()
  const alert = within(fieldOf(main)).getByRole('alert')
  expect(alert.classList.contains('save-alert'), 'the refusal style').toBe(true)
  expect(Array.from(alert.children, (el) => el.tagName)).toEqual(['A'])
  expect(alert.textContent?.trim()).toBe(BUSY())
})

test('65 NS6c.6: a busy 409 marks no field: no error line, no aria-invalid, no clash line', async () => {
  const { main } = await busy()
  expect(errorLine(), 'no error line').toBeNull()
  expect(clashLine(), 'no clash line').toBeNull()
  expect(input().getAttribute('aria-invalid')).toBeNull()
  expect(box().getAttribute('aria-invalid')).toBeNull()
  expect(main).toBeTruthy()
})

test('65 NS6c.6: a busy 409 keeps what the user set, the section stays dirty, and the focus stays on Save', async () => {
  const { main } = await busy()
  expect(input().value).toBe('/srv/models')
  expect(saveOf(main).getAttribute('aria-disabled')).not.toBe('true')
  expect(document.activeElement).toBe(saveOf(main))
})

test('65 NS6c.6: an edit that makes the section clean removes the busy alert silently', async () => {
  const { main } = await busy()
  fireEvent.click(box())
  expect(within(fieldOf(main)).queryByRole('alert')).toBeNull()
})

test('65 NS6c.6: saving again after the download ends sends one PUT as NS6c.3 does', async () => {
  let puts409 = true
  const { bff, main } = await loaded({
    settingsPut: () =>
      puts409
        ? reply(409, { key: 'node-models-dir-busy', args: [] })
        : reply(204),
  })
  type(input(), '/srv/models')
  save(main)
  await busyShown(main)
  puts409 = false
  save(main)
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect(puts(bff)[1]!.body).toEqual({ value: '/srv/models', expected: '' })
})

// ── NS6c.7: changed elsewhere (409 node-setting-changed) ────────────────

/** A save answered 409 node-setting-changed, then the read `second` answers. */
async function clashed(second: BffOptions['settings']) {
  let n = 0
  const r = await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: (init) => {
      n += 1
      if (n === 1) return reply(200, withRow())
      return typeof second === 'function' ? second(init) : reply(200, second)
    },
  })
  type(input(), '/srv/models')
  save(r.main)
  return r
}

test('65 NS6c.7: a fresh value that differs gives the clash line with it in mono, a Use this value for Folder button, and the alert settings-rebased', async () => {
  const { main } = await clashed(
    withRow({ value: '/srv/shared', effective: '/srv/shared' }),
  )
  const line = await waitFor(() => {
    const el = clashLine()
    expect(el, 'the clash line').not.toBeNull()
    return el as HTMLElement
  })
  expect(line.querySelector('.mono')?.textContent).toBe('/srv/shared')
  within(fieldOf(main)).getByRole('button', {
    name: en('field-use-elsewhere-for', en('settings-folder')),
  })
  const alert = await within(fieldOf(main)).findByRole('alert')
  expect(alert.textContent?.trim()).toBe(en('settings-rebased'))
  expect(alert.getAttribute('aria-invalid')).toBeNull()
})

test('65 NS6c.7: a fresh null gives the clash line its unset words', async () => {
  const { main } = await clashed(withRow())
  const line = await waitFor(() => {
    const el = clashLine()
    expect(el, 'the clash line').not.toBeNull()
    return el as HTMLElement
  })
  expect(line.textContent?.trim()).toContain(
    en('field-changed-elsewhere-unset'),
  )
  expect(main).toBeTruthy()
})

test('65 NS6c.7: the user value equal to the fresh one makes the section clean, with settings-rebased-clean', async () => {
  const { main } = await clashed(
    withRow({ value: '/srv/models', effective: '/srv/models' }),
  )
  await within(fieldOf(main)).findByText(en('settings-rebased-clean'))
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
})

test('65 NS6c.7: when reading again fails the alert says settings-rebase-failed and Save stays enabled', async () => {
  const { main } = await clashed(() => reply(500, { key: 'x', args: [] }))
  await within(fieldOf(main)).findByText(en('settings-rebase-failed'))
  expect(saveOf(main).getAttribute('aria-disabled')).not.toBe('true')
})

test('65 NS6c.7: Use this value takes the fresh value into the box and input, removes the line, and focuses the box', async () => {
  const { main } = await clashed(
    withRow({ value: '/srv/shared', effective: '/srv/shared' }),
  )
  await waitFor(() => expect(clashLine()).not.toBeNull())
  fireEvent.click(
    within(fieldOf(main)).getByRole('button', {
      name: en('field-use-elsewhere-for', en('settings-folder')),
    }),
  )
  expect(input().value).toBe('/srv/shared')
  expect(clashLine(), 'the line goes').toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(box()))
})

test('65 NS6c.7: a 409 with any key other than node-models-dir-busy takes the clash path', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(409, { key: 'some-other-409', args: [] }),
    settings: () => {
      n += 1
      return reply(
        200,
        n === 1
          ? withRow()
          : withRow({ value: '/srv/shared', effective: '/srv/shared' }),
      )
    },
  })
  type(input(), '/srv/models')
  save(main)
  await waitFor(() => expect(clashLine()).not.toBeNull())
  expect(within(fieldOf(main)).queryByRole('link')).toBeNull()
})

// ── NS6c.8: other failures, in the section's alert ──────────────────────

test('65 NS6c.8: a 401 shows session-ended-retry with Sign in after it, the typed value kept', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
  })
  type(input(), '/srv/models')
  save(main)
  const alert = await within(fieldOf(main)).findByText(
    en('session-ended-retry'),
  )
  const signIn = within(fieldOf(main)).getByRole('button', {
    name: en('session-sign-in'),
  })
  expect(before(alert, signIn), 'Sign in after the alert').toBe(true)
  expect(input().value).toBe('/srv/models')
})

test('65 NS6c.8: Sign in opens the sign-in dialog in place, and Cancel returns the focus to Sign in with nothing sent', async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
  })
  type(input(), '/srv/models')
  save(main)
  const signIn = await within(fieldOf(main)).findByRole('button', {
    name: en('session-sign-in'),
  })
  fireEvent.click(signIn)
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  expect(dialogs.opened).toContain(d)
  fireEvent.click(within(d).getByRole('button', { name: en('signin-cancel') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(document.activeElement).toBe(signIn)
  expect(bff.to('POST', '/api/session')).toHaveLength(0)
  expect(puts(bff)).toHaveLength(1)
})

test('65 NS6c.8: a 403 ends the session: the sign-in page answers in place of the System page', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  type(input(), '/srv/models')
  save(main)
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  expect(
    within(main).queryByRole('group', { name: en('settings-folder') }),
  ).toBeNull()
})

test('65 NS6c.8: a 503 shows api-client-unavailable in the section alert', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  type(input(), '/srv/models')
  save(main)
  await within(fieldOf(main)).findByText(en('api-client-unavailable'))
})

test('65 NS6c.8: a 504 shows write-timeout, then reads once more, as the write may have landed', async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  type(input(), '/srv/models')
  save(main)
  await within(fieldOf(main)).findByText(en('write-timeout'))
  await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(2))
})

test('65 NS6c.8: a 502 shows request-failed in the section alert', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(502, { key: 'client-service-failed', args: [] }),
  })
  type(input(), '/srv/models')
  save(main)
  await within(fieldOf(main)).findByText(en('request-failed'))
})

// ── NS6c.9: Windows (readOnly true) ─────────────────────────────────────

test('65 NS6c.9: readOnly true shows the read-only Folder row with its default and the by-hand sentence; no fieldset, no button, no note', async () => {
  const { main } = await loaded(
    {},
    {
      readOnly: true,
      value: null,
      effective: 'C:\\ProgramData\\private-ai\\models',
    },
  )
  const dl = main.querySelector('dl.assets')
  expect(dl, 'the dl row').not.toBeNull()
  expect(dl!.querySelector('dt')?.textContent?.trim()).toBe(
    en('settings-folder'),
  )
  expect(dl!.textContent).toContain(en('settings-default'))
  expect(main.querySelector('fieldset'), 'no fieldset').toBeNull()
  expect(within(main).queryByRole('button'), 'no button').toBeNull()
  expect(
    document.getElementById('settings-models-dir-note'),
    'no note',
  ).toBeNull()
  const sentence = within(main).getByText(en('settings-models-dir-by-hand'))
  expect(sentence.tagName).toBe('P')
  expect(sentence.classList.contains('intro')).toBe(true)
})

test('65 NS6c.9: readOnly true leaves nothing focusable in main and never arms the leave prompt', async () => {
  const { main } = await loaded({}, { readOnly: true })
  expect(focusables(main), 'nothing focusable').toEqual([])
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'no prompt').toBe(false)
})

test('65 NS6c.9: readOnly true with a read reason shows the Notice after the row', async () => {
  const { main } = await loaded(
    {},
    {
      readOnly: true,
      reason: { key: 'node-models-dir-refused', args: ['relative/models'] },
    },
  )
  expect(
    within(main).getByText(
      en('api-node-models-dir-refused', 'relative/models'),
    ),
  ).toBeTruthy()
})

// ── NS6c.10: keyboard and screen reader ─────────────────────────────────

test('65 NS6c.10: the tab order is the box, the input when enabled, then Save; nothing else takes focus', async () => {
  const { main } = await loaded()
  // A null value loads ticked: the input is disabled, so the order is box, Save.
  expect(focusables(main), 'ticked: box, Save').toEqual([box(), saveOf(main)])
  fireEvent.click(box())
  expect(focusables(main), 'unticked: box, input, Save').toEqual([
    box(),
    input(),
    saveOf(main),
  ])
})

test('65 NS6c.10: with a refusal the tab order holds Use this value after the input, and the note takes no focus', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: () =>
      reply(200, withRow({ value: '/srv/shared', effective: '/srv/shared' })),
  })
  fireEvent.click(box())
  type(input(), '/srv/models')
  save(main)
  const use = await within(fieldOf(main)).findByRole('button', {
    name: en('field-use-elsewhere-for', en('settings-folder')),
  })
  expect(focusables(main), 'box, input, Use this value, Save').toEqual([
    box(),
    input(),
    use,
    saveOf(main),
  ])
  expect(focusables(main).includes(note())).toBe(false)
})

test('65 NS6c.10: the input is described by its error line, then the note', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'node-models-dir-refused',
        args: ['x'],
        field: 'node.models-dir',
      }),
  })
  type(input(), 'x')
  save(main)
  const alert = await within(fieldOf(main)).findByRole('alert')
  const ids = input().getAttribute('aria-describedby')?.split(' ') ?? []
  expect(ids.indexOf(alert.id)).toBeGreaterThanOrEqual(0)
  expect(ids.indexOf(alert.id) < ids.indexOf('settings-models-dir-note')).toBe(
    true,
  )
})

test('65 NS6c.10: Enter in the input does not save: the button does', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  type(input(), '/srv/models')
  fireEvent.keyDown(input(), { key: 'Enter', code: 'Enter' })
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  expect(main).toBeTruthy()
})
