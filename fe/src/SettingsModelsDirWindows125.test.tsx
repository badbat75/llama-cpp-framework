// fe/src/SettingsModelsDirWindows125.test.tsx
// Brief 125 (fe/briefs/125-models-dir-windows.md), slice NS6w-3: on Windows the
// models folder of Settings > System is saved from the page. "MW125.n" is the
// brief's criterion n. The geometry of MW125.10 is the UX check's.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
  type ModelProfile,
} from './test/bff.ts'

const GET = '/api/settings'
const PUT = '/api/settings/node.models-dir'
const PROFILES = '/api/profiles/model'
const DEFAULT = 'C:\\ProgramData\\private-ai\\models'
const DIR = 'D:\\models'
const COMMAND = 'icacls "D:\\models" /grant "*S-1-5-80-0:(OI)(CI)RX"'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  dialogs.restore()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  window.getSelection()?.removeAllRanges()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The settings body with the Windows `node.models-dir` row, `row` replacing
 * any of it (`windows: undefined` drops the flag from the JSON). */
function withRow(row: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    ...SETTINGS,
    settings: {
      ...SETTINGS.settings,
      'node.models-dir': {
        value: null,
        effective: DEFAULT,
        reason: null,
        default: DEFAULT,
        windows: true,
        ...row,
      },
    },
  }
}

async function open(options: BffOptions = {}, row = {}) {
  const bff = fakeBff({
    settings: withRow(row),
    modelProfiles: [],
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/system')
  const main = screen.getByRole('main')
  return { bff, main }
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

function byId<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no element #${id}`)
  return el as T
}

const box = () => byId<HTMLInputElement>('settings-models-dir-box')
const input = () => byId<HTMLInputElement>('settings-models-dir-control')
const note = () => byId<HTMLElement>('settings-models-dir-note')
const command = () => document.getElementById('settings-models-dir-grant')
const copyStatus = () =>
  document.getElementById('settings-models-dir-grant-status')

const fieldOf = (main: HTMLElement) =>
  within(main).getByRole('group', { name: en('settings-folder') })
const saveOf = (main: HTMLElement) =>
  within(fieldOf(main)).getByRole('button', {
    name: en('settings-models-dir-save'),
  })
const copyOf = (main: HTMLElement) =>
  within(fieldOf(main)).getByRole('button', {
    name: en('settings-models-dir-grant-copy'),
  })

const type = (value: string) => fireEvent.change(input(), { target: { value } })

/** Unticks the box, types `value` and presses Save. */
function saveTyped(main: HTMLElement, value: string) {
  if (box().checked) fireEvent.click(box())
  type(value)
  const button = saveOf(main)
  button.focus()
  fireEvent.click(button)
}

const introOf = (main: HTMLElement) =>
  within(main).getByRole('heading', {
    level: 2,
    name: en('settings-models-dir-title'),
  }).nextElementSibling as HTMLElement

const describedBy = (el: Element) =>
  el.getAttribute('aria-describedby')?.split(' ') ?? []

const focusables = (main: HTMLElement) =>
  Array.from(
    main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]:not(h1)',
    ),
  ).filter((el) => !(el as HTMLInputElement).disabled)

const refusal = (key: string, args: string[]) =>
  reply(422, { key, args, field: 'node.models-dir' })

/** A save of `typed` refused with `key`; answers the alert. */
async function refused(
  key: string,
  args: string[],
  typed = DIR,
  row: Record<string, unknown> = {},
) {
  const r = await loaded({ settingsPut: () => refusal(key, args) }, row)
  saveTyped(r.main, typed)
  const alert = await within(fieldOf(r.main)).findByRole('alert')
  return { ...r, alert }
}

const noRead = (args = [DIR], typed = DIR) =>
  refused('node-models-dir-services-no-read', args, typed)

function stubClipboard(writeText: (text: string) => Promise<void>) {
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText },
  })
}

const selected = () => window.getSelection()?.toString() ?? ''

// ── MW125.2: the flag ───────────────────────────────────────────────────

test.each([
  ['true', { windows: true }],
  ['false', { windows: false }],
  ['absent', { windows: undefined }],
])('MW125.2: a row with windows %s loads the page', async (_name, row) => {
  const { main } = await loaded({}, row)
  expect(within(main).queryByText(en('settings-failed'))).toBeNull()
})

test.each([
  ['a string', 'yes'],
  ['a number', 1],
  ['null', null],
])(
  'MW125.2: a windows that is %s fails the read as settings-failed',
  async (_name, windows) => {
    const { main } = await open({}, { windows })
    expect(await within(main).findByText(en('settings-failed'))).toBeTruthy()
  },
)

test.each([
  ['true', true],
  ['a string', 'yes'],
])(
  'MW125.2: a readOnly member that is %s is ignored, the section shows',
  async (_name, readOnly) => {
    const { main } = await loaded({}, { readOnly })
    expect(fieldOf(main)).toBeTruthy()
    expect(main.querySelector('dl')).toBeNull()
  },
)

// ── MW125.3: the section ────────────────────────────────────────────────

test('MW125.3: the Windows row is one fieldset and no dl, the box ticked, the input disabled at the default, Save aria-disabled', async () => {
  const { main } = await loaded()
  expect(main.querySelectorAll('fieldset')).toHaveLength(1)
  expect(main.querySelector('dl')).toBeNull()
  expect(box().checked).toBe(true)
  expect(input().disabled).toBe(true)
  expect(input().value).toBe(DEFAULT)
  expect(saveOf(main).getAttribute('aria-disabled')).toBe('true')
  expect(command(), 'no command before a refusal').toBeNull()
})

test('MW125.3: the intro and the note are the Windows texts, the note named last in the describedby of the box and of the input', async () => {
  const { main } = await loaded()
  expect(introOf(main).textContent?.trim()).toBe(
    en('settings-models-dir-intro-windows'),
  )
  expect(note().textContent?.trim()).toBe(
    en('settings-models-dir-note-windows'),
  )
  expect(describedBy(box()).at(-1)).toBe(note().id)
  expect(describedBy(input()).at(-1)).toBe(note().id)
})

test('MW125.3: with no windows the intro and the note are the earlier ones', async () => {
  const { main } = await loaded({}, { windows: undefined })
  expect(introOf(main).textContent?.trim()).toBe(
    en('settings-models-dir-intro'),
  )
  expect(note().textContent?.trim()).toBe(en('settings-models-dir-note'))
})

// ── MW125.4: a save ─────────────────────────────────────────────────────

test('MW125.4: D:\\models is sent once with one backslash, and the status reads the Windows saved sentence with the fresh folder in mono', async () => {
  let n = 0
  const { bff, main } = await loaded({
    settingsPut: () => reply(204),
    settings: () =>
      reply(200, withRow(++n === 1 ? {} : { value: DIR, effective: DIR })),
  })
  saveTyped(main, DIR)
  await findText(fieldOf(main), en('settings-models-dir-saved-windows', DIR))
  expect(bff.to('PUT', PUT).map((c) => c.body)).toEqual([
    { value: DIR, expected: '' },
  ])
  expect(bff.to('GET', GET)).toHaveLength(2)
  expect(
    Array.from(
      within(fieldOf(main))
        .getAllByRole('status')[0]!
        .querySelectorAll('span.mono'),
    ).map((e) => e.textContent),
  ).toEqual([DIR])
})

test('MW125.4: the ticked box sends the empty string', async () => {
  const { bff, main } = await loaded(
    { settingsPut: () => reply(204) },
    { value: DIR, effective: DIR },
  )
  fireEvent.click(box())
  fireEvent.click(saveOf(main))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({ value: '', expected: DIR })
})

// ── MW125.5: the refusals ───────────────────────────────────────────────

test.each<[string, string[], () => string, string[]]>([
  [
    'node-models-dir-refused',
    ['D:\\a;b'],
    () => en('settings-models-dir-invalid-windows', 'D:\\a;b'),
    [],
  ],
  [
    'node-models-dir-missing',
    ['D:\\gone'],
    () => en('api-node-models-dir-missing-windows', 'D:\\gone'),
    [],
  ],
  [
    'node-models-dir-not-local',
    ['\\\\host\\share'],
    () => en('api-node-models-dir-not-local', '\\\\host\\share'),
    ['\\\\host\\share'],
  ],
  [
    'node-models-dir-link',
    ['D:\\link', 'E:\\real'],
    () => en('api-node-models-dir-link', 'D:\\link', 'E:\\real'),
    ['D:\\link', 'E:\\real'],
  ],
  [
    'node-models-dir-services-no-read',
    [DIR],
    () => en('api-node-models-dir-services-no-read', DIR),
    [DIR],
  ],
  ['not-on-this-os', [], () => en('api-other', 'not-on-this-os'), []],
])(
  'MW125.5: on Windows a 422 %s shows its text under the field, the input invalid, described and focused, the value kept, nothing read again',
  async (key, args, expected, mono) => {
    const typed = args[0] ?? DIR
    const { bff, alert } = await refused(key, args, typed)
    expect(alert.textContent?.trim()).toBe(expected())
    if (mono.length > 0) {
      expect(
        Array.from(alert.querySelectorAll('span.mono'), (e) => e.textContent),
        'the paths in span.mono',
      ).toEqual(mono)
    }
    expect(alert.id).toBe('settings-models-dir-error')
    expect(input().getAttribute('aria-invalid')).toBe('true')
    expect(describedBy(input())).toContain(alert.id)
    await waitFor(() => expect(document.activeElement).toBe(input()))
    expect(input().value).toBe(typed)
    await quiet(bff)
    expect(bff.to('GET', GET), 'no second read').toHaveLength(1)
  },
)

test.each([
  ['node-models-dir-refused', 'settings-models-dir-invalid'],
  ['node-models-dir-missing', 'api-node-models-dir-missing'],
])(
  'MW125.5: without windows a 422 %s keeps the earlier text',
  async (key, text) => {
    const { alert } = await refused(key, ['/srv/x'], '/srv/x', {
      windows: undefined,
    })
    expect(alert.textContent?.trim()).toBe(en(text, '/srv/x'))
  },
)

// ── MW125.6: the command ────────────────────────────────────────────────

test('MW125.6: only services-no-read shows the command, right after the error and outside the alert, with a Copy button', async () => {
  const { main, alert } = await noRead()
  const code = command()!
  expect(code, 'the command').not.toBeNull()
  expect(code.tagName).toBe('CODE')
  expect(code.textContent).toBe(COMMAND)
  expect(alert.contains(code), 'outside the alert').toBe(false)
  expect(alert.contains(copyOf(main))).toBe(false)
  expect(alert.nextElementSibling?.contains(code), 'right after').toBe(true)
  expect(before(code, note()), 'before the note').toBe(true)
})

test.each([
  ['node-models-dir-missing', ['D:\\gone']],
  ['node-models-dir-link', ['D:\\link', 'E:\\real']],
])('MW125.6: a %s refusal shows no command', async (key, args) => {
  await refused(key, args)
  expect(command()).toBeNull()
  expect(copyStatus()).toBeNull()
})

test('MW125.6: the command names the folder of the refusal, not what the input holds', async () => {
  await noRead(['D:\\models'], 'd:/Models/')
  expect(input().value).toBe('d:/Models/')
  expect(command()?.textContent).toBe(COMMAND)
})

test.each([
  ['an edit of the input', () => type('D:\\other')],
  ['an edit of the box', () => fireEvent.click(box())],
])('MW125.6: the command goes at %s', async (_name, edit) => {
  await noRead()
  expect(command()).not.toBeNull()
  edit()
  expect(command()).toBeNull()
  expect(copyStatus()).toBeNull()
})

test('MW125.6: the command goes at the next Save', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () =>
      ++n === 1
        ? refusal('node-models-dir-services-no-read', [DIR])
        : reply(204),
  })
  saveTyped(main, DIR)
  await within(fieldOf(main)).findByRole('alert')
  expect(command()).not.toBeNull()
  fireEvent.click(saveOf(main))
  await waitFor(() => expect(command()).toBeNull())
})

// ── MW125.7: the folder in the command ──────────────────────────────────

test.each([
  ['D:\\my models\\', '"D:\\my models"'],
  ['D:\\models\\\\', '"D:\\models"'],
  ['D:\\', '"D:\\."'],
  ['D:\\two  spaces', '"D:\\two  spaces"'],
])('MW125.7: the folder %s is written %s', async (folder, quoted) => {
  await noRead([folder], folder)
  expect(command()?.textContent).toBe(
    en('settings-models-dir-grant-command', quoted),
  )
})

// The manager's own form (crates/core/src/checks.rs `quoted_folder`) trims
// trailing slashes of either kind.
test.each([
  ['D:/models/', '"D:/models"'],
  ['D:/', '"D:\\."'],
])('MW125.7: the folder %s is written %s', async (folder, quoted) => {
  await noRead([folder], folder)
  expect(command()?.textContent).toBe(
    en('settings-models-dir-grant-command', quoted),
  )
})

// ── MW125.8: copy ───────────────────────────────────────────────────────

test('MW125.8: the button is an .ot-add, then an empty status of its own', async () => {
  const { main } = await noRead()
  expect(copyOf(main).classList.contains('ot-add')).toBe(true)
  expect(copyOf(main).querySelector('svg')).not.toBeNull()
  const status = copyStatus()!
  expect(status, 'the status').not.toBeNull()
  expect(status.tagName).toBe('P')
  expect(status.getAttribute('role')).toBe('status')
  expect(status.textContent).toBe('')
  expect(before(copyOf(main), status)).toBe(true)
})

test('MW125.8: a press writes the exact command and says Copied., the focus on the button', async () => {
  const written: string[] = []
  stubClipboard((text) => {
    written.push(text)
    return Promise.resolve()
  })
  const { main } = await noRead()
  const button = copyOf(main)
  button.focus()
  fireEvent.click(button)
  await waitFor(() => expect(copyStatus()?.textContent).toBe(en('page-copied')))
  expect(written).toEqual([COMMAND])
  expect(document.activeElement).toBe(button)
})

test.each([
  ['there is no clipboard', () => {}],
  [
    'the clipboard refuses',
    () => stubClipboard(() => Promise.reject(new Error('denied'))),
  ],
])(
  'MW125.8: when %s the command is selected and the status says so, the focus on the button',
  async (_name, arrange) => {
    arrange()
    const { main } = await noRead()
    const button = copyOf(main)
    button.focus()
    fireEvent.click(button)
    await waitFor(() =>
      expect(copyStatus()?.textContent).toBe(
        en('settings-models-dir-grant-selected'),
      ),
    )
    expect(selected()).toBe(COMMAND)
    expect(document.activeElement).toBe(button)
  },
)

test('MW125.8: a second press empties the status before it says it again', async () => {
  const { main } = await noRead()
  fireEvent.click(copyOf(main))
  const status = copyStatus()!
  const text = en('settings-models-dir-grant-selected')
  await waitFor(() => expect(status.textContent).toBe(text))
  const seen: string[] = []
  const observer = new MutationObserver(() =>
    seen.push(status.textContent ?? ''),
  )
  observer.observe(status, {
    childList: true,
    characterData: true,
    subtree: true,
  })
  fireEvent.click(copyOf(main))
  await waitFor(() => expect(seen.at(-1)).toBe(text))
  observer.disconnect()
  expect(seen).toContain('')
})

// ── MW125.9: keyboard ───────────────────────────────────────────────────

const row = (name: string, model: string): ModelProfile => ({
  id: `id-${name}`,
  name,
  engine: 'llama.cpp',
  engineAvailable: true,
  usedBy: [],
  model,
})

test('MW125.9: the tab order is the box, the input, Copy the command, Save folder, the outside line links', async () => {
  const { main } = await loaded({
    modelProfiles: [row('out', 'E:\\m\\a.gguf')],
    settingsPut: () => refusal('node-models-dir-services-no-read', [DIR]),
  })
  const link = await within(main).findByRole('link', { name: 'out' })
  saveTyped(main, DIR)
  await within(fieldOf(main)).findByRole('alert')
  await waitFor(() => expect(document.activeElement).toBe(input()))
  expect(focusables(main)).toEqual([
    box(),
    input(),
    copyOf(main),
    saveOf(main),
    link,
    // 129 LW129.7: the Logs section's two links end the page.
    ...main.querySelectorAll('a[href^="#/logs/"]'),
  ])
})

// ── MW125.10: the styles of the row (boxes are the UX check's) ──────────

/** The declarations of the sheet's top-level rules that match `el`. */
function declarationsOf(el: Element): string {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/@[^{;]+\{(?:[^{}]*\{[^{}]*\})*[^{}]*\}/g, '')
  return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
    .filter((m) =>
      m[1]!.split(',').some((sel) => {
        try {
          return el.matches(sel.trim())
        } catch {
          return false
        }
      }),
    )
    .map((m) => m[2]!.replace(/\s+/g, ' '))
    .join(';')
}

test('MW125.10: the command wraps anywhere in a flex row, keeps its spaces, and has no cut or scroll box', async () => {
  await noRead()
  const code = command()!
  const own = declarationsOf(code)
  expect(own).toMatch(/overflow-wrap: anywhere/)
  expect(own).toMatch(/min-width: 0/)
  expect(own).toMatch(/white-space: pre-wrap/)
  expect(own).not.toMatch(/overflow(-x)?: |text-overflow/)
  expect(declarationsOf(code.parentElement!)).toMatch(/display: flex/)
})

// ── MW125.11: the outside line ──────────────────────────────────────────

const PATHS = [
  row('lower', 'd:\\Models\\a.gguf'),
  row('slashes', 'D:/models/a.gguf'),
  row('sibling', 'D:\\models-old\\a.gguf'),
  row('default', `${DEFAULT}\\a.gguf`),
  row('posix', '/m/a.gguf'),
  row('unset', ''),
]

test.each([
  ['D:\\models', DIR],
  ['D:\\models with a trailing backslash', `${DIR}\\`],
])(
  'MW125.11: with %s the drive paths outside are named, in either slash and case',
  async (_name, effective) => {
    const { bff, main } = await loaded(
      { modelProfiles: PATHS },
      { value: effective, effective },
    )
    await waitFor(() => expect(bff.to('GET', PROFILES)).not.toHaveLength(0))
    await quiet(bff)
    const line = document.getElementById('settings-models-dir-outside')
    expect(line, 'the line').not.toBeNull()
    expect(
      within(line!)
        .getAllByRole('link')
        .map((a) => a.textContent),
    ).toEqual(['sibling', 'default'])
    expect(main).toBeTruthy()
  },
)

test('MW125.11: without windows a drive path is not counted', async () => {
  const { bff } = await loaded(
    { modelProfiles: [row('posix', '/m/a.gguf'), row('drive', 'E:\\a.gguf')] },
    { windows: undefined, value: '/srv/models', effective: '/srv/models' },
  )
  await quiet(bff)
  const line = await waitFor(() => {
    const el = document.getElementById('settings-models-dir-outside')
    expect(el).not.toBeNull()
    return el!
  })
  expect(
    within(line)
      .getAllByRole('link')
      .map((a) => a.textContent),
  ).toEqual(['posix'])
})

// ── MW125.12: nothing left ──────────────────────────────────────────────

test('MW125.12: the sources hold neither the by-hand key nor readOnly on the setting', () => {
  const read = (file: string) =>
    readFileSync(join(import.meta.dirname, file), 'utf8')
  for (const file of ['SettingsSystem.tsx', 'Settings.tsx']) {
    expect(read(file), file).not.toMatch(/settings-models-dir-by-hand|readOnly/)
  }
})
