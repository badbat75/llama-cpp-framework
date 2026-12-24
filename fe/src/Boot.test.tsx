// Start at boot on the instance page (fe/briefs/01-server.md, slice 1c,
// section 4.6, criteria 45 to 45g, with 40, 43 to 43b, 46a and section 6):
// the checkbox field below the run controls, read once with the header,
// written at once by the signed-in session, its errors and a
// sign-in after a 401. The whole app renders against a fake bff (mocked
// fetch) on fake timers, as RunControls.test.tsx, so the idle poll is
// counted exactly; "1c.45a" is the brief's criterion 45a.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { StrictMode } from 'react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  before,
  deferred,
  en,
  fakeBff,
  INSTANCES,
  isHidden,
  navigate,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** Fake timers for the polls; setImmediate and microtasks stay real. */
function fakeClock() {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
}

/** Lets every answer and render that is due now land; the clock stays. */
async function flush() {
  await act(async () => {
    for (let i = 0; i < 20; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
  await flush()
}

/** The app at `hash` (an administrator by default), loaded. */
async function open(options: BffOptions = {}, hash = '#/instances/default') {
  fakeClock()
  startAt(hash)
  const bff = fakeBff(options)
  render(<App />)
  await flush()
  return { bff, main: screen.getByRole('main') }
}

/** The instance page with its header and Server profile section shown
 *  (17a.10: the form moved to the profile's page, the section took its place). */
async function loaded(options: BffOptions = {}) {
  const { bff, main } = await open(options)
  expect(
    within(main).queryByRole('heading', {
      level: 2,
      name: en('instance-profile-title'),
    }),
    'the Server profile section is shown',
  ).not.toBeNull()
  return { bff, main }
}

const BOOT = '/api/instances/default/boot'
const SERVER = '/api/profiles/server/default'

function bootReads(bff: ReturnType<typeof fakeBff>): number {
  return bff.to('GET', BOOT).length
}

function bootWrites(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.to('PUT', BOOT).map((c) => c.body)
}

function posts(bff: ReturnType<typeof fakeBff>): string[] {
  return bff.calls
    .filter((c) => c.method === 'POST' && c.path.startsWith('/api/instances'))
    .map((c) => c.path)
}

function bootGroup(main: HTMLElement): HTMLElement {
  return within(main).getByRole('group', { name: en('boot-label') })
}

function bootBox(main: HTMLElement): HTMLInputElement {
  return within(bootGroup(main)).getByRole('checkbox', {
    name: en('boot-toggle'),
  }) as HTMLInputElement
}

/** The field's status line: the one status of the group (45f). */
function bootStatus(main: HTMLElement): HTMLElement {
  const all = within(bootGroup(main)).queryAllByRole('status')
  expect(all, 'one status line in Start at boot').toHaveLength(1)
  return all[0]!
}

function bootAlerts(main: HTMLElement): string[] {
  return within(bootGroup(main))
    .queryAllByRole('alert')
    .map((a) => a.textContent ?? '')
}

function bootSignIns(main: HTMLElement): HTMLButtonElement[] {
  return within(bootGroup(main)).queryAllByRole('button', {
    name: en('session-sign-in'),
  }) as HTMLButtonElement[]
}

function aboutBoot(main: HTMLElement): HTMLButtonElement {
  return within(bootGroup(main)).getByRole('button', {
    name: `${en('field-about')} ${en('boot-label')}`,
  }) as HTMLButtonElement
}

/** The h2 of the section brief 16 slice 17a left in the form's place. */
function serverTitle(main: HTMLElement): HTMLElement {
  return within(main).getByRole('heading', {
    level: 2,
    name: en('instance-profile-title'),
  })
}

function button(main: HTMLElement, key: string): HTMLButtonElement {
  return within(main).getByRole('button', { name: en(key) })
}

/** The run status: the header's status outside Start at boot, outside the
 * Instance tags field (brief 15, section 3: its Action feedback is its own)
 * and outside the stale-state region (amended by 63 SL.8: that region is a
 * status too). */
function runStatus(main: HTMLElement): HTMLElement {
  const h2 = serverTitle(main)
  const boot = within(main).queryByRole('group', { name: en('boot-label') })
  const tags = within(main).queryByRole('group', {
    name: en('instance-tags-own'),
  })
  const all = within(main)
    .getAllByRole('status')
    .filter(
      (s) =>
        before(s, h2) &&
        !(boot?.contains(s) ?? false) &&
        !(tags !== null && before(tags, s) && before(s, h2)) &&
        s.closest('.stale-state') === null,
    )
  expect(all, 'one run status').toHaveLength(1)
  return all[0]!
}

/** The run alert's Sign in (43a), outside Start at boot. */
function runSignIn(main: HTMLElement): HTMLButtonElement {
  const boot = bootGroup(main)
  const all = within(main)
    .queryAllByRole('button', { name: en('session-sign-in') })
    .filter((b) => before(b, serverTitle(main)) && !boot.contains(b))
  expect(all, 'one run Sign in').toHaveLength(1)
  return all[0] as HTMLButtonElement
}

function h1(main: HTMLElement): HTMLElement {
  return within(main).getByRole('heading', { level: 1, name: 'default' })
}

function inactive(el: HTMLElement): boolean {
  return el.getAttribute('aria-disabled') === 'true'
}

/** Focuses `el` and clicks it, as a pointer, Enter or Space does. */
function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

function portBox(main: HTMLElement): HTMLInputElement {
  return within(
    within(main).getByRole('group', { name: 'Batch threads' }),
  ).getByRole('textbox', { name: 'Batch threads' })
}

/** Signs in as `user` in the open sign-in dialog. */
async function signInInDialog(user: string) {
  const d = screen.getByRole('dialog', { name: en('signin-title') })
  expect(dialogs.opened, 'opened with showModal()').toContain(d)
  type(within(d).getByRole('textbox', { name: en('signin-username') }), user)
  type(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    'hunter2',
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await flush()
  expect(screen.queryByRole('dialog'), 'the dialog closed').toBeNull()
}

const SESSION_ENDED = () => reply(401, { key: 'session-required', args: [] })

/** Boot answers: read `enabled` first, and `write` for every PUT. */
function boot(
  enabled: boolean,
  write?: (body: unknown, n: number) => Response | Promise<Response>,
  reread?: (n: number) => Response | Promise<Response>,
): BffOptions['boot'] {
  return {
    read: (_id, n) =>
      n === 1 || reread === undefined ? reply(200, { enabled }) : reread(n),
    write: write ? (body, _id, n) => write(body, n) : undefined,
  }
}

// ── Failure paths first: a failed read (45a) ────────────────────────────

// A failed read of the boot state: the answer, and the key whose text the
// field shows in place of the checkbox.
const BOOT_READ_FAILURES: [
  string,
  () => Response | Promise<Response>,
  string,
][] = [
  [
    '503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
    en('api-client-unavailable'),
  ],
  [
    '502 client-not-authorized',
    () => reply(502, { key: 'client-not-authorized', args: [] }),
    en('api-client-not-authorized'),
  ],
  [
    '404 client-no-instance',
    () => reply(404, { key: 'client-no-instance', args: [] }),
    en('boot-load-failed'),
  ],
  [
    '502 client-other',
    () => reply(502, { key: 'client-other', args: ['secret-detail'] }),
    en('boot-load-failed'),
  ],
  [
    '500 no key',
    () => reply(500, { error: 'secret-detail' }),
    en('boot-load-failed'),
  ],
  ['200 {}', () => reply(200, {}), en('boot-load-failed')],
  [
    '200 enabled a string',
    () => reply(200, { enabled: 'true' }),
    en('boot-load-failed'),
  ],
  ['200 null', () => reply(200, 'null'), en('boot-load-failed')],
  ['200 not json', () => reply(200, 'secret-detail'), en('boot-load-failed')],
  [
    'network',
    () => Promise.reject(new TypeError('secret-detail')),
    en('boot-load-failed'),
  ],
]

test.each(BOOT_READ_FAILURES)(
  '1c.45a: a failed read shows the legend, its About toggle and a plain paragraph by key in place of the checkbox, never the body: %s',
  async (what, read, text) => {
    const { main } = await loaded({ boot: { read } })
    const group = within(main).queryByRole('group', { name: en('boot-label') })
    expect(group, `${what}: the group is shown`).not.toBeNull()
    const g = within(group!)
    expect(g.queryByRole('checkbox'), `${what}: no checkbox`).toBeNull()
    const message = g.getByText(text)
    expect(message.tagName, `${what}: a paragraph`).toBe('P')
    expect(
      message.closest('[role="alert"], [role="status"]'),
      `${what}: not an alert nor a status`,
    ).toBeNull()
    // The legend's About toggle stays; no retry button (45a).
    expect(
      g.getAllByRole('button').map((b) => b.textContent?.trim()),
      `${what}: only the About toggle`,
    ).toEqual([`${en('field-about')} ${en('boot-label')}`])
    expect(document.body.textContent, what).not.toContain('secret-detail')
  },
)

test('1c.45a: until the read answers the field is not rendered; then the checkbox shows enabled', async () => {
  for (const enabled of [true, false]) {
    const gate = deferred()
    const { main } = await loaded({ boot: { read: () => gate.promise } })
    expect(button(main, 'run-start'), 'the header is shown').toBeTruthy()
    expect(
      within(main).queryByRole('group', { name: en('boot-label') }),
      `${enabled}: no group while the read runs`,
    ).toBeNull()
    expect(
      within(main).queryByRole('checkbox', { name: en('boot-toggle') }),
      `${enabled}: no checkbox while the read runs`,
    ).toBeNull()
    await act(async () => {
      gate.resolve(reply(200, { enabled }))
    })
    await flush()
    expect(bootBox(main).checked, String(enabled)).toBe(enabled)
    cleanup()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

test('1c.45a: read once when the header is shown, not polled; not read without a header; read again when the page opens again', async () => {
  const { bff, main } = await loaded()
  expect(bootReads(bff), 'one read at opening').toBe(1)
  await advance(5000)
  await advance(5000)
  await advance(5000)
  expect(bff.to('GET', '/api/instances').length, 'the idle poll ran').toBe(4)
  expect(bootReads(bff), 'not polled').toBe(1)
  // Opening the page again reads again. The excursion is the Overview: the
  // tiles read no boot at all (13 N.2), so a detour through '#/' adds nothing
  // to this count and the number stays this page's own. The tiles, and the
  // host read the shell adds to every page, are pinned in
  // HearthTilesBoot.test.tsx and NodeNav.test.tsx.
  navigate('#/')
  await flush()
  navigate('#/instances/default')
  await flush()
  expect(bootGroup(main)).toBeTruthy()
  expect(bootReads(bff)).toBe(2)
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()

  const missing = await open({}, '#/instances/ghost')
  expect(within(missing.main).queryByText(en('instance-gone'))).not.toBeNull()
  expect(missing.bff.to('GET', '/api/instances/ghost/boot')).toHaveLength(0)
  expect(
    within(missing.main).queryByRole('group', { name: en('boot-label') }),
  ).toBeNull()
})

// ── Who can change it (45b) ─────────────────────────────────────────────

// "Administrators only" (R3): 45b's user half went with the disabled box, so
// every signed-in session gets the same enabled box and writes with the same PUT.
test('1c.45b: a signed-in session gets the checkbox enabled, and a change shows the new value and sends PUT {enabled}', async () => {
  const { bff, main } = await loaded({ boot: boot(false) })
  const box = bootBox(main)
  expect(box.disabled, 'enabled').toBe(false)
  expect(inactive(box), 'not aria-disabled').toBe(false)
  press(bootBox(main))
  await flush()
  expect(bootBox(main).checked, 'the new value at once').toBe(true)
  expect(bootWrites(bff)).toEqual([{ enabled: true }])
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

test('1c.45b: an administrator gets the checkbox enabled', async () => {
  const { main } = await loaded()
  const box = bootBox(main)
  expect(box.disabled).toBe(false)
  expect(inactive(box)).toBe(false)
})

// ── Failure paths of the write (45e) ────────────────────────────────────

// A failed write: the answer, and the alert key the bar must show (never the
// body). The `en(...)` texts are what the strings file gives for that key.
const BOOT_WRITE_FAILURES: [
  string,
  () => Response | Promise<Response>,
  string,
][] = [
  [
    '403 client-not-authorized',
    () => reply(403, { key: 'client-not-authorized', args: [] }),
    en('api-client-not-authorized'),
  ],
  [
    '503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
    en('api-client-unavailable'),
  ],
  [
    '404 client-no-instance',
    () => reply(404, { key: 'client-no-instance', args: [] }),
    en('instance-gone'),
  ],
  [
    '502 client-service-failed',
    () =>
      reply(502, {
        key: 'client-service-failed',
        args: ['secret-detail'],
      }),
    en('api-client-service-failed'),
  ],
  [
    '502 client-other',
    () => reply(502, { key: 'client-other', args: ['secret-detail'] }),
    en('request-failed'),
  ],
  [
    '422 another key',
    () => reply(422, { key: 'secret-detail', args: [] }),
    en('request-failed'),
  ],
  ['500 not json', () => reply(500, 'secret-detail'), en('request-failed')],
  [
    'network',
    () => Promise.reject(new TypeError('secret-detail')),
    en('request-failed'),
  ],
  // A 2xx of another shape is a failure too (45d).
  ['200 {}', () => reply(200, {}), en('request-failed')],
  [
    '200 enabled a string',
    () => reply(200, { enabled: 'true' }),
    en('request-failed'),
  ],
  ['204', () => reply(204), en('request-failed')],
  ['200 not json', () => reply(200, 'secret-detail'), en('request-failed')],
]

test.each(BOOT_WRITE_FAILURES)(
  '1c.45e: a failed write shows its alert by key, never the body; status empty; the box shows the state read again: %s',
  async (what, write, text) => {
    // Read off; the change asks on; the read after the failure says on (set
    // elsewhere meanwhile), which the previous value (off) cannot give.
    const { bff, main } = await loaded({
      boot: boot(false, write, () => reply(200, { enabled: true })),
    })
    press(bootBox(main))
    await flush()
    expect(bootWrites(bff), what).toEqual([{ enabled: true }])
    expect(bootAlerts(main), what).toEqual([text])
    expect(bootStatus(main).textContent, `${what}: status empty`).toBe('')
    expect(bootReads(bff), `${what}: read again`).toBe(2)
    expect(bootBox(main).checked, `${what}: the state read again`).toBe(true)
    expect(inactive(bootBox(main)), `${what}: active again`).toBe(false)
    expect(document.activeElement, `${what}: focus stays`).toBe(bootBox(main))
    expect(bootSignIns(main), `${what}: no Sign in`).toEqual([])
    expect(document.body.textContent, what).not.toContain('secret-detail')
  },
)

test('1c.45e: while the read after a failure runs the box stays aria-disabled; when it fails the box shows its value before the change', async () => {
  for (const before_ of [false, true]) {
    const gate = deferred()
    const { bff, main } = await loaded({
      boot: boot(
        before_,
        () => reply(503, { key: 'client-unavailable', args: [] }),
        () => gate.promise,
      ),
    })
    press(bootBox(main))
    await flush()
    expect(bootReads(bff), String(before_)).toBe(2)
    expect(inactive(bootBox(main)), `${before_}: until the read answers`).toBe(
      true,
    )
    expect(bootBox(main).disabled, `${before_}: never disabled`).toBe(false)
    await act(async () => {
      gate.resolve(reply(503, { key: 'client-unavailable', args: [] }))
    })
    await flush()
    expect(bootBox(main).checked, `${before_}: the value before`).toBe(before_)
    expect(inactive(bootBox(main)), String(before_)).toBe(false)
    expect(bootAlerts(main), String(before_)).toEqual([
      en('api-client-unavailable'),
    ])
    expect(bootStatus(main).textContent, String(before_)).toBe('')
    cleanup()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

test('1c.45e, 43a: a 401 shows session-ended-retry and a Sign in after the alert, inside the group; the page stays signed in', async () => {
  const { bff, main } = await loaded({ boot: boot(false, SESSION_ENDED) })
  press(bootBox(main))
  await flush()
  expect(bootAlerts(main)).toEqual([en('session-ended-retry')])
  expect(bootStatus(main).textContent).toBe('')
  const signIns = bootSignIns(main)
  expect(signIns, 'one Sign in in the group').toHaveLength(1)
  const alert = within(bootGroup(main)).getByText(en('session-ended-retry'))
  expect(before(alert, signIns[0]!), 'Sign in after the alert').toBe(true)
  // The box shows the state read again, off.
  expect(bootReads(bff)).toBe(2)
  expect(bootBox(main).checked).toBe(false)
  // 36a's state: the banner, the nav and the page stay.
  const banner = screen.getByRole('banner')
  expect(banner.textContent).toContain(en('session-signed-in-as', 'alice'))
  expect(h1(main)).toBeTruthy()
  expect(
    within(main).getByRole('group', { name: en('boot-label') }),
    'the field is where it was',
  ).toBeTruthy()
  expect(within(main).queryByText(en('signin-required'))).toBeNull()
})

test('1c.45e, 43a: the boot Sign in opens the sign-in dialog; Escape and Cancel close it, focus back on it, alert kept, nothing sent', async () => {
  for (const how of ['Escape', 'Cancel']) {
    const { bff, main } = await loaded({ boot: boot(false, SESSION_ENDED) })
    press(bootBox(main))
    await flush()
    press(bootSignIns(main)[0]!)
    await flush()
    const d = screen.getByRole('dialog', { name: en('signin-title') })
    expect(d.tagName, `${how}: a native <dialog>`).toBe('DIALOG')
    expect(dialogs.opened, `${how}: opened with showModal()`).toContain(d)
    const user = within(d).getByRole('textbox', {
      name: en('signin-username'),
    })
    if (how === 'Escape') {
      fireEvent.keyDown(user, { key: 'Escape', code: 'Escape' })
    } else {
      fireEvent.click(
        within(d).getByRole('button', { name: en('signin-cancel') }),
      )
    }
    await flush()
    expect(screen.queryByRole('dialog'), how).toBeNull()
    expect(document.activeElement, `${how}: focus on the boot Sign in`).toBe(
      bootSignIns(main)[0],
    )
    expect(bootAlerts(main), how).toEqual([en('session-ended-retry')])
    expect(bff.to('POST', '/api/session'), how).toHaveLength(0)
    expect(bootWrites(bff), `${how}: nothing resent`).toHaveLength(1)
    cleanup()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

// ── A sign-in after the 401 (43b) ───────────────────────────────────────

test('1c.43b, 45e: the same administrator signs in again: the alert and Sign in go, focus on the checkbox, edits intact, nothing resent or read', async () => {
  const { bff, main } = await loaded({ boot: boot(false, SESSION_ENDED) })
  press(bootBox(main))
  await flush()
  press(bootSignIns(main)[0]!)
  await flush()
  await signInInDialog('alice')
  expect(bootAlerts(main)).toEqual([])
  expect(bootSignIns(main)).toEqual([])
  expect(document.activeElement).toBe(bootBox(main))
  expect(
    bff.to('GET', SERVER),
    '17a.10: this page reads no server file',
  ).toHaveLength(0)
  expect(bootReads(bff), 'no new boot read').toBe(2)
  expect(bootWrites(bff), 'nothing resent').toHaveLength(1)
})

// "Administrators only" (R3): 43b compares by `user` only, so the boot box
// follows no role: a sign-in as another user leaves it as it is, enabled, with
// no new read.
test('1c.43b: a sign-in as another user after a boot 401 leaves the box enabled, with no new read; focus on the h1', async () => {
  const { bff, main } = await loaded({
    boot: boot(false, SESSION_ENDED),
    signIn: () => reply(200, { user: 'carol' }),
  })
  press(bootBox(main))
  await flush()
  press(bootSignIns(main)[0]!)
  await flush()
  await signInInDialog('carol')
  expect(screen.getByRole('banner').textContent).toContain(
    en('session-signed-in-as', 'carol'),
  )
  expect(bootAlerts(main)).toEqual([])
  expect(bootSignIns(main)).toEqual([])
  expect(bootBox(main).disabled, 'enabled, as before the sign-in').toBe(false)
  expect(bootReads(bff), 'no new boot read').toBe(2)
  expect(document.activeElement).toBe(h1(main))
  expect(bootWrites(bff)).toHaveLength(1)
})

test('1c.43b: a sign-in as another user after a run 401 leaves the box enabled, without a new read; focus on the h1', async () => {
  const { bff, main } = await loaded({
    run: SESSION_ENDED,
    signIn: () => reply(200, { user: 'carol' }),
  })
  expect(bootBox(main).disabled, 'enabled before the sign-in').toBe(false)
  press(button(main, 'run-stop'))
  await flush()
  press(runSignIn(main))
  await flush()
  await signInInDialog('carol')
  expect(bootBox(main).disabled, 'enabled after the sign-in').toBe(false)
  expect(bootReads(bff), 'no new boot read').toBe(1)
  expect(document.activeElement).toBe(h1(main))
})

test('1c.43b: a sign-in from either Sign in ends both the run and the boot session-ended alerts; focus on the control of that dialog', async () => {
  for (const from of ['boot', 'run'] as const) {
    const { bff, main } = await loaded({
      run: SESSION_ENDED,
      boot: boot(false, SESSION_ENDED),
    })
    press(button(main, 'run-stop'))
    await flush()
    press(bootBox(main))
    await flush()
    expect(bootAlerts(main), from).toEqual([en('session-ended-retry')])
    expect(runSignIn(main), from).toBeTruthy()
    press(from === 'boot' ? bootSignIns(main)[0]! : runSignIn(main))
    await flush()
    await signInInDialog('alice')
    expect(bootAlerts(main), `${from}: boot alert gone`).toEqual([])
    expect(bootSignIns(main), from).toEqual([])
    const left = within(main)
      .queryAllByRole('alert')
      .filter((a) => before(a, serverTitle(main)))
    expect(left, `${from}: run alert gone`).toEqual([])
    expect(
      within(main).queryAllByRole('button', { name: en('session-sign-in') }),
      `${from}: no Sign in left in main`,
    ).toEqual([])
    expect(document.activeElement, from).toBe(
      from === 'boot' ? bootBox(main) : button(main, 'run-stop'),
    )
    expect(posts(bff), from).toHaveLength(1)
    expect(bootWrites(bff), from).toHaveLength(1)
    cleanup()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

test('1c.43b, 45e: a boot 401 that answers after a sign-in from the run Sign in still shows session-ended-retry and the boot Sign in; the box shows the value read again', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    run: SESSION_ENDED,
    // Read off; the change asks on; the read after the 401 says on.
    boot: boot(
      false,
      () => gate.promise,
      () => reply(200, { enabled: true }),
    ),
  })
  press(bootBox(main))
  await flush()
  expect(bootWrites(bff), 'the boot PUT is pending').toEqual([
    { enabled: true },
  ])
  // A run action gets a 401; the same administrator signs in again there.
  press(button(main, 'run-stop'))
  await flush()
  press(runSignIn(main))
  await flush()
  await signInInDialog('alice')
  expect(
    screen.getByRole('banner').textContent,
    'the same user, page kept',
  ).toContain(en('session-signed-in-as', 'alice'))
  expect(h1(main)).toBeTruthy()
  // Now the boot PUT answers 401: its alert is stamped when it arrives.
  await act(async () => {
    gate.resolve(SESSION_ENDED())
  })
  await flush()
  expect(bootAlerts(main), 'the boot alert shows').toEqual([
    en('session-ended-retry'),
  ])
  const signIns = bootSignIns(main)
  expect(signIns, 'one Sign in in the group').toHaveLength(1)
  const alert = within(bootGroup(main)).getByText(en('session-ended-retry'))
  expect(before(alert, signIns[0]!), 'Sign in after the alert').toBe(true)
  expect(bootStatus(main).textContent).toBe('')
  expect(bootReads(bff), 'read again after the 401').toBe(2)
  expect(bootBox(main).checked, 'the value read again').toBe(true)
  expect(inactive(bootBox(main)), 'active again').toBe(false)
})

test('1c.43b: a sign-in ends only session-ended alerts: a boot 503 alert stays after a sign-in from the run Sign in, the run alert goes', async () => {
  const { bff, main } = await loaded({
    run: SESSION_ENDED,
    boot: boot(false, () =>
      reply(503, { key: 'client-unavailable', args: [] }),
    ),
  })
  press(bootBox(main))
  await flush()
  expect(bootAlerts(main)).toEqual([en('api-client-unavailable')])
  press(button(main, 'run-stop'))
  await flush()
  expect(runSignIn(main)).toBeTruthy()
  press(runSignIn(main))
  await flush()
  await signInInDialog('alice')
  expect(bootAlerts(main), 'the boot 503 alert stays').toEqual([
    en('api-client-unavailable'),
  ])
  expect(bootSignIns(main), 'no boot Sign in').toEqual([])
  const runAlerts = within(main)
    .queryAllByRole('alert')
    .filter((a) => before(a, serverTitle(main)) && !bootGroup(main).contains(a))
  expect(runAlerts, 'the run alert is gone').toEqual([])
  expect(
    within(main).queryAllByRole('button', { name: en('session-sign-in') }),
    'no Sign in left in main',
  ).toEqual([])
  expect(bootWrites(bff), 'nothing resent').toHaveLength(1)
  expect(posts(bff), 'nothing resent').toHaveLength(1)
})

// ── The write (45c, 45d) ────────────────────────────────────────────────

test('1c.45c: a change shows the new value at once and sends PUT {enabled}; while it runs the box is aria-disabled, focus stays, a further click sends nothing, no text', async () => {
  for (const from of [false, true]) {
    const gate = deferred()
    const { bff, main } = await loaded({
      boot: boot(from, () => gate.promise),
    })
    const box = bootBox(main)
    press(box)
    await flush()
    expect(bootBox(main).checked, `${from}: the new value at once`).toBe(!from)
    expect(bootWrites(bff), String(from)).toEqual([{ enabled: !from }])
    expect(inactive(bootBox(main)), `${from}: aria-disabled`).toBe(true)
    expect(bootBox(main).disabled, `${from}: never disabled`).toBe(false)
    expect(document.activeElement, `${from}: focus stays`).toBe(bootBox(main))
    expect(bootStatus(main).textContent, `${from}: no text`).toBe('')
    expect(bootAlerts(main), String(from)).toEqual([])
    // A click (or Space, which clicks) while it runs changes nothing.
    press(bootBox(main))
    await flush()
    expect(bootWrites(bff), `${from}: no second PUT`).toHaveLength(1)
    expect(bootBox(main).checked, `${from}: unchanged`).toBe(!from)
    expect(document.activeElement, String(from)).toBe(bootBox(main))
    await act(async () => {
      gate.resolve(reply(200, { enabled: !from }))
    })
    await flush()
    expect(inactive(bootBox(main)), `${from}: active again`).toBe(false)
    cleanup()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  }
})

// The reply's `{enabled}` and the status it must show, over the value the read
// gave and the one the change asked.
const BOOT_REPLY_CASES: [boolean, boolean, string][] = [
  [false, true, en('boot-on')],
  [true, false, en('boot-off')],
  // The reply wins over the value asked.
  [false, false, en('boot-off')],
  [true, true, en('boot-on')],
]

test.each(BOOT_REPLY_CASES)(
  '1c.45d: a 2xx {enabled} sets the box from the reply and the status reads boot-on or boot-off: from %s, replied %s',
  async (from, replied, status) => {
    const what = `from ${from}, replied ${replied}`
    const { bff, main } = await loaded({
      boot: boot(from, () => reply(200, { enabled: replied })),
    })
    press(bootBox(main))
    await flush()
    expect(bootWrites(bff), what).toEqual([{ enabled: !from }])
    expect(bootBox(main).checked, what).toBe(replied)
    expect(bootStatus(main).textContent, what).toBe(status)
    expect(bootAlerts(main), what).toEqual([])
    expect(inactive(bootBox(main)), what).toBe(false)
    expect(bootReads(bff), `${what}: no read after a success`).toBe(1)
  },
)

test('1c.45d: under StrictMode a 2xx {enabled: true} still reads boot-on and the box is active again', async () => {
  fakeClock()
  startAt('#/instances/default')
  const bff = fakeBff({
    boot: boot(false, () => reply(200, { enabled: true })),
  })
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
  await flush()
  const main = screen.getByRole('main')
  press(bootBox(main))
  await flush()
  expect(bootWrites(bff)).toEqual([{ enabled: true }])
  expect(bootStatus(main).textContent).toBe(en('boot-on'))
  expect(inactive(bootBox(main)), 'not aria-disabled').toBe(false)
})

// ── Where its messages are (45f, 40) ────────────────────────────────────

test('1c.45f, 40: the field comes after the run messages, before the Server section; its status, alert and Sign in follow the checkbox inside the group', async () => {
  const { main } = await loaded({
    run: SESSION_ENDED,
    boot: boot(false, SESSION_ENDED),
  })
  const group = bootGroup(main)
  expect(before(runStatus(main), group), 'after the run status').toBe(true)
  expect(
    before(group, serverTitle(main)),
    'before the section 17a.10 left in the form place',
  ).toBe(true)
  expect(group.contains(runStatus(main)), 'not the run status').toBe(false)
  // The status is in the DOM before any change, empty.
  const status = bootStatus(main)
  expect(status.tagName).toBe('P')
  expect(status.textContent).toBe('')
  expect(before(bootBox(main), status), 'status after the checkbox').toBe(true)
  expect(bootAlerts(main), 'no alert until there is text').toEqual([])

  press(button(main, 'run-stop'))
  await flush()
  expect(before(runSignIn(main), group), 'after the run Sign in').toBe(true)
  press(bootBox(main))
  await flush()
  const alert = within(group).getByRole('alert')
  expect(alert.tagName).toBe('P')
  expect(before(bootStatus(main), alert), 'alert after the status').toBe(true)
  expect(before(alert, bootSignIns(main)[0]!), 'Sign in after the alert').toBe(
    true,
  )
})

test('1c.45f: the status and the alert go at the next change, and when the page is left', async () => {
  const gate = deferred()
  const { main } = await loaded({
    boot: boot(false, (_body, n) =>
      n === 1
        ? reply(200, { enabled: true })
        : n === 2
          ? reply(503, { key: 'client-unavailable', args: [] })
          : gate.promise,
    ),
  })
  press(bootBox(main))
  await flush()
  expect(bootStatus(main).textContent).toBe(en('boot-on'))
  press(bootBox(main))
  expect(bootStatus(main).textContent, 'status cleared at the change').toBe('')
  await flush()
  expect(bootAlerts(main)).toEqual([en('api-client-unavailable')])
  press(bootBox(main))
  expect(bootAlerts(main), 'alert cleared at the change').toEqual([])
  await act(async () => {
    gate.resolve(reply(200, { enabled: false }))
  })
  await flush()
  expect(bootStatus(main).textContent).toBe(en('boot-off'))
  navigate('#/')
  await flush()
  navigate('#/instances/default')
  await flush()
  expect(bootStatus(main).textContent, 'left and back: empty').toBe('')
})

test('1c.45e, 45f: a boot write that fails after the page was left sends nothing more: no read again, no other request', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({ boot: boot(false, () => gate.promise) })
  press(bootBox(main))
  await flush()
  expect(bootWrites(bff), 'the boot PUT is pending').toEqual([
    { enabled: true },
  ])
  navigate('#/nope')
  await flush()
  expect(
    within(main).queryByRole('group', { name: en('boot-label') }),
    'the page is gone',
  ).toBeNull()
  const reads = bootReads(bff)
  const sent = bff.calls.length
  await act(async () => {
    gate.resolve(reply(503, { key: 'client-unavailable', args: [] }))
  })
  await flush()
  expect(bootReads(bff), 'no boot read for a page that was left').toBe(reads)
  expect(
    bff.calls.slice(sent).map((c) => `${c.method} ${c.path}`),
    'no request at all',
  ).toEqual([])
})

// ── Not part of the Server form (45) ────────────────────────────────────

test('1c.45 (17a.10): a boot change on the instance page marks nothing: the page has no save bar of its own, no beforeunload, leaving asks nothing', async () => {
  const { bff, main } = await loaded()
  press(bootBox(main))
  await flush()
  expect(bootWrites(bff)).toHaveLength(1)
  expect(
    main.querySelector('.save-bar'),
    'the form, and with it the save bar, is on the profile page',
  ).toBeNull()
  expect(
    within(main).queryByRole('button', { name: en('save-button') }),
    'no Save',
  ).toBeNull()
  const e = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(e)
  expect(e.defaultPrevented, 'beforeunload not armed').toBe(false)
  const nav = screen.getByRole('navigation', { name: en('nav-label') })
  fireEvent.click(within(nav).getByRole('link', { name: 'coder' }))
  await flush()
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(dialogs.opened, 'no dialog opened').toEqual([])
  expect(
    within(main).queryByRole('heading', { level: 1, name: 'coder' }),
    'the link was followed',
  ).not.toBeNull()
})

test('1c.45 (17a.7): a Save on the server profile page sends the form only: revision and values, no boot key, and no boot write of the instance', async () => {
  // The boot field stayed on the instance page (17a.10) and the form moved
  // here, so what is left of 45 is that the two never travel together.
  const { bff, main } = await loadedProfile()
  type(portBox(main), '18')
  fireEvent.click(button(main, 'save-button'))
  await flush()
  const saves = bff.to('PUT', SERVER)
  expect(saves, 'the save of the profile page').toHaveLength(1)
  const values = (saves[0]!.body as { values: Record<string, unknown> }).values
  expect(values.ThreadsBatch).toBe(18)
  expect(
    Object.keys(values).filter((k) => /boot|enabled/i.test(k)),
    'no boot value in the save',
  ).toEqual([])
  expect(
    Object.keys(saves[0]!.body as object).sort(),
    'only revision and values',
  ).toEqual(['revision', 'values'])
  expect(
    bff.to('PUT', BOOT),
    'the boot state is never written from here',
  ).toHaveLength(0)
})

/** The server profile page, with its form shown, on fake timers. */
async function loadedProfile() {
  fakeClock()
  startAt('#/profiles/server/default')
  const bff = fakeBff()
  render(<App />)
  // Under the fake clock a findBy never resolves: the flush lands the reads
  // due now, then the look is synchronous.
  await flush()
  const main = screen.getByRole('main')
  within(main).getByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  return { bff, main }
}

// ── Names and keyboard (45, 46a, section 6) ─────────────────────────────

test('1c.45, 6: group "Start at boot" with button "About Start at boot", which shows the hint, and checkbox "start llama-server when the system starts"', async () => {
  const { main } = await loaded()
  const group = bootGroup(main)
  const about = aboutBoot(main)
  expect(about.tagName).toBe('BUTTON')
  expect(about.getAttribute('aria-expanded')).toBe('false')
  // One line since the web UI is for administrators only: no trailing line
  // break, no "Changing it needs an administrator."
  const hint = en('boot-hint')
  expect(hint).not.toContain('\n')
  expect(isHidden(within(group).queryByText(hint))).toBe(true)
  fireEvent.click(about)
  expect(about.getAttribute('aria-expanded')).toBe('true')
  expect(isHidden(within(group).queryByText(hint))).toBe(false)
  expect(group.textContent).not.toContain('needs an administrator')
  expect(before(about, bootBox(main)), 'About before the checkbox').toBe(true)
  expect(bootBox(main).type).toBe('checkbox')
})

/** The elements Tab reaches in main, in DOM order. */
function tabbable(main: HTMLElement): HTMLElement[] {
  return [
    ...main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el),
  )
}

test('1c.46a: Tab goes the display name pencil, Start, Stop, Restart, the run Sign in, About Start at boot, the checkbox, the boot Sign in, About Instance tags, Add tag, then the Instance profile link, its switch and its button', async () => {
  const { main } = await loaded({
    run: SESSION_ENDED,
    boot: boot(false, SESSION_ENDED),
    // 17a.10: the section names the profile the instance runs, so the fixture
    // has to name one for the link to exist.
    instances: [
      { ...INSTANCES[0]!, instanceProfile: 'default' },
      INSTANCES[1]!,
    ],
    instanceProfiles: [
      { id: 'default', server: 'default', models: [], usedBy: ['default'] },
      { id: 'coder', server: 'default', models: [], usedBy: [] },
    ],
  })
  // 17a.10: the form is gone from this page, so the last stops are the section
  // that took its place: the link of the profile the instance runs, then the
  // 17d.6a switch to another one (the fake's pool has `default` free, so the
  // select and its button are there).
  const profileLink = within(main).getByRole('link', {
    name: en('instance-profile-open'),
  })
  const profileSelect = within(main).getByRole('combobox', {
    name: en('instance-profile-switch-label'),
  })
  const profileSwitch = within(main).getByRole('button', {
    name: en('instance-profile-switch'),
  })
  // Brief 12, section 5, as brief 15 section 3 leaves it: the tags field
  // follows Start at boot, so its stops come before the Server form's first
  // field. This fixture's instance has no tags, so the field has its About
  // toggle and the + alone.
  const tagsAbout = within(main).getByRole('button', {
    name: `${en('field-about')} ${en('instance-tags-own')}`,
  })
  const tagAdd = within(main).getByRole('button', {
    name: en('instance-tag-add'),
  })
  // 17f2.8: the display name pencil is the page's first stop, before Start.
  const pencil = within(main).getByRole('button', {
    name: en('instance-name-edit'),
  })
  // 23 A7.1: the back link to the Overview is the first stop of the page.
  const back = within(main).getByRole('link', { name: en('instance-back') })
  // 120 FU120.6: the Show log link is on the state line, before the run buttons.
  const showLog = within(main).getByRole('link', {
    name: `${en('instance-show-log')} ${en('logs-opens-window')}`,
  })
  // 138 SP138.21: the Speeds section's link and switch stand before Tags.
  // A findBy never resolves under the fake clock.
  await flush()
  within(main).getByRole('switch', { name: en('node-usage-live') })
  const speedsStops = (root: HTMLElement): [string, HTMLElement][] => [
    ['Speed history', root.querySelector<HTMLElement>('a[href="#/speeds"]')!],
    [
      'Live updates',
      within(root).getByRole('switch', { name: en('node-usage-live') }),
    ],
  ]
  const names = (expected: [string, HTMLElement][]) => {
    const map = new Map(expected.map(([n, el]) => [el as Element, n]))
    return tabbable(main)
      .slice(0, expected.length)
      .map((el) => map.get(el) ?? el.outerHTML)
  }
  let expected: [string, HTMLElement][] = [
    ['Overview back link', back],
    ['Edit display name', pencil],
    ['Show log', showLog],
    ['Start', button(main, 'run-start')],
    ['Stop', button(main, 'run-stop')],
    ['Restart', button(main, 'run-restart')],
    ['About Start at boot', aboutBoot(main)],
    ['Start at boot', bootBox(main)],
    ...speedsStops(main),
    ['About Instance tags', tagsAbout],
    ['Add tag', tagAdd],
    ['Instance profile switch', profileSelect],
    ['Instance profile switch button', profileSwitch],
    ['Instance profile open link', profileLink],
  ]
  expect(names(expected)).toEqual(expected.map(([n]) => n))

  press(button(main, 'run-stop'))
  await flush()
  press(bootBox(main))
  await flush()
  expected = [
    ['Overview back link', back],
    ['Edit display name', pencil],
    ['Show log', showLog],
    ['Start', button(main, 'run-start')],
    ['Stop', button(main, 'run-stop')],
    ['Restart', button(main, 'run-restart')],
    ['run Sign in', runSignIn(main)],
    ['About Start at boot', aboutBoot(main)],
    ['Start at boot', bootBox(main)],
    ['boot Sign in', bootSignIns(main)[0]!],
    ...speedsStops(main),
    ['About Instance tags', tagsAbout],
    ['Add tag', tagAdd],
    ['Instance profile switch', profileSelect],
    ['Instance profile switch button', profileSwitch],
    ['Instance profile open link', profileLink],
  ]
  expect(names(expected)).toEqual(expected.map(([n]) => n))
})

test('1c.46a, 45c: the checkbox stays in the Tab sequence while its write runs', async () => {
  const gate = deferred()
  const { main } = await loaded({ boot: boot(false, () => gate.promise) })
  press(bootBox(main))
  await flush()
  expect(inactive(bootBox(main))).toBe(true)
  expect(tabbable(main)).toContain(bootBox(main))
})

// The user's tab path (the box in it, not out of it) is "6: Tab goes ..." in
// InstancePage.test.tsx, which runs for every signed-in session.

test('GW10.14 (GW6a): a 409 exclusive-group-boot says what holds the boot and leaves the box off', async () => {
  const { main } = await loaded({
    boot: {
      read: () => reply(200, { enabled: false }),
      write: () =>
        reply(409, {
          key: 'exclusive-group-boot',
          args: ['Qwen fast', 'gpu'],
        }),
    },
  })
  fireEvent.click(bootBox(main))
  await flush()
  expect(bootAlerts(main)).toEqual([
    'Not changed: Qwen fast takes turns with this instance and already starts with the system. Turn that off first.',
  ])
  expect(bootBox(main).checked).toBe(false)
})
