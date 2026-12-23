// fe/src/HfAccount33.test.tsx
// Brief 33, slice E1 (fe/briefs/33-hf-account.md, sections 3 to 5, criteria
// 33 E1.1 to 33 E1.9): the Hugging Face account section of Node info. Its
// place and its read, the states it shows, the Read again, Disconnect with
// its confirm, and the failure paths. Connect is E2's, the downloads' refused
// repo E3's: neither is here. E1.8 (the copy) is in CopyFacts17f.test.tsx.
// E1.9 (320 px, 200 % text) is not a jsdom test: see the report.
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
  DEVICES,
  deferred,
  en,
  fakeBff,
  findText,
  getText,
  HF_ACCOUNT,
  held,
  navigate,
  NODE,
  queryText,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

// The page is reached by a navigation, as a visitor reaches it.
beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** A connected account as GET /api/hf/account answers it (api-contract.md M5c). */
function account(over: Record<string, unknown> = {}): Response {
  return reply(200, {
    ...HF_ACCOUNT,
    configured: true,
    connected: true,
    account: 'alice',
    state: 'ok',
    ...over,
  })
}

/** The first answer, then `then` for every read after it. */
function readsThen(first: Response, then: Response) {
  let n = 0
  return () => (++n === 1 ? first.clone() : then.clone())
}

/** The app at `#/node`, its node read answered by NODE and the account by `over`. */
async function open(over: BffOptions = {}) {
  const bff = fakeBff({ node: NODE, devices: DEVICES, ...over })
  render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: en('nav-this-node'),
  })
  return { bff, main, h1 }
}

/** The account section, once the node read has ended and the section is on the page. */
async function section(main: HTMLElement): Promise<HTMLElement> {
  return within(main).findByRole('region', { name: en('hf-title') })
}

/** The section's own h2. */
function headingOf(sec: HTMLElement): HTMLElement {
  return within(sec).getByRole('heading', { level: 2, name: en('hf-title') })
}

/** The Disconnect button of the section (before its confirm opens). */
function disconnectOf(sec: HTMLElement): HTMLElement {
  return within(sec).getByRole('button', { name: en('hf-disconnect') })
}

/** The confirm group the section opens in place. */
async function confirmOf(sec: HTMLElement): Promise<HTMLElement> {
  return within(sec).findByRole('group')
}

/** A moment as the page writes it: local time, to the minute (as node-read-at does). */
function shown(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

// ── 33 E1.1: the section, its place, its read, the sign-out ────────────────

test('33 E1.1: a 401 account read signs the app out: the sign-in page with the session-ended notice, one read sent', async () => {
  const { bff } = await open({
    hfAccount: () => reply(401, { key: 'session-required', args: [] }),
  })
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  expect(
    getText(main, en('signin-session-ended')),
    'the notice of an ended session',
  ).toBeTruthy()
  expect(bff.to('GET', '/api/hf/account').length, 'one read, no retry').toBe(1)
})

test('33 E1.1: a 403 account read (session-not-administrator) ends the session: the sign-in page with the revoked notice', async () => {
  await open({
    hfAccount: () => reply(403, { key: 'session-not-administrator', args: [] }),
  })
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  expect(
    getText(main, en('session-revoked')),
    'the notice of a session the manager refused',
  ).toBeTruthy()
})

test('33 E1.1: a slow account read holds nothing: the host list and the engines show while it is pending', async () => {
  const h = held()
  const { main } = await open({ hfAccount: h.answer })
  await within(main).findByRole('heading', {
    level: 2,
    name: en('node-engines'),
  })
  expect(
    main.querySelectorAll('dl').length,
    'the host list is on the page',
  ).toBeGreaterThan(0)
  await section(main)
})

test('33 E1.1: the section is a region named by its h2 Hugging Face account, after the host list and before Engines, the h2 focusable by script', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  const h2 = headingOf(sec)
  expect(h2.getAttribute('tabindex'), 'the h2 takes the focus by script').toBe(
    '-1',
  )
  const engines = within(main).getByRole('heading', {
    level: 2,
    name: en('node-engines'),
  })
  expect(before(main.querySelector('dl')!, h2), 'after the host list').toBe(
    true,
  )
  expect(before(h2, engines), 'before Engines').toBe(true)
})

test('33 E1.1: no account read while the node read runs, one read sent when the section mounts', async () => {
  const h = held()
  const bff = fakeBff({
    node: h.answer,
    devices: DEVICES,
    hfAccount: account(),
  })
  render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('nav-this-node'),
  })
  expect(
    bff.to('GET', '/api/hf/account').length,
    'no account read while the node is read',
  ).toBe(0)
  h.resolve(reply(200, NODE))
  await section(main)
  await waitFor(() => expect(bff.to('GET', '/api/hf/account').length).toBe(1))
})

test('33 E1.1: the section has no list and no h3 in a connected state', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  expect(
    sec.querySelectorAll('dl, h3').length,
    'no list of values and no h3 in the section',
  ).toBe(0)
})

// ── 33 E1.2: the status line ───────────────────────────────────────────────

test('33 E1.2: the section has one status line after its h2, empty once the first read has landed', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  const status = within(sec).getByRole('status')
  expect(status.tagName, 'a paragraph').toBe('P')
  expect(
    status.classList.contains('boot-status'),
    'the boot-status class',
  ).toBe(true)
  expect(status.textContent, 'a first read says nothing in it').toBe('')
  expect(before(headingOf(sec), status), 'after the h2').toBe(true)
})

// ── 33 E1.3: what shows, by state ──────────────────────────────────────────

test('33 E1.3: while the first read runs the section shows the loading words in a muted paragraph, and the status line stays empty', async () => {
  const h = held()
  const { main } = await open({ hfAccount: h.answer })
  const sec = await section(main)
  const loading = await findText(sec, en('hf-account-loading'))
  expect(loading.tagName, 'a paragraph').toBe('P')
  expect(loading.classList.contains('muted'), 'muted').toBe(true)
  expect(
    loading.closest('[role="status"]'),
    'the words are not the status line',
  ).toBeNull()
  expect(within(sec).getByRole('status').textContent).toBe('')
})

test('33 E1.3: a connected account says Connected as its name, then the intro, with Disconnect', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  expect(getText(sec, en('hf-intro'))).toBeTruthy()
  expect(disconnectOf(sec)).toBeTruthy()
})

test('33 E1.3: the account name is a mono span in the sentence, so it breaks anywhere', async () => {
  const { main } = await open({
    hfAccount: account({ account: 'x'.repeat(96) }),
  })
  const sec = await section(main)
  const name = await findText(sec, 'x'.repeat(96))
  expect(name.tagName, 'a span').toBe('SPAN')
  expect(name.classList.contains('mono'), 'mono').toBe(true)
})

test('33 E1.3: a connection Hugging Face gave no name for says Connected with no name', async () => {
  const { main } = await open({ hfAccount: account({ account: null }) })
  const sec = await section(main)
  await findText(sec, en('hf-connected-unnamed'))
})

test('33 E1.3: an account that is not a string reads as no name (A1: any other type is null)', async () => {
  const { main } = await open({ hfAccount: account({ account: 7 }) })
  const sec = await section(main)
  await findText(sec, en('hf-connected-unnamed'))
  expect(queryText(sec, '7'), 'the number is not shown').toBeNull()
})

test('33 E1.3: an ok connection shows no expiry date, even when the reply carries one', async () => {
  const { main } = await open({
    hfAccount: account({ expiresAt: 1800000000 }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  expect(sec.querySelectorAll('time').length, 'no time element').toBe(0)
})

test('33 E1.3: a refresh that failed says until when, the date a time element local to the minute, and offers Disconnect', async () => {
  const { main } = await open({
    hfAccount: account({ state: 'refresh-failed', expiresAt: 1800000000 }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-refresh-failed', shown(1800000000)))
  const time = sec.querySelector('time')
  expect(time, 'the date is a time element').not.toBeNull()
  expect(time!.textContent, 'local to the minute').toBe(shown(1800000000))
  expect(
    Date.parse(time!.getAttribute('datetime') ?? ''),
    'the moment as sent',
  ).toBe(1800000000 * 1000)
  expect(disconnectOf(sec)).toBeTruthy()
})

test('33 E1.3: a refresh that failed with no date says the undated words', async () => {
  const { main } = await open({
    hfAccount: account({ state: 'refresh-failed', expiresAt: null }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-refresh-failed-undated'))
  expect(sec.querySelectorAll('time').length, 'no time element').toBe(0)
})

test('33 E1.3: an expiry that is not a number reads as no date (A1), the undated words', async () => {
  const { main } = await open({
    hfAccount: account({ state: 'refresh-failed', expiresAt: 'soon' }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-refresh-failed-undated'))
  expect(sec.querySelectorAll('time').length, 'no time element').toBe(0)
})

test('33 E1.3: an expired connection says so and offers Disconnect; with no app id the not-configured words too', async () => {
  const { main } = await open({
    hfAccount: reply(200, {
      ...HF_ACCOUNT,
      configured: false,
      connected: false,
      account: null,
      expiresAt: 1800000000,
      state: 'expired',
    }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-expired'))
  expect(getText(sec, en('hf-not-configured'))).toBeTruthy()
  expect(disconnectOf(sec)).toBeTruthy()
})

test('33 E1.3: no app id and no account: the intro and the not-configured words, and no button', async () => {
  const { main } = await open({ hfAccount: reply(200, HF_ACCOUNT) })
  const sec = await section(main)
  await findText(sec, en('hf-not-configured'))
  expect(getText(sec, en('hf-intro'))).toBeTruthy()
  expect(within(sec).queryAllByRole('button'), 'no button').toHaveLength(0)
})

test('33 E1.3: an app id and no account: the intro and the no-account words, and no Disconnect', async () => {
  const { main } = await open({
    hfAccount: reply(200, { ...HF_ACCOUNT, configured: true }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-none'))
  expect(getText(sec, en('hf-intro'))).toBeTruthy()
  expect(
    within(sec).queryByRole('button', { name: en('hf-disconnect') }),
    'no Disconnect with no account',
  ).toBeNull()
})

// ── 33 E1.4: a read that is not a 200 of the known shape, Read again ───────

test('33 E1.4: a 503 client-unavailable read says the client words in the section, with Read again', async () => {
  const { main } = await open({
    hfAccount: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('api-client-unavailable'))
  expect(
    within(sec).getByRole('button', { name: en('read-again') }),
    'Read again',
  ).toBeTruthy()
})

test('33 E1.4: a 200 of a state the page does not know reads as failed: the failed words and Read again', async () => {
  const { main } = await open({ hfAccount: account({ state: 'bogus' }) })
  const sec = await section(main)
  await findText(sec, en('hf-account-failed'))
  expect(
    within(sec).getByRole('button', { name: en('read-again') }),
    'Read again',
  ).toBeTruthy()
})

test('33 E1.4: a 200 whose body is no JSON reads as failed', async () => {
  const { main } = await open({
    hfAccount: () => reply(200, 'this is not json'),
  })
  const sec = await section(main)
  await findText(sec, en('hf-account-failed'))
})

test('33 E1.4: Read again sends one read per press, and when it succeeds the focus moves to the section h2', async () => {
  const { bff, main } = await open({
    hfAccount: readsThen(
      reply(503, { key: 'client-unavailable', args: [] }),
      account(),
    ),
  })
  const sec = await section(main)
  await findText(sec, en('api-client-unavailable'))
  const again = within(sec).getByRole('button', { name: en('read-again') })
  again.focus()
  fireEvent.click(again)
  await findText(sec, en('hf-connected', 'alice'))
  expect(bff.to('GET', '/api/hf/account').length, 'one read per press').toBe(2)
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the h2').toBe(
      headingOf(sec),
    ),
  )
})

test('33 E1.4: a Read again that fails again keeps the focus on the button', async () => {
  const { main } = await open({
    hfAccount: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('api-client-unavailable'))
  const again = within(sec).getByRole('button', { name: en('read-again') })
  again.focus()
  fireEvent.click(again)
  await waitFor(() =>
    expect(document.activeElement, 'the focus stays on Read again').toBe(again),
  )
})

test('33 E1.4: a press of Read again while its read runs sends nothing more', async () => {
  const second = deferred()
  const { bff, main } = await open({
    hfAccount: (() => {
      let n = 0
      return () =>
        ++n === 1
          ? reply(503, { key: 'client-unavailable', args: [] })
          : second.promise
    })(),
  })
  const sec = await section(main)
  await findText(sec, en('api-client-unavailable'))
  const again = within(sec).getByRole('button', { name: en('read-again') })
  fireEvent.click(again)
  fireEvent.click(again)
  await quiet(bff)
  expect(
    bff.to('GET', '/api/hf/account').length,
    'the first press read once, the second sent nothing',
  ).toBe(2)
})

// ── 33 E1.5: the page's own Read again ─────────────────────────────────────

test("33 E1.5: the page's own Read again reads the account again as well as the node", async () => {
  const { bff, main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  const page = within(main).getAllByRole('button', {
    name: en('read-again'),
  })[0]!
  fireEvent.click(page)
  await waitFor(() => {
    expect(bff.to('GET', '/api/node').length, 'the node read again').toBe(2)
    expect(
      bff.to('GET', '/api/hf/account').length,
      'the account read again',
    ).toBe(2)
  })
})

test('33 E1.5: an account re-read that fails keeps what the section shows', async () => {
  const second = deferred()
  let n = 0
  const { main } = await open({
    hfAccount: () => (++n === 1 ? account() : second.promise),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(
    within(main).getAllByRole('button', { name: en('read-again') })[0]!,
  )
  await act(async () => {
    second.resolve(reply(503, { key: 'client-unavailable', args: [] }))
  })
  expect(
    getText(sec, en('hf-connected', 'alice')),
    'the connected sentence is kept',
  ).toBeTruthy()
  expect(
    queryText(sec, en('hf-account-failed')),
    'no failed words in place of it',
  ).toBeNull()
})

test('33 E1.1: a node read that goes from failed to loaded does not remount the section: the open Disconnect confirm stays', async () => {
  let node = 0
  const { bff, main } = await open({
    node: () =>
      ++node === 1 ? reply(500, 'a manager detail') : reply(200, NODE),
    hfAccount: account(),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  await confirmOf(sec)
  fireEvent.click(
    within(main).getAllByRole('button', { name: en('read-again') })[0]!,
  )
  await within(main).findByRole('heading', {
    level: 2,
    name: en('node-engines'),
  })
  expect(
    within(main).getByRole('region', { name: en('hf-title') }),
    'the section is the one on the page before the read',
  ).toBe(sec)
  expect(
    within(sec).queryByRole('group'),
    'the confirm is still open',
  ).not.toBeNull()
  // The page's own Read again re-reads the account too (33 E1.5): the mount
  // read and that one, no read at the remount.
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/hf/account').length,
      'mount, then Read again',
    ).toBe(2),
  )
})

// ── 33 E1.6: Disconnect asks in place ──────────────────────────────────────

test('33 E1.6: Disconnect asks in place: the question, the verb Disconnect, Cancel focused, and no DELETE sent yet', async () => {
  const { bff, main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  expect(getText(group, en('hf-disconnect-ask'))).toBeTruthy()
  expect(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
    'the verb',
  ).toBeTruthy()
  await waitFor(() =>
    expect(document.activeElement, 'Cancel has the focus').toBe(
      within(group).getByRole('button', { name: en('confirm-cancel') }),
    ),
  )
  expect(bff.to('DELETE', '/api/hf/account').length, 'nothing sent').toBe(0)
})

test('33 E1.6: Cancel closes the confirm with no DELETE, and the focus returns to Disconnect', async () => {
  const { bff, main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  const disconnect = disconnectOf(sec)
  fireEvent.click(disconnect)
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-cancel') }),
  )
  await waitFor(() =>
    expect(within(sec).queryByRole('group'), 'the confirm is gone').toBeNull(),
  )
  expect(document.activeElement, 'the focus is back on Disconnect').toBe(
    disconnect,
  )
  expect(bff.to('DELETE', '/api/hf/account').length).toBe(0)
})

test('33 E1.6: Escape closes the confirm, and the focus returns to Disconnect', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  const disconnect = disconnectOf(sec)
  fireEvent.click(disconnect)
  const group = await confirmOf(sec)
  fireEvent.keyDown(group, { key: 'Escape', code: 'Escape' })
  await waitFor(() =>
    expect(within(sec).queryByRole('group'), 'the confirm is gone').toBeNull(),
  )
  expect(document.activeElement, 'the focus is back on Disconnect').toBe(
    disconnect,
  )
})

test('33 E1.6: while the disconnect runs both buttons of the confirm are aria-disabled, the group says so, and a second press sends nothing', async () => {
  const d = deferred()
  const { bff, main } = await open({
    hfAccount: account(),
    hfDisconnect: () => d.promise,
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  const verb = within(group).getByRole('button', { name: en('hf-disconnect') })
  fireEvent.click(verb)
  await findText(group, en('hf-disconnecting'))
  expect(verb.getAttribute('aria-disabled'), 'the verb is inert').toBe('true')
  expect(
    within(group)
      .getByRole('button', { name: en('confirm-cancel') })
      .getAttribute('aria-disabled'),
    'Cancel is inert',
  ).toBe('true')
  fireEvent.click(verb)
  await quiet(bff)
  expect(bff.to('DELETE', '/api/hf/account').length, 'one DELETE').toBe(1)
})

// ── 33 E1.7: the answer of Disconnect ──────────────────────────────────────

test('33 E1.7: a disconnect the manager confirms says the account is disconnected, reads again, and moves the focus to the section h2', async () => {
  const { bff, main } = await open({
    hfAccount: readsThen(
      account(),
      reply(200, { ...HF_ACCOUNT, configured: true }),
    ),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(sec, en('hf-disconnected'))
  expect(bff.to('DELETE', '/api/hf/account').length, 'one DELETE').toBe(1)
  await findText(sec, en('hf-none'))
  expect(bff.to('GET', '/api/hf/account').length, 're-read').toBe(2)
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the h2').toBe(
      headingOf(sec),
    ),
  )
})

test('33 E1.7: a disconnect Hugging Face did not confirm (revoked false) says so', async () => {
  const { main } = await open({
    hfAccount: readsThen(
      account(),
      reply(200, { ...HF_ACCOUNT, configured: true }),
    ),
    hfDisconnect: reply(200, { revoked: false }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(sec, en('hf-disconnected-not-revoked'))
})

test('33 E1.7: until the re-read lands the section shows no account: the none words, and not the name', async () => {
  const pending = held()
  const { main } = await open({
    hfAccount: (() => {
      let n = 0
      return (init?: RequestInit) =>
        ++n === 1 ? account().clone() : pending.answer(init)
    })(),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(sec, en('hf-disconnected'))
  expect(getText(sec, en('hf-none')), 'the none words').toBeTruthy()
  expect(
    queryText(sec, en('hf-connected', 'alice')),
    'the name is gone',
  ).toBeNull()
})

test('33 E1.7: a refused disconnect (503 client-unavailable) keeps the account, says the client words in an alert, and the verb is active again', async () => {
  const { main } = await open({
    hfAccount: account(),
    hfDisconnect: reply(503, { key: 'client-unavailable', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  const verb = within(group).getByRole('button', { name: en('hf-disconnect') })
  fireEvent.click(verb)
  expect((await within(group).findByRole('alert')).textContent).toBe(
    en('api-client-unavailable'),
  )
  expect(verb.getAttribute('aria-disabled'), 'active again').toBeNull()
  expect(
    getText(sec, en('hf-connected', 'alice')),
    'the account is kept',
  ).toBeTruthy()
})

test('33 E1.7: a disconnect that times out (504 client-timeout) says the write-timeout words and reads again', async () => {
  const { bff, main } = await open({
    hfAccount: account(),
    hfDisconnect: reply(504, { key: 'client-timeout', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  expect((await within(group).findByRole('alert')).textContent).toBe(
    en('write-timeout'),
  )
  await waitFor(() =>
    expect(bff.to('GET', '/api/hf/account').length, 'a re-read').toBe(2),
  )
})

test('33 E1.7: any other refusal of Disconnect (502 client-other) says the request-failed words', async () => {
  const { main } = await open({
    hfAccount: account(),
    hfDisconnect: reply(502, { key: 'client-other', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  expect((await within(group).findByRole('alert')).textContent).toBe(
    en('request-failed'),
  )
})

test('33 E1.7: a disconnect the manager refuses as not-administrator ends the session: the sign-in page', async () => {
  const { main } = await open({
    hfAccount: account(),
    hfDisconnect: reply(403, { key: 'session-not-administrator', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  const signedOut = screen.getByRole('main')
  await within(signedOut).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  expect(
    getText(signedOut, en('session-revoked')),
    'the notice of a session the manager refused',
  ).toBeTruthy()
})

// ── 33 E1: the review of the slice (Cancel, the newest read, status, configured) ──

/** The section's own status line: the paragraph outside the confirm group. */
function statusLine(sec: HTMLElement): HTMLElement {
  const el = sec.querySelector<HTMLElement>('p.boot-status')
  expect(el, 'the section has its status line').not.toBeNull()
  return el!
}

test('33 E1.7: Cancel while the disconnect runs does nothing, and the refusal that follows is shown', async () => {
  const d = deferred()
  const { bff, main } = await open({
    hfAccount: account(),
    hfDisconnect: () => d.promise,
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(group, en('hf-disconnecting'))
  fireEvent.click(getText(group, en('confirm-cancel')))
  await quiet(bff)
  expect(
    sec.querySelector('[role="group"]'),
    'the confirm is still open',
  ).not.toBeNull()
  expect(
    getText(group, en('hf-disconnecting')),
    'the status still says it runs',
  ).toBeTruthy()
  expect(bff.to('DELETE', '/api/hf/account').length, 'one DELETE').toBe(1)
  d.resolve(reply(503, { key: 'client-unavailable', args: [] }))
  expect((await within(group).findByRole('alert')).textContent).toBe(
    en('api-client-unavailable'),
  )
})

test('33 E1.2: a read sent before a disconnect that lands after its re-read does not bring the account back', async () => {
  const slow = deferred()
  let n = 0
  const { main } = await open({
    hfAccount: () => {
      n++
      if (n === 1) return account()
      if (n === 2) return slow.promise
      return reply(200, { ...HF_ACCOUNT, configured: true })
    },
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(getAllByRoleText(main, en('read-again'))[0]!)
  await waitFor(() => expect(n, 'the page read is in flight').toBe(2))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(sec, en('hf-none'))
  await act(async () => {
    slow.resolve(account())
  })
  expect(
    queryText(sec, en('hf-connected', 'alice')),
    'the stale read is dropped',
  ).toBeNull()
  expect(getText(sec, en('hf-none')), 'the none words stay').toBeTruthy()
})

test.each([
  ['missing', { ...HF_ACCOUNT, configured: undefined }],
  ['not a boolean', { ...HF_ACCOUNT, configured: 'yes' }],
])(
  '33 E1.4: a 200 whose configured is %s reads as failed: the failed words',
  async (_what, body) => {
    const { main } = await open({ hfAccount: reply(200, body) })
    const sec = await section(main)
    await findText(sec, en('hf-account-failed'))
  },
)

test('33 E1.7: after a 504 whose re-read shows no account, the status says the write-timeout words', async () => {
  const { main } = await open({
    hfAccount: readsThen(
      account(),
      reply(200, { ...HF_ACCOUNT, configured: true }),
    ),
    hfDisconnect: reply(504, { key: 'client-timeout', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(sec, en('hf-none'))
  expect(statusLine(sec).textContent, 'the status says the timeout').toBe(
    en('write-timeout'),
  )
})

function getAllByRoleText(main: HTMLElement, name: string): HTMLElement[] {
  return within(main).getAllByRole('button', { name })
}

// ── 33 E1.10 to E1.13: a read that cannot disconnect, the focus, the status ──

const CONNECTED = {
  ...HF_ACCOUNT,
  configured: true,
  connected: true,
  account: 'alice',
  state: 'ok',
}
const NOTHING = { ...HF_ACCOUNT, configured: true }

/** The bodies of successive reads, the last one for every read after them. */
function bodies(...list: Record<string, unknown>[]): () => Response {
  let n = 0
  return () => reply(200, list[Math.min(n++, list.length - 1)])
}

test('33 E1.10: a 504 whose re-read shows no account closes the confirm and drops its alert; the status keeps the timeout until a connected read; the connected read moves no focus into the section', async () => {
  const { main } = await open({
    hfAccount: bodies(CONNECTED, NOTHING, CONNECTED),
    hfDisconnect: reply(504, { key: 'client-timeout', args: [] }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(sec, en('hf-none'))
  expect(
    sec.querySelector('[role="group"]'),
    'the confirm is closed',
  ).toBeNull()
  expect(within(sec).queryByRole('alert'), 'the alert is gone').toBeNull()
  expect(
    statusLine(sec).textContent,
    'the status keeps the timeout until a connected read',
  ).toBe(en('write-timeout'))
  const again = getAllByRoleText(main, en('read-again'))[0]!
  fireEvent.click(again)
  await findText(sec, en('hf-connected', 'alice'))
  expect(sec.querySelector('[role="group"]'), 'no confirm').toBeNull()
  // The focus was in the confirm when it closed: it went to the h2 (33 E1.11)
  // and the connected read leaves it there.
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the h2').toBe(
      headingOf(sec),
    ),
  )
})

test("33 E1.10: the page's Read again that shows no account closes an open confirm, the focus goes to the h2; a later connected read leaves it there", async () => {
  const { main } = await open({
    hfAccount: bodies(CONNECTED, NOTHING, CONNECTED),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  await confirmOf(sec)
  const again = getAllByRoleText(main, en('read-again'))[0]!
  fireEvent.click(again)
  await findText(sec, en('hf-none'))
  await waitFor(() =>
    expect(
      sec.querySelector('[role="group"]'),
      'the confirm is closed',
    ).toBeNull(),
  )
  // The focus was in the confirm: the close sends it to the h2 (33 E1.11).
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the h2').toBe(
      headingOf(sec),
    ),
  )
  fireEvent.click(again)
  await findText(sec, en('hf-connected', 'alice'))
  expect(sec.querySelector('[role="group"]'), 'no confirm').toBeNull()
  expect(
    document.activeElement,
    'the later connected read leaves the focus on the h2',
  ).toBe(headingOf(sec))
})

test('33 E1.11: when the confirm closes with the focus inside it, the focus goes to the section h2', async () => {
  const d = deferred()
  const { main } = await open({
    hfAccount: bodies(CONNECTED, NOTHING),
    hfDisconnect: () => d.promise,
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await within(group).findByText(en('hf-disconnecting'))
  await waitFor(() =>
    expect(
      sec.contains(document.activeElement),
      'the focus is inside the confirm',
    ).toBe(true),
  )
  d.resolve(reply(504, { key: 'client-timeout', args: [] }))
  await findText(sec, en('hf-none'))
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the section h2').toBe(
      headingOf(sec),
    ),
  )
})

test('33 E1.11: when the confirm closes with the focus outside it, the focus stays where it is', async () => {
  const d = deferred()
  const { main } = await open({
    hfAccount: bodies(CONNECTED, NOTHING),
    hfDisconnect: () => d.promise,
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await within(group).findByText(en('hf-disconnecting'))
  const again = getAllByRoleText(main, en('read-again'))[0]!
  again.focus()
  d.resolve(reply(504, { key: 'client-timeout', args: [] }))
  await findText(sec, en('hf-none'))
  await waitFor(() =>
    expect(
      sec.querySelector('[role="group"]'),
      'the confirm is closed',
    ).toBeNull(),
  )
  expect(document.activeElement, 'the focus stays on the page Read again').toBe(
    again,
  )
})

test('33 E1.12: a read that shows an account again empties the section status', async () => {
  const { main } = await open({
    hfAccount: bodies(CONNECTED, NOTHING, CONNECTED),
    hfDisconnect: reply(200, { revoked: true }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await findText(sec, en('hf-disconnected'))
  fireEvent.click(getAllByRoleText(main, en('read-again'))[0]!)
  await findText(sec, en('hf-connected', 'alice'))
  expect(statusLine(sec).textContent, 'the status is emptied').toBe('')
})

test('33 E1.13: in the ok state the intro paragraph carries muted', async () => {
  const { main } = await open({ hfAccount: bodies(CONNECTED) })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  expect(
    getText(sec, en('hf-intro')).classList.contains('muted'),
    'the intro is muted',
  ).toBe(true)
})

// ── 33 E4: the instances download gated repos (M5g) ────────────────────────

// The listing-only limit, retired by E4: a literal, since EN no longer holds it.
const RETIRED_LIMIT =
  'Instances cannot download gated repos yet: only their list of files uses the account.'

test('33 E4.1: a connected account shows no listing-only limit', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  expect(
    queryText(sec, RETIRED_LIMIT),
    'the limit is gone in the ok state',
  ).toBeNull()
})

test('33 E4.1: an app id with no account shows no listing-only limit', async () => {
  const { main } = await open({
    hfAccount: reply(200, { ...HF_ACCOUNT, configured: true }),
  })
  const sec = await section(main)
  await findText(sec, en('hf-none'))
  expect(
    queryText(sec, RETIRED_LIMIT),
    'the limit is gone with no account',
  ).toBeNull()
})

test('33 E4.2: the intro of a connected account takes section 4 words, with the downloads and the start', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  expect(
    getText(sec, en('hf-intro')).textContent,
    'the intro names the downloads and the start',
  ).toContain('An instance takes it up when it starts.')
})

test('33 E4.2: the disconnect question says a running instance may be unable to download until it restarts', async () => {
  const { main } = await open({ hfAccount: account() })
  const sec = await section(main)
  await findText(sec, en('hf-connected', 'alice'))
  fireEvent.click(disconnectOf(sec))
  const group = await confirmOf(sec)
  expect(
    getText(group, en('hf-disconnect-ask')).textContent,
    'the question names the restart',
  ).toContain(
    'A running instance may be unable to download any model until it restarts.',
  )
})
