// The restart offer and the instance's server profile switch (fe/briefs/16-server-profiles-and-instances.md,
// slice 17d, as its "17d check (2026-11-26)" amends it: 17d.1a, 17d.2a, 17d.3a,
// 17d.4a, 17d.5b, 17d.6a, 17d.7a and 17d.9a replace 17d.1, 17d.2, 17d.3, 17d.4,
// 17d.5, 17d.6, 17d.7 and 17d.9, and win). The offer is the row of secondary
// Restart buttons a save or a switch leaves where the change needs a restart to
// apply: inside the sticky Save bar on the model and server profile pages, above
// the table on the Models list, and nowhere on the instance page, whose head
// carries its own Restart (17d.6a, 17e.7a). The instance page's Server profile
// switch (17d.6a, 17d.7a, 17d.8) went with brief 26.13; its Instance profile
// section is pinned in InstanceProfiles5.test.tsx. The server profile save
// answers a list of running instance ids since the IP6f ruling (26.16).
// The whole app renders against the fake bff (mocked fetch).
//
// The names the offer fills its texts with are the display names the app shows
// (22 D4.37, built by `instanceName` of test/bff.ts), read from the app's own
// instance list; an id the list lacks shows as the id (17d.1a).
//
// What jsdom cannot see is left to the designer's `fe/ux` run of the
// `instance-server-switch` and `model-profiles-restart-offer` states: the offer's
// buttons wrapping one per line at 320 px and 200 % text with no sideways scroll
// (17d.10), and the switch's long option cut after the id (17c.11a).
//
// The 17d review's defects are pinned by the tests ending with its label: D2
// (the focus does not come back to the offer's button after its Sign in's
// dialog) by one test per place the offer lives, each signing in THROUGH the
// dialog; D1 (the offer's buttons are not laid out as the run row's: the icon
// touches the words) by the cascade test of the Models list section, read off
// the sheet; the Models list carry-over (the offer's own status line and alert
// surviving the next switch's answer) by the two tests of that section; and
// the review's adviser note 1, as its re-check's D3 amends it (the switch's
// button sits in its select's `.field-control` after the select, at its own
// width, with the select's hint after the button) by the layout test of the
// instance page section.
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
  instanceName,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

/** The `rotate-cw` icon of the run row's Restart (Icon.tsx): its second
 *  stroke, the one no other icon carries. */
const ROTATE_CW = 'M21 3v5h-5'

/** The instances of every test: one with a label, one with a port (the auto
 *  name), one stopped with neither. */
const INSTANCES: Instance[] = [
  {
    id: 'default',
    engine: 'llama.cpp',
    state: 'active',
    label: 'Coding assistant',
  },
  { id: 'coder', engine: 'llama.cpp', state: 'inactive', port: 8580 },
  { id: 'embed', engine: 'llama.cpp', state: 'inactive' },
]

/** The name the app shows for one of them (22 D4.37). */
const NAME = {
  default: instanceName(INSTANCES[0]!),
  coder: instanceName(INSTANCES[1]!),
  embed: instanceName(INSTANCES[2]!),
}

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

// ── Helpers every group shares ──────────────────────────────────────────

/** An element's text, with the page's runs of whitespace folded. */
function text(el: Element): string {
  return (el.textContent ?? '').replace(/\s+/g, ' ').trim()
}

function inactive(el: HTMLElement): boolean {
  return (
    (el as HTMLButtonElement).disabled ||
    el.getAttribute('aria-disabled') === 'true'
  )
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The offer's buttons on screen, in DOM order: every button whose name is
 *  `restart-offer-button` filled with a name. */
function offerButtons(root: HTMLElement): HTMLButtonElement[] {
  return within(root).queryAllByRole('button', {
    name: /^Restart /,
  }) as HTMLButtonElement[]
}

/** The elements of `root` whose whole text is `wanted`, the deepest ones: a name
 *  inside a link splits the sentence over text nodes, so a text query no longer
 *  finds it (118 RC118.3). */
function wholeAll(
  root: HTMLElement,
  wanted: string,
  selector = '*',
): HTMLElement[] {
  const norm = (el: Element) =>
    (el.textContent ?? '').replace(/\s+/g, ' ').trim()
  return [...root.querySelectorAll<HTMLElement>(selector)].filter(
    (el) =>
      norm(el) === wanted && ![...el.children].some((c) => norm(c) === wanted),
  )
}

/** The links of an element: their text and href, in order. */
function linksOf(el: Element): [string, string | null][] {
  return [...el.querySelectorAll('a')].map((a) => [
    a.textContent ?? '',
    a.getAttribute('href'),
  ])
}

/** The `role="status"` line holding `text`. */
function statusOf(root: HTMLElement, text: string): HTMLElement {
  const el = wholeAll(root, text)[0]
  expect(el, `${text}: found by its whole text`).toBeTruthy()
  const line = el!.closest('[role="status"]')
  expect(line, `${text}: in a role="status" line`).not.toBeNull()
  return line as HTMLElement
}

/** The alert place holds `text` (exact), as a role="alert" of its own. */
function alertOf(root: HTMLElement, text: string): HTMLElement {
  const el = within(root).getByText(text)
  const alert = el.closest('[role="alert"]')
  expect(alert, `${text}: in a role="alert"`).not.toBe(null)
  return alert as HTMLElement
}

/** The offer's button for one instance, by the name it shows. */
function offerButton(root: HTMLElement, name: string): HTMLButtonElement {
  return within(root).getByRole('button', {
    name: en('restart-offer-button', name),
  }) as HTMLButtonElement
}

/** Signs in through the dialog a Sign in opened, as the user does: the
 *  username, the password, Sign in. The fake answers the same user, so the
 *  page stays (App's `renewed`), and the dialog closes. */
async function signInInDialog(user = 'alice') {
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  expect(dialogs.opened, 'opened with showModal()').toContain(d)
  type(within(d).getByRole('textbox', { name: en('signin-username') }), user)
  type(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    'hunter2',
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() =>
    expect(screen.queryByRole('dialog'), 'the dialog closed').toBeNull(),
  )
}

/** Every button of the offer carries the run row's `rotate-cw` icon (17d.1a). */
function expectRotateIcons(buttons: HTMLButtonElement[]) {
  for (const b of buttons)
    expect(
      b.querySelector(`svg path[d="${ROTATE_CW}"]`),
      `${text(b)}: the rotate-cw icon`,
    ).not.toBeNull()
}

// ── The sheet, read for the cascade (17d review D1) ──────────────────────
//
// jsdom applies no CSS, so the offer's button rules are read off the sheet the
// way `Instances17c.test.tsx` reads the run row's: comments dropped, the rules
// from the brace balance, the nesting from the balance before the selector, the
// specificity from the part's compounds. The reader is a local copy, because a
// test file imports no other test file.

// ── The model profile page (17d.4, 17d.4a) ─────────────────────────────

const MODEL = 'Qwen3-27B'
const MODEL_PUT = `/api/profiles/model/${MODEL}`
const POOLING = en('model-profile-pooling')

/** The model profile page, loaded, with `values` and the save's `answer`. */
async function modelPage(options: BffOptions = {}) {
  cleanup()
  startAt(`#/profiles/model/${MODEL}`)
  const bff = fakeBff({
    instances: INSTANCES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {},
          { revision: 'r1', values: { embeddings: 'true', pooling: 'mean' } },
        ),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await within(main).findByRole('button', { name: en('save-button') })
  return { bff, main }
}

/** The Save bar. */
function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the sticky Save bar').toBeTruthy()
  return el as HTMLElement
}

/** The bar's own status line (the offer adds a status of its own inside the
 *  bar, so the bar's line is picked by its class, not by counting). */
function barStatus(main: HTMLElement): HTMLElement {
  const all = within(bar(main)).queryAllByRole('status', {
    hidden: true,
  })
  const line = all.filter((s) => s.classList.contains('save-status'))
  expect(line, 'the bar has its one status line').toHaveLength(1)
  return line[0]!
}

function pick(main: HTMLElement, label: string, value: string) {
  fireEvent.change(within(main).getByRole('combobox', { name: label }), {
    target: { value },
  })
}

/** The alerts of the Save bar, with the text each shows: the bar holds the
 *  offer's alert as a row of its own (17d.3a), so the offer's words are read
 *  here, and their absence is the offer's alert gone. */
function barAlerts(main: HTMLElement): string[] {
  return within(bar(main))
    .queryAllByRole('alert')
    .map((a) => text(a))
}

/** The Sign in buttons of the Save bar, outside any dialog. */
function barSignIns(main: HTMLElement): HTMLButtonElement[] {
  return (
    within(bar(main)).queryAllByRole('button', {
      name: en('session-sign-in'),
    }) as HTMLButtonElement[]
  ).filter((b) => b.closest('dialog') === null)
}

function saveButton(main: HTMLElement): HTMLButtonElement {
  return within(main).getByRole('button', {
    name: en('save-button'),
  }) as HTMLButtonElement
}

/** Saves and waits for the n-th PUT of this model profile. */
async function saveModel(
  main: HTMLElement,
  bff: ReturnType<typeof fakeBff>,
  n = 1,
) {
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', MODEL_PUT)).toHaveLength(n))
  await waitFor(() =>
    expect(text(barStatus(main)), 'the save answered').not.toBe(
      en('save-saving'),
    ),
  )
}

/** Edits Pooling and saves, the save answering `answer`. */
async function modelSave(
  answer: NonNullable<BffOptions['modelProfileSave']>,
  options: BffOptions = {},
) {
  const { bff, main } = await modelPage({
    modelProfileSave: answer,
    ...options,
  })
  pick(main, POOLING, 'rank')
  await saveModel(main, bff)
  return { bff, main }
}

test('16 17d.4a, 17d.1a: a save answering restart ids says save-saved-restart-ids with the display names, and the offer is a row of the Save bar under its buttons, one secondary button per instance with the rotate-cw icon', async () => {
  const { main } = await modelSave(() =>
    reply(200, {
      revision: 'r2',
      running: true,
      restart: ['default', 'coder'],
    }),
  )
  expect(text(barStatus(main)), 'the names, joined by ", "').toBe(
    en('save-saved-restart-ids', `${NAME.default}, ${NAME.coder}`),
  )
  const buttons = offerButtons(main)
  expect(
    buttons.map((b) => text(b)),
    'one button per id, in the reply order',
  ).toEqual([
    en('restart-offer-button', NAME.default),
    en('restart-offer-button', NAME.coder),
  ])
  expectRotateIcons(buttons)
  for (const b of buttons)
    expect(
      b.closest('.save-bar'),
      `${text(b)}: a row of the bar`,
    ).not.toBeNull()
  // 17d.9a: the offer follows the bar's status and its buttons, before the
  // page's content.
  const actions = bar(main).querySelector('.save-actions')
  expect(actions, 'the bar has its buttons').not.toBeNull()
  expect(before(actions!, buttons[0]!), 'the offer is after the buttons').toBe(
    true,
  )
  expect(
    buttons.every((b) => b.getAttribute('aria-disabled') !== 'true'),
    'the offer can be used at once',
  ).toBe(true)
})

test('16 17d.9: an offer appearing moves no focus: it stays on the Save button that was used', async () => {
  const { bff, main } = await modelPage({
    modelProfileSave: () =>
      reply(200, { revision: 'r2', running: true, restart: ['default'] }),
  })
  const button = saveButton(main)
  button.focus()
  pick(main, POOLING, 'rank')
  await saveModel(main, bff)
  expect(offerButtons(main), 'the offer is there').toHaveLength(1)
  expect(document.activeElement, 'nothing took the focus').toBe(button)
})

test('16 17d.1a (28 ruling 1): an id the app’s instance list lacks is named instance-unnamed, in the button and in the status line, never as the id', async () => {
  const { main } = await modelSave(() =>
    reply(200, { revision: 'r2', running: true, restart: ['ghost'] }),
  )
  expect(text(barStatus(main)), 'the name, unread').toBe(
    en('save-saved-restart-ids', en('instance-unnamed')),
  )
  expect(
    offerButtons(main).map((b) => text(b)),
    'the button names the instance unnamed',
  ).toEqual([en('restart-offer-button', en('instance-unnamed'))])
})

test('16 17d.2, 17d.1a: a click sends POST restart for that id, every button of the offer is aria-disabled and the status reads restart-offer-running with the name, and the 204 leaves restart-offer-sent', async () => {
  const gate = deferred()
  const { bff, main } = await modelSave(
    () =>
      reply(200, {
        revision: 'r2',
        running: true,
        restart: ['default', 'coder'],
      }),
    { run: (action) => (action === 'restart' ? gate.promise : reply(204)) },
  )
  const buttons = offerButtons(main)
  const first = offerButton(main, NAME.default)
  press(first)
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  expect(bff.to('POST', '/api/instances/coder/restart'), 'one id').toHaveLength(
    0,
  )
  expect(
    buttons.map((b) => inactive(b)),
    'every button of the offer is switched off while it runs',
  ).toEqual([true, true])
  expect(text(statusOf(main, en('restart-offer-running', NAME.default)))).toBe(
    en('restart-offer-running', NAME.default),
  )
  gate.resolve(reply(204))
  await waitFor(() =>
    expect(
      text(statusOf(main, en('restart-offer-sent', NAME.default))),
      'the sent line',
    ).toBe(en('restart-offer-sent', NAME.default)),
  )
  expect(
    linksOf(statusOf(main, en('restart-offer-sent', NAME.default))),
    'the sent line names the instance as a link (118 RC118.1)',
  ).toEqual([[NAME.default, '#/instances/default']])
  expect(
    offerButtons(main).map((b) => text(b)),
    'the sent instance’s button goes, the other stays (56 RO.1)',
  ).toEqual([en('restart-offer-button', NAME.coder)])
  expect(
    offerButtons(main).map((b) => inactive(b)),
    'the remaining button works again',
  ).toEqual([false])
})

test('16 17d.2a: a restart answered 504 client-timeout shows write-timeout and the instances list is read again', async () => {
  const { bff, main } = await modelSave(
    () => reply(200, { revision: 'r2', running: true, restart: ['default'] }),
    {
      run: () => reply(504, { key: 'client-timeout', args: [] }),
    },
  )
  const reads = bff.to('GET', '/api/instances').length
  press(offerButton(main, NAME.default))
  await waitFor(() =>
    expect(text(alertOf(main, en('write-timeout')))).toBe(en('write-timeout')),
  )
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/instances').length,
      'the list read again (17f.10)',
    ).toBeGreaterThan(reads),
  )
})

test('16 17d.2: a restart refused instance-no-model-profiles says api-instance-no-model-profiles with the name', async () => {
  const { main } = await modelSave(
    () => reply(200, { revision: 'r2', running: true, restart: ['coder'] }),
    {
      run: () =>
        reply(409, { key: 'instance-no-model-profiles', args: ['coder'] }),
    },
  )
  press(offerButton(main, NAME.coder))
  await waitFor(() =>
    expect(
      text(alertOf(main, en('api-instance-no-model-profiles', NAME.coder))),
    ).toBe(en('api-instance-no-model-profiles', NAME.coder)),
  )
})

test('16 17d.2: a restart answered 401 shows the session alert and a Sign in after it, the focus back on the button clicked', async () => {
  const { main } = await modelSave(
    () => reply(200, { revision: 'r2', running: true, restart: ['default'] }),
    { run: () => reply(401, { key: 'session-required', args: [] }) },
  )
  const button = offerButton(main, NAME.default)
  press(button)
  await waitFor(() =>
    expect(text(alertOf(main, en('session-ended-retry')))).toBe(
      en('session-ended-retry'),
    ),
  )
  const signIn = within(bar(main)).getByRole('button', {
    name: en('session-sign-in'),
  })
  expect(
    before(alertOf(main, en('session-ended-retry')), signIn),
    'the Sign in after the alert',
  ).toBe(true)
  expect(document.activeElement, 'the focus back on the button').toBe(button)
})

test('16 17d.2 (17d review D2): on the model profile page, signing in through the offer’s dialog puts the focus back on the restart button that was clicked, and the offer’s session alert and its Sign in are gone', async () => {
  const { main } = await modelSave(
    () => reply(200, { revision: 'r2', running: true, restart: ['default'] }),
    { run: () => reply(401, { key: 'session-required', args: [] }) },
  )
  const button = offerButton(main, NAME.default)
  press(button)
  await waitFor(() =>
    expect(text(alertOf(main, en('session-ended-retry')))).toBe(
      en('session-ended-retry'),
    ),
  )
  press(within(bar(main)).getByRole('button', { name: en('session-sign-in') }))
  await signInInDialog()
  expect(barAlerts(main), 'the offer’s session alert is gone').toEqual([])
  expect(barSignIns(main), 'and its Sign in').toEqual([])
  expect(
    document.activeElement,
    'the focus back on the restart button clicked',
  ).toBe(button)
})

test('16 17d.4: running true with restart [] keeps save-saved-restart and shows no offer, and running false says save-saved', async () => {
  const running = await modelSave(() =>
    reply(200, { revision: 'r2', running: true, restart: [] }),
  )
  await waitFor(() =>
    expect(text(barStatus(running.main))).toBe(en('save-saved-restart')),
  )
  expect(offerButtons(running.main), 'no id to offer: no button').toEqual([])
  const stopped = await modelSave(() =>
    reply(200, { revision: 'r2', running: false, restart: [] }),
  )
  await waitFor(() =>
    expect(text(barStatus(stopped.main))).toBe(en('save-saved')),
  )
  expect(offerButtons(stopped.main)).toEqual([])
})

test('16 17d.4a: an edit removes the offer, and the next save answers its own', async () => {
  // The save answers by the call: the first leaves a restart id, the second
  // leaves none, so what the second shows is its own answer and not the echo
  // of the first (17d.4a).
  const { bff, main } = await modelSave((_body, _id, n) =>
    n === 1
      ? reply(200, { revision: 'r2', running: true, restart: ['default'] })
      : reply(200, { revision: 'r3', running: false, restart: [] }),
  )
  expect(offerButtons(main)).toHaveLength(1)
  pick(main, POOLING, 'mean')
  expect(offerButtons(main), 'the edit answers the offer').toEqual([])
  await saveModel(main, bff, 2)
  expect(offerButtons(main), 'the second save left no restart id').toEqual([])
  expect(text(barStatus(main))).toBe(en('save-saved'))
})

// ── The server profile page (17d.3, 17d.3a) ────────────────────────────

const SERVER_PUT = '/api/profiles/server/default'

/** The server profile page of `default`, loaded, with the save's `answer`. */
async function serverPage(options: BffOptions = {}) {
  cleanup()
  startAt('#/profiles/server/default')
  const bff = fakeBff({ instances: INSTANCES, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  await within(main).findByRole('button', { name: en('save-button') })
  return { bff, main }
}

/** Edits Batch threads (the Port left the form with 26.16) and saves, the save
 * answering `answer`. */
async function serverSave(
  answer: NonNullable<BffOptions['serverProfileSave']>,
  options: BffOptions = {},
) {
  const { bff, main } = await serverPage({
    serverProfileSave: answer,
    ...options,
  })
  type(within(main).getByRole('textbox', { name: 'Batch threads' }), '17')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', SERVER_PUT)).toHaveLength(1))
  await waitFor(() =>
    expect(text(barStatus(main)), 'the save answered').not.toBe(
      en('save-saving'),
    ),
  )
  return { bff, main }
}

test('16 17d.3a, 17d.1a: a save answering running [default] (IP6f ruling 2026-11-29) says save-saved-restart-ids with that instance’s name and offers it as a row of the Save bar under its buttons', async () => {
  const { main } = await serverSave(() =>
    reply(200, { revision: 'r-2', running: ['default'], notConverged: [] }),
  )
  expect(text(barStatus(main)), 'the document names default').toBe(
    en('save-saved-restart-ids', NAME.default),
  )
  const buttons = offerButtons(main)
  expect(buttons.map((b) => text(b))).toEqual([
    en('restart-offer-button', NAME.default),
  ])
  expectRotateIcons(buttons)
  expect(buttons[0]!.closest('.save-bar'), 'a row of the bar').not.toBeNull()
  const actions = bar(main).querySelector('.save-actions')!
  expect(before(actions, buttons[0]!), 'under the buttons').toBe(true)
})

test('16 17d.3a (IP6f ruling 2026-11-29): an empty running list says save-saved and shows no offer', async () => {
  const { main } = await serverSave(() =>
    reply(200, { revision: 'r-2', running: [], notConverged: [] }),
  )
  expect(text(barStatus(main))).toBe(en('save-saved'))
  expect(offerButtons(main), 'no instance runs it: no offer').toEqual([])
})

test('16 17d.3a: an edit removes the offer', async () => {
  const { main } = await serverSave(() =>
    reply(200, { revision: 'r-2', running: ['default'], notConverged: [] }),
  )
  expect(offerButtons(main)).toHaveLength(1)
  type(within(main).getByRole('textbox', { name: 'Batch threads' }), '18')
  expect(offerButtons(main), 'the edit answers the offer').toEqual([])
})

test('16 17d.3a, 17d.2 (17d review D2): on the server profile page, signing in through the offer’s dialog puts the focus back on the restart button that was clicked, and the offer’s session alert and its Sign in are gone', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, { revision: 'r-2', running: ['default'], notConverged: [] }),
    { run: () => reply(401, { key: 'session-required', args: [] }) },
  )
  const button = offerButton(main, NAME.default)
  press(button)
  await waitFor(() =>
    expect(text(alertOf(main, en('session-ended-retry')))).toBe(
      en('session-ended-retry'),
    ),
  )
  press(within(bar(main)).getByRole('button', { name: en('session-sign-in') }))
  await signInInDialog()
  expect(barAlerts(main), 'the offer’s session alert is gone').toEqual([])
  expect(barSignIns(main), 'and its Sign in').toEqual([])
  expect(
    document.activeElement,
    'the focus back on the restart button clicked',
  ).toBe(button)
})

// ── The Models list (17d.5, 17d.5b) ────────────────────────────────────

// The instance page's server profile switch (17d.6a, 17d.7a, 17d.8) went with
// brief 26.13: the Instance profile section replaced it, and its tests are in
// InstanceProfiles5.test.tsx (26.13).
