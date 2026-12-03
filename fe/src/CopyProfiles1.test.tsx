// Brief 26 section 12 (fe/briefs/26-instance-profiles.md, CP.0 to CP.4 and its
// acceptance list 1 to 5 and 7): the server profile and the instance profile
// create forms offer "A copy of another profile" beside their usual start, as
// the model profile form does (22 C). Both forms are driven by one table of
// their differences, so every rule is pinned on each. Item 6 (320 px, 200 %
// text) is the designer's UX check, `server-profiles-new-copy` and
// `instance-profiles-new-copy` of fe/ux/check.js.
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
  before,
  deferred,
  en,
  fakeBff,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'
import strings from './strings/en_US.json'

const SERVERS: ServerProfile[] = [
  { id: 'default', tags: [] },
  { id: 'svc', tags: [] },
]
const IPOOL: InstanceProfile[] = [
  { id: 'small', server: 'default', models: [], usedBy: ['default'] },
  { id: 'svc', server: 'svc', models: [], usedBy: [] },
]

type Kind = {
  label: string
  hash: string
  /** The options of a fake with a non-empty pool of the kind. */
  full: BffOptions
  /** The options of a fake whose pool of the kind is empty. */
  empty: BffOptions
  opener: string
  formTitle: string
  nameLabel: string
  /** The two radios, in CP.1's order. */
  radios: [string, string]
  copyLabel: string
  copyChoose: string
  copyHint: string
  /** The ids of the pool of the kind. */
  ids: string[]
  /** The other choice's own control, when it has one: its label and a value. */
  other: { label: string; value: string } | null
  route: string
  createOption: 'serverProfileCreate' | 'instanceProfileCreate'
  /** The create body of the first radio, with `name` named (28 V2e.2). */
  firstBody: (id: string) => Record<string, unknown>
  /** What picks the first radio's value, if it needs one. */
  firstPick: () => void
  copyBody: (id: string, from: string) => Record<string, unknown>
  refusalKey: string
  refusalText: string
  pageHash: (id: string) => string
  /** The h1 of the page at arrival, before its read names it (28 V2b.1). */
  kindHeading: string
}

function select(form: HTMLElement, label: string): HTMLSelectElement {
  return within(form).getByRole('combobox', {
    name: label,
  }) as HTMLSelectElement
}

const KINDS: Kind[] = [
  {
    label: 'server profile form',
    hash: '#/profiles/server',
    full: { serverProfiles: SERVERS },
    empty: { serverProfiles: [] },
    opener: 'server-profiles-new',
    formTitle: 'server-profiles-new-title',
    nameLabel: 'server-profile-name',
    radios: ['server-source-defaults', 'server-source-copy'],
    copyLabel: 'server-profile-copy-from',
    copyChoose: 'server-profile-copy-choose',
    copyHint: 'server-profile-copy-hint',
    ids: ['default', 'svc'],
    other: null,
    route: '/api/profiles/server',
    createOption: 'serverProfileCreate',
    firstBody: (id) => ({ engine: 'llama.cpp', name: id }),
    firstPick: () => {},
    copyBody: (id, from) => ({ engine: 'llama.cpp', name: id, from }),
    refusalKey: 'no-server-profile-named',
    refusalText: 'api-no-server-profile-named',
    pageHash: (id) => `#/profiles/server/${id}`,
    kindHeading: 'server-profile-heading',
  },
  {
    label: 'instance profile form',
    hash: '#/profiles/instance',
    full: { serverProfiles: SERVERS, instanceProfiles: IPOOL },
    empty: { serverProfiles: SERVERS, instanceProfiles: [] },
    opener: 'instance-profiles-new',
    formTitle: 'instance-profiles-new-title',
    nameLabel: 'instance-profile-name',
    radios: ['instance-profile-source-new', 'instance-profile-source-copy'],
    copyLabel: 'instance-profile-copy-from',
    copyChoose: 'instance-profile-copy-choose',
    copyHint: 'instance-profile-copy-hint',
    ids: ['small', 'svc'],
    other: { label: 'instance-profiles-column-server', value: 'svc' },
    route: '/api/profiles/instance',
    createOption: 'instanceProfileCreate',
    firstBody: (id) => ({ name: id, server: 'svc' }),
    firstPick: () => {
      fireEvent.change(
        screen.getByRole('combobox', {
          name: en('instance-profiles-column-server'),
        }),
        { target: { value: 'svc' } },
      )
    },
    copyBody: (id, from) => ({ name: id, from }),
    refusalKey: 'no-instance-profile-named',
    refusalText: 'api-no-instance-profile-named',
    pageHash: (id) => `#/profiles/instance/${id}`,
    kindHeading: 'instance-profile-heading',
  },
]

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

async function flushTasks(n = 2) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The page of `k` with its pool read, and its create form open. */
async function openForm(k: Kind, options: BffOptions) {
  startAt(k.hash)
  const bff = fakeBff({ ...options })
  render(<App />)
  const main = screen.getByRole('main')
  const opener = await within(main).findByRole('button', {
    name: en(k.opener),
  })
  press(opener)
  const form = await within(main).findByRole('form', { name: en(k.formTitle) })
  return { bff, main, form }
}

function nameBox(k: Kind, form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en(k.nameLabel),
  }) as HTMLInputElement
}

function radio(form: HTMLElement, key: string): HTMLInputElement {
  return within(form).getByRole('radio', { name: en(key) }) as HTMLInputElement
}

function fieldsetOf(form: HTMLElement): HTMLElement {
  return within(form).getByRole('group', {
    name: en('model-profile-start-from'),
  })
}

function copySelect(k: Kind, form: HTMLElement): HTMLSelectElement {
  return select(form, en(k.copyLabel))
}

function copySelectOrNull(k: Kind, form: HTMLElement) {
  return within(form).queryByRole('combobox', { name: en(k.copyLabel) })
}

function createButton(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', { name: en('create-button') })
}

/** What `el` says about itself at the moment the focus lands on it. */
function watchFocus(el: HTMLElement, form: HTMLElement, wanted: string) {
  const at = { focused: false, described: [] as string[], shown: false }
  el.addEventListener('focus', () => {
    at.focused = true
    at.described = (el.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .filter(Boolean)
      .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
    at.shown = (form.textContent ?? '').includes(wanted)
  })
  return at
}

function creates(bff: ReturnType<typeof fakeBff>, k: Kind) {
  return bff.to('POST', k.route)
}

for (const k of KINDS) {
  test(`CP.1 (acceptance 1), ${k.label}: the Start from fieldset follows Name and holds the two native radios in order, the first checked on open, and with an empty pool of the kind there is no copy radio`, async () => {
    const { form } = await openForm(k, k.full)
    const set = fieldsetOf(form)
    expect(set.tagName, 'a fieldset').toBe('FIELDSET')
    expect(before(nameBox(k, form), set), 'the fieldset is after Name').toBe(
      true,
    )
    expect(before(set, createButton(form)), 'and before Create').toBe(true)
    const radios = within(set).getAllByRole('radio') as HTMLInputElement[]
    expect(
      radios.map((r) => r.getAttribute('type')),
      'native radios',
    ).toEqual(['radio', 'radio'])
    expect(
      radios.map((r) => radio(form, k.radios[radios.indexOf(r)]!) === r),
      'in CP.1’s order, named by their labels',
    ).toEqual([true, true])
    expect(
      radios.map((r) => r.checked),
      'the first is checked',
    ).toEqual([true, false])
    cleanup()
    const empty = await openForm(k, k.empty)
    expect(
      within(empty.form).queryAllByRole('radio', { name: en(k.radios[1]) }),
      'nothing to copy: no copy radio',
    ).toHaveLength(0)
    expect(
      radio(empty.form, k.radios[0]).checked,
      'the first radio stays, checked',
    ).toBe(true)
  })

  test(`CP.1 (acceptance 2), ${k.label}: switching keeps what each choice holds and moves no focus, and only the checked choice's control shows`, async () => {
    const { form } = await openForm(k, k.full)
    const first = radio(form, k.radios[0])
    const copy = radio(form, k.radios[1])
    expect(copySelectOrNull(k, form), 'the copy select is not shown yet').toBe(
      null,
    )
    if (k.other)
      expect(
        within(form).queryByRole('combobox', { name: en(k.other.label) }),
        'the first choice shows its own control',
      ).not.toBeNull()
    if (k.other) type(select(form, en(k.other.label)), k.other.value)
    press(copy)
    expect(
      document.activeElement,
      'the press moved no focus off the radio',
    ).toBe(copy)
    const pick = copySelect(k, form)
    expect(
      [...pick.options].map((o) => (o.textContent ?? '').trim()),
      'the choose option, then the pool ids',
    ).toEqual([en(k.copyChoose), ...k.ids])
    expect(pick.options[0]!.value, 'the choice has no value').toBe('')
    expect(
      [...(pick.getAttribute('aria-describedby') ?? '').split(/\s+/)].some(
        (id) =>
          (document.getElementById(id)?.textContent ?? '').includes(
            en(k.copyHint),
          ),
      ),
      'the hint describes the select',
    ).toBe(true)
    if (k.other)
      expect(
        within(form).queryByRole('combobox', { name: en(k.other.label) }),
        'only the checked choice’s control shows',
      ).toBeNull()
    type(pick, k.ids[1]!)
    press(first)
    expect(document.activeElement, 'no focus moved').toBe(first)
    expect(copySelectOrNull(k, form), 'the copy select is hidden again').toBe(
      null,
    )
    if (k.other)
      expect(
        select(form, en(k.other.label)).value,
        'the first choice kept its value',
      ).toBe(k.other.value)
    press(copy)
    expect(copySelect(k, form).value, 'the copy choice kept its value').toBe(
      k.ids[1],
    )
  })

  test(`CP.3 (acceptance 3), ${k.label}: Copy with nothing chosen says field-error-choose under the select, marks it, moves the focus there once the words rendered, and sends nothing`, async () => {
    const { bff, form } = await openForm(k, k.full)
    type(nameBox(k, form), 'solo2')
    press(radio(form, k.radios[1]))
    const pick = copySelect(k, form)
    const wanted = en('field-error-choose')
    const at = watchFocus(pick, form, wanted)
    press(createButton(form))
    await flushTasks()
    const error = within(form).getByText(wanted)
    expect(before(pick, error), 'the words are under the select').toBe(true)
    expect(pick.getAttribute('aria-invalid'), 'the select is marked').toBe(
      'true',
    )
    expect(at.focused, 'the focus moved to the select').toBe(true)
    expect(at.shown, 'after the words rendered').toBe(true)
    expect(
      at.described.some((d) => d.includes(wanted)),
      'the select is described by the words',
    ).toBe(true)
    await quiet(bff)
    expect(creates(bff, k), 'a page check sends nothing').toHaveLength(0)
  })

  test(`CP.3 (acceptance 4), ${k.label}: the two bodies are sent exactly as written: the first choice, then the copy`, async () => {
    const first = await openForm(k, k.full)
    type(nameBox(k, first.form), '  solo2  ')
    k.firstPick()
    press(createButton(first.form))
    await waitFor(() => expect(creates(first.bff, k)).toHaveLength(1))
    expect(creates(first.bff, k)[0]!.body, 'the first choice').toEqual(
      k.firstBody('solo2'),
    )
    cleanup()
    const second = await openForm(k, k.full)
    type(nameBox(k, second.form), '  solo3  ')
    press(radio(second.form, k.radios[1]))
    type(copySelect(k, second.form), k.ids[1]!)
    press(createButton(second.form))
    await waitFor(() => expect(creates(second.bff, k)).toHaveLength(1))
    expect(creates(second.bff, k)[0]!.body, 'the copy').toEqual(
      k.copyBody('solo3', k.ids[1]!),
    )
  })

  test(`CP.3 (acceptance 5), ${k.label}: a 422 with field from lands under the copy select, marks it and sends one request`, async () => {
    const { bff, form } = await openForm(k, {
      ...k.full,
      [k.createOption]: () =>
        reply(422, { key: k.refusalKey, args: ['gone'], field: 'from' }),
    })
    type(nameBox(k, form), 'solo2')
    press(radio(form, k.radios[1]))
    const pick = copySelect(k, form)
    type(pick, k.ids[0]!)
    press(createButton(form))
    const text = en(k.refusalText, 'gone')
    const error = await within(form).findByText(text)
    expect(before(pick, error), 'the words are under the select').toBe(true)
    expect(pick.getAttribute('aria-invalid'), 'the select is marked').toBe(
      'true',
    )
    expect(
      (pick.getAttribute('aria-describedby') ?? '')
        .split(/\s+/)
        .some((id) => document.getElementById(id)?.textContent === text),
      'the select is described by the words',
    ).toBe(true)
    expect(
      within(form).queryAllByRole('alert'),
      'the field error is not the form alert',
    ).toHaveLength(0)
    expect(creates(bff, k), 'one request').toHaveLength(1)
  })

  test(`CP.3 (acceptance 5), ${k.label}: a 201 of a copy lands on the new profile's page with its h1 focused`, async () => {
    const gate = deferred()
    const { bff, form } = await openForm(k, {
      ...k.full,
      [k.createOption]: () => gate.promise,
      // The created profile's page reads it: a named 200 (28 V2b.1).
      instanceProfile: () =>
        reply(200, {
          id: 'solo3',
          name: 'solo3',
          server: 'svc',
          models: [],
          usedBy: [],
          revision: 'r1',
        }),
    })
    type(nameBox(k, form), 'solo3')
    press(radio(form, k.radios[1]))
    type(copySelect(k, form), k.ids[0]!)
    press(createButton(form))
    await waitFor(() => expect(creates(bff, k)).toHaveLength(1))
    gate.resolve(reply(201, { id: 'solo3' }))
    await waitFor(() => expect(window.location.hash).toBe(k.pageHash('solo3')))
    // 28 V2b.1: the h1 is the kind's heading until a read names the profile
    // (a server read may land first, and then it is the name).
    const h1 = await screen.findByRole('heading', { level: 1 })
    expect([en(k.kindHeading), 'solo3']).toContain(h1.textContent)
    // 28 V2b.1 (review item 6): the h1 becomes the name once the read names it.
    await waitFor(() =>
      expect(screen.getByRole('heading', { level: 1 }).textContent).toBe(
        'solo3',
      ),
    )
    await waitFor(() => expect(document.activeElement).toBe(h1))
  })
}

test('CP.4 (acceptance 7): strings/en_US.json holds the ten keys of CP.4 with the English of the brief', () => {
  const table: Record<string, string> = strings
  const keys = [
    'server-source-defaults',
    'server-source-copy',
    'server-profile-copy-from',
    'server-profile-copy-hint',
    'server-profile-copy-choose',
    'instance-profile-source-new',
    'instance-profile-source-copy',
    'instance-profile-copy-from',
    'instance-profile-copy-hint',
    'instance-profile-copy-choose',
  ]
  expect(
    keys.filter((key) => table[key] === undefined),
    'keys missing from strings/en_US.json',
  ).toEqual([])
  expect(
    keys.filter((key) => table[key] !== en(key)),
    'keys whose text is not the brief’s',
  ).toEqual([])
})
