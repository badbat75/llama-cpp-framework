// Brief 90, slice 90c (fe/briefs/90-instance-page-and-configurations.md, the
// Server profile section of the instance profile page): one select, labelled
// "Server profile in use", lists every named server profile of the pool with
// the one the profile uses selected, and a "Switch server profile" button
// writes the choice. The link to that profile moves under the field as "Open
// this server profile". The tests name their criterion (90.n). The layout, the
// 320 px and the Tab order of 90.19 are the UX check's; jsdom draws no boxes.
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
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'
import { instanceProfileHref, serverProfileHref } from './route.ts'
import strings from './strings/en_US.json'

// ── The fixture ─────────────────────────────────────────────────────────

/** The instance profile every test opens, and its routes (IP4's paths). */
const PROFILE = 'office'
const READ = `/api/profiles/instance/${PROFILE}`
const SERVER_PUT = `${READ}/server`
const MODELS_POST = `${READ}/models`

/** The page's read: the contract's body, over `over`. No model entries, so the
 *  page's own names are the server and profile names only. */
function doc(server: string): Record<string, unknown> {
  return {
    id: PROFILE,
    server,
    models: [],
    usedBy: ['default'],
    revision: 'r1',
  }
}

/** The reads answer these rows in order, the last one for ever after: a page
 *  that writes reads the profile again, so each row is what that read sees. */
function readsInOrder(rows: Record<string, unknown>[]) {
  let n = 0
  return () =>
    reply(200, rows[Math.min(n++, rows.length - 1)] ?? doc('default'))
}

/** The node's server profiles: three, the one in use and two others. */
const SERVERS: ServerProfile[] = [
  { id: 'default', tags: [], port: 8080 },
  { id: 'fast', tags: [], port: 8081 },
  { id: 'lab', tags: [], port: 8082 },
]

/** Their names: every one named, so each is offered (28 V2b.3). */
const NAMES = {
  server: { default: 'Edge rig', fast: 'Fast rig', lab: 'Lab rig' },
  instance: { [PROFILE]: 'Office profile' },
  model: { 'Qwen3-27B': 'Qwen chat', 'gemma-3-12b-it': 'Gemma garden' },
}

/** The model pool, every model named, for the add the stand-in test makes. */
const MODEL_POOL: ModelProfile[] = [
  {
    id: 'Qwen3-27B',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [],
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

/** The pool, for the app's own reads (the nav, the list the back link leads to). */
const POOL: InstanceProfile[] = [
  {
    id: PROFILE,
    server: 'default',
    models: [],
    usedBy: ['default'],
  },
]

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt(instanceProfileHref(PROFILE))
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app on the profile's page, over `options`. */
function open(options: BffOptions = {}) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc('default')),
    serverProfiles: SERVERS,
    profileNames: NAMES,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** The page with its head read and the bff quiet. */
async function loaded(options: BffOptions = {}) {
  const r = open(options)
  await within(r.main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(r.bff)
  return r
}

/** The Server profile section, found by its h2. */
async function serverSection(main: HTMLElement): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-server-title'),
  })
  const s = h2.closest('section')
  expect(s, 'the section holds its heading').not.toBeNull()
  return s as HTMLElement
}

/** The section once its select is drawn (the pool answered). */
async function selectReady(main: HTMLElement): Promise<HTMLElement> {
  const s = await serverSection(main)
  await within(s).findByRole('combobox', {
    name: en('instance-profile-server-switch-label'),
  })
  return s
}

function switchSelect(s: HTMLElement): HTMLSelectElement {
  return within(s).getByRole('combobox', {
    name: en('instance-profile-server-switch-label'),
  }) as HTMLSelectElement
}

function switchButton(s: HTMLElement): HTMLButtonElement {
  return within(s).getByRole('button', {
    name: en('instance-profile-server-switch'),
  }) as HTMLButtonElement
}

function openLink(s: HTMLElement): HTMLAnchorElement | null {
  return within(s).queryByRole('link', {
    name: en('instance-profile-server-open'),
  }) as HTMLAnchorElement | null
}

/** The section's elements as tag and class, in document order, the options
 *  left out: the layout a pool of one must share with a pool of three (90.22). */
function layoutOf(s: HTMLElement): string[] {
  return [...s.querySelectorAll('*')]
    .filter((el) => el.tagName !== 'OPTION')
    .map(
      (el) => `${el.tagName.toLowerCase()}.${el.getAttribute('class') ?? ''}`,
    )
}

/** The button is off: `aria-disabled="true"`, never the native attribute (90.3). */
function off(el: HTMLElement): boolean {
  return el.getAttribute('aria-disabled') === 'true'
}

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function choose(select: HTMLSelectElement, value: string) {
  fireEvent.change(select, { target: { value } })
}

/** The PUTs of the switch the page has sent. */
function sent(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.to('PUT', SERVER_PUT).map((c) => c.body)
}

/** The reads of the profile the page has sent. */
function reads(bff: ReturnType<typeof fakeBff>): number {
  return bff.to('GET', READ).length
}

/** The option texts and values of a select, the placeholder included. */
function optionsOf(select: HTMLSelectElement): Array<[string, string]> {
  return [...select.options].map((o) => [text(o), o.value])
}

// ── 90.19: the refusals of the pool and the cases with nothing to switch to ──

test('90.19 (d): when the pool failed to read there is no select and no button; the one in use is its name link, and no Open link is drawn', async () => {
  const { main } = await loaded({
    serverProfiles: reply(503, { key: 'client-unavailable', args: [] }),
  })
  const s = await serverSection(main)
  await within(s).findByText(en('api-client-unavailable'))
  expect(within(s).queryByRole('combobox'), 'no select').toBeNull()
  expect(
    within(s).queryByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
    'no button',
  ).toBeNull()
  expect(
    openLink(s),
    'no Open link: the name link is the same destination',
  ).toBeNull()
  expect(
    within(s).getByRole('link', { name: 'Edge rig' }).getAttribute('href'),
    'the one in use shown as its name link',
  ).toBe(serverProfileHref('default'))
})

// 90f: was "no select when nothing else has a name": the one in use is drawn.
test('90.22 (d): a pool of the one in use draws the select with that one option selected, the button off and the Open link; no name link', async () => {
  const { main } = await loaded({
    serverProfiles: [SERVERS[0]!],
  })
  const s = await selectReady(main)
  expect(optionsOf(switchSelect(s))).toEqual([['Edge rig', 'default']])
  expect(switchSelect(s).value, 'the one in use is selected').toBe('default')
  expect(off(switchButton(s)), 'the button is off').toBe(true)
  expect(openLink(s)?.getAttribute('href')).toBe(serverProfileHref('default'))
  expect(
    within(s).queryByRole('link', { name: 'Edge rig' }),
    'no name link: the Open link carries the destination',
  ).toBeNull()
})

// 90f: new: the off button of a pool of one sends nothing.
test('90.22: a press on the off button of a pool of one sends nothing, and the select stays enabled', async () => {
  const { bff, main } = await loaded({
    serverProfiles: [SERVERS[0]!],
  })
  const s = await selectReady(main)
  expect(
    switchSelect(s).getAttribute('aria-disabled'),
    'the select is enabled',
  ).toBeNull()
  press(switchButton(s))
  await quiet(bff)
  expect(sent(bff), 'a press on the off button sends nothing').toEqual([])
})

// 90f: new: the section of a pool of one has the layout of a pool of three.
test('90.22: the layout of a pool of one is the layout of a pool of three: the same elements in the same order, the select and the button in one control row', async () => {
  const three = await loaded()
  const threeLayout = layoutOf(await selectReady(three.main))
  cleanup()
  const one = await loaded({ serverProfiles: [SERVERS[0]!] })
  const s = await selectReady(one.main)
  expect(layoutOf(s), 'the same elements, classes and order').toEqual(
    threeLayout,
  )
  expect(
    switchSelect(s).closest('.field-control'),
    'the select and the button share one control row',
  ).toBe(switchButton(s).closest('.field-control'))
})

test('90.19 (e): while the pool is still being read nothing is drawn under the h2; the field appears once it is read', async () => {
  const pending = deferred()
  const { main } = await loaded({
    serverProfiles: () => pending.promise,
  })
  const s = await serverSection(main)
  expect(within(s).queryByRole('combobox'), 'no select yet').toBeNull()
  expect(
    within(s).queryByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
    'no button yet',
  ).toBeNull()
  expect(openLink(s), 'no link yet').toBeNull()
  expect(
    within(s).queryByRole('link'),
    'no link at all while the pool is read: not the server in use either',
  ).toBeNull()
  expect(
    within(s).queryByText(en('instance-server-none')),
    'no None while the pool is read',
  ).toBeNull()
  await act(async () => {
    pending.resolve(reply(200, SERVERS))
  })
  await selectReady(main)
})

// ── 90.19: the cases (a) to (c) with the select ─────────────────────────

test('90.19 (a): the field is one row, the label, the select and the button in one control row, the hint its description, and the Open link after the hint', async () => {
  const { main } = await loaded()
  const s = await selectReady(main)
  const select = switchSelect(s)
  const button = switchButton(s)
  const link = await within(s).findByRole('link', {
    name: en('instance-profile-server-open'),
  })
  const label = within(s).getByText(en('instance-profile-server-switch-label'))
  expect(before(label, select), 'the label is before the select').toBe(true)
  expect(
    select.parentElement,
    'the select shares its row with the button',
  ).toBe(button.parentElement)
  expect(
    select.parentElement?.classList.contains('field-control'),
    'the row is a field-control',
  ).toBe(true)
  expect(before(select, button), 'the button follows the select').toBe(true)
  const hint = within(s).getByText(en('instance-profile-server-switch-hint'))
  expect(
    link.closest('.field-control'),
    '114 S114.5: the Open link is in the control row',
  ).toBe(select.closest('.field-control'))
  expect(before(button, link), 'the link follows the button').toBe(true)
  expect(before(link, hint), 'the hint follows the row, link included').toBe(
    true,
  )
  expect(link.closest('p'), 'no p holds the link').toBeNull()
  const described = (select.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => s.querySelector(`[id="${id}"]`))
  expect(
    described.some((el) => el?.contains(hint) ?? false),
    'the hint describes the select',
  ).toBe(true)
  expect(
    link.getAttribute('href'),
    'the link leads to the profile in use',
  ).toBe(serverProfileHref('default'))
  expect(
    within(s).queryByRole('link', { name: 'Edge rig' }),
    "no name link above the field: the name is the select's selected option",
  ).toBeNull()
})

test('90.19 (a): the select lists every named server profile of the pool in the pool order, the one in use included in its place, each by its name and never an id, with no choose option, and selects the one in use', async () => {
  const { main } = await loaded()
  const s = await selectReady(main)
  const select = switchSelect(s)
  expect(
    optionsOf(select),
    'every server profile, the one in use in its place',
  ).toEqual([
    ['Edge rig', 'default'],
    ['Fast rig', 'fast'],
    ['Lab rig', 'lab'],
  ])
  expect(select.value, 'the one in use is selected').toBe('default')
  expect(
    [...select.options].some((o) => o.value === ''),
    'no choose option in case (a)',
  ).toBe(false)
  expect(off(switchButton(s)), 'the button waits for a different choice').toBe(
    true,
  )
})

test('90.19 (b): when the profile names no server profile the first option is the choose option, selected; every profile is offered; the button is off; no Open link; "None" is not drawn', async () => {
  const { main } = await loaded({
    instanceProfile: () => reply(200, doc('')),
  })
  const s = await selectReady(main)
  const select = switchSelect(s)
  expect(optionsOf(select)).toEqual([
    [en('instance-profile-server-choose'), ''],
    ['Edge rig', 'default'],
    ['Fast rig', 'fast'],
    ['Lab rig', 'lab'],
  ])
  expect(select.value, 'the choose option is selected').toBe('')
  expect(off(switchButton(s)), 'the button is off').toBe(true)
  expect(openLink(s), 'no Open link').toBeNull()
  expect(
    within(s).queryByText(en('instance-server-none')),
    'the choose option says it: "None" is not drawn',
  ).toBeNull()
})

test('90.19 (b): when the profile names a server profile the pool lacks, the choose option is selected and no Open link is drawn', async () => {
  const { main } = await loaded({
    instanceProfile: () => reply(200, doc('gone')),
  })
  const s = await selectReady(main)
  const select = switchSelect(s)
  expect(select.value, 'the choose option is selected').toBe('')
  expect(
    [...select.options].map((o) => o.value),
    'the three profiles of the pool are offered',
  ).toEqual(['', 'default', 'fast', 'lab'])
  expect(off(switchButton(s)), 'the button is off').toBe(true)
  expect(openLink(s), 'no Open link').toBeNull()
})

test('90.19 (c): when the name of the profile in use is unread its option reads name-unread and is selected; the Open link is drawn, and names-failed stays on the page', async () => {
  const { main } = await loaded({
    profileNames: {
      server: { fast: 'Fast rig', lab: 'Lab rig' },
      instance: NAMES.instance,
      model: NAMES.model,
    },
  })
  const s = await selectReady(main)
  const select = switchSelect(s)
  expect(optionsOf(select)).toEqual([
    [en('name-unread'), 'default'],
    ['Fast rig', 'fast'],
    ['Lab rig', 'lab'],
  ])
  expect(select.value, 'the unread one is selected').toBe('default')
  expect(openLink(s)?.getAttribute('href'), 'the Open link is drawn').toBe(
    serverProfileHref('default'),
  )
  // One names line on the page: the page's own, above the section (namesAbove).
  expect(
    within(main).queryAllByText(en('names-failed')),
    'one names-failed line on the page',
  ).toHaveLength(1)
})

// 90f: was "the names-failed line comes after the name link": with the one in
// use drawn as the select's option, the line comes after the field.
test('90.19 (d, the section line): with the select drawn for the one in use, the names-failed line the section draws comes after the field', async () => {
  // Only the server in use is named, so no other profile is offered: the page's
  // own names line stays down (its references are read) and the section says
  // the rest are unread, below its field.
  const { main } = await loaded({
    profileNames: {
      server: { default: 'Edge rig' },
      instance: NAMES.instance,
      model: NAMES.model,
    },
  })
  const s = await selectReady(main)
  const failed = await within(s).findByText(en('names-failed'))
  expect(
    before(switchSelect(s), failed),
    'the names-failed line comes after the field',
  ).toBe(true)
})

// 90f (coordinator): nothing is drawn while the names read is awaited (28 V2a.3).
test('90.22 (names pending): a pool of one draws no select and no button while the names are awaited; when the names arrive the select shows the one in use', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    serverProfiles: [SERVERS[0]!],
    profileNames: () => gate.promise,
  })
  const s = await serverSection(main)
  expect(
    within(s).queryByRole('combobox'),
    'no select while the names are awaited',
  ).toBeNull()
  expect(
    within(s).queryByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
    'no button while the names are awaited',
  ).toBeNull()
  expect(openLink(s), 'no Open link while the names are awaited').toBeNull()
  expect(within(s).queryByText(en('names-failed'))).toBeNull()
  gate.resolve(reply(200, NAMES))
  const sel = switchSelect(await selectReady(main))
  expect(optionsOf(sel), 'the one in use, named').toEqual([
    ['Edge rig', 'default'],
  ])
  expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(0)
})

// 90f (coordinator, 2a): the one profile is unnamed and in use.
test('90.19 (2a): a pool of one whose only profile is unnamed draws the select with the name-unread option selected, the Open link, and names-failed after the field', async () => {
  const { main } = await loaded({
    serverProfiles: [SERVERS[0]!],
    profileNames: { server: {}, instance: NAMES.instance, model: NAMES.model },
  })
  const s = await selectReady(main)
  expect(switchSelect(s).value, 'the one in use is selected').toBe('default')
  expect(text(switchSelect(s).selectedOptions[0] ?? null)).toBe(
    en('name-unread'),
  )
  expect(openLink(s), 'the Open link is drawn').not.toBeNull()
  // The page's own names-failed line is up once, above the sections (namesAbove,
  // the one-line rule of 28 V2b.3): the section draws none of its own.
  expect(
    within(main).getAllByText(en('names-failed')),
    'one names-failed line on the page',
  ).toHaveLength(1)
  expect(
    within(s).queryByText(en('names-failed')),
    'the section draws no second names-failed line',
  ).toBeNull()
})

// 90f (coordinator, 2b): the one in use is absent from the pool, one other is named.
test('90.19 (2b): the profile the page names is absent from a pool holding one other named server profile: the choose option is selected, that profile is the one option, no Open link', async () => {
  const { main } = await loaded({
    instanceProfile: () => reply(200, doc('ghost')),
    serverProfiles: [SERVERS[1]!],
  })
  const s = await selectReady(main)
  const sel = switchSelect(s)
  expect(
    optionsOf(sel),
    'the choose option, then the other server profile',
  ).toEqual([
    [en('instance-profile-server-choose'), ''],
    ['Fast rig', 'fast'],
  ])
  expect(sel.value, 'the choose option is selected').toBe('')
  expect(off(switchButton(s)), 'the button is off').toBe(true)
  expect(openLink(s)).toBeNull()
})

// 90f (reviewer): while the names are awaited the fallback link (the profile the
// profile uses, absent from the pool) is not drawn with empty text.
test('90.22 (names pending, fallback link): no link with empty text is drawn while the names are awaited', async () => {
  const gate = deferred()
  const { main } = await loaded({
    instanceProfile: () => reply(200, doc('ghost')),
    serverProfiles: [SERVERS[1]!],
    profileNames: () => gate.promise,
  })
  const s = await serverSection(main)
  const empty = [...s.querySelectorAll('a')].filter(
    (el) => (el.textContent ?? '').trim() === '',
  )
  expect(
    empty,
    'no empty focusable link while the names are awaited',
  ).toHaveLength(0)
})

// 90f (reviewer): a Shadow with its own name, whose original's name is empty and
// absent from the names read: the Model column reads name-unread, so the page
// says names-failed with one Read again.
test('90.22 (names, own name): a Shadow with its own name whose original is unnamed says names-failed with one Read again', async () => {
  const { main } = await loaded({
    instanceProfile: () =>
      reply(200, {
        ...doc('default'),
        models: [
          {
            id: '5e6f7a8b',
            name: 'Qwen3-27B_cp01',
            shadowOf: { id: 'Old-Coder', name: '' },
            keys: 0,
            values: {},
          },
        ],
      }),
  })
  await within(main).findByText(en('names-failed'))
  expect(
    within(main).getAllByRole('button', { name: en('read-again') }),
    'one Read again on the page',
  ).toHaveLength(1)
})

// 90f (designer, the server-one screenshots): a Shadow row answers its own id,
// which the model names read does not hold; its shadowOf names the model.
test('90.22 (names): a Shadow of a named model is named by its shadowOf: the page says no names-failed line', async () => {
  const { main } = await loaded({
    instanceProfile: () =>
      reply(200, {
        ...doc('default'),
        models: [
          { id: 'Qwen3-27B', keys: 0, values: {} },
          {
            id: '5e6f7a8b',
            name: 'Qwen3-27B',
            shadowOf: { id: 'Qwen3-27B', name: 'Qwen3-27B' },
            keys: 0,
            values: {},
          },
        ],
      }),
  })
  expect(
    within(main).queryByText(en('names-failed')),
    'every model of the profile is named',
  ).toBeNull()
})

// 90f: the control of the Shadow test: an unnamed model entry does say names-failed.
test('90.22 (names control): an unnamed model entry of the profile says names-failed', async () => {
  const { main } = await loaded({
    instanceProfile: () =>
      reply(200, {
        ...doc('default'),
        models: [{ id: 'ghost-model', keys: 0, values: {} }],
      }),
  })
  await within(main).findByText(en('names-failed'))
})

// ── 90.19, 90.3: the enable rule and the choice ─────────────────────────

test('90.19 (enable rule): a choice alone sends nothing and switches the button on; putting the one in use back switches it off again, and still nothing is sent', async () => {
  const { bff, main } = await loaded()
  const s = await selectReady(main)
  const button = switchButton(s)
  expect(off(button), 'off at rest').toBe(true)
  choose(switchSelect(s), 'fast')
  expect(off(button), 'a different choice switches the button on').toBe(false)
  expect(sent(bff), 'the choice alone sends nothing').toEqual([])
  choose(switchSelect(s), 'default')
  expect(off(button), 'the one in use put back: off again').toBe(true)
  press(button)
  expect(sent(bff), 'a press of the off button sends nothing').toEqual([])
})

test('90.19 (enable rule): while the write runs the select and the button are aria-disabled and a second press sends nothing', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    instanceProfileServerSet: () => gate.promise,
  })
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  expect(
    off(switchSelect(s)),
    'the select is aria-disabled while sending',
  ).toBe(true)
  expect(off(switchButton(s)), 'the button is off while sending').toBe(true)
  press(switchButton(s))
  expect(sent(bff), 'a second press sends nothing').toHaveLength(1)
  await act(async () => {
    gate.resolve(reply(200, { running: [], notConverged: [] }))
  })
})

// ── 90.19, 90.5: after the answer ───────────────────────────────────────

test('90.5 (2xx): the select shows the server profile just written, the button is off, the focus stays on the button, and the status names the new profile', async () => {
  const { bff, main } = await loaded()
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(switchSelect(s).value, 'the select shows the profile written').toBe(
      'fast',
    ),
  )
  expect(optionsOf(switchSelect(s))[1]).toEqual(['Fast rig', 'fast'])
  expect(off(switchButton(s)), 'the button is off').toBe(true)
  expect(document.activeElement, 'the focus stays on the button').toBe(
    switchButton(s),
  )
  await within(s).findByText(en('instance-profile-server-switched', 'Fast rig'))
})

test('90.5 (2xx, the page moved on during the write): a page that reads another server profile while the write runs still shows the profile written', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    // The open reads A; the add of a model during the write reads C.
    instanceProfile: readsInOrder([doc('default'), doc('lab')]),
    instanceProfileServerSet: () => gate.promise,
  })
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  // A model add of the page while the switch is held: its re-read moves the
  // server to C before the switch answers.
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('instance-profile-models-title'),
  })
  const models = h2.closest('section') as HTMLElement
  await within(models).findByText(en('instance-profile-models-intro'))
  press(
    within(models).getByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  const form = await within(models).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  choose(
    within(form).getByRole('combobox', {
      name: en('instance-profile-models-add-label'),
    }) as HTMLSelectElement,
    'gemma-3-12b-it',
  )
  press(
    within(form).getByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
  )
  await waitFor(() => expect(bff.to('POST', MODELS_POST)).toHaveLength(1))
  await waitFor(() => expect(reads(bff)).toBeGreaterThanOrEqual(2))
  await act(async () => {
    gate.resolve(reply(200, { running: [], notConverged: [] }))
  })
  await waitFor(() =>
    expect(
      switchSelect(s).value,
      'the profile written is shown, not the server the page moved to',
    ).toBe('fast'),
  )
  expect(off(switchButton(s)), 'the button is off').toBe(true)
})

test('90.5 (refusal, field): a refusal naming the field keeps the choice, puts its words under the select and the focus on the select', async () => {
  const { bff, main } = await loaded({
    instanceProfileServerSet: () =>
      reply(422, {
        key: 'no-server-profile-named',
        args: ['fast'],
        field: 'server',
      }),
  })
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  await within(s).findByText(en('api-no-server-profile-named', 'fast'))
  expect(switchSelect(s).value, 'the choice is kept').toBe('fast')
  expect(off(switchButton(s)), 'the button stays on').toBe(false)
  expect(switchSelect(s).getAttribute('aria-invalid')).toBe('true')
  await waitFor(() =>
    expect(document.activeElement, 'the focus moves to the select').toBe(
      switchSelect(s),
    ),
  )
})

test('90.5 (refusal, other): a refusal that names no field keeps the choice, the button on, and the alert under the controls', async () => {
  const { bff, main } = await loaded({
    instanceProfileServerSet: () => reply(500),
  })
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  const alert = await within(s).findByRole('alert')
  expect(text(alert)).toBe(en('request-failed'))
  expect(switchSelect(s).value, 'the choice is kept').toBe('fast')
  expect(off(switchButton(s)), 'the button stays on').toBe(false)
  expect(
    before(switchButton(s), alert),
    'the alert is under the controls',
  ).toBe(true)
})

// ── 90.20: the words ────────────────────────────────────────────────────

test('90.20: the English of the server switch is "Server profile in use", "Switch server profile" and "Open this server profile", read from en_US.json', () => {
  expect(strings['instance-profile-server-switch-label']).toBe(
    'Server profile in use',
  )
  expect(strings['instance-profile-server-switch']).toBe(
    'Switch server profile',
  )
  expect(strings['instance-profile-server-open']).toBe(
    'Open this server profile',
  )
  expect(
    Object.values(strings as Record<string, string>),
    'no switch label reads Switch to any more',
  ).not.toContain('Switch to')
})

// ── 90.20: the stand-in a 2xx keeps (the 90a lesson) ───────────────────

test("90.20 (stand-in, A, B, then A elsewhere): a stand-in kept after a 2xx is dropped when the profile's server changes to A from elsewhere, so the select shows A again", async () => {
  const { bff, main } = await loaded({
    // A at the open, B after the switch, A again after the add (another client).
    instanceProfile: readsInOrder([
      doc('default'),
      doc('fast'),
      doc('default'),
    ]),
  })
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  await waitFor(() => expect(switchSelect(s).value).toBe('fast'))
  // The page re-reads after a write of its own: the add moves the profile's
  // server back to A, which the page then shows.
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('instance-profile-models-title'),
  })
  const models = h2.closest('section') as HTMLElement
  await within(models).findByText(en('instance-profile-models-intro'))
  press(
    within(models).getByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  const form = await within(models).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  choose(
    within(form).getByRole('combobox', {
      name: en('instance-profile-models-add-label'),
    }) as HTMLSelectElement,
    'gemma-3-12b-it',
  )
  press(
    within(form).getByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
  )
  await waitFor(() => expect(bff.to('POST', MODELS_POST)).toHaveLength(1))
  await waitFor(() => expect(reads(bff)).toBeGreaterThanOrEqual(3))
  await waitFor(() =>
    expect(
      switchSelect(s).value,
      'A from elsewhere: the stand-in B is dropped, the select shows A',
    ).toBe('default'),
  )
  expect(off(switchButton(s)), 'the button is off again').toBe(true)
  expect(openLink(s)?.getAttribute('href')).toBe(serverProfileHref('default'))
})

test('90.20 (stand-in, lag): a re-read that still answers the old server keeps the stand-in the 2xx set; the select keeps showing the profile just written', async () => {
  const { bff, main } = await loaded({
    // The re-read after the switch lags: it still answers A, the server
    // the profile had before the write, so nothing has changed.
    instanceProfile: readsInOrder([doc('default')]),
  })
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  await waitFor(() => expect(reads(bff)).toBeGreaterThanOrEqual(2))
  await quiet(bff)
  expect(
    switchSelect(s).value,
    'the server did not change on the read: the stand-in stays',
  ).toBe('fast')
  expect(off(switchButton(s)), 'the button is off').toBe(true)
  expect(openLink(s)?.getAttribute('href')).toBe(serverProfileHref('fast'))
})

// ── 114: the link follows the shown choice, the status moves into the field ──

test('114 S114.6: while the select shows another server profile the Open link leads to the shown one, and back to the one in use when put back', async () => {
  const { main } = await loaded()
  const s = await selectReady(main)
  choose(switchSelect(s), 'fast')
  expect(openLink(s)?.getAttribute('href')).toBe(serverProfileHref('fast'))
  choose(switchSelect(s), 'default')
  expect(openLink(s)?.getAttribute('href')).toBe(serverProfileHref('default'))
})

test('114 S114.7: the status line sits in the .field after the hint; a refusal puts the alert after it, in the field', async () => {
  const { bff, main } = await loaded({
    instanceProfileServerSet: () => reply(500),
  })
  const s = await selectReady(main)
  const field = switchSelect(s).closest('.field') as HTMLElement
  const status = within(s).getByRole('status')
  expect(status.parentElement, 'the status is a child of the field').toBe(field)
  const hint = within(s).getByText(en('instance-profile-server-switch-hint'))
  expect(before(hint, status), 'the status follows the hint').toBe(true)
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  const alert = await within(s).findByRole('alert')
  expect(alert.parentElement, 'the alert is a child of the field').toBe(field)
  expect(before(status, alert), 'the alert follows the status').toBe(true)
})

test('114 S114.7: a refusal naming the field puts the alert after the hint and the field error, in the field', async () => {
  const { bff, main } = await loaded({
    instanceProfileServerSet: () =>
      reply(422, {
        key: 'no-server-profile-named',
        args: ['fast'],
        field: 'server',
      }),
  })
  const s = await selectReady(main)
  const field = switchSelect(s).closest('.field') as HTMLElement
  choose(switchSelect(s), 'fast')
  press(switchButton(s))
  await waitFor(() => expect(sent(bff)).toHaveLength(1))
  const error = await within(s).findByText(
    en('api-no-server-profile-named', 'fast'),
  )
  const status = within(s).getByRole('status')
  expect(status.parentElement).toBe(field)
  expect(before(error, status), 'the status follows the field error').toBe(true)
})

test('114 S114.7 (guard): when the pool failed and no field is drawn the status stays in the section, in no .field', async () => {
  const { main } = await loaded({
    serverProfiles: reply(503, { key: 'client-unavailable', args: [] }),
  })
  const s = await serverSection(main)
  await within(s).findByText(en('api-client-unavailable'))
  expect(within(s).getByRole('status').closest('.field')).toBeNull()
})
