// The app shell (fe/briefs/01-server.md, slice 1a, section 2.1): skip link,
// banner, nav and main, the session read on start, hash routes, page titles
// and focus. The whole app renders against a fake bff (mocked fetch); test
// names carry the brief's criterion number ("1a.4" is criterion 4).
import {
  act,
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
import strings from './strings/en_US.json'
import {
  EN,
  ROLE_WORDS,
  before,
  deferred,
  en,
  fakeBff,
  navigate,
  reply,
  startAt,
} from './test/bff.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The names of the links in the nav, in order. */
function navLinks(): string[] {
  const nav = screen.getByRole('navigation', { name: en('nav-label') })
  return within(nav)
    .queryAllByRole('link')
    .map((a) => a.textContent ?? '')
}

// ── Failure paths first ─────────────────────────────────────────────────

test('1a.8: an unknown route shows not-found with a link to the overview', async () => {
  startAt('#/no-such-page')
  fakeBff()
  render(<App />)
  const main = screen.getByRole('main')
  expect(await within(main).findByText(en('not-found'))).toBeTruthy()
  const home = within(main).getByRole('link', { name: en('not-found-home') })
  expect(home.getAttribute('href')).toBe('#/')
})

test('1a.8 (2.6): the not-found sentence is the h1 and the page title', async () => {
  fakeBff()
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: en('overview-title') })
  navigate('#/no-such-page')
  const h1 = await screen.findByRole('heading', {
    level: 1,
    name: en('not-found'),
  })
  await waitFor(() => expect(document.activeElement).toBe(h1))
  expect(document.title).toBe(en('page-title', en('not-found')))
})

test('09 S1a.3 (1a.2): until the session answers, main shows loading and there is no nav at all (amended by 62 GE.2)', async () => {
  const session = deferred()
  const bff = fakeBff({ session: () => session.promise })
  render(<App />)
  const main = screen.getByRole('main')
  const status = within(main).getByRole('status')
  expect(status.tagName).toBe('P')
  expect(status.textContent).toBe(en('loading'))
  // 09 S1a.4: signed out or pending there is no nav (and no Menu button), so
  // there is no nav to hold an Overview entry.
  expect(document.querySelector('nav')).toBeNull()
  expect(document.getElementById('menu-button')).toBeNull()
  await act(async () => {
    session.resolve(reply(200, { user: 'alice' }))
  })
  await screen.findByRole('button', { name: en('session-sign-out') })
  // Signed in, the nav is today's shell: Overview, the host's instance links
  // with Node info under them, then Model profiles (09 S1a.4, and brief 20
  // 20 N.3: the Nodes group holds the host, its instances and Node info).
  // 78 GN.1: the Gateway entry lands under the node after the nav's read.
  await screen.findByRole('link', { name: en('nav-node-gateway') })
  expect(
    navLinks(),
    'the nav links once the session answers, in the order of 20 N.3 and 20 N.7',
  ).toEqual([
    en('nav-overview'),
    en('nav-this-node'),
    // Brief 78 (GN.1): the Gateway entry leads the node's nested list, above the instances.
    en('nav-node-gateway'),
    'default',
    'coder',
    // Brief 26 (26.1): Instance profiles leads the Profiles group.
    en('nav-instance-profiles'),
    en('nav-server-profiles'),
    en('nav-model-profiles'),
    en('nav-settings-network'),
    // Brief 36 (NS3b.1): System follows Network; Gateway left Settings (78 GN.4).
    en('nav-settings-system'),
    en('nav-about'),
  ])
  expect(bff.to('GET', '/api/session')).toHaveLength(1)
})

test('1a.4: a failed instances read leaves the instance links out of the nav, the Overview shows the error (amended by 62 GE.2)', async () => {
  fakeBff({
    instances: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  render(<App />)
  expect(
    await screen.findByText(en('instances-manager-unavailable')),
  ).toBeTruthy()
  await screen.findByRole('button', { name: en('session-sign-out') })
  const nav = screen.getByRole('navigation', { name: en('nav-label') })
  expect(
    within(nav).queryByRole('link', { name: 'default' }),
    // Brief 20 (20 N.6): the group is shown, the links are what a failed read
    // leaves out.
    'no instance link',
  ).toBeNull()
  // Model profiles stays (fe/briefs/02-models.md, 2a criterion 1).
  // 78 GN.1: the Gateway entry lands under the node after the nav's read.
  await screen.findByRole('link', { name: en('nav-node-gateway') })
  expect(navLinks()).toEqual([
    en('nav-overview'),
    en('nav-this-node'),
    // Brief 78 (GN.1): the Gateway entry leads the node's nested list; the failed
    // instances read leaves no instance links, so the list holds the entry alone.
    en('nav-node-gateway'),
    // Brief 26 (26.1): Instance profiles leads the Profiles group.
    en('nav-instance-profiles'),
    en('nav-server-profiles'),
    en('nav-model-profiles'),
    en('nav-settings-network'),
    // Brief 36 (NS3b.1): System follows Network; Gateway left Settings (78 GN.4).
    en('nav-settings-system'),
    en('nav-about'),
  ])
})

// The bff's sign-in may not exist yet (404); a failure is signed out too.
const SESSION_FAILURES: [string, () => Response | Promise<Response>][] = [
  ['404', () => reply(404, 'Not Found')],
  ['network', () => Promise.reject(new TypeError('Failed to fetch'))],
  ['500', () => reply(500, { key: 'secret-detail', args: [] })],
  ['200 not json', () => reply(200, 'secret-detail')],
  ['200 {}', () => reply(200, {})],
]

test.each(SESSION_FAILURES)(
  '09 S1a.1 (1a.3): any session reply but 200 leaves the app signed out: the sign-in page, no Overview and no Sign in: %s',
  async (what, session) => {
    fakeBff({ session })
    render(<App />)
    const main = screen.getByRole('main')
    expect(
      await within(main).findByRole('heading', {
        level: 1,
        name: en('signin-title'),
      }),
      what,
    ).toBeTruthy()
    expect(
      [...main.children].map((el) => el.className),
      `${what}: main holds the sign-in page only`,
    ).toEqual(['signin-page'])
    expect(
      document.querySelector('ul.tiles'),
      `${what}: no instance tiles`,
    ).toBeNull()
    expect(
      document.body.textContent,
      `${what}: no framework version`,
    ).not.toContain(en('version-label', '2.99.0'))
    const banner = screen.getByRole('banner')
    expect(
      within(banner).queryByRole('button', { name: en('session-sign-in') }) ??
        within(banner).queryByRole('link', { name: en('session-sign-in') }),
      `${what}: no banner Sign in (09 S1a.4)`,
    ).toBeNull()
    expect(
      within(banner).queryByRole('button', { name: en('session-sign-out') }),
      what,
    ).toBeNull()
    expect(document.querySelector('nav'), `${what}: no nav`).toBeNull()
    expect(document.body.textContent, what).not.toContain('secret-detail')
  },
)

// ── The shell ───────────────────────────────────────────────────────────

test('1a.1: skip link, banner, navigation and main come in that order', async () => {
  fakeBff()
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  const skip = screen.getByRole('link', { name: en('skip-to-content') })
  const banner = screen.getByRole('banner')
  const nav = screen.getByRole('navigation', { name: en('nav-label') })
  const main = screen.getByRole('main')
  expect(before(skip, banner)).toBe(true)
  expect(before(banner, nav)).toBe(true)
  expect(before(nav, main)).toBe(true)
  // The skip link is the first focusable element.
  const focusable = document.querySelectorAll('a[href], button, input, select')
  expect(focusable[0]).toBe(skip)
  const home = within(banner).getByRole('link', { name: en('app-name') })
  expect(home.getAttribute('href')).toBe('#/')
})

test('1a.1: the skip link moves focus to main without changing the route', async () => {
  fakeBff()
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: en('overview-title') })
  fireEvent.click(screen.getByRole('link', { name: en('skip-to-content') }))
  const main = screen.getByRole('main')
  await waitFor(() => expect(main.contains(document.activeElement)).toBe(true))
  expect(window.location.hash).toBe('#/')
  expect(
    screen.getByRole('heading', { level: 1, name: en('overview-title') }),
  ).toBeTruthy()
})

test('09 S1a.4 (1a.3): signed out, the banner offers no Sign in, there is no nav, and the form is in main', async () => {
  fakeBff({ session: 'signed-out' })
  render(<App />)
  const main = screen.getByRole('main')
  // The page IS the form (S1a.1): the banner's Sign in pill is gone, so a
  // visitor has one way to sign in and it is where they already are.
  await within(main).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  const banner = screen.getByRole('banner')
  expect(
    within(banner).queryByRole('button', { name: en('session-sign-in') }) ??
      within(banner).queryByRole('link', { name: en('session-sign-in') }),
    'no Sign in in the banner',
  ).toBeNull()
  expect(
    within(banner).queryByRole('button', { name: en('session-sign-out') }),
    'not signed in',
  ).toBeNull()
  expect(document.querySelector('nav'), 'no nav signed out').toBeNull()
  expect(
    document.getElementById('menu-button'),
    'no Menu button signed out',
  ).toBeNull()
  // The header keeps the home link, and it leads to the Overview (S1a.4).
  const home = within(banner).getByRole('link', { name: en('app-name') })
  expect(home.getAttribute('href')).toBe('#/')
})

test('1a.1, 4: a session reply of {"user"} alone signs in: the banner shows the user, then Sign out, and no role word', async () => {
  fakeBff({ session: () => reply(200, { user: 'alice' }) })
  render(<App />)
  const banner = screen.getByRole('banner')
  const signOut = await within(banner).findByRole('button', {
    name: en('session-sign-out'),
  })
  const text = banner.textContent ?? ''
  const name = text.indexOf(en('session-signed-in-as', 'alice'))
  const out = text.indexOf(en('session-sign-out'))
  expect(name, 'the user name shows').toBeGreaterThanOrEqual(0)
  expect(out, 'Sign out comes after it').toBeGreaterThan(name)
  // The role words are gone: every signed-in session is an administrator.
  for (const word of ROLE_WORDS)
    expect(text, `no ${word} in the banner`).not.toContain(word)
  expect(signOut).toBeTruthy()
  expect(
    within(banner).queryByRole('button', { name: en('session-sign-in') }),
  ).toBeNull()
})

test('1a.1: a session reply that still carries canConfigure signs in the same way (an older bff sent it)', async () => {
  for (const canConfigure of [true, false]) {
    fakeBff({ session: () => reply(200, { user: 'alice', canConfigure }) })
    render(<App />)
    const banner = screen.getByRole('banner')
    await within(banner).findByRole('button', {
      name: en('session-sign-out'),
    })
    const text = banner.textContent ?? ''
    const who = String(canConfigure)
    expect(text, who).toContain(en('session-signed-in-as', 'alice'))
    for (const word of ROLE_WORDS)
      expect(text, `${who}: no ${word}`).not.toContain(word)
    // Signed in: the nav holds the host's instance links (brief 20 20 N.4: the
    // host list is named by the host label, here the fallback "This node", the
    // default reply carrying no host name).
    const nav = screen.getByRole('navigation', { name: en('nav-label') })
    expect(
      await within(nav).findByRole('list', { name: en('nav-this-node') }),
      who,
    ).toBeTruthy()
    cleanup()
    vi.unstubAllGlobals()
  }
})

test('1a.4: signed in, the nav holds Overview then the host list with the Gateway entry and one link per instance, in order (amended by 62 GE.2, 78 GN.1)', async () => {
  fakeBff({
    instances: [
      { id: 'coder', label: 'coder', engine: 'llama.cpp', state: 'active' },
      {
        id: 'default',
        label: 'default',
        engine: 'llama.cpp',
        state: 'inactive',
      },
      {
        id: 'big-model',
        label: 'big-model',
        engine: 'llama.cpp',
        state: 'failed',
      },
    ],
  })
  render(<App />)
  // 09 S1a.3: while the session read is pending there is no nav at all, so the
  // nav is taken once the session answers.
  const nav = await screen.findByRole('navigation', { name: en('nav-label') })
  // 78 GN.1: the Gateway entry lands under the node after the nav's read, as the
  // first item of the nested list, above the instances.
  await screen.findByRole('link', { name: en('nav-node-gateway') })
  const list = await within(nav).findByRole('list', {
    name: en('nav-this-node'),
  })
  // The instances land with their own read: wait for the last of them.
  await within(list).findByRole('link', { name: 'big-model' })
  const links = within(list).getAllByRole('link')
  expect(links.map((a) => a.textContent)).toEqual([
    en('nav-node-gateway'),
    'coder',
    'default',
    'big-model',
  ])
  expect(links.map((a) => a.getAttribute('href'))).toEqual([
    '#/settings/gateway',
    '#/instances/coder',
    '#/instances/default',
    '#/instances/big-model',
  ])
  expect(navLinks()).toEqual([
    en('nav-overview'),
    en('nav-this-node'),
    // Brief 78 (GN.1): the Gateway entry leads the node's nested list, above the instances.
    en('nav-node-gateway'),
    'coder',
    'default',
    'big-model',
    // Brief 26 (26.1): Instance profiles leads the Profiles group.
    en('nav-instance-profiles'),
    en('nav-server-profiles'),
    en('nav-model-profiles'),
    en('nav-settings-network'),
    // Brief 36 (NS3b.1): System follows Network; Gateway left Settings (78 GN.4).
    en('nav-settings-system'),
    en('nav-about'),
  ])
  const overview = within(nav).getByRole('link', { name: en('nav-overview') })
  expect(before(overview, list)).toBe(true)
})

test('1a.5: the link of the current page has aria-current="page"', async () => {
  fakeBff()
  render(<App />)
  // 09 S1a.3: the nav is there once the session read answered.
  const nav = await screen.findByRole('navigation', { name: en('nav-label') })
  const list = await within(nav).findByRole('list', {
    name: en('nav-this-node'),
  })
  const overview = within(nav).getByRole('link', { name: en('nav-overview') })
  const defaultLink = within(list).getByRole('link', { name: 'default' })
  expect(overview.getAttribute('aria-current')).toBe('page')
  expect(defaultLink.getAttribute('aria-current')).toBeNull()
  navigate('#/instances/default')
  await waitFor(() =>
    expect(defaultLink.getAttribute('aria-current')).toBe('page'),
  )
  expect(overview.getAttribute('aria-current')).toBeNull()
  expect(
    within(list)
      .getByRole('link', { name: 'coder' })
      .getAttribute('aria-current'),
  ).toBeNull()
})

test('1a.6: the Menu button shows and hides the nav; Escape in the nav closes it and returns focus', async () => {
  fakeBff()
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  const menu = screen.getByRole('button', { name: en('nav-menu') })
  const nav = screen.getByRole('navigation', { name: en('nav-label') })
  expect(menu.getAttribute('aria-expanded')).toBe('false')
  const controlled = document.getElementById(
    menu.getAttribute('aria-controls') ?? '',
  )
  expect(controlled, 'aria-controls names the nav').not.toBeNull()
  expect(
    controlled === nav ||
      controlled!.contains(nav) ||
      nav.contains(controlled!),
  ).toBe(true)
  fireEvent.click(menu)
  expect(menu.getAttribute('aria-expanded')).toBe('true')
  fireEvent.click(menu)
  expect(menu.getAttribute('aria-expanded')).toBe('false')
  fireEvent.click(menu)
  const overview = within(nav).getByRole('link', { name: en('nav-overview') })
  overview.focus()
  fireEvent.keyDown(overview, { key: 'Escape', code: 'Escape' })
  expect(menu.getAttribute('aria-expanded')).toBe('false')
  expect(document.activeElement).toBe(menu)
})

test('1a.6: Escape on the Menu button right after opening closes the nav, focus stays on the button', async () => {
  fakeBff()
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  const menu = screen.getByRole('button', { name: en('nav-menu') })
  menu.focus()
  fireEvent.click(menu)
  expect(menu.getAttribute('aria-expanded')).toBe('true')
  expect(document.activeElement).toBe(menu)
  fireEvent.keyDown(menu, { key: 'Escape', code: 'Escape' })
  expect(menu.getAttribute('aria-expanded'), 'Escape closes the menu').toBe(
    'false',
  )
  expect(document.activeElement).toBe(menu)
})

test('1a.7: a route change sets the page title and moves focus to the h1', async () => {
  fakeBff()
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: en('overview-title') })
  await waitFor(() =>
    expect(document.title).toBe(en('page-title', en('overview-title'))),
  )
  navigate('#/instances/default')
  const h1 = await screen.findByRole('heading', { level: 1, name: 'default' })
  await waitFor(() => expect(document.activeElement).toBe(h1))
  expect(document.title).toBe(en('page-title', 'default'))
  expect(h1.getAttribute('tabindex')).toBe('-1')
  navigate('#/')
  const overview = await screen.findByRole('heading', {
    level: 1,
    name: en('overview-title'),
  })
  await waitFor(() => expect(document.activeElement).toBe(overview))
  expect(document.title).toBe(en('page-title', en('overview-title')))
})

test('1a.7: the sign-in page is titled Sign in, signed out at the sign-in page and at a protected one', async () => {
  startAt('#/sign-in')
  fakeBff({ session: 'signed-out' })
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  await waitFor(() =>
    expect(document.title).toBe(en('page-title', en('signin-title'))),
  )
  // 09 S1a.6: signed out, every hash is the sign-in page, so it is the title
  // everywhere, and 09 S1a.1 leaves one h1 in the document. 09 S1a.9: an
  // in-app arrival moves the focus to that h1.
  navigate('#/instances/default')
  const h1 = await screen.findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  expect(
    [...document.querySelectorAll('h1')],
    'the sign-in page is the one page',
  ).toEqual([h1])
  await waitFor(() => expect(document.activeElement).toBe(h1))
  expect(document.title).toBe(en('page-title', en('signin-title')))
})

// ── Strings ─────────────────────────────────────────────────────────────

// 33 E4.1 (M5g): the instances download gated repos, so the listing-only limit
// goes from the strings file. Its own test: the 1a strings check below stops at
// its first mismatch.
test('33 E4.1: en_US.json has no hf-limit key', () => {
  const table: Record<string, string> = strings
  expect(Object.keys(table), 'the retired key').not.toContain('hf-limit')
})

test('1a strings: en_US.json holds the English the brief gives (section 5.5)', () => {
  const table: Record<string, string> = strings
  const wrong = Object.entries(EN)
    .filter(([key, english]) => table[key] !== english)
    .map(([key]) => key)
  expect(wrong, 'keys missing or with other text').toEqual([])
  // The web UI is run by administrators only, so the English of the
  // non-administrator views goes with them (fe/briefs/01-server.md,
  // "Administrators only", 5.5 and 2.8): the Server page has no read-only
  // Notice, the API key has no withheld sentence, and the banner names no role.
  // 2h.1's 130 adds one: the model profile page's read-only Notice is replaced by
  // model-profile-partly-editable, so model-profile-read-only is out of the strings file.
  // 22 D2.10 adds one more: the muted line beside the bottom Delete button is
  // replaced by the status row's model-profile-on, so
  // model-profile-delete-needs-off is out too.
  // 22 D4.12 adds two more: the profile pages' status row leaves (22 D4.9), so
  // its two sentences leave with it.
  // 16 17f2.10 adds seven: 17f's Rename form leaves the page, and its keys
  // leave the strings file with it (the display name form uses instance-name-*
  // and keeps instance-label-cancel).
  // 24 A2.1 adds two more: the page's state paragraph becomes a state line with
  // its own switch, so the two sentences that pointed at the list and at the
  // Delete leave with it (model-profile-on-short and model-profile-off-short
  // are their short forms).
  // 22 P.9a adds one more: the bff answers a repo with no GGUF 502
  // hf-bad-answer, never a 200 with no files, so the text that named an empty
  // listing leaves the strings list with it.
  // Slice IP5 (fe/briefs/22-model-sources.md, IP5.1 to IP5.7) adds the words of
  // the Status column, the list's switch answers, the off note, the page's
  // switch state texts and the delete-needs-off reason: a model profile has no
  // switch, so all of them leave the strings file. One stayed:
  // api-model-profile-enabled is a reason the manager answers a delete, read by
  // RowDelete.tsx for every list (the Server page's model list, which showed
  // the On/Off word, left with brief 26.13).
  const removed = [
    // Brief 138 SP138.28: the live speeds no longer come from the gateway.
    'speeds-live-unsupported',
    // Brief 132 (LT4a): the Models offered list's words.
    'gateway-routes-endpoints',
    'gateway-routes-available',
    'gateway-routes-unavailable',
    'gateway-routes-served-by',
    // Brief 134 (LT5): the tree says it.
    'gateway-routes-intro',
    // Brief 129: the Logs menu, its picker, the filter's hint and the two
    // words of a Follow that gave up.
    'nav-logs',
    'logs-picker',
    'logs-filter-hint',
    'logs-follow-lost',
    'logs-follow-failed',
    // Brief 121 (MP121.13, MP121.17): the prepare's button and name field.
    'prepare-open',
    'prepare-name',
    'prepare-name-hint',
    // Brief 121 (MP121.17): the summary line and the per-engine sampling rows.
    'model-profile-summary-strata-pack',
    'model-profile-summary-strata-native',
    'model-profile-summary-strata-none',
    'model-profile-summary',
    'model-profile-summary-no-model',
    'model-profile-sampling-overrides',
    'model-profile-temperature',
    'model-profile-temperature-hint',
    'model-profile-top-k-hint',
    'model-profile-top-p-hint',
    'model-profile-min-p-hint',
    'model-profile-repeat-penalty',
    'model-profile-repeat-penalty-hint',
    'model-profile-presence-penalty',
    'model-profile-presence-penalty-hint',
    'model-profile-reasoning-effort',
    'model-profile-reasoning-effort-hint',
    'strata-model-sampling',
    'strata-model-temperature',
    'strata-model-top-p',
    'strata-model-top-k',
    'strata-model-min-p',
    'strata-model-presence',
    'strata-model-repetition',
    'strata-model-sampling-hint',
    'strata-model-effort',
    'strata-model-effort-placeholder',
    'strata-model-effort-hint',
    'field-default-words-card',
    'field-default-words-model-else',
    // 121 MP121.1: the list's Engine column is now Engines.
    'model-profiles-column-engine',
    // 29 F3c: the Models folder field leaves the server form (the folder is the node's).
    'server-models-folder',
    // 72 BI72.11: the Bootstrap interface has no placeholder.
    'server-nccl-ifname-default',
    'server-models-folder-hint',
    'server-read-only',
    'server-api-key-withheld',
    'session-role-admin',
    'session-role-user',
    'model-profile-read-only',
    // Brief 93 (93.8): the sentence over the configurations and the item line leave.
    'model-profile-placement-elsewhere',
    'model-profile-shadows-item',
    'model-profile-delete-needs-off',
    'server-profile-unused',
    'server-profile-used-by',
    'model-profile-on',
    'model-profile-off',
    'instance-rename',
    'instance-label',
    'instance-label-hint',
    'instance-label-save',
    'instance-label-saving',
    'instance-label-saved',
    'instance-label-cleared',
    'hf-quants-empty',
    'model-profiles-column-status',
    'model-profiles-delete-needs-off',
    'model-profiles-off-note',
    'model-profiles-switched-on',
    'model-profiles-switched-off',
    'model-profiles-switched-on-restart',
    'model-profiles-switched-off-restart',
    'model-profiles-switched-on-restart-ids',
    'model-profiles-switched-off-restart-ids',
    'model-profile-on-short',
    'model-profile-off-short',
    'model-profile-switch-dirty',
    'api-model-profile-enabled',
    // Brief 26, IP6f (26.13 and 26.15, the brief's item 14): the instance
    // page's 17d server-profile section and its 17e model-profiles section
    // leave, and the create form's server-profile select leaves with them.
    'instance-server-title',
    'instance-server-switch',
    'instance-server-switch-label',
    'instance-server-switch-hint',
    'instance-server-switching',
    'instance-server-switched',
    'instance-server-switched-restart',
    'instance-server-open',
    'instance-models-title',
    'instance-models-add',
    'instance-models-add-title',
    'instance-models-empty',
    'instance-models-column-model',
    'instance-models-column-enabled',
    'instance-models-remove',
    'instance-models-remove-title',
    'instance-models-column-value',
    'instance-models-default-value',
    'instance-models-edit',
    'instance-models-edited',
    'instance-models-removed',
    'instance-new-server',
    'instance-new-server-hint',
    'instance-new-server-loading',
    'instance-new-server-failed',
    'instance-new-no-free',
    // 26.16: the server profiles list loses its Port column.
    'server-profiles-column-port',
    'server-profile-port-hint',
    // 24 A4b: the address replaces the header's Port line.
    'instance-port',
    // Also unused by the code now (the 17e model list, the Bind to field).
    'instance-models-intro',
    'instance-models-failed',
    'instance-models-all',
    'instance-models-all-label',
    'instance-models-column-pool',
    'instance-models-column-here',
    'instance-models-saving',
    'instance-models-on',
    'instance-models-off',
    'instance-models-on-restart',
    'instance-models-off-restart',
    'instance-models-all-on',
    'instance-models-all-off',
    'instance-models-all-restart',
    'instance-new-server-choose',
    'instance-server-option',
    'instance-server-no-free',
    'server-bind-to',
    'server-bind-localhost',
    'server-bind-all',
    'server-bind-gone',
    'model-profiles-status-on',
    'model-profiles-status-off',
    // 57 NS5d: the Gateway section's copy of the bff text, retired.
    'settings-port-held-bff',
    // 68 GQ.11 (GQ5a): the gateway's address leaves Network for Settings >
    // Gateway, its own Save and saved lines with it.
    'settings-gateway-intro',
    'settings-gateway-bind-saved-restarting',
    'settings-gateway-bind-saved-stopped',
    'settings-gateway-address-change',
    // No code reads these three after GQ5a1: the Address field of the Web UI,
    // the gateway section's Save address and the exposure line.
    'settings-address',
    'settings-gateway-save',
    'settings-gateway-network',
    // 109 SG109: the GPUs field has no placeholder, its rows are checkboxes.
    'strata-entry-gpu-placeholder',
    // 66c BI: the Host field of the instance page's Address section gave way to
    // the Bind choice; its label, hint and two saved lines are retired.
    'instance-address-host',
    'instance-address-host-hint',
    'instance-address-saved',
    'instance-address-saved-restart',
    // Brief 70 (MT.1, MT.3): the node page's old GPU memory section leaves
    // for the Usage section; its title and live line are retired.
    'node-gpu-memory-title',
    'node-gpu-memory-live',
    // 88b (88.18): the Duplicate's form, its two writes and its arrival are retired.
    'instance-profile-duplicate-title',
    'instance-profile-duplicate-name',
    'instance-profile-duplicate-name-hint',
    'instance-profile-duplicate-note',
    'instance-profile-duplicate-button',
    'instance-profile-duplicating',
    'instance-profile-duplicate-unknown',
    'instance-profile-duplicate-unlisted',
    'instance-profile-duplicate-add-unknown',
    'instance-profile-duplicate-gone',
    'instance-profile-duplicate-open-list',
    'instance-profile-duplicated',
    // 90b (90.12): the muted "Shadow of" line under a configuration's name is
    // the Model cell's link now; its key leaves with the line.
    'instance-profile-shadow-of',
    // Brief 95 (95.3): the MoE cache row is editable, so its "stays as the file has it" note leaves.
    'model-profile-moe-later',
    // Brief 101 (101.1): the read-only ple row and its note variant leave for the text field.
    'model-profile-assets-read-only-ple',
    // Brief 112 (SA112.16): the refusal lists the profiles, one per value.
    'api-model-profile-file-shared-with',
    // Brief 125 (MW125.12): Windows saves the models folder from the page.
    'settings-models-dir-by-hand',
  ]
  expect(
    Object.keys(table).filter((key) => removed.includes(key)),
    'strings the brief removed',
  ).toEqual([])
})

// ── The page's own file ─────────────────────────────────────────────────

/** The inline icon of brief criterion 8a, replaced by the hearth mark of
 *  fe/briefs/07-hearth-h3-mark.md (H3.6): the outline path, the accent of the
 *  light scheme and, in the dark block, the dark accent. */
const ICON_HREF =
  "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='2 3 28 28'%3E%3Cstyle%3Epath{fill:%237b3a8f}@media (prefers-color-scheme:dark){path{fill:%23dcaaf0}}%3C/style%3E%3Cpath fill-rule='evenodd' d='M5 30V15a11 11 0 0 1 22 0v15zM17.79 18.12 18.8 24h-5.6l1.01-5.88a3.6 3.6 0 1 1 3.58 0z'/%3E%3C/svg%3E"

test('1b.8a (2.7): index.html declares one inline SVG icon in the head, after the viewport meta', () => {
  const html = readFileSync(
    join(import.meta.dirname, '..', 'index.html'),
    'utf8',
  )
  const doc = new DOMParser().parseFromString(html, 'text/html')
  const icons = [...doc.querySelectorAll('link')].filter((l) =>
    (l.getAttribute('rel') ?? '').toLowerCase().split(/\s+/).includes('icon'),
  )
  expect(icons, 'one link rel="icon"').toHaveLength(1)
  const icon = icons[0]!
  expect(icon.parentElement, 'in the head').toBe(doc.head)
  expect(icon.getAttribute('rel')).toBe('icon')
  expect(icon.getAttribute('type')).toBe('image/svg+xml')
  expect(icon.getAttribute('href')).toBe(ICON_HREF)
  const viewport = doc.head.querySelector('meta[name="viewport"]')
  expect(viewport, 'the viewport meta').not.toBeNull()
  expect(before(viewport!, icon), 'after the viewport meta').toBe(true)
})

// ── The banner's CSS ────────────────────────────────────────────────────

test('46b (4b): index.css breaks a long user name inside the banner', () => {
  // A user name with no break point (32 characters, the useradd(8) maximum)
  // keeps its full width and can push the page past a 320 px viewport.
  // jsdom does no layout, so the brief lets this be pinned as the CSS rule:
  // overflow-wrap: anywhere on the signed-in span of .session. Comments are
  // dropped first, so a comment that quotes the rule is not a green.
  const raw = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const css = raw.replace(/\/\*[\s\S]*?\*\//g, '')
  expect(
    /\.session\s*>?\s*span\s*\{[^}]*overflow-wrap:\s*anywhere/.test(css),
    'no overflow-wrap: anywhere rule for the signed-in span of .session',
  ).toBe(true)
})
