// Brief 110 (fe/briefs/110-rename-restarts.md, plan step 34f): renaming a
// configuration an active instance serves asks once, in the Save bar; OK saves
// and then restarts those instances. Criteria RR110.1 to RR110.9, the names cite
// them. Both engines run through the same fixture (a llama.cpp entry and a
// Strata entry); a test.each names the engine.
//
// Not pinned here (jsdom draws no boxes and applies no sheet): RR110.10, the
// layout at 320 px and 200 % text, and RR110.11's screen-reader order, which
// the UX states `instance-profile-entry-rename-*` carry (fe/ux/check.js).
// Assumptions: the group is found by the name its aria-labelledby gives; Escape
// is sent from the focused control (Cancel); "the offer's status line" says the
// sent words once is read as a role=status element holding them.
import {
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
import { instanceProfileModelHref } from './route.ts'
import {
  DEVICES,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  type Instance,
  type ProfileNamesBody,
} from './test/bff.ts'

/** The strings file's text of `key`, `{n}` filled (a key the file lacks reads `[key]`). */
function words(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key] ?? `[${key}]`
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'coder'
const ENTRY = '9c0d1e2f'
const SOURCE = '1ffa699d'
const NAME = 'Qwen3-27B_cp01'
const NEW = 'Qwen3-27B_cp02'
const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${ENTRY}`

type Engine = 'llama.cpp' | 'strata'
const ENGINES: Engine[] = ['llama.cpp', 'strata']

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder' },
  model: { [SOURCE]: 'Qwen3-27B' },
}

/** Alpha and Beta run the profile, Gamma is stopped, Delta runs another one. */
function rows(engine: Engine): Instance[] {
  const row = (
    id: string,
    label: string,
    state: string,
    instanceProfile: string,
  ): Instance => ({ id, engine, state, label, instanceProfile })
  return [
    row('alpha', 'Alpha rig', 'active', PROFILE),
    row('beta', 'Beta rig', 'active', PROFILE),
    row('gamma', 'Gamma rig', 'inactive', PROFILE),
    row('delta', 'Delta rig', 'active', 'other'),
  ]
}

type Setup = {
  engine?: Engine
  instances?: Instance[]
  /** The instance list's answer, when it is not the rows (a held read). */
  list?: () => Promise<Response> | Response
  /** The `running` of the save's 2xx. */
  running?: string[]
  save?: (body: unknown, n: number) => Response | Promise<Response>
  run?: (id: string, n: number) => Response | Promise<Response>
}

async function open(setup: Setup = {}) {
  const engine = setup.engine ?? 'llama.cpp'
  const state = { name: NAME, revision: 'r-1' }
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  const entry = () => {
    const doc = instanceProfileModelEntryDoc(
      engine === 'strata'
        ? Object.fromEntries(
            Object.keys(instanceProfileModelEntryDoc().values).map((k) => [
              k,
              null,
            ]),
          )
        : {},
      {
        profile: PROFILE,
        server: 'default',
        model: ENTRY,
        name: state.name,
        shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
        revision: state.revision,
        ...(engine === 'strata'
          ? { engine: 'strata', engineAvailable: true, enabled: true }
          : {}),
      },
    )
    return reply(200, doc)
  }
  const bff = fakeBff({
    devices: DEVICES,
    instances: setup.list ?? setup.instances ?? rows(engine),
    instanceProfiles: [
      {
        id: PROFILE,
        server: 'default',
        models: [SOURCE],
        usedBy: [],
        ...(engine === 'strata' ? { engine, engineAvailable: true } : {}),
      },
    ],
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [
          {
            id: ENTRY,
            name: state.name,
            shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
            keys: 0,
            ...(engine === 'strata' ? { enabled: true } : {}),
          },
        ],
        usedBy: [],
        revision: 'r1',
      }),
    profileNames: () => reply(200, NAMES),
    serverProfiles: [
      {
        id: 'default',
        tags: [],
        port: 8080,
        ...(engine === 'strata' ? { engine, engineAvailable: true } : {}),
      },
    ],
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    instanceProfileModelEntry: (_p: string, model: string) =>
      model === ENTRY || model === state.name
        ? entry()
        : reply(404, { key: 'no-instance-profile-model', args: [] }),
    instanceProfileModelSave: (body: unknown, _p: string, _m: string, n) => {
      if (setup.save !== undefined) return setup.save(body, n)
      const sent = (body as { values?: Record<string, string> }).values ?? {}
      if (sent['display-name'] !== undefined) state.name = sent['display-name']
      state.revision = `r-${n + 1}`
      return reply(200, {
        revision: state.revision,
        running: setup.running ?? [],
        notConverged: [],
      })
    },
    ...(setup.run !== undefined
      ? { run: (_a: string, id: string, n: number) => setup.run!(id, n) }
      : {}),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(
      main.querySelector('#instance-profile-entry-summary') ??
        main.querySelector('#instance-profile-entry-name'),
    ).not.toBeNull(),
  )
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  await quiet(bff)
  return { bff, main, engine }
}

beforeEach(() => startAt(''))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

const text = (el: Element | null | undefined) =>
  (el?.textContent ?? '').replace(/\s+/g, ' ').trim()

function nameField(main: HTMLElement): HTMLInputElement {
  return within(main).getByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  }) as HTMLInputElement
}
function type(main: HTMLElement, value: string) {
  fireEvent.change(nameField(main), { target: { value } })
}
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })

/** Types a new name and presses Save changes. */
function rename(main: HTMLElement, value = NEW) {
  type(main, value)
  fireEvent.click(saveButton(main))
}

const QUESTION_ID = 'instance-profile-entry-rename-question'
const EFFECTS_ID = 'instance-profile-entry-rename-effects'
const CONFIRM_ID = 'instance-profile-entry-rename-confirm'

const groupOf = (main: HTMLElement) =>
  main.querySelector(`#${QUESTION_ID}`)?.closest('[role="group"]') as
    HTMLElement | null | undefined
const verbOf = (main: HTMLElement) =>
  main.querySelector(`#${CONFIRM_ID}`) as HTMLElement
const cancelOf = (main: HTMLElement) =>
  within(groupOf(main)!).getByRole('button', { name: en('confirm-cancel') })

const puts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', ENTRY_PATH) as { body: { values: Record<string, string> } }[]

/** The ids POSTed a restart, in the order they arrived. */
const restarts = (bff: { calls: { method: string; path: string }[] }) =>
  bff.calls
    .filter(
      (c) =>
        c.method === 'POST' &&
        /^\/api\/instances\/[^/]+\/restart$/.test(c.path),
    )
    .map((c) => c.path.split('/')[3]!)

/** The bar's status lines outside the restart offer. */
const barStatuses = (main: HTMLElement) =>
  [...main.querySelectorAll('[role="status"]')]
    .filter((el) => el.closest('.restart-offer') === null)
    .map((el) => text(el))

async function asked(main: HTMLElement) {
  await waitFor(() => expect(groupOf(main)).toBeTruthy())
}

/** Presses the verb of the question. */
function confirm(main: HTMLElement) {
  fireEvent.click(verbOf(main))
}

const QUESTION = (ids = 'Alpha rig, Beta rig', name = NEW) =>
  en('instance-profile-entry-rename-question', name, ids)

// ── RR110.1: when the page asks ─────────────────────────────────────────

test.each(ENGINES)(
  'RR110.1 (%s): a dirty name with an active row of the profile asks and sends nothing yet',
  async (engine) => {
    const { bff, main } = await open({ engine })
    rename(main)
    await asked(main)
    await quiet(bff)
    expect(puts(bff), 'no save while it asks').toHaveLength(0)
    expect(restarts(bff)).toHaveLength(0)
  },
)

test('RR110.1: Ctrl+S asks as the button does', async () => {
  const { bff, main } = await open()
  type(main, NEW)
  fireEvent.keyDown(document, { key: 's', code: 'KeyS', ctrlKey: true })
  await asked(main)
  expect(puts(bff)).toHaveLength(0)
})

test.each([
  ['a stopped row of the profile', 'gamma'],
  ["another profile's active row", 'delta'],
])(
  'RR110.1: %s alone does not ask: the save is sent at once',
  async (_t, id) => {
    const only = rows('llama.cpp').filter((r) => r.id === id)
    const { bff, main } = await open({ instances: only })
    rename(main)
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    expect(groupOf(main)).toBeFalsy()
  },
)

test('RR110.1: with the instance list not read yet the save is sent at once, as today', async () => {
  const held = deferred()
  const { bff, main } = await open({ list: () => held.promise })
  rename(main)
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(groupOf(main)).toBeFalsy()
  held.resolve(reply(200, rows('llama.cpp')))
})

test('RR110.1: a save that leaves the name clean asks nothing', async () => {
  const { bff, main } = await open()
  await waitFor(() =>
    expect(
      main.querySelector('#model-profile-ctx-size-control'),
    ).not.toBeNull(),
  )
  fireEvent.change(main.querySelector('#model-profile-ctx-size-control')!, {
    target: { value: '2048' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(groupOf(main)).toBeFalsy()
  expect(Object.keys(puts(bff)[0]!.body.values)).not.toContain('display-name')
})

test('RR110.1: a name the page refuses asks nothing (91.4)', async () => {
  const { bff, main } = await open()
  rename(main, 'bad name!')
  await within(main).findByText(en('save-invalid'))
  expect(groupOf(main)).toBeFalsy()
  expect(puts(bff)).toHaveLength(0)
})

// ── RR110.2: the question ───────────────────────────────────────────────

test.each(ENGINES)(
  'RR110.2 (%s): the group is named by the question with the new name and the asked instances by name, described by the effects',
  async (engine) => {
    const { main } = await open({ engine })
    rename(main, `  ${NEW}  `)
    await asked(main)
    const group = groupOf(main)!
    expect(group.className).toContain('confirm-group')
    const question = main.querySelector(`#${QUESTION_ID}`)!
    expect(group.getAttribute('aria-labelledby')).toBe(QUESTION_ID)
    expect(text(question)).toBe(QUESTION())
    expect(group.getAttribute('aria-describedby')).toBe(EFFECTS_ID)
    expect(text(main.querySelector(`#${EFFECTS_ID}`))).toBe(
      en('instance-profile-entry-rename-effects'),
    )
  },
)

test('RR110.2: the verb is the primary Save and restart, Cancel the secondary, in that order, and focus is on Cancel', async () => {
  const { main } = await open()
  rename(main)
  await asked(main)
  const verb = verbOf(main)
  expect(text(verb)).toBe(en('instance-profile-entry-rename-confirm'))
  expect(verb.className).toContain('primary')
  expect(verb.className).not.toContain('danger')
  const cancel = cancelOf(main)
  expect(cancel.className).toContain('secondary')
  expect(
    verb.compareDocumentPosition(cancel) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  await waitFor(() => expect(document.activeElement).toBe(cancel))
})

// ── RR110.3: Cancel, Escape, an edit ────────────────────────────────────

test('RR110.3: Cancel closes the group, sends nothing, keeps the edit, focus on Save changes', async () => {
  const { bff, main } = await open()
  rename(main)
  await asked(main)
  fireEvent.click(cancelOf(main))
  await waitFor(() => expect(groupOf(main)).toBeFalsy())
  expect(nameField(main).value).toBe(NEW)
  expect(document.activeElement).toBe(saveButton(main))
  await quiet(bff)
  expect(puts(bff)).toHaveLength(0)
  expect(restarts(bff)).toHaveLength(0)
  expect(within(main).queryByText(en('save-unsaved'))).not.toBeNull()
})

test('RR110.3: Escape does the same as Cancel', async () => {
  const { bff, main } = await open()
  rename(main)
  await asked(main)
  fireEvent.keyDown(cancelOf(main), { key: 'Escape' })
  await waitFor(() => expect(groupOf(main)).toBeFalsy())
  expect(nameField(main).value).toBe(NEW)
  expect(document.activeElement).toBe(saveButton(main))
  await quiet(bff)
  expect(puts(bff)).toHaveLength(0)
})

test('RR110.3: while the group is open Save changes and Discard are aria-disabled', async () => {
  const { main } = await open()
  rename(main)
  await asked(main)
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  expect(
    within(main)
      .getByRole('button', { name: en('save-discard') })
      .getAttribute('aria-disabled'),
  ).toBe('true')
})

test('RR110.3: typing in a field closes the group silently and the focus stays in the field', async () => {
  const { bff, main } = await open()
  rename(main)
  await asked(main)
  nameField(main).focus()
  fireEvent.change(nameField(main), { target: { value: `${NEW}x` } })
  await waitFor(() => expect(groupOf(main)).toBeFalsy())
  expect(document.activeElement).toBe(nameField(main))
  await quiet(bff)
  expect(puts(bff)).toHaveLength(0)
})

// ── RR110.4 and RR110.5: the OK, saved then restarted ───────────────────

test.each(ENGINES)(
  'RR110.4 (%s): the verb closes the group and sends one PUT with display-name, focus on Save changes',
  async (engine) => {
    const held = deferred()
    const { bff, main } = await open({ engine, save: () => held.promise })
    rename(main)
    await asked(main)
    confirm(main)
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    expect(groupOf(main)).toBeFalsy()
    expect(puts(bff)[0]!.body.values['display-name']).toBe(NEW)
    expect(document.activeElement).toBe(
      main.querySelector('#instance-profile-entry-save'),
    )
    expect(
      main.querySelector('#instance-profile-entry-save')?.textContent,
    ).toBe(en('save-saving'))
    expect(restarts(bff), 'nothing restarts before the answer').toHaveLength(0)
    held.resolve(reply(200, { revision: 'r-9', running: [], notConverged: [] }))
  },
)

test('RR110.5 (RR110.11): the one live status of the offer holds the restarting words while the chain runs, and the same node holds the sent words once it ends', async () => {
  const first = deferred()
  const { bff, main } = await open({
    running: ['alpha', 'beta'],
    run: (id) => (id === 'alpha' ? first.promise : reply(204)),
  })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha']))
  const live = () => [
    ...main.querySelectorAll('.restart-offer [role="status"]'),
  ]
  const running = en('restart-offer-running', 'Alpha rig')
  await waitFor(() => expect(live().map(text)).toEqual([running]))
  const node = live()[0]!
  first.resolve(reply(204))
  const sent = words('restart-offer-sent-many', 'Alpha rig, Beta rig')
  await waitFor(() => expect(text(node)).toBe(sent))
  expect(node.isConnected, 'the same node, still in the document').toBe(true)
  expect(text(node)).not.toContain('Restarting')
  expect(live(), 'no second status element').toEqual([node])
})

test.each(ENGINES)(
  'RR110.5 (%s): after the 2xx the asked ids restart one after the other in the list order, then the offer says so',
  async (engine) => {
    const first = deferred()
    const { bff, main } = await open({
      engine,
      running: ['beta', 'alpha'],
      run: (id) => (id === 'alpha' ? first.promise : reply(204)),
    })
    rename(main)
    await asked(main)
    confirm(main)
    await waitFor(() => expect(restarts(bff)).toEqual(['alpha']))
    const putAt = bff.calls.findIndex(
      (c) => c.method === 'PUT' && c.path === ENTRY_PATH,
    )
    const postAt = bff.calls.findIndex((c) => c.path.endsWith('/restart'))
    expect(putAt).toBeLessThan(postAt)
    // Beta waits for Alpha's answer, and neither has a button meanwhile.
    await quiet(bff)
    expect(restarts(bff), 'one at a time').toEqual(['alpha'])
    expect(
      within(main).queryAllByRole('button', { name: /^Restart / }),
    ).toHaveLength(0)
    await within(main).findByText(en('restart-offer-running', 'Alpha rig'))
    expect(barStatuses(main)).toContain(
      en('instance-profile-entry-renamed', NEW),
    )
    first.resolve(reply(204))
    await waitFor(() => expect(restarts(bff)).toEqual(['alpha', 'beta']))
    const sent = words('restart-offer-sent-many', 'Alpha rig, Beta rig')
    await waitFor(() =>
      expect(
        [...main.querySelectorAll('.restart-offer p')].map(text),
      ).toContain(sent),
    )
    const para = main.querySelector('.restart-offer p.restart-offer-status')
    expect(
      [...(para?.querySelectorAll('a') ?? [])].map((a) => [
        a.textContent,
        a.getAttribute('href'),
      ]),
      'the paragraph links each name to its page, in order (118 RC118.1)',
    ).toEqual([
      ['Alpha rig', '#/instances/alpha'],
      ['Beta rig', '#/instances/beta'],
    ])
    expect(
      main.querySelectorAll('.restart-offer p.visually-hidden a'),
      'the hidden status holds no link (118 RC118.1)',
    ).toHaveLength(0)
    expect(
      [...main.querySelectorAll('[role="status"]')].filter(
        (el) => text(el) === sent,
      ),
      'the words are said once in a status line',
    ).toHaveLength(1)
    expect(
      within(main).queryAllByRole('button', { name: /^Restart / }),
    ).toHaveLength(0)
    expect(document.activeElement).toBe(saveButton(main))
    expect(barStatuses(main)).toContain(
      en('instance-profile-entry-renamed', NEW),
    )
  },
)

test('RR110.5: only the asked ids that the answer names restart: a stopped asked id is not sent', async () => {
  const { bff, main } = await open({ running: ['alpha'] })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha']))
  await quiet(bff)
  expect(restarts(bff)).toEqual(['alpha'])
})

// ── RR110.6: a restart that fails or is refused ─────────────────────────

test.each(ENGINES)(
  "RR110.6 (%s): a 502 keeps that instance's button, the bar says not-restarted, and the next id is still sent",
  async (engine) => {
    const { bff, main } = await open({
      engine,
      running: ['alpha', 'beta'],
      run: (id) =>
        id === 'alpha'
          ? reply(502, { key: 'client-service-failed', args: [] })
          : reply(204),
    })
    rename(main)
    await asked(main)
    confirm(main)
    await waitFor(() => expect(restarts(bff)).toEqual(['alpha', 'beta']))
    await within(main).findByRole('button', {
      name: en('restart-offer-button', 'Alpha rig'),
    })
    expect(
      within(main).queryByRole('button', {
        name: en('restart-offer-button', 'Beta rig'),
      }),
    ).toBeNull()
    expect(within(main).getByRole('alert').textContent).toContain(
      en('api-client-service-failed'),
    )
    await waitFor(() =>
      expect(barStatuses(main)).toContain(
        en('instance-profile-entry-rename-not-restarted', NEW, 'Alpha rig'),
      ),
    )
    expect(document.activeElement).toBe(saveButton(main))
  },
)

test('RR110.6: a 401 stops the chain: Sign in shows and every id not sent keeps its button', async () => {
  const { bff, main } = await open({
    running: ['alpha', 'beta'],
    run: () => reply(401, { key: 'session-required', args: [] }),
  })
  rename(main)
  await asked(main)
  confirm(main)
  await within(main).findByRole('button', { name: en('session-sign-in') })
  await quiet(bff)
  expect(restarts(bff), 'the chain stopped at the first').toEqual(['alpha'])
  for (const name of ['Alpha rig', 'Beta rig'])
    expect(
      within(main).getByRole('button', {
        name: en('restart-offer-button', name),
      }),
    ).toBeTruthy()
})

test('RR110.6: a 403 stops the chain the same way', async () => {
  const { bff, main } = await open({
    running: ['alpha', 'beta'],
    run: () => reply(403, { key: 'client-not-authorized', args: [] }),
  })
  rename(main)
  await asked(main)
  confirm(main)
  await within(main).findByRole('alert')
  await quiet(bff)
  expect(restarts(bff)).toEqual(['alpha'])
  expect(
    within(main).getByRole('button', {
      name: en('restart-offer-button', 'Beta rig'),
    }),
  ).toBeTruthy()
})

// ── RR110.7: a refused save ─────────────────────────────────────────────

test('RR110.7: a 409 profile-name-taken restarts nothing, shows under the field, and the next Save asks again', async () => {
  const { bff, main } = await open({
    save: () => reply(409, { key: 'profile-name-taken', args: [] }),
  })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(nameField(main).getAttribute('aria-invalid')).toBe('true'),
  )
  await quiet(bff)
  expect(restarts(bff)).toHaveLength(0)
  expect(document.activeElement).toBe(nameField(main))
  // The next Save asks again.
  type(main, `${NEW}b`)
  fireEvent.click(saveButton(main))
  await asked(main)
  expect(puts(bff)).toHaveLength(1)
})

// ── RR110.8: the answer and the prediction disagree ─────────────────────

test('RR110.8: an id the answer names but was not asked gets the plain offer button and the saved-restart-ids status, no restart', async () => {
  const { bff, main } = await open({ running: ['alpha', 'beta', 'delta'] })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha', 'beta']))
  await within(main).findByRole('button', {
    name: en('restart-offer-button', 'Delta rig'),
  })
  await quiet(bff)
  expect(restarts(bff), 'delta was not asked').toEqual(['alpha', 'beta'])
  expect(barStatuses(main)).toContain(en('save-saved-restart-ids', 'Delta rig'))
})

test('RR110.8: an empty running after the OK says save-saved and restarts nothing', async () => {
  const { bff, main } = await open({ running: [] })
  rename(main)
  await asked(main)
  confirm(main)
  await within(main).findByText(en('save-saved'))
  await quiet(bff)
  expect(restarts(bff)).toHaveLength(0)
})

// ── Today's flow where nothing is asked ─────────────────────────────────

test('RR110.1: with no active row a save answering running keeps the plain offer and sends no restart', async () => {
  const { bff, main } = await open({
    instances: rows('llama.cpp').filter((r) => r.id === 'gamma'),
    running: ['gamma'],
  })
  rename(main)
  await within(main).findByText(en('save-saved-restart-ids', 'Gamma rig'))
  await within(main).findByRole('button', {
    name: en('restart-offer-button', 'Gamma rig'),
  })
  await quiet(bff)
  expect(restarts(bff)).toHaveLength(0)
})

// ── RR110.9: the warning ────────────────────────────────────────────────

test('RR110.9: the warning keeps the clients sentence only', async () => {
  const { main } = await open()
  type(main, NEW)
  const warning = await within(main).findByText(
    words('instance-profile-entry-name-warning', NAME, NEW),
  )
  expect(text(warning)).toBe(
    `Clients that ask for ${NAME} must be changed to ${NEW}.`,
  )
  expect(main.textContent ?? '').not.toContain('keeps serving')
})

// ── Designer review D1: the question's buttons scroll nothing ───────────

test('RR110.2 (designer review D1): the sheet gives `.save-bar .confirm-group button` scroll-margin-bottom 0, over the bar buttons negative margin', () => {
  const css = readFileSync(join(__dirname, 'index.css'), 'utf8').replace(
    /\/\*[\s\S]*?\*\//g,
    '',
  )
  const rule = [...css.matchAll(/(^|\})\s*([^{}@]+)\{([^{}]*)\}/g)].find((m) =>
    m[2]!
      .split(',')
      .some(
        (sel) =>
          sel.trim().replace(/\s+/g, ' ') === '.save-bar .confirm-group button',
      ),
  )
  expect(
    rule,
    'a top-level rule for .save-bar .confirm-group button',
  ).toBeDefined()
  expect(
    /scroll-margin-bottom\s*:\s*0(px|rem)?\s*(;|$)/.test(rule![3]!),
    'scroll-margin-bottom: 0',
  ).toBe(true)
})
