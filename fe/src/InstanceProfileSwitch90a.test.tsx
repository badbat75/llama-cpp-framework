// Brief 90, slice 90a (fe/briefs/90-instance-page-and-configurations.md, the
// instance page's Instance profile section): one select, labelled "Profile in
// use", lists every named profile of the pool with the one the instance runs
// selected, and a "Switch profile" button writes the choice. The link to the
// profile's page moves under the field as "Open this instance profile". The
// tests name their criterion (90.n); the brief's cases (a) to (e) of 90.2 are
// pinned one by one. The layout, the 320 px and the 40 px boxes of 90.7 are the
// UX check's (90.8, InstanceProfileSwitch90aUx.test.ts); jsdom draws no boxes.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type Instance,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'
import { instanceProfileHref } from './route.ts'
import strings from './strings/en_US.json'

// ── Fixtures ──────────────────────────────────────────────────────────────

/** The instance the page opens: it runs the default instance profile. */
const ITEM: Instance = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8100,
  serverProfile: 'default',
  instanceProfile: 'default',
  hostname: '127.0.0.1',
  removable: true,
}

/** Three named profiles, in this order: the one the instance runs is the first. */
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
    server: 'default',
    models: [],
    usedBy: [],
  },
  {
    id: 'lab',
    name: 'Lab profile',
    server: 'default',
    models: [],
    usedBy: [],
  },
]

const SERVERS: ServerProfile[] = [
  { id: 'default', engine: 'llama.cpp', port: 8580, tags: [], instance: null },
]

const PROFILE_PUT = '/api/instances/default/profile'
const NO_NAMES = { server: {}, instance: {}, model: {} }

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt('#/instances/default')
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ───────────────────────────────────────────────────────────────

/** The instance page, opened with `options` over the fixtures above. */
function openPage(options: Parameters<typeof fakeBff>[0] = {}) {
  const bff = fakeBff({
    instances: [ITEM],
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** The section of 26.13, found by its heading, once the page has its head. */
async function sectionOf(main: HTMLElement): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-title'),
  })
  const s = h2.closest('section')
  expect(s, 'the section holds its heading').not.toBeNull()
  return s as HTMLElement
}

/** The section once its select is drawn (the pool answered). */
async function switchReady(main: HTMLElement): Promise<HTMLElement> {
  const s = await sectionOf(main)
  await within(s).findByRole('combobox', {
    name: en('instance-profile-switch-label'),
  })
  return s
}

function select(s: HTMLElement): HTMLSelectElement {
  return within(s).getByRole('combobox', {
    name: en('instance-profile-switch-label'),
  }) as HTMLSelectElement
}

function button(s: HTMLElement): HTMLButtonElement {
  return within(s).getByRole('button', {
    name: en('instance-profile-switch'),
  }) as HTMLButtonElement
}

function openLink(s: HTMLElement): HTMLAnchorElement | null {
  return within(s).queryByRole('link', {
    name: en('instance-profile-open'),
  }) as HTMLAnchorElement | null
}

/** The text of the option the select shows. */
function shownText(sel: HTMLSelectElement): string {
  return sel.selectedOptions[0]?.textContent ?? ''
}

function optionTexts(sel: HTMLSelectElement): string[] {
  return [...sel.options].map((o) => o.textContent ?? '')
}

function optionValues(sel: HTMLSelectElement): string[] {
  return [...sel.options].map((o) => o.value)
}

/** The button is off: aria-disabled, never the native disabled. */
function isOff(b: HTMLElement): boolean {
  return b.getAttribute('aria-disabled') === 'true'
}

function sentPuts(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.calls
    .filter((c) => c.method === 'PUT' && c.path === PROFILE_PUT)
    .map((c) => c.body)
}

function choose(sel: HTMLElement, value: string) {
  fireEvent.change(sel, { target: { value } })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The elements of `root` a Tab press reaches, in document order (no
 *  disabled control, no tabindex -1). aria-disabled stays in the sequence. */
function tabbable(root: HTMLElement): HTMLElement[] {
  return [
    ...root.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      el.tabIndex >= 0 && !(el as HTMLButtonElement).disabled && el.isConnected,
  )
}

/** The section's `role="alert"` holding `wanted`. */
function alertOf(s: HTMLElement, wanted: string): HTMLElement {
  const el = within(s).getByText(wanted)
  const alert = el.closest('[role="alert"]')
  expect(alert, `${wanted}: in a role="alert"`).not.toBeNull()
  return alert as HTMLElement
}

// ── 90.1: the structure ───────────────────────────────────────────────────

test('90.1: the section has one select, labelled Profile in use, that lists every named profile of the pool in the pool order, with the profile the instance runs selected', async () => {
  const { main } = openPage()
  const sel = select(await switchReady(main))
  expect(
    optionValues(sel),
    'every named profile, the current one included, in the pool order',
  ).toEqual(['default', 'coder', 'lab'])
  expect(optionTexts(sel), 'each option is the profile name').toEqual([
    'Default profile',
    'Coder profile',
    'Lab profile',
  ])
  expect(shownText(sel), 'the one the instance runs is selected').toBe(
    'Default profile',
  )
})

test('90.1: no option shows an id, and no link to the profile by its name stands in the section', async () => {
  const { main } = openPage()
  const s = await switchReady(main)
  const sel = select(s)
  for (const o of sel.options) {
    expect(o.textContent, `${o.value}: the option is not its id`).not.toBe(
      o.value,
    )
  }
  expect(
    within(s).queryByRole('link', { name: 'Default profile' }),
    'the name line of 17d/26.13 is gone: the select shows the name',
  ).toBeNull()
})

test('90.1: the order is the label, the select, the button, the hint the select describes, then the open link', async () => {
  const { main } = openPage()
  const s = await switchReady(main)
  const sel = select(s)
  const btn = button(s)
  const link = openLink(s)
  expect(link, 'the open link is drawn').not.toBeNull()
  const label = within(s).getByText(en('instance-profile-switch-label'))
  expect(before(label, sel), 'the label is before the select').toBe(true)
  expect(before(sel, btn), 'the select is before the button').toBe(true)
  expect(
    before(btn, link as HTMLElement),
    'the open link is after the button',
  ).toBe(true)
  expect(
    sel.getAttribute('aria-describedby'),
    'the select is described by the hint',
  ).not.toBeNull()
  const hintId = sel.getAttribute('aria-describedby') ?? ''
  expect(
    s.querySelector(`[id="${hintId}"]`)?.textContent ?? '',
    'the hint is the brief hint',
  ).toContain(en('instance-profile-switch-hint'))
})

test('90.1: the open link reads Open this instance profile and leads to the profile page', async () => {
  const { main } = openPage()
  const s = await switchReady(main)
  const link = openLink(s)
  expect(link?.textContent).toBe(en('instance-profile-open'))
  expect(link?.getAttribute('href')).toBe('#/profiles/instance/default')
})

// ── 90.2: the five cases ──────────────────────────────────────────────────

test('90.2 (a): the current profile is named and in the pool, so there is no choose option, its option is selected and the open link is drawn', async () => {
  const { main } = openPage()
  const s = await switchReady(main)
  const sel = select(s)
  expect(
    optionValues(sel).includes(''),
    'no choose option when the instance runs a named profile of the pool',
  ).toBe(false)
  expect(sel.value).toBe('default')
  expect(openLink(s)).not.toBeNull()
})

test.each([
  ['the instance names no profile', null],
  ['the instance names one the pool lacks', 'ghost'],
])(
  '90.2 (b): %s, so the choose option is selected, the button is off and no open link is drawn',
  async (_case, profile) => {
    const { main } = openPage({
      instances: [{ ...ITEM, instanceProfile: profile }],
    })
    const s = await switchReady(main)
    const sel = select(s)
    expect(sel.value, 'the choose option is selected').toBe('')
    expect(shownText(sel)).toBe(en('instance-profile-switch-choose'))
    expect(isOff(button(s)), 'the button is off').toBe(true)
    expect(openLink(s), 'no open link: there is no profile to open').toBeNull()
  },
)

test('90.2 (c): a current profile whose name is unread is its option, reading Name not read and selected, with names-failed and Read again after the field', async () => {
  const { main } = openPage({
    profileNames: NO_NAMES,
    instanceProfiles: [{ ...POOL[0]!, name: null }, POOL[1]!, POOL[2]!],
  })
  const s = await switchReady(main)
  const sel = select(s)
  expect(sel.value, 'the current profile is selected').toBe('default')
  expect(shownText(sel)).toBe(en('name-unread'))
  expect(
    within(s).getByText(en('names-failed')),
    'the names-failed line stays',
  ).toBeTruthy()
  expect(
    within(s).getByRole('button', { name: en('read-again') }),
    'Read again stays',
  ).toBeTruthy()
  expect(
    before(select(s), within(s).getByText(en('names-failed'))),
    'names-failed is after the field',
  ).toBe(true)
})

test('90.2 (d): a pool that failed to read draws no select, no button and no open link', async () => {
  const { main } = openPage({ instanceProfiles: reply(500, {}) })
  const s = await sectionOf(main)
  await flushTasks(6)
  expect(within(s).queryByRole('combobox')).toBeNull()
  expect(
    within(s).queryByRole('button', { name: en('instance-profile-switch') }),
  ).toBeNull()
  expect(openLink(s)).toBeNull()
})

test('90.2 (d): with no other profile named, the field is not drawn: the current profile reads as the name link, and no open link is drawn', async () => {
  const { main } = openPage({
    instanceProfiles: [POOL[0]!, { ...POOL[1]!, name: null }],
  })
  const s = await sectionOf(main)
  const nameLink = await within(s).findByRole('link', {
    name: 'Default profile',
  })
  expect(nameLink.getAttribute('href')).toBe('#/profiles/instance/default')
  expect(within(s).queryByRole('combobox')).toBeNull()
  expect(
    within(s).queryByRole('button', { name: en('instance-profile-switch') }),
  ).toBeNull()
  expect(openLink(s), 'the name link is the same destination').toBeNull()
})

test('90.2 (e): while the pool is still read nothing is drawn under the heading', async () => {
  const gate = deferred()
  const { main } = openPage({ instanceProfiles: () => gate.promise })
  const s = await sectionOf(main)
  expect(within(s).queryByRole('combobox')).toBeNull()
  expect(
    within(s).queryByRole('button', { name: en('instance-profile-switch') }),
  ).toBeNull()
  expect(within(s).queryByRole('link')).toBeNull()
  gate.resolve(reply(200, { rows: POOL }))
  await within(s).findByRole('combobox', {
    name: en('instance-profile-switch-label'),
  })
})

// ── 90.3: the enable rule ─────────────────────────────────────────────────

test('90.3: the button is aria-disabled while the select shows the profile the instance runs, and is never native disabled', async () => {
  const { main } = openPage()
  const s = await switchReady(main)
  expect(isOff(button(s)), 'off at rest').toBe(true)
  expect(button(s).disabled, 'not native disabled').toBe(false)
})

test('90.3: choosing another profile turns the button on, and the choice alone sends nothing', async () => {
  const { bff, main } = openPage()
  const s = await switchReady(main)
  choose(select(s), 'coder')
  expect(isOff(button(s)), 'on once a different profile is chosen').toBe(false)
  expect(sentPuts(bff), 'the choice alone sends nothing').toEqual([])
})

test('90.3: choosing the profile the instance runs again switches the button off, and pressing it sends nothing', async () => {
  const { bff, main } = openPage()
  const s = await switchReady(main)
  choose(select(s), 'coder')
  choose(select(s), 'default')
  expect(isOff(button(s)), 'off again when the choice is put back').toBe(true)
  press(button(s))
  await flushTasks()
  expect(sentPuts(bff), 'a press on the off button sends nothing').toEqual([])
})

test('90.3: while a write is in flight the select and the button are aria-disabled, and a second press sends nothing more', async () => {
  const gate = deferred()
  const { bff, main } = openPage({ instanceProfileSwitch: () => gate.promise })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  press(button(s))
  await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
  expect(select(s).getAttribute('aria-disabled'), 'the select is busy').toBe(
    'true',
  )
  expect(isOff(button(s)), 'the button is off while sending').toBe(true)
  press(button(s))
  await flushTasks()
  expect(sentPuts(bff), 'the second press sends nothing').toHaveLength(1)
  gate.resolve(reply(200, { running: [], notConverged: [] }))
  await waitFor(() =>
    expect(select(s).getAttribute('aria-disabled')).toBeNull(),
  )
})

// ── 90.4: the request is unchanged; the refusals are unchanged ────────────

test('90.4: the switch sends one PUT whose body is {instanceProfile} alone', async () => {
  const { bff, main } = openPage({
    instanceProfileSwitch: () => reply(200, { running: [], notConverged: [] }),
  })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  press(button(s))
  await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
  expect(sentPuts(bff)[0]).toEqual({ instanceProfile: 'coder' })
})

test.each([
  [
    'no-instance-profile-named',
    409,
    { key: 'no-instance-profile-named', args: ['ghost'] },
    en('api-no-instance-profile-named', 'ghost'),
  ],
  [
    'address-in-use',
    409,
    { key: 'address-in-use', args: ['gpu-a'] },
    en('api-address-in-use', 'gpu-a'),
  ],
  [
    'bff-port-in-use',
    409,
    { key: 'bff-port-in-use', args: [] },
    en('api-bff-port-in-use'),
  ],
  [
    'gateway-port-in-use',
    409,
    { key: 'gateway-port-in-use', args: [] },
    en('api-gateway-port-in-use'),
  ],
  [
    'client-no-instance',
    409,
    { key: 'client-no-instance', args: [] },
    en('instance-gone'),
  ],
  [
    'client-not-authorized',
    409,
    { key: 'client-not-authorized', args: [] },
    en('api-client-not-authorized'),
  ],
  [
    'client-unavailable',
    503,
    { key: 'client-unavailable', args: [] },
    en('api-client-unavailable'),
  ],
  [
    'client-service-failed',
    500,
    { key: 'client-service-failed', args: [] },
    en('api-client-service-failed'),
  ],
  [
    'client-timeout',
    504,
    { key: 'client-timeout', args: [] },
    en('write-timeout'),
  ],
  [
    'an unknown 422 key',
    422,
    { key: 'mystery-key', args: [] },
    en('api-other', 'mystery-key'),
  ],
  ['a failure with no key', 500, {}, en('request-failed')],
])(
  '90.4: a refusal %s is said in the section alert by its own text',
  async (_name, status, body, expected) => {
    const { bff, main } = openPage({
      instanceProfileSwitch: () => reply(status, body),
    })
    const s = await switchReady(main)
    choose(select(s), 'coder')
    press(button(s))
    await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
    expect(alertOf(s, expected).textContent).toBe(expected)
  },
)

test('90.4: a 401 says session-ended-retry in the alert and draws Sign in', async () => {
  const { bff, main } = openPage({
    instanceProfileSwitch: () =>
      reply(401, { key: 'session-required', args: [] }),
  })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  press(button(s))
  await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
  expect(alertOf(s, en('session-ended-retry')).textContent).toBe(
    en('session-ended-retry'),
  )
  expect(
    within(s).getByRole('button', { name: en('session-sign-in') }),
  ).toBeTruthy()
})

test('90.4: a 403 session-revoked says session-revoked in the alert and draws no Sign in', async () => {
  const { bff, main } = openPage({
    instanceProfileSwitch: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  press(button(s))
  await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
  expect(alertOf(s, en('session-revoked')).textContent).toBe(
    en('session-revoked'),
  )
  expect(
    within(s).queryByRole('button', { name: en('session-sign-in') }),
  ).toBeNull()
})

// ── 90.5: after the answer ────────────────────────────────────────────────

test('90.5: after a 2xx the select shows the profile just written, the button is off, and the focus stays on the button', async () => {
  const { bff, main } = openPage({
    instanceProfileSwitch: () => {
      bff.setInstances([{ ...ITEM, instanceProfile: 'coder' }])
      return reply(200, { running: [], notConverged: [] })
    },
  })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  const btn = button(s)
  press(btn)
  await waitFor(() =>
    expect(
      within(s).getByText(en('instance-profile-switched', 'Coder profile')),
    ).toBeTruthy(),
  )
  await flushTasks()
  expect(select(s).value, 'the select shows the profile written').toBe('coder')
  expect(shownText(select(s))).toBe('Coder profile')
  expect(isOff(button(s)), 'the button is off').toBe(true)
  expect(document.activeElement, 'the focus stays on the button').toBe(btn)
})

test('90.5: after a refusal the select keeps the choice, the button stays on, and the alert sits after the controls', async () => {
  const { bff, main } = openPage({
    instanceProfileSwitch: () =>
      reply(409, { key: 'bff-port-in-use', args: [] }),
  })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  press(button(s))
  await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
  const alert = alertOf(s, en('api-bff-port-in-use'))
  expect(select(s).value, 'the choice is not undone').toBe('coder')
  expect(isOff(button(s)), 'the button stays on').toBe(false)
  expect(before(button(s), alert), 'the alert is after the button').toBe(true)
})

test('90.5: after a switch and a re-read, a change back to the profile the switch replaced shows that profile, not the one written (90a review)', async () => {
  // The page's idle poll (5 s) is the re-read that finds the change: it is
  // the only read of the list that comes without a write of this page.
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = openPage({
    instanceProfileSwitch: () => {
      bff.setInstances([{ ...ITEM, instanceProfile: 'coder' }])
      return reply(200, { running: [], notConverged: [] })
    },
  })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  press(button(s))
  await waitFor(() =>
    expect(
      within(s).getByText(en('instance-profile-switched', 'Coder profile')),
    ).toBeTruthy(),
  )
  await flushTasks()
  expect(select(s).value, 'the switch shows the profile written').toBe('coder')
  // The instance changes elsewhere back to the profile the switch replaced,
  // and the page reads the list again.
  const listReads = () =>
    bff.calls.filter((c) => c.method === 'GET' && c.path === '/api/instances')
      .length
  const before = listReads()
  bff.setInstances([{ ...ITEM, instanceProfile: 'default' }])
  await vi.advanceTimersByTimeAsync(5000)
  await waitFor(() =>
    expect(listReads(), 'the page read the list again').toBeGreaterThan(before),
  )
  await flushTasks()
  expect(select(s).value, 'the select').toBe('default')
  expect(shownText(select(s)), 'the option shown').toBe('Default profile')
  expect(
    openLink(s)?.getAttribute('href'),
    'the open link leads to the profile the instance runs',
  ).toBe(instanceProfileHref('default'))
  expect(isOff(button(s)), 'the button is off').toBe(true)
})

test('90.5: after a 2xx whose re-read still shows the profile the switch replaced, the select keeps the profile written and the button is off (90a review)', async () => {
  const { bff, main } = openPage({
    instanceProfileSwitch: () => reply(200, { running: [], notConverged: [] }),
  })
  const s = await switchReady(main)
  choose(select(s), 'coder')
  press(button(s))
  await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(
      within(s).getByText(en('instance-profile-switched', 'Coder profile')),
    ).toBeTruthy(),
  )
  await flushTasks()
  expect(select(s).value, 'the select keeps the profile written').toBe('coder')
  expect(shownText(select(s))).toBe('Coder profile')
  expect(isOff(button(s)), 'the button is off').toBe(true)
})

// ── 90.6: the words ───────────────────────────────────────────────────────

test('90.6: en_US.json has the exact English of the switch words the brief gives', () => {
  const table = strings as Record<string, string>
  expect(table['instance-profile-switch-label']).toBe('Profile in use')
  expect(table['instance-profile-switch']).toBe('Switch profile')
  expect(table['instance-profile-open']).toBe('Open this instance profile')
  expect(table['instance-profile-switch-hint']).toBe(
    'The instance reads its instance profile when it starts.',
  )
  expect(table['instance-profile-switch-choose']).toBe(
    'Choose an instance profile',
  )
  expect(table['instance-profile-switched']).toBe(
    'This instance now uses the instance profile {0}.',
  )
  expect(table['instance-profile-switched-restart']).toBe(
    'This instance now uses the instance profile {0}: restart it to apply.',
  )
})

test('90.6: the retired wording of the switch is in no value of en_US.json', () => {
  const values = Object.values(strings as Record<string, string>)
  expect(values, 'Use this instance profile is gone').not.toContain(
    'Use this instance profile',
  )
  // 90.20 (slice 90c): the server switch's label is "Server profile in use",
  // so no label of the switches reads Switch to any more.
  expect(
    values.filter((v) => v === 'Switch to'),
    '90.20: no switch keeps Switch to',
  ).toHaveLength(0)
})

// ── 90.7: keyboard, focus, screen reader ──────────────────────────────────

describe('90.7: keyboard and names', () => {
  test('90.7: the Tab order of the section is the select, the button, then the open link', async () => {
    const { main } = openPage()
    const s = await switchReady(main)
    expect(tabbable(s)).toEqual([select(s), button(s), openLink(s)])
  })

  test('90.7: Sign in follows the open link in the Tab order when it shows', async () => {
    const { bff, main } = openPage({
      instanceProfileSwitch: () =>
        reply(401, { key: 'session-required', args: [] }),
    })
    const s = await switchReady(main)
    choose(select(s), 'coder')
    press(button(s))
    await waitFor(() => expect(sentPuts(bff)).toHaveLength(1))
    const signIn = await within(s).findByRole('button', {
      name: en('session-sign-in'),
    })
    expect(tabbable(s)).toEqual([select(s), button(s), openLink(s), signIn])
  })

  test('90.7: the select is named Profile in use, the button reads Switch profile and is dimmed while off, and the link reads Open this instance profile', async () => {
    const { main } = openPage()
    const s = await switchReady(main)
    expect(select(s).getAttribute('aria-disabled')).toBeNull()
    expect(button(s).textContent).toBe('Switch profile')
    expect(isOff(button(s))).toBe(true)
    expect(openLink(s)?.textContent).toBe('Open this instance profile')
  })

  test('90.7: the status line is mounted empty before a switch, as role status', async () => {
    const { main } = openPage()
    const s = await switchReady(main)
    const status = within(s).getByRole('status')
    expect(status.textContent).toBe('')
  })
})

/** Lets the page's effects and the reads they start settle. */
async function flushTasks(n = 3) {
  await Promise.all(
    Array.from({ length: n }, () => new Promise((r) => setTimeout(r, 0))),
  )
}

/** Whether `a` comes before `b` in document order. */
function before(a: Node, b: Node): boolean {
  return (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
}
