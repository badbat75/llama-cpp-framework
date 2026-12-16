// Brief 30 (fe/briefs/30-not-converged.md), slice N2, criteria N2.7, N2.8 and
// N2.10 on the instance profile page and the instance page. The rows a write
// answers (`notConverged`, each `{instance, key, args}`) show under the status
// line of the section that wrote them (N2.7, N2.8); a row for the instance the
// page is about turns the instance page's own status into save-saved-unfit in
// place of its "now uses" and "listens on" words (N2.8); an instance the list
// does not name reads name-unread (N2.10). N2.9 (the rename of a model profile)
// is out of this slice. "30 N2.n" is the brief's criterion n. The whole app
// renders against the fake bff (mocked fetch).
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
import { Icon } from './Icon.tsx'
import { instanceProfileHref } from './route.ts'
import {
  before,
  en,
  fakeBff,
  INTERFACES,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type InterfaceRow,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const READ = `/api/profiles/instance/${PROFILE}`
const SERVER_PUT = `${READ}/server`
const MODELS_POST = `${READ}/models`
const MODEL = 'Qwen3-27B'
const NAME_DEFAULT = 'Edge'
const NAME_CODER = 'Coder'

/** A row for the instance `id`: the memory reason of brief 11 (the words name
 * the model profile and the instance by its name). */
function row(id: string) {
  return {
    instance: id,
    key: 'model-profile-over-memory',
    args: [MODEL, id, '2048', '1024'],
  }
}

/** The line a row shows for the instance named `name`. */
function rowText(name: string): string {
  return en(
    'unfit-row',
    name,
    en('api-model-profile-over-memory', MODEL, name, '2048', '1024'),
  )
}

const INSTANCES: Instance[] = [
  { id: 'default', engine: 'llama.cpp', state: 'active', label: NAME_DEFAULT },
  { id: 'coder', engine: 'llama.cpp', state: 'inactive', label: NAME_CODER },
]
const SERVERS: ServerProfile[] = [
  { id: 'default', tags: [], port: 8080 },
  { id: 'fast', tags: [], port: 8081 },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
  {
    id: 'gemma-3-12b-it',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [],
    model: '/m/gemma-3-12b-it.gguf',
  },
]
const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [MODEL], usedBy: ['default'] },
]
/** The instance profile page's read: one model listed, the server `default`. */
function profileDoc(models: string[] = [MODEL]) {
  return {
    id: PROFILE,
    server: 'default',
    models: models.map((id) => ({ id, keys: 0 })),
    usedBy: ['default'],
    revision: 'r1',
  }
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

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function choose(select: HTMLElement, value: string) {
  fireEvent.change(select, { target: { value } })
}

/** The alert divs of a section: the rows a write left there. */
function rowBoxes(root: HTMLElement): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>('div[role="alert"]'))
}

function rowLines(root: HTMLElement): string[] {
  return rowBoxes(root).flatMap((box) =>
    Array.from(box.querySelectorAll('p.notice')).map((p) => text(p)),
  )
}

/** The section of `key` (its h2 names it). */
async function section(main: HTMLElement, key: string): Promise<HTMLElement> {
  const h = await within(main).findByRole('heading', {
    level: 2,
    name: en(key),
  })
  return h.closest('section') as HTMLElement
}

/** The status line of a section: the one `role="status"` that is not an offer's
 *  nor the add form's own (the form stays open after an add, 88.2). */
function sectionStatus(s: HTMLElement): HTMLElement {
  const all = within(s)
    .queryAllByRole('status')
    .filter(
      (el) =>
        el.closest('.restart-offer') === null && el.closest('form') === null,
    )
  expect(all, 'one status line in the section').toHaveLength(1)
  return all[0]!
}

// ── 30 N2.7: the instance profile page ─────────────────────────────────────

function openProfile(options: BffOptions = {}) {
  startAt(instanceProfileHref(PROFILE))
  const bff = fakeBff({
    instances: INSTANCES,
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, profileDoc()),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

async function profileLoaded(options: BffOptions = {}) {
  const r = openProfile(options)
  await within(r.main).findByRole('heading', { level: 1, name: PROFILE })
  return r
}

test('30 N2.7: the server switch shows its rows under its own status line, the words of that line stay, and the next switch clears them', async () => {
  let switches = 0
  const { bff, main } = await profileLoaded({
    instanceProfileServerSet: () =>
      ++switches === 1
        ? reply(200, { running: [], notConverged: [row('coder')] })
        : reply(200, { running: [], notConverged: [] }),
  })
  const s = await section(main, 'instance-profile-server-title')
  await within(s).findByRole('link', {
    name: en('instance-profile-server-open'),
  })
  choose(
    within(s).getByRole('combobox', {
      name: en('instance-profile-server-switch-label'),
    }),
    'fast',
  )
  press(
    within(s).getByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
  )
  await waitFor(() =>
    expect(
      bff.calls.filter((c) => c.method === 'PUT' && c.path === SERVER_PUT),
    ).toHaveLength(1),
  )
  await waitFor(() =>
    expect(text(sectionStatus(s))).toBe(
      en('instance-profile-server-switched', 'fast'),
    ),
  )
  expect(rowLines(s)).toEqual([rowText(NAME_CODER)])
  expect(before(sectionStatus(s), rowBoxes(s)[0]!), 'under the status').toBe(
    true,
  )
  choose(
    within(s).getByRole('combobox', {
      name: en('instance-profile-server-switch-label'),
    }),
    'default',
  )
  press(
    within(s).getByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
  )
  await waitFor(() => expect(switches).toBe(2))
  await waitFor(() => expect(rowBoxes(s)).toHaveLength(0))
})

test('30 N2.7: adding a model profile shows its rows under the status line, which keeps its words', async () => {
  const { bff, main } = await profileLoaded({
    instanceProfile: () => reply(200, profileDoc([MODEL])),
    instanceProfileModelAdd: () =>
      reply(201, {
        id: '7d8e9f01',
        name: 'gemma-3-12b-it',
        running: [],
        notConverged: [row('default')],
      }),
  })
  const s = await section(main, 'instance-profile-models-title')
  await within(s).findByText(en('instance-profile-models-intro'))
  press(
    within(s).getByRole('button', { name: en('instance-profile-models-add') }),
  )
  const form = await within(s).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  choose(
    within(form).getByRole('combobox', {
      name: en('instance-profile-models-add-label'),
    }),
    'gemma-3-12b-it',
  )
  press(
    within(form).getByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
  )
  await waitFor(() =>
    expect(
      bff.calls.filter((c) => c.method === 'POST' && c.path === MODELS_POST),
    ).toHaveLength(1),
  )
  await waitFor(() => expect(rowLines(s)).toHaveLength(1))
  expect(text(sectionStatus(s))).toBe(
    en('instance-profile-model-added', 'gemma-3-12b-it'),
  )
  expect(before(sectionStatus(s), rowBoxes(s)[0]!)).toBe(true)
  expect(rowLines(s)).toEqual([rowText(NAME_DEFAULT)])
})

test('30 N2.7: removing a model profile shows its rows under the status line, which keeps its words', async () => {
  const { bff, main } = await profileLoaded({
    instanceProfileModelRemove: () =>
      reply(200, { running: [], notConverged: [row('coder')] }),
  })
  const s = await section(main, 'instance-profile-models-title')
  await within(s).findByText(en('instance-profile-models-intro'))
  press(
    within(s).getByRole('button', {
      name: en('instance-profile-models-remove-row', MODEL),
    }),
  )
  const group = await within(s).findByRole('group', {
    name: en('instance-profile-models-remove-question', MODEL),
  })
  press(
    within(group).getByRole('button', {
      name: en('instance-profile-models-remove'),
    }),
  )
  await waitFor(() =>
    expect(bff.calls.filter((c) => c.method === 'DELETE')).toHaveLength(1),
  )
  await waitFor(() => expect(rowLines(s)).toHaveLength(1))
  expect(text(sectionStatus(s))).toBe(
    en('instance-profile-model-removed', MODEL),
  )
  expect(rowLines(s)).toEqual([rowText(NAME_CODER)])
})

// ── 30 N2.8: the instance page ─────────────────────────────────────────────

const ITEM: Instance = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8100,
  label: NAME_DEFAULT,
  instanceProfile: 'office',
  hostname: null,
  // 66c: the record's choice (Only localhost) and a fixed port.
  bind: 'localhost',
  dynamicPort: false,
  urls: ['http://127.0.0.1:8100/'],
  removable: true,
}

/** The loopback interface and eno1 holding only a private address: choosing
 *  All interfaces then asks nothing on Save (66c BI.8). */
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]

/** Chooses All interfaces in the Address section, once its choice is there. */
async function chooseAll(s: HTMLElement) {
  fireEvent.click(await within(s).findByRole('radio', { name: en('bind-all') }))
}

function openInstance(options: BffOptions = {}) {
  startAt('#/instances/default')
  const bff = fakeBff({
    instances: [ITEM, { ...INSTANCES[1]!, id: 'coder', label: NAME_CODER }],
    instanceProfiles: [
      ...POOL,
      { id: 'edge', server: 'default', models: [], usedBy: [] },
    ],
    serverProfiles: SERVERS,
    interfaces: () => reply(200, PRIVATE_ONLY),
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

async function instanceLoaded(options: BffOptions = {}) {
  const r = openInstance(options)
  await within(r.main).findByRole('button', { name: en('run-stop') })
  return r
}

test('30 N3.5 (as N2.8 amends it): the profile switch with a row for this instance shows no row and reads save-saved-unfit', async () => {
  const { bff, main } = await instanceLoaded({
    instanceProfileSwitch: () =>
      reply(200, { running: [], notConverged: [row('default')] }),
  })
  const s = await section(main, 'instance-profile-title')
  await waitFor(() =>
    expect(
      (
        within(s).getByRole('combobox', {
          name: en('instance-profile-switch-label'),
        }) as HTMLSelectElement
      ).selectedOptions[0]?.textContent,
    ).toBe('office'),
  )
  choose(
    within(s).getByRole('combobox', {
      name: en('instance-profile-switch-label'),
    }),
    'edge',
  )
  press(within(s).getByRole('button', { name: en('instance-profile-switch') }))
  await waitFor(() =>
    expect(
      bff.calls.filter(
        (c) =>
          c.method === 'PUT' && c.path === '/api/instances/default/profile',
      ),
    ).toHaveLength(1),
  )
  await waitFor(() =>
    expect(text(sectionStatus(s))).toBe(en('save-saved-unfit')),
  )
  expect(rowBoxes(s), 'its own row is not shown (30 N3.5)').toHaveLength(0)
})

test('30 N2.8: a row for another instance leaves the switch words and shows the row under the status', async () => {
  const { bff, main } = await instanceLoaded({
    instanceProfileSwitch: () =>
      reply(200, { running: [], notConverged: [row('coder')] }),
  })
  const s = await section(main, 'instance-profile-title')
  await waitFor(() =>
    expect(
      (
        within(s).getByRole('combobox', {
          name: en('instance-profile-switch-label'),
        }) as HTMLSelectElement
      ).selectedOptions[0]?.textContent,
    ).toBe('office'),
  )
  choose(
    within(s).getByRole('combobox', {
      name: en('instance-profile-switch-label'),
    }),
    'edge',
  )
  press(within(s).getByRole('button', { name: en('instance-profile-switch') }))
  await waitFor(() =>
    expect(
      bff.calls.filter(
        (c) =>
          c.method === 'PUT' && c.path === '/api/instances/default/profile',
      ),
    ).toHaveLength(1),
  )
  await waitFor(() => expect(rowLines(s)).toHaveLength(1))
  expect(text(sectionStatus(s))).toBe(en('instance-profile-switched', 'edge'))
  expect(rowLines(s)).toEqual([rowText(NAME_CODER)])
})

test('30 N3.5 (as N2.8 amends it): the address save with a row for this instance shows no row and reads save-saved-unfit', async () => {
  const { bff, main } = await instanceLoaded({
    instanceAddress: () =>
      reply(200, { running: [], notConverged: [row('default')] }),
  })
  const s = await section(main, 'instance-address-title')
  await chooseAll(s)
  press(within(s).getByRole('button', { name: en('instance-address-save') }))
  await waitFor(() =>
    expect(
      bff.calls.filter(
        (c) =>
          c.method === 'PUT' && c.path === '/api/instances/default/address',
      ),
    ).toHaveLength(1),
  )
  await waitFor(() =>
    expect(text(sectionStatus(s))).toBe(en('save-saved-unfit')),
  )
  expect(rowBoxes(s), 'its own row is not shown (30 N3.5)').toHaveLength(0)
})

test('30 N2.8: an address save with a row for another instance keeps the address words under the status', async () => {
  const { bff, main } = await instanceLoaded({
    instanceAddress: () => {
      // The list read after the write shows the saved choice.
      bff.setInstances([
        { ...ITEM, bind: 'all', urls: [] },
        { ...INSTANCES[1]!, id: 'coder', label: NAME_CODER },
      ])
      return reply(200, { running: [], notConverged: [row('coder')] })
    },
  })
  const s = await section(main, 'instance-address-title')
  await chooseAll(s)
  press(within(s).getByRole('button', { name: en('instance-address-save') }))
  await waitFor(() =>
    expect(
      bff.calls.filter(
        (c) =>
          c.method === 'PUT' && c.path === '/api/instances/default/address',
      ),
    ).toHaveLength(1),
  )
  await waitFor(() => expect(rowLines(s)).toHaveLength(1))
  expect(text(sectionStatus(s))).toBe(
    en('instance-bind-saved', '8100', en('bind-words-all')),
  )
  expect(rowLines(s)).toEqual([rowText(NAME_CODER)])
})

// ── 30 N2.10: an instance the list does not name ───────────────────────────

test('30 N2.10: a row for an id the list does not hold reads name-unread on the instance profile page, and shows no id', async () => {
  const { bff, main } = await profileLoaded({
    instanceProfileServerSet: () =>
      reply(200, { running: [], notConverged: [row('deadbeef')] }),
  })
  const s = await section(main, 'instance-profile-server-title')
  await within(s).findByRole('link', {
    name: en('instance-profile-server-open'),
  })
  choose(
    within(s).getByRole('combobox', {
      name: en('instance-profile-server-switch-label'),
    }),
    'fast',
  )
  press(
    within(s).getByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
  )
  await waitFor(() =>
    expect(
      bff.calls.filter((c) => c.method === 'PUT' && c.path === SERVER_PUT),
    ).toHaveLength(1),
  )
  await waitFor(() => expect(rowLines(s)).toHaveLength(1))
  expect(rowLines(s)).toEqual([rowText(en('name-unread'))])
  expect(text(s), 'no id in the section').not.toContain('deadbeef')
})

// ── 30 N3.4: a row on the instance profile page and the instance page ──────

/** The icon and the whole text of a row, each in its own place (N3.4): one
 * `p.notice` holding the triangle-alert icon and the text in one span, and no
 * `p.save-alert` line. */
function expectNotice(box: HTMLElement, words: string) {
  const notices = box.querySelectorAll<HTMLElement>('p.notice')
  expect(notices, 'one notice per row').toHaveLength(1)
  const triangle = render(<Icon name="triangle-alert" />)
  const markup = triangle.container.innerHTML
  triangle.unmount()
  expect(notices[0]!.innerHTML, 'the triangle-alert icon').toContain(markup)
  expect(
    notices[0]!.querySelector('span')?.textContent,
    'the text in one span',
  ).toBe(words)
  expect(
    box.querySelectorAll('p.save-alert'),
    'no save-alert line',
  ).toHaveLength(0)
}

test('30 N3.4: a row on the instance profile page is a p.notice of the icon and its whole text, in the div that keeps role=alert', async () => {
  const { bff, main } = await profileLoaded({
    instanceProfileServerSet: () =>
      reply(200, { running: [], notConverged: [row('coder')] }),
  })
  const s = await section(main, 'instance-profile-server-title')
  await within(s).findByRole('link', {
    name: en('instance-profile-server-open'),
  })
  choose(
    within(s).getByRole('combobox', {
      name: en('instance-profile-server-switch-label'),
    }),
    'fast',
  )
  press(
    within(s).getByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
  )
  await waitFor(() =>
    expect(
      bff.calls.filter((c) => c.method === 'PUT' && c.path === SERVER_PUT),
    ).toHaveLength(1),
  )
  await waitFor(() => expect(rowBoxes(s)).toHaveLength(1))
  expect(rowBoxes(s)[0]!.getAttribute('role')).toBe('alert')
  expectNotice(rowBoxes(s)[0]!, rowText(NAME_CODER))
})

test('30 N3.4: a row on the instance page is a p.notice of the icon and its whole text', async () => {
  const { bff, main } = await instanceLoaded({
    instanceAddress: () =>
      reply(200, { running: [], notConverged: [row('coder')] }),
  })
  const s = await section(main, 'instance-address-title')
  await chooseAll(s)
  press(within(s).getByRole('button', { name: en('instance-address-save') }))
  await waitFor(() =>
    expect(
      bff.calls.filter(
        (c) =>
          c.method === 'PUT' && c.path === '/api/instances/default/address',
      ),
    ).toHaveLength(1),
  )
  await waitFor(() => expect(rowBoxes(s)).toHaveLength(1))
  expect(rowBoxes(s)[0]!.getAttribute('role')).toBe('alert')
  expectNotice(rowBoxes(s)[0]!, rowText(NAME_CODER))
})
