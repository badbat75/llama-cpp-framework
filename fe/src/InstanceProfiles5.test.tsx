// Brief 26, slice IP6f (fe/briefs/26-instance-profiles.md, sections 6 and 7):
// the instance page's instance profile section (26.13, which replaces 17d's
// Server profile section and takes the 17e Model profiles section away), its
// address section (26.14, the port and the host move to the instance), the
// create form's Instance profile select (26.15), and the server profile pages
// without a port (26.16). The brief's acceptance items 12, 13 and 15.
//
// The English of every new key is the brief's own sentence, read from
// strings/en_US.json by `words` below, so a key the coder has not written
// reads `[key]` and its test is red. The keys 26.13 and 26.15 retire
// (`instance-server-*`, `instance-models-*`, `instance-server-open`,
// `instance-new-server*`, `instance-new-no-free`, `server-profiles-column-port`)
// are pinned gone by the `removed` list of App.test.tsx (the brief's item 14);
// the tests that used them (InstanceModels17e, InstancePage, Instances17c,
// ServerSave, ServerProfiles1 to 3, ServerProfilePage1 to 3) are that slice's
// sweep, so this file does not repeat them: it pins the absence of the 17d and
// 17e sections on the instance page, which no other file can.
//
// Two readings the brief leaves open, written as the slice's report says:
//  - 26.16 names no field for the server profiles' Used by. `usedBy` is the
//    name `GET /api/profiles/model` rows already carry for the same cell (IP5),
//    so the fixtures write it there, on the pool row and on the profile
//    document.
//  - 26.15 keeps `instance-new-profiles-link` with the "free" rule gone, and
//    does not say where it stands. It is pinned as a link of the create form,
//    with no place pinned.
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
  deferred,
  en,
  fakeBff,
  INTERFACES,
  isHidden,
  reply,
  serverProfileDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type InterfaceRow,
  type ServerProfile,
} from './test/bff.ts'
import strings from './strings/en_US.json'

// ── The words ─────────────────────────────────────────────────────────────

/** The English of `key` as the strings file has it, the key in brackets when
 *  the file has it not: the red of a key the slice has to write (IP6d's
 *  `words`, the same reading). The keys of 26.13 to 26.16 are all new, so this
 *  is the only source: the `EN` mirror of the test bff carries no copy. */
function words(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key] ?? `[${key}]`
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

/** The words brief 26 writes for the keys it rewrites (26.15's note and link,
 *  26.16's intro, Used by and delete reason), spelled as the brief spells
 *  them. These are not read from the strings file: read there, a text the
 *  coder has not changed yet reads its old words and the test passes, which
 *  pins nothing. Every one is the sentence the coder must land on, and matches
 *  the copy in `EN` of fe/test/bff.ts that `1a strings` pins. */
const REWRITTEN: Record<string, string> = {
  'instance-new-note':
    "The new instance gets the first free port of the node's engine range, which its page can change. It does not start at boot until you set it there.",
  'instance-new-profiles-link': 'Instance profiles',
  'server-profiles-intro':
    'Each server profile holds the llama-server settings an instance profile runs with: its devices, its tags and the rest. Several instance profiles may use the same one.',
  'server-profiles-unused': 'No instance profile',
  'server-profiles-delete-in-use':
    'An instance profile uses it: give that instance profile another server profile to delete this one.',
}

function rewritten(key: string): string {
  const text = REWRITTEN[key]
  expect(text, `${key}: the brief's words are written here`).not.toBeUndefined()
  return text!
}

// ── Fixtures ──────────────────────────────────────────────────────────────

/** The instance the page opens: the record of 26.13 and 26.14, with an
 *  instance profile, a Bind choice (66c: Only localhost) and a port. */
const ITEM: Instance = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8100,
  serverProfile: 'default',
  instanceProfile: 'default',
  hostname: null,
  bind: 'localhost',
  dynamicPort: false,
  urls: ['http://127.0.0.1:8100/'],
  removable: true,
}

/** The loopback interface and eno1 holding only a private address: no public
 *  address in any choice, so Save asks nothing (66c BI.8). */
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]
const LIST: Instance[] = [ITEM]

/** The instance profile pool: the one the instance runs, and two others. */
const POOL: InstanceProfile[] = [
  {
    id: 'default',
    name: 'Default profile',
    server: 'default',
    models: ['Qwen3-27B'],
    usedBy: ['default'],
  },
  {
    id: 'coder',
    name: 'Coder profile',
    server: 'fast',
    models: [],
    usedBy: [],
  },
  { id: 'lab', name: 'Lab profile', server: 'default', models: [], usedBy: [] },
]

/** One row of GET /api/profiles/server, with the instance profiles that name
 *  it (26.16) beside the `instance` of today. */
function serverRow(
  id: string,
  usedBy: string[],
  port = 8580,
  tags: string[] = [],
): ServerProfile {
  return {
    id,
    engine: 'llama.cpp',
    port,
    tags,
    usedBy,
    instance: usedBy[0] ?? null,
  }
}

/** The pool of 26.16: one named by two instance profiles, one by none. */
const SERVERS: ServerProfile[] = [
  serverRow('default', ['coder', 'lab']),
  serverRow('fast', [], 9931),
]

/** The server profile document of 26.16: the fake's own document, with the
 *  instance profiles that name this one beside today's `instance`. */
function profileDocument(usedBy: string[]): Record<string, unknown> {
  return serverProfileDoc({}, { usedBy, instance: usedBy[0] ?? null })
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt('#/instances/default')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ───────────────────────────────────────────────────────────────

async function flushTasks(n = 3) {
  await Promise.all(
    Array.from({ length: n }, () => new Promise((r) => setTimeout(r, 0))),
  )
}

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

function choose(select: HTMLElement, value: string) {
  fireEvent.change(select, { target: { value } })
}

function inactive(el: HTMLElement): boolean {
  return el.getAttribute('aria-disabled') === 'true'
}

/** The texts of a control's `aria-describedby` runs. */
function described(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
}

/** The `role="alert"` of `root` holding `wanted`. */
function alertOf(root: HTMLElement, wanted: string): HTMLElement {
  const el = within(root).getByText(wanted)
  const alert = el.closest('[role="alert"]')
  expect(alert, `${wanted}: in a role="alert"`).not.toBeNull()
  return alert as HTMLElement
}

/** The status line of `root` that is not the restart offer's (26.12). */
function sectionStatus(root: HTMLElement): HTMLElement {
  const all = within(root)
    .queryAllByRole('status')
    .filter((el) => el.closest('.restart-offer') === null)
  expect(
    all,
    'the section has its one status line beside the offer',
  ).toHaveLength(1)
  return all[0]!
}

/** The offer's buttons, named by `restart-offer-button` filled (26.12). */
function offerButtons(root: HTMLElement): HTMLButtonElement[] {
  return within(root).queryAllByRole('button', {
    name: /^Restart /,
  }) as HTMLButtonElement[]
}

/** The section of the page named by the `h2` the brief gives it. */
async function section(main: HTMLElement, key: string): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: words(key),
  })
  const s = h2.closest('section') ?? h2.parentElement
  expect(s, `the ${key} section holds its heading`).not.toBeNull()
  return s as HTMLElement
}

/** What `el` says about itself at the moment the focus lands on it. */
function watchFocus(el: HTMLElement, wanted: string) {
  const at = { focused: false, described: [] as string[], shown: false }
  el.addEventListener('focus', () => {
    at.focused = true
    at.described = described(el)
    at.shown = (el.closest('section')?.textContent ?? '').includes(wanted)
  })
  return at
}

// ── The instance page ─────────────────────────────────────────────────────

/** The app at the instance page. */
function openInstance(options: BffOptions = {}) {
  const bff = fakeBff({
    instances: LIST,
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    interfaces: () => reply(200, PRIVATE_ONLY),
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** The instance page with its head read. The page polls its state, so no
 *  `quiet` here: counts settle on the read that lands (fe/test/bff.ts). */
async function instanceLoaded(options: BffOptions = {}) {
  const r = openInstance(options)
  await within(r.main).findByRole('heading', { level: 1, name: /^/ })
  await flushTasks(6)
  return r
}

const PROFILE_PUT = '/api/instances/default/profile'
const ADDRESS_PUT = '/api/instances/default/address'
const MODELS_READ = '/api/instances/default/profiles/model'

function sentPut(bff: ReturnType<typeof fakeBff>, path: string): unknown[] {
  return bff.calls
    .filter((c) => c.method === 'PUT' && c.path === path)
    .map((c) => c.body)
}

/** The instance profile section of 26.13, with its link. */
async function profileSection(main: HTMLElement): Promise<HTMLElement> {
  const s = await section(main, 'instance-profile-title')
  // The selected option of the select: findByText would also match an option
  // that is not the one the instance runs.
  await waitFor(() => {
    const sel = within(s).getByRole('combobox', {
      name: words('instance-profile-switch-label'),
    }) as HTMLSelectElement
    expect(sel.selectedOptions[0]?.textContent).toBe('Default profile')
  })
  return s
}

function profileSelect(s: HTMLElement): HTMLSelectElement {
  return within(s).getByRole('combobox', {
    name: words('instance-profile-switch-label'),
  }) as HTMLSelectElement
}

function profileButton(s: HTMLElement): HTMLButtonElement {
  return within(s).getByRole('button', {
    name: words('instance-profile-switch'),
  }) as HTMLButtonElement
}

/** The address section of 26.14. */
async function addressSection(main: HTMLElement): Promise<HTMLElement> {
  return section(main, 'instance-address-title')
}

/** The Bind choice's radio of `key` (`bind-all`, `bind-some`), once the
 *  section has read the interfaces. */
async function modeRadio(s: HTMLElement, key: string): Promise<HTMLElement> {
  return within(s).findByRole('radio', { name: words(key) })
}

/** The Port field (66c BI.1): a group named Port holding the Dynamic box and
 *  the one text input. */
function portGroup(s: HTMLElement): HTMLElement {
  return within(s).getByRole('group', {
    name: words('instance-address-port'),
  })
}

function portField(s: HTMLElement): HTMLInputElement {
  return within(portGroup(s)).getByRole('textbox') as HTMLInputElement
}

function saveButton(s: HTMLElement): HTMLButtonElement {
  return within(s).getByRole('button', {
    name: words('instance-address-save'),
  }) as HTMLButtonElement
}

/** Chooses All interfaces and types a port, presses Save, and waits for the
 *  one write. */
async function saveAddress(
  s: HTMLElement,
  bff: ReturnType<typeof fakeBff>,
  port: string,
) {
  fireEvent.click(await modeRadio(s, 'bind-all'))
  type(portField(s), port)
  press(saveButton(s))
  await waitFor(() => expect(sentPut(bff, ADDRESS_PUT)).toHaveLength(1))
}

// ── 26.13: the instance profile section ───────────────────────────────────

test('26.13: the page has a section named instance-profile-title that names the instance profile it runs in its select, with an open link to that profile (90.1), and no section named instance-server-title and none named instance-models-title', async () => {
  const { main } = await instanceLoaded()
  const s = await profileSection(main)
  const h2 = within(s).getByRole('heading', {
    level: 2,
    name: words('instance-profile-title'),
  })
  const sel = profileSelect(s)
  const link = within(s).getByRole('link', {
    name: words('instance-profile-open'),
  })
  expect(before(h2, sel), 'the select is under the heading').toBe(true)
  expect(
    sel.selectedOptions[0]?.textContent,
    'the select shows the instance profile it runs',
  ).toBe('Default profile')
  expect(
    link.getAttribute('href'),
    'the open link leads to that instance profile',
  ).toBe('#/profiles/instance/default')
  // The 17d and 17e sections go (26.13 "What goes"): the page has no Server
  // profile section and no Model profiles section any more. The two headings
  // are named by their words, because 26.13 retires `instance-server-title`
  // and `instance-models-title` and the coder takes them out of the strings
  // file (the brief's item 14).
  for (const heading of ['Server profile', 'Model profiles']) {
    expect(
      within(main).queryAllByRole('heading', { level: 2, name: heading }),
      `${heading}: the section of 17d/17e is gone`,
    ).toHaveLength(0)
  }
})

test('26.13: the Profile in use select is named instance-profile-switch-label, lists every named instance profile of the pool with the one it runs selected (90.1), is described by instance-profile-switch-hint, keeps its button switched off until a choice, and for it the page reads the pool, writes nothing, and reads the model profiles of 17e never', async () => {
  const { bff, main } = await instanceLoaded()
  const s = await profileSection(main)
  const select = profileSelect(s)
  const button = profileButton(s)
  const link = within(s).getByRole('link', {
    name: words('instance-profile-open'),
  })
  expect(before(select, button), 'the button follows the select').toBe(true)
  expect(before(button, link), 'the open link follows the button').toBe(true)
  // 90.1: every named profile of the pool, the one it runs included, in the
  // pool's order; the one it runs is the selected option.
  expect(
    [...select.options].map((o) => o.value),
    'every named profile of the pool, the one it runs included, in the pool order',
  ).toEqual(['default', 'coder', 'lab'])
  expect(
    select.selectedOptions[0]?.value,
    'the one the instance runs is selected',
  ).toBe('default')
  // 28 V2b.3: each option is its profile's name, valued by its id (26.6).
  expect(
    [...select.options].map((o) => text(o)),
    'each option is its name, as 26.6 R8 rules for the select this copies',
  ).toEqual(['Default profile', 'Coder profile', 'Lab profile'])
  expect(
    [...select.options].map((o) => text(o)).join(' '),
    'no option names a port',
  ).not.toContain('port')
  expect(described(select), 'the brief hint describes the select').toContain(
    words('instance-profile-switch-hint'),
  )
  expect(inactive(button), 'the button waits for a choice').toBe(true)
  expect(
    bff.to('GET', '/api/profiles/instance').length,
    'the pool read gives the field its options',
  ).toBeGreaterThan(0)
  expect(
    bff.to('GET', MODELS_READ).length,
    '17e is gone: the page reads the instance model profiles not at all',
  ).toBe(0)
  expect(sentPut(bff, PROFILE_PUT), 'the page writes nothing at rest').toEqual(
    [],
  )
})

// 90f: was "the field shows only when another instance profile exists": the
// field shows with a pool of the one it runs (90.22), with its one option and the button off.
test('26.13: the field shows with a pool of the one it runs: the select holds that profile, the button is off and the Open link is drawn', async () => {
  const { main } = await instanceLoaded({
    instanceProfiles: [POOL[0]!],
  })
  const s = await section(main, 'instance-profile-title')
  const sel = (await within(s).findByRole('combobox', {
    name: words('instance-profile-switch-label'),
  })) as HTMLSelectElement
  await waitFor(() =>
    expect(
      sel.selectedOptions[0]?.textContent,
      'the one in use is selected',
    ).toBe('Default profile'),
  )
  expect(sel.options, 'one option').toHaveLength(1)
  expect(
    within(s)
      .getByRole('button', { name: words('instance-profile-switch') })
      .getAttribute('aria-disabled'),
    'the button is off',
  ).toBe('true')
  expect(
    within(s).getByRole('link', { name: words('instance-profile-open') }),
    'the Open link is drawn',
  ).toBeTruthy()
})

test('26.13: the switch sends PUT .../profile with the chosen id alone, and on the answer of nothing running names the new profile, reads instance-profile-switched in its status and reads the instances list again', async () => {
  const before = { reads: 0 }
  const { bff, main } = await instanceLoaded({
    instanceProfileSwitch: () => {
      bff.setInstances([{ ...ITEM, instanceProfile: 'coder' }])
      return reply(200, { running: [], notConverged: [] })
    },
  })
  const s = await profileSection(main)
  before.reads = bff.to('GET', '/api/instances').length
  const select = profileSelect(s)
  choose(select, 'coder')
  expect(sentPut(bff, PROFILE_PUT), 'the select alone sends nothing').toEqual(
    [],
  )
  press(profileButton(s))
  await waitFor(() => expect(sentPut(bff, PROFILE_PUT)).toHaveLength(1))
  expect(
    sentPut(bff, PROFILE_PUT)[0],
    'the body names the instance profile alone',
  ).toEqual({ instanceProfile: 'coder' })
  // 28 V2b.3: the sentence names the profile by its name.
  const sentence = words('instance-profile-switched', 'Coder profile')
  await waitFor(() =>
    expect(text(sectionStatus(s)), 'the status says the switch is done').toBe(
      sentence,
    ),
  )
  expect(
    profileSelect(s).selectedOptions[0]?.textContent,
    'the select shows the instance profile it now runs',
  ).toBe('Coder profile')
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/instances').length,
      'the list read again after the write',
    ).toBeGreaterThan(before.reads),
  )
})

test('26.13: a switch answered running reads instance-profile-switched-restart with the new profile and shows no restart offer: the head’s Restart is the page’s (26.12, IP6f review R16)', async () => {
  const gate = deferred()
  const { bff, main } = await instanceLoaded({
    instanceProfileSwitch: () => gate.promise,
  })
  const s = await profileSection(main)
  choose(profileSelect(s), 'coder')
  press(profileButton(s))
  await waitFor(() => expect(sentPut(bff, PROFILE_PUT)).toHaveLength(1))
  gate.resolve(reply(200, { running: ['default'], notConverged: [] }))
  const sentence = words('instance-profile-switched-restart', 'Coder profile')
  await waitFor(() =>
    expect(text(sectionStatus(s)), 'the status asks for a restart').toBe(
      sentence,
    ),
  )
  expect(
    offerButtons(main).map((b) => text(b)),
    'no offer repeats the head’s Restart (R16)',
  ).toEqual([])
  expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(0)
})

test('26.13: the refusals go in the section alert by their own words and the section keeps the profile it runs: 409 no-instance-profile-named, 401 with a Sign in that opens the sign-in dialog, 403 session-revoked, and anything else as request-failed', async () => {
  const cases: Array<[() => Response, string]> = [
    [
      () => reply(409, { key: 'no-instance-profile-named', args: ['ghost'] }),
      en('api-no-instance-profile-named', 'ghost'),
    ],
    [
      () => reply(401, { key: 'session-required', args: [] }),
      en('session-ended-retry'),
    ],
    [
      () => reply(403, { key: 'session-not-administrator', args: [] }),
      en('session-revoked'),
    ],
    [() => reply(500), en('request-failed')],
  ]
  for (const [answer, sentence] of cases) {
    const { bff, main } = await instanceLoaded({
      instanceProfileSwitch: answer,
    })
    const s = await profileSection(main)
    choose(profileSelect(s), 'coder')
    press(profileButton(s))
    await waitFor(() => expect(sentPut(bff, PROFILE_PUT)).toHaveLength(1))
    await waitFor(() =>
      expect(text(alertOf(s, sentence)), sentence).toBe(sentence),
    )
    expect(
      within(s)
        .getByRole('link', { name: words('instance-profile-open') })
        .getAttribute('href'),
      `${sentence}: 114 S114.6: the open link follows the shown choice`,
    ).toBe('#/profiles/instance/coder')
    cleanup()
  }
  const signed = await instanceLoaded({
    instanceProfileSwitch: () =>
      reply(401, { key: 'session-required', args: [] }),
  })
  const s = await profileSection(signed.main)
  choose(profileSelect(s), 'coder')
  press(profileButton(s))
  await waitFor(() => expect(sentPut(signed.bff, PROFILE_PUT)).toHaveLength(1))
  press(await within(s).findByRole('button', { name: en('session-sign-in') }))
  await screen.findByRole('dialog', { name: en('signin-title') })
})

// ── 26.14: the address section ────────────────────────────────────────────

test('26.14 (66c BI.1): the section named instance-address-title holds the Bind choice prefilled from the record, a Port group prefilled and taking digits, and after them the Save address button and its status line; the Host field and its hint are gone', async () => {
  const { main } = await instanceLoaded()
  const s = await addressSection(main)
  const only = await modeRadio(s, 'bind-some')
  const group = portGroup(s)
  const port = portField(s)
  const save = saveButton(s)
  expect((only as HTMLInputElement).checked, 'the record choice').toBe(true)
  expect(port.value, 'the port the record gives').toBe('8100')
  expect(port.getAttribute('inputmode'), 'the port takes digits').toBe(
    'numeric',
  )
  expect(before(only, group), 'the choice, then the port').toBe(true)
  expect(before(group, save), 'the button follows the fields').toBe(true)
  const status = sectionStatus(s)
  expect(before(save, status), 'the status follows the button').toBe(true)
  expect(text(status), 'empty at rest').toBe('')
  expect(
    within(s).queryByText('Host', {
      selector: 'label',
    }),
    'no Host label',
  ).toBeNull()
})

test('26.14: a record with no port leaves the port field empty', async () => {
  const { main } = await instanceLoaded({
    instances: [{ ...ITEM, port: 0 }],
  })
  const s = await addressSection(main)
  expect(portField(s).value, 'no port').toBe('')
})

test('26.14 (66c BI.3): a save sends PUT .../address with the choice, the port as a number and dynamicPort false, never a hostname, and on the answer of nothing running reads instance-bind-saved naming the port and the choice, and reads the instances list again', async () => {
  const before = { reads: 0 }
  const { bff, main } = await instanceLoaded({
    instanceAddress: () => {
      bff.setInstances([{ ...ITEM, bind: 'all', port: 9090, urls: [] }])
      return reply(200, { running: [], notConverged: [] })
    },
  })
  const s = await addressSection(main)
  before.reads = bff.to('GET', '/api/instances').length
  await saveAddress(s, bff, '9090')
  expect(sentPut(bff, ADDRESS_PUT)[0], 'the body of 66c BI.3').toEqual({
    bind: 'all',
    port: 9090,
    dynamicPort: false,
  })
  await waitFor(() =>
    expect(text(sectionStatus(s)), 'the status names what it saved').toBe(
      words('instance-bind-saved', '9090', words('bind-words-all')),
    ),
  )
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/instances').length,
      'the list read again after the write',
    ).toBeGreaterThan(before.reads),
  )
})

// 26.14 checks the choice and the port on the page (a mode chosen, a port from
// 1 to 65535), so the page never sends an empty bind: the tests below pin that.

test('26.14 (66c BI.7): a save made while stopped, answered running, reads instance-bind-saved-restart naming the port and the choice, and shows no restart offer (IP6f review R16)', async () => {
  const gate = deferred()
  const { bff, main } = await instanceLoaded({
    instanceAddress: () => gate.promise,
  })
  const s = await addressSection(main)
  fireEvent.click(await modeRadio(s, 'bind-all'))
  type(portField(s), '8581')
  press(saveButton(s))
  await waitFor(() => expect(sentPut(bff, ADDRESS_PUT)).toHaveLength(1))
  bff.setInstances([
    { ...ITEM, state: 'active', bind: 'all', port: 8581, urls: [] },
  ])
  gate.resolve(reply(200, { running: ['default'], notConverged: [] }))
  await waitFor(() =>
    expect(text(sectionStatus(s)), 'the status asks for a restart').toBe(
      words('instance-bind-saved-restart', '8581', words('bind-words-all')),
    ),
  )
  expect(
    offerButtons(main).map((b) => text(b)),
    'no offer repeats the head’s Restart (R16)',
  ).toEqual([])
})

test('26.14: a port that is empty, not a whole number, zero, above 65535, or a number with a fraction says field-error-port on the Port field, marks it, and sends nothing', async () => {
  for (const value of ['', 'abc', '0', '65536', '8.5', '-1']) {
    const { bff, main } = await instanceLoaded()
    const s = await addressSection(main)
    const port = portField(s)
    // An empty port is `field-error-required` (66c 2.2), the rest the port's own.
    const wanted =
      value === '' ? words('field-error-required') : words('field-error-port')
    const at = watchFocus(port, wanted)
    type(port, value)
    press(saveButton(s))
    await flushTasks(4)
    expect(
      sentPut(bff, ADDRESS_PUT),
      `"${value}": the page checks it, nothing sent`,
    ).toEqual([])
    expect(
      port.getAttribute('aria-invalid'),
      `"${value}": the Port is marked`,
    ).toBe('true')
    expect(
      described(port),
      `"${value}": the Port is described by the check's words`,
    ).toContain(wanted)
    expect(text(s), `"${value}": the words are in the section`).toContain(
      wanted,
    )
    expect(at.focused, 'the focus moves to the marked Port').toBe(true)
    cleanup()
  }
})

test('26.14 (66c BI.10): a record with no Bind choice (an earlier address) and Save with no mode says bind-error-choose on the All radio, marks it, and sends nothing', async () => {
  const { bff, main } = await instanceLoaded({
    instances: [{ ...ITEM, bind: '', hostname: '0.0.0.0' }],
  })
  const s = await addressSection(main)
  const all = await modeRadio(s, 'bind-all')
  const at = watchFocus(all, words('bind-error-choose'))
  press(saveButton(s))
  await flushTasks(4)
  expect(sentPut(bff, ADDRESS_PUT), 'nothing sent').toEqual([])
  expect(text(s), 'the words are in the section').toContain(
    words('bind-error-choose'),
  )
  expect(at.focused, 'the focus moves to the All radio').toBe(true)
})

test('26.14: a 409 address-in-use with field port says api-address-in-use naming the instance, in the section alert, marking the Port and described by it, and the focus moves there once the words are rendered', async () => {
  const { bff, main } = await instanceLoaded({
    instanceAddress: () =>
      reply(409, { key: 'address-in-use', args: ['coder'], field: 'port' }),
  })
  const s = await addressSection(main)
  const port = portField(s)
  const sentence = words('api-address-in-use', 'coder')
  const at = watchFocus(port, sentence)
  type(port, '8581')
  press(saveButton(s))
  await waitFor(() => expect(sentPut(bff, ADDRESS_PUT)).toHaveLength(1))
  await flushTasks(6)
  expect(text(alertOf(s, sentence)), sentence).toBe(sentence)
  expect(port.getAttribute('aria-invalid'), 'the Port is marked').toBe('true')
  expect(at.focused, 'the focus moves to the marked Port').toBe(true)
  expect(at.shown, 'the focus moves after the words render').toBe(true)
  expect(
    at.described.some((d) => d.includes(sentence)),
    'the Port is described by the words',
  ).toBe(true)
})

test('26.14: 422 invalid-port marks the Port with field-error-port; 401 offers a Sign in, 403 says session-revoked, and anything else is request-failed in the alert', async () => {
  // A value the page's own check accepts, so the write goes out (26.14).
  const { bff, main } = await instanceLoaded({
    instanceAddress: () =>
      reply(422, { key: 'invalid-port', args: ['0'], field: 'port' }),
  })
  const s0 = await addressSection(main)
  const el = portField(s0)
  type(el, '8101')
  press(saveButton(s0))
  await waitFor(() => expect(sentPut(bff, ADDRESS_PUT)).toHaveLength(1))
  await flushTasks(6)
  const sentence = words('field-error-port')
  expect(text(alertOf(s0, sentence)), sentence).toBe(sentence)
  expect(el.getAttribute('aria-invalid'), 'its own field is marked').toBe(
    'true',
  )
  cleanup()
  const alertCases: Array<[() => Response, string]> = [
    [
      () => reply(401, { key: 'session-required', args: [] }),
      en('session-ended-retry'),
    ],
    [
      () => reply(403, { key: 'session-not-administrator', args: [] }),
      en('session-revoked'),
    ],
    [() => reply(500), en('request-failed')],
  ]
  for (const [answer, sentence] of alertCases) {
    const { bff, main } = await instanceLoaded({ instanceAddress: answer })
    const s = await addressSection(main)
    type(portField(s), '8101')
    press(saveButton(s))
    await waitFor(() => expect(sentPut(bff, ADDRESS_PUT)).toHaveLength(1))
    await flushTasks(6)
    expect(text(alertOf(s, sentence)), sentence).toBe(sentence)
    cleanup()
  }
  const signed = await instanceLoaded({
    instanceAddress: () => reply(401, { key: 'session-required', args: [] }),
  })
  const s = await addressSection(signed.main)
  type(portField(s), '8101')
  press(saveButton(s))
  await waitFor(() => expect(sentPut(signed.bff, ADDRESS_PUT)).toHaveLength(1))
  await flushTasks(6)
  press(within(s).getByRole('button', { name: en('session-sign-in') }))
  await screen.findByRole('dialog', { name: en('signin-title') })
})

// ── 26.15: the new instance form ──────────────────────────────────────────

const RUNNING: Instance = {
  id: 'running',
  engine: 'llama.cpp',
  state: 'active',
  port: 8080,
  serverProfile: 'default',
  instanceProfile: 'default',
  removable: false,
}

/** The Overview, with its instances drawn. */
async function overview(
  options: BffOptions = {},
  list: Instance[] = [RUNNING],
): Promise<{ bff: ReturnType<typeof fakeBff>; main: HTMLElement }> {
  startAt('#/')
  const bff = fakeBff({ instanceProfiles: POOL, ...options, instances: list })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('list')
  return { bff, main }
}

/** The create form, opened from the list's `+`. */
async function openForm(main: HTMLElement): Promise<HTMLElement> {
  const add = within(main).getByRole('button', { name: en('instances-new') })
  press(add)
  return within(main).findByRole('form', { name: en('instances-new-title') })
}

function idBox(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en('profile-name-label'),
  }) as HTMLInputElement
}

function profileSelectIn(form: HTMLElement): HTMLSelectElement {
  return within(form).getByRole('combobox', {
    name: words('instance-new-instance-profile'),
  }) as HTMLSelectElement
}

function buttonIn(form: HTMLElement, key: string): HTMLElement {
  return within(form).getByRole('button', { name: en(key) })
}

test('26.15: the create form names its select instance-new-instance-profile, opens on instance-new-instance-profile-choose, lists every instance profile of the pool by its name, is described by its hint, and the form shows no link to the pool', async () => {
  const { main } = await overview()
  const form = await openForm(main)
  const select = profileSelectIn(form)
  expect(
    [...select.options].map((o) => text(o)),
    'the choice, then every instance profile, the ones an instance runs included',
  ).toEqual([
    words('instance-new-instance-profile-choose'),
    'Default profile',
    'Coder profile',
    'Lab profile',
  ])
  expect(select.selectedIndex, 'it starts on the choice').toBe(0)
  expect(select.options[0]!.value, 'the choice has no value').toBe('')
  expect(described(select), 'the hint describes the select').toContain(
    words('instance-new-instance-profile-hint'),
  )
  // 26.15 ruling 2026-11-29: the link shows only for an empty pool
  // (Instances17c pins that case).
  expect(
    within(form).queryAllByRole('link', {
      name: rewritten('instance-new-profiles-link'),
    }),
    'a non-empty pool shows no link',
  ).toHaveLength(0)
})

test("26.15: the form says the new note: the first free port of the node's engine range, which its page can change", async () => {
  const { main } = await overview()
  const form = await openForm(main)
  expect(
    text(within(form).getByText(rewritten('instance-new-note'))),
    'the note of 26.15',
  ).toBe(rewritten('instance-new-note'))
})

test('26.15 (28 V2c.3: the Name for the id): Create sends POST /api/instances with the engine, the trimmed name as label and the instance profile, and the page it lands on shows the port the 201 answers with, in its name and in its Port field', async () => {
  const { bff, main } = await overview({
    instanceCreate: () => {
      // The list read after the create: the record with no port of its own, so
      // the port the page shows can only be the one the 201 gave (26.15, and
      // IP4d's create answers the address with no second read).
      bff.setInstances([
        RUNNING,
        {
          id: 'lab',
          engine: 'llama.cpp',
          state: 'inactive',
          instanceProfile: 'coder',
          removable: true,
        },
      ])
      return reply(201, { id: 'lab', port: 23620 })
    },
  })
  const posts = () =>
    bff.calls.filter((c) => c.method === 'POST' && c.path === '/api/instances')
  const form = await openForm(main)
  type(idBox(form), '  lab  ')
  choose(profileSelectIn(form), 'coder')
  press(buttonIn(form, 'create-button'))
  await waitFor(() => expect(posts(), 'one create').toHaveLength(1))
  expect(posts()[0]!.body, 'the body of 26.15, with no id').toEqual({
    engine: 'llama.cpp',
    instanceProfile: 'coder',
    label: 'lab',
  })
  await waitFor(() => {
    if (window.location.hash === '#/instances/lab') return
    throw new Error(`the page is at ${window.location.hash}`)
  })
  const page = screen.getByRole('main')
  expect(
    await within(page).findByRole('heading', {
      level: 1,
      name: en('instance-name-auto', 'llama.cpp', '23620'),
    }),
    'the page names the instance by the port the answer gave',
  ).toBeTruthy()
  const s = await addressSection(page)
  expect(portField(s).value, 'the Port field holds that port').toBe('23620')
})

test('26.15: a create refused 422 no-instance-profile-named says its words in the form alert, and sends nothing more', async () => {
  const { bff, main } = await overview({
    instanceCreate: () =>
      reply(422, { key: 'no-instance-profile-named', args: ['ghost'] }),
  })
  const form = await openForm(main)
  type(idBox(form), 'lab')
  // The profile existed when the form was filled and was gone at the write:
  // the select offers only the pool's, the answer names the missing one.
  choose(profileSelectIn(form), 'coder')
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances').length, 'one create').toBe(1),
  )
  await flushTasks(6)
  const sentence = en('api-no-instance-profile-named', 'ghost')
  expect(text(alertOf(form, sentence)), sentence).toBe(sentence)
  expect(bff.to('POST', '/api/instances').length, 'nothing sent again').toBe(1)
})

// ── 26.16: the server profiles ────────────────────────────────────────────

/** The app at the server profiles list. */
async function listLoaded(options: BffOptions = {}) {
  startAt('#/profiles/server')
  const bff = fakeBff({ serverProfiles: SERVERS, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('server-profiles-title') })
  await flushTasks()
  return { bff, main }
}

function table(main: HTMLElement): HTMLElement {
  return within(main).getByRole('table', { name: en('server-profiles-title') })
}

function heads(main: HTMLElement): string[] {
  return within(table(main))
    .getAllByRole('columnheader')
    .map((h) => text(h))
}

function dataRows(main: HTMLElement): HTMLElement[] {
  return within(table(main))
    .getAllByRole('row')
    .filter((row) => within(row).queryAllByRole('columnheader').length === 0)
}

function cellsOf(row: Element): Element[] {
  return [...row.querySelectorAll('td, th')]
}

function rowOf(main: HTMLElement, id: string): HTMLElement {
  const row = dataRows(main).find((r) => text(cellsOf(r)[0]) === id)
  expect(row, `the row of ${id}`).not.toBeUndefined()
  return row!
}

/** The cell of the column whose head says `heading`, in the row of `id`. */
function cellOf(main: HTMLElement, id: string, heading: string): HTMLElement {
  const heads = within(table(main)).getAllByRole('columnheader')
  const n = heads.findIndex((h) => text(h) === heading)
  expect(n, `the ${heading} column`).toBeGreaterThan(-1)
  return cellsOf(rowOf(main, id))[n] as HTMLElement
}

/** The row's trash can, named by `server-profiles-delete-row` with the id. */
function minusOf(main: HTMLElement, id: string): HTMLElement {
  return within(table(main)).getByRole('button', {
    name: en('server-profiles-delete-row', id),
  })
}

test('26.16: the list columns are Server profile, Tags, Used by and Actions, with no Port, and the Used by cell links each instance profile that names the row, reading server-profiles-unused when none does', async () => {
  const { main } = await listLoaded()
  expect(
    heads(main).filter((h) => h !== ''),
    'the columns of 26.16, in order',
  ).toEqual([
    en('server-profiles-column-name'),
    en('server-profiles-column-tags'),
    en('server-profiles-column-used-by'),
    en('profiles-column-actions'),
  ])
  expect(
    heads(main),
    'no Port column: 26.16 retires the head of `server-profiles-column-port`, whose words are "Port"',
  ).not.toContain('Port')
  const used = cellOf(main, 'default', en('server-profiles-column-used-by'))
  expect(
    within(used)
      .getAllByRole('link')
      .map((a) => ({ name: text(a), href: a.getAttribute('href') })),
    'one link per instance profile that names it, in order',
  ).toEqual([
    { name: 'coder', href: '#/profiles/instance/coder' },
    { name: 'lab', href: '#/profiles/instance/lab' },
  ])
  const free = cellOf(main, 'fast', en('server-profiles-column-used-by'))
  expect(text(free), 'a row none names').toBe(
    rewritten('server-profiles-unused'),
  )
  expect(
    within(free).queryAllByRole('link'),
    'and no instance link (26.16: the instance links go)',
  ).toHaveLength(0)
})

test('26.16: the list intro is the sentence of 26.16, saying nothing about a port or addresses', async () => {
  const { main } = await listLoaded()
  const intro = within(main).getByText(rewritten('server-profiles-intro'))
  expect(text(intro), 'the intro of 26.16').toBe(
    rewritten('server-profiles-intro'),
  )
})

test('26.16: the trash can of a row an instance profile names is switched off and names server-profiles-delete-in-use as its hidden reason, and a row no instance profile names is active and names nothing', async () => {
  const { main } = await listLoaded()
  const used = minusOf(main, 'default')
  expect(inactive(used), 'an instance profile names it: switched off').toBe(
    true,
  )
  const reason = document.getElementById(used.getAttribute('aria-describedby')!)
  expect(reason, 'the reason is its description').not.toBeNull()
  expect(text(reason), 'the words of 26.16').toBe(
    rewritten('server-profiles-delete-in-use'),
  )
  expect(isHidden(reason), 'visually hidden').toBe(true)
  const free = minusOf(main, 'fast')
  expect(inactive(free), 'no instance profile names it: active').toBe(false)
  expect(free.getAttribute('aria-describedby'), 'and no reason').toBeNull()
})

/** The server profile page of `id`, with the profile document answered. */
async function pageLoaded(
  id: string,
  usedBy: string[],
  options: BffOptions = {},
) {
  startAt(`#/profiles/server/${id}`)
  const bff = fakeBff({
    serverProfiles: SERVERS,
    serverProfile: () => reply(200, profileDocument(usedBy)),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: id })
  // The Server section drawn: its h2 comes with the read document, so from
  // here the page stands as the slice will find it (ServerProfilePage1's
  // `loaded` waits the same way).
  await within(main).findByRole('heading', {
    level: 2,
    name: en('server-title'),
  })
  await flushTasks(6)
  return { bff, main }
}

/** The Used by row of the page's head: its `<dt>` and the `<dd>` after it. */
function usedByRow(main: HTMLElement): HTMLElement {
  const dt = within(main).getByText(en('server-profiles-column-used-by'), {
    selector: 'dt',
  })
  const dd = dt.nextElementSibling
  expect(dd, 'the row has its value').not.toBeNull()
  expect(dd!.tagName, 'a dd').toBe('DD')
  return dd as HTMLElement
}

test('26.16: the profile page links each instance profile that names it in its Used by row, and reads server-profiles-unused when none does', async () => {
  const { main } = await pageLoaded('default', ['coder', 'lab'])
  const dd = usedByRow(main)
  expect(
    within(dd)
      .getAllByRole('link')
      .map((a) => ({ name: text(a), href: a.getAttribute('href') })),
    'one link per instance profile, in order',
  ).toEqual([
    { name: 'coder', href: '#/profiles/instance/coder' },
    { name: 'lab', href: '#/profiles/instance/lab' },
  ])
  cleanup()
  const free = await pageLoaded('fast', [])
  expect(text(usedByRow(free.main)), 'none names it').toBe(
    rewritten('server-profiles-unused'),
  )
})

test('26.16: the profile page has no Port field and no Bind to field, the address being the instance of 26.14', async () => {
  const { main } = await pageLoaded('default', ['coder'])
  // The two fields of the server form 26.16 takes off this page, named by
  // their words: the page has no textbox named "Port" (`server-port`) and no
  // group named "Bind to" (`server-bind-to`, the field of the file's
  // `Hostname`: ServerProfilePage1's `box` reads that group today). Named by
  // words, so the test stands after the coder drops keys no code uses (the
  // brief's item 14).
  expect(
    within(main).queryByRole('textbox', { name: 'Port' }),
    'Port: the field is gone from the page',
  ).toBeNull()
  expect(
    within(main).queryByRole('group', { name: 'Bind to' }),
    'Bind to: the field is gone from the page',
  ).toBeNull()
})
