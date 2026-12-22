// fe/src/SettingsModelsDirOutside123a.test.tsx
// Brief 123 (fe/briefs/123-small-leftovers.md), slice 123a: Settings > System
// names the model profiles whose model file is outside the models folder, and
// the busy alert links to the Model profiles page. "SL123.n" is the brief's
// criterion n. The wrapping at 320 px and 200 % text is the UX check's.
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
  en,
  fakeBff,
  held,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
  type ModelProfile,
} from './test/bff.ts'

const PROFILES = '/api/profiles/model'
const DIR = '/srv/models'
const LINE = 'settings-models-dir-outside'

beforeEach(() => {
  startAt('#/')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The settings body with the models folder in use. */
function folder(effective: string | null, readOnly?: boolean) {
  return {
    ...SETTINGS,
    settings: {
      ...SETTINGS.settings,
      'node.models-dir': {
        value: effective,
        effective,
        reason: null,
        default: '/var/lib/private-ai/models',
        readOnly,
      },
    },
  }
}

/** A row of the model profile list: its id is not its name. */
function row(name: string, model: string): ModelProfile {
  return {
    id: `id-${name}`,
    name,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model,
  }
}

const OUTSIDE = row('Swift-Qwen4', '/m/qwen/swift.gguf')

/** Signed in, then the System page, its folder section read. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({
    settings: folder(DIR),
    modelProfiles: [OUTSIDE],
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  const before = bff.to('GET', PROFILES).length
  navigate('#/settings/system')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-models-dir-title'),
  })
  await quiet(bff)
  /** The profile reads of this page. */
  const reads = () => bff.to('GET', PROFILES).length - before
  return { bff, main, reads }
}

const line = () => document.getElementById(LINE)

async function shown(): Promise<HTMLElement> {
  return waitFor(() => {
    const el = line()
    expect(el, `#${LINE}`).not.toBeNull()
    return el as HTMLElement
  })
}

const names = (el: HTMLElement) =>
  within(el)
    .queryAllByRole('link')
    .map((a) => a.textContent)

function saveTyped(main: HTMLElement, value: string) {
  const field = within(main).getByRole('group', {
    name: en('settings-folder'),
  })
  fireEvent.change(within(field).getByRole('textbox'), { target: { value } })
  const button = within(field).getByRole('button', {
    name: en('settings-models-dir-save'),
  })
  button.focus()
  fireEvent.click(button)
  return { field, button }
}

test('SL123.1: one profile outside gives the singular line directly after the fieldset, the folder in mono, the name linked to its page, after one profile read', async () => {
  const { main, reads } = await open()
  const p = await shown()
  expect(p.tagName).toBe('P')
  expect(p.classList.contains('intro')).toBe(true)
  expect(p.previousElementSibling).toBe(main.querySelector('fieldset'))
  expect(p.textContent).toBe(
    en('settings-models-dir-outside-one', DIR, 'Swift-Qwen4'),
  )
  expect(p.querySelector('span.mono')?.textContent).toBe(DIR)
  expect(
    within(p).getByRole('link', { name: 'Swift-Qwen4' }).getAttribute('href'),
  ).toBe('#/profiles/model/id-Swift-Qwen4')
  expect(p.getAttribute('role'), 'not a live region').toBeNull()
  expect(p.getAttribute('aria-live')).toBeNull()
  expect(reads()).toBe(1)
})

test('SL123.1: more profiles give the counted line, every name linked, in the reply order, none cut', async () => {
  const all = ['Zeta', 'Alpha', 'Mid', 'Beta', 'Omega']
  await open({ modelProfiles: all.map((n) => row(n, `/m/${n}.gguf`)) })
  const p = await shown()
  expect(p.textContent).toBe(
    en('settings-models-dir-outside', '5', DIR, all.join(', ')),
  )
  expect(names(p)).toEqual(all)
})

test('SL123.2: inside is the folder and a slash, its trailing slash ignored; an empty or relative model is not counted', async () => {
  await open({
    settings: folder(`${DIR}/`),
    modelProfiles: [
      row('inside', `${DIR}/a.gguf`),
      row('deeper', `${DIR}/x/b.gguf`),
      row('sibling', `${DIR}-old/a.gguf`),
      row('unset', ''),
      row('relative', 'm/a.gguf'),
      row('elsewhere', '/m/a.gguf'),
    ],
  })
  expect(names(await shown())).toEqual(['sibling', 'elsewhere'])
})

test.each([
  ['a save', 204],
  ['a clash', 409],
])(
  'SL123.3: the line does not follow the typing, and %s recomputes it against the new effective with no second profile read',
  async (_name, status) => {
    let n = 0
    const { main, reads } = await open({
      modelProfiles: [
        row('old', `${DIR}/a.gguf`),
        row('new', '/srv/new/b.gguf'),
      ],
      settings: () => reply(200, folder(++n === 1 ? DIR : '/srv/new')),
      settingsPut: () =>
        status === 204
          ? reply(204)
          : reply(409, { key: 'node-setting-changed', args: [] }),
    })
    expect(names(await shown())).toEqual(['new'])
    const field = within(main).getByRole('group', {
      name: en('settings-folder'),
    })
    fireEvent.change(within(field).getByRole('textbox'), {
      target: { value: '/srv/typed' },
    })
    expect(line()?.textContent, 'typing').toBe(
      en('settings-models-dir-outside-one', DIR, 'new'),
    )
    saveTyped(main, '/srv/typed')
    await waitFor(() =>
      expect(line()?.textContent).toBe(
        en('settings-models-dir-outside-one', '/srv/new', 'old'),
      ),
    )
    expect(reads()).toBe(1)
  },
)

test.each<[string, () => BffOptions]>([
  ['the read runs', () => ({ modelProfiles: held().answer })],
  [
    'the read answers 500',
    () => ({ modelProfiles: () => reply(500, { key: 'x', args: [] }) }),
  ],
  [
    'the read meets a network failure',
    () => ({
      modelProfiles: () => Promise.reject(new TypeError('Failed to fetch')),
    }),
  ],
  ['effective is null', () => ({ settings: folder(null) })],
  [
    'nothing is outside',
    () => ({ modelProfiles: [row('in', `${DIR}/a.gguf`)] }),
  ],
])(
  'SL123.4: no line and no alert while %s, the folder section there',
  async (_name, options) => {
    const { main, reads } = await open(options())
    expect(reads(), 'the profiles were asked').toBe(1)
    expect(line()).toBeNull()
    expect(within(main).queryByRole('alert')).toBeNull()
    expect(
      within(main).getByRole('group', { name: en('settings-folder') }),
    ).toBeTruthy()
  },
)

test('SL123.1: a read-only folder asks no profile list and shows no line', async () => {
  const { reads } = await open({ settings: folder(DIR, true) })
  expect(reads()).toBe(0)
  expect(line()).toBeNull()
})

test('SL123.5 SL123.6: the busy alert links Model profiles to a new tab, focus and value kept, and the tab order ends Save folder, that link, the line links', async () => {
  const { main } = await open({
    modelProfiles: [OUTSIDE, row('Other', '/m/other.gguf')],
    settingsPut: () => reply(409, { key: 'node-models-dir-busy', args: [] }),
  })
  await shown()
  const { field, button } = saveTyped(main, '/srv/next')
  const alert = await within(field).findByRole('alert')
  expect(alert.textContent?.trim()).toBe(
    en('api-node-models-dir-busy', en('nav-model-profiles')),
  )
  const link = within(alert).getByRole('link', {
    name: en('nav-model-profiles'),
  })
  expect(link.getAttribute('href')).toBe('#/profiles/model')
  expect(link.getAttribute('target')).toBe('_blank')
  expect(link.getAttribute('rel')).toBe('noopener noreferrer')
  expect(document.activeElement).toBe(button)
  const textbox = within(field).getByRole<HTMLInputElement>('textbox')
  expect(textbox.value).toBe('/srv/next')
  const stops = Array.from(
    main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]:not(h1)',
    ),
  )
  expect(stops).toEqual([
    within(field).getByRole('checkbox', { name: en('field-default') }),
    textbox,
    button,
    link,
    ...within(line()!).getAllByRole('link'),
  ])
})

test.each<[string, Record<string, string>, () => string]>([
  ['the names read has it', { 'id-gone': 'Stored name' }, () => 'Stored name'],
  ['the names read lacks it', {}, () => en('name-unread')],
])(
  'SL123.1: a row with no name, when %s, is never named by its id and keeps its link',
  async (_case, model, shownAs) => {
    await open({
      modelProfiles: [{ ...row('gone', '/m/gone.gguf'), name: null }],
      profileNames: { server: {}, instance: {}, model },
    })
    const p = await shown()
    await waitFor(() => expect(names(p)).toEqual([shownAs()]))
    expect(within(p).getByRole('link').getAttribute('href')).toBe(
      '#/profiles/model/id-gone',
    )
    expect(p.textContent).not.toContain('id-gone')
  },
)
