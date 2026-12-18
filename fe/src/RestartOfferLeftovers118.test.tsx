// Brief 118 (fe/briefs/118-restart-offer-leftovers.md), RC118.1 to RC118.6. Names:
// `118 RC118.n:`. The names of the "is restarting" sentence are links; Save and
// Discard wait for a rename's restart chain; the chain finishes when the offer
// unmounts. The fixture is brief 110's (a rename that asks, then restarts).
// RC118.2's reflow and RC118.1's wrap at 320 px are the UX states'
// `instance-profile-entry-rename-restarted*`.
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

/** The strings file's text of `key`, `{n}` filled. */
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
  const view = render(<App />)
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
  return { bff, main, engine, view }
}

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
const CONFIRM_ID = 'instance-profile-entry-rename-confirm'

const groupOf = (main: HTMLElement) =>
  main.querySelector(`#${QUESTION_ID}`)?.closest('[role="group"]') as
    HTMLElement | null | undefined
const verbOf = (main: HTMLElement) =>
  main.querySelector(`#${CONFIRM_ID}`) as HTMLElement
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

async function asked(main: HTMLElement) {
  await waitFor(() => expect(groupOf(main)).toBeTruthy())
}

/** Presses the verb of the question. */
function confirm(main: HTMLElement) {
  fireEvent.click(verbOf(main))
}

beforeEach(() => startAt(''))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The links of an element: text and href, in order. */
function linksOf(el: Element | null | undefined): [string, string | null][] {
  return [...(el?.querySelectorAll('a') ?? [])].map((a) => [
    a.textContent ?? '',
    a.getAttribute('href'),
  ])
}

const ended = (main: HTMLElement) =>
  main.querySelector<HTMLElement>(
    '.restart-offer p.restart-offer-status:not([role])',
  )

const inactive = (el: HTMLElement) =>
  el.getAttribute('aria-disabled') === 'true'

const discardOf = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-discard') })

// ── RC118.1: the names are links ────────────────────────────────────────

test('118 RC118.1: one restarted id: the ended paragraph holds one link, the display name, to its page', async () => {
  const { bff, main } = await open({ running: ['alpha'] })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha']))
  await waitFor(() => expect(ended(main)).not.toBeNull())
  expect(text(ended(main))).toBe(words('restart-offer-sent', 'Alpha rig'))
  expect(linksOf(ended(main))).toEqual([['Alpha rig', '#/instances/alpha']])
})

test('118 RC118.1: two ids: two links in the offer’s order with ", " between, and the other words unchanged', async () => {
  const { bff, main } = await open({ running: ['alpha', 'beta'] })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha', 'beta']))
  await waitFor(() => expect(ended(main)).not.toBeNull())
  expect(text(ended(main))).toBe(
    words('restart-offer-sent-many', 'Alpha rig, Beta rig'),
  )
  expect(linksOf(ended(main))).toEqual([
    ['Alpha rig', '#/instances/alpha'],
    ['Beta rig', '#/instances/beta'],
  ])
})

test('118 RC118.1: an id the list lacks is a link whose text is the id', async () => {
  // A list read after the chain started no longer names the id.
  const list = deferred()
  let reads = 0
  const { bff, main } = await open({
    running: ['alpha'],
    list: () => {
      reads += 1
      return reads === 1 ? reply(200, rows('llama.cpp')) : list.promise
    },
  })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha']))
  list.resolve(
    reply(
      200,
      rows('llama.cpp').filter((r) => r.id !== 'alpha'),
    ),
  )
  await waitFor(() => expect(ended(main)).not.toBeNull())
  const links = linksOf(ended(main))
  expect(links).toHaveLength(1)
  expect(links[0]![1]).toBe('#/instances/alpha')
})

test('118 RC118.1: the chain’s hidden status holds no link, and says the words once', async () => {
  const { bff, main } = await open({ running: ['alpha', 'beta'] })
  rename(main)
  await asked(main)
  confirm(main)
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha', 'beta']))
  await waitFor(() => expect(ended(main)).not.toBeNull())
  const hidden = main.querySelector('.restart-offer p.visually-hidden')
  expect(hidden, 'the hidden status stays').not.toBeNull()
  expect(hidden!.querySelectorAll('a')).toHaveLength(0)
  expect(text(hidden)).toBe(
    words('restart-offer-sent-many', 'Alpha rig, Beta rig'),
  )
})

test('118 RC118.2: the paragraph takes the focus when the last focused button goes, and Tab from it reaches the first link', async () => {
  const gate = deferred()
  const { main } = await open({
    running: ['alpha'],
    run: () => gate.promise,
  })
  rename(main)
  await asked(main)
  confirm(main)
  // The chain has no button; the focus is where the OK left it (Save).
  gate.resolve(reply(204))
  await waitFor(() => expect(ended(main)).not.toBeNull())
  const p = ended(main)!
  expect(p.getAttribute('tabindex')).toBe('-1')
  const tabbable = [
    ...document.querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input, select, textarea, [tabindex]:not([tabindex="-1"])',
    ),
  ]
  const next = tabbable.find(
    (el) => p.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
  )
  expect(next, 'the next stop after the paragraph is its first link').toBe(
    p.querySelector('a'),
  )
})

// ── RC118.4: Save and Discard wait for the chain ────────────────────────

/** A chain of two whose first restart is held, one edit made while it runs. */
async function duringChain() {
  const first = deferred()
  const o = await open({
    running: ['alpha', 'beta'],
    run: (id) => (id === 'alpha' ? first.promise : reply(204)),
  })
  rename(o.main)
  await asked(o.main)
  confirm(o.main)
  await waitFor(() => expect(restarts(o.bff)).toEqual(['alpha']))
  await waitFor(() => expect(puts(o.bff)).toHaveLength(1))
  type(o.main, 'Qwen3-27B_cp03')
  return { ...o, first }
}

test('118 RC118.4: while the chain runs Save changes is aria-disabled and a click sends nothing', async () => {
  const { bff, main } = await duringChain()
  expect(inactive(saveButton(main))).toBe(true)
  fireEvent.click(saveButton(main))
  await quiet(bff)
  expect(puts(bff)).toHaveLength(1)
  expect(groupOf(main), 'no question either').toBeFalsy()
})

test('118 RC118.4: Ctrl+S and Meta+S send nothing during the chain', async () => {
  const { bff, main } = await duringChain()
  fireEvent.keyDown(document, { key: 's', code: 'KeyS', ctrlKey: true })
  fireEvent.keyDown(document, { key: 's', code: 'KeyS', metaKey: true })
  await quiet(bff)
  expect(puts(bff)).toHaveLength(1)
  expect(groupOf(main)).toBeFalsy()
})

test('118 RC118.4: Discard is aria-disabled during the chain, sends nothing and clears nothing', async () => {
  const { bff, main } = await duringChain()
  expect(inactive(discardOf(main))).toBe(true)
  fireEvent.click(discardOf(main))
  await quiet(bff)
  expect(nameField(main).value, 'the edit stays').toBe('Qwen3-27B_cp03')
  expect(puts(bff)).toHaveLength(1)
})

test('118 RC118.4: an edit during the chain keeps the page dirty, and when the chain ends Save and Discard act again (the next Save asks)', async () => {
  const { bff, main, first } = await duringChain()
  expect(nameField(main).value).toBe('Qwen3-27B_cp03')
  first.resolve(reply(204))
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha', 'beta']))
  await waitFor(() => expect(ended(main)).not.toBeNull())
  expect(inactive(saveButton(main)), 'Save acts again').toBe(false)
  expect(inactive(discardOf(main)), 'Discard acts again').toBe(false)
  fireEvent.click(saveButton(main))
  await asked(main)
  expect(puts(bff), 'it asked first (RR110.1)').toHaveLength(1)
})

test('118 RC118.4: a session refusal ends the chain too: Save acts again', async () => {
  const { bff, main, first } = await duringChain()
  first.resolve(reply(401, { key: 'session-required', args: [] }))
  await within(main).findByRole('button', { name: en('session-sign-in') })
  await quiet(bff)
  expect(inactive(saveButton(main))).toBe(false)
})

test('118 RC118.4: the offer stays shown during the chain whether the page is dirty or not', async () => {
  const { main } = await duringChain()
  expect(main.querySelector('.restart-offer')).not.toBeNull()
})

// ── RC118.5: the chain finishes if the offer goes ───────────────────────

test('118 RC118.5: the page unmounted while the first restart is held, the second restart is still sent after the first answers', async () => {
  const first = deferred()
  const { bff, view } = await open({
    running: ['alpha', 'beta'],
    run: (id) => (id === 'alpha' ? first.promise : reply(204)),
  })
  rename(screenOf(view))
  await waitFor(() => expect(groupOf(screenOf(view))).toBeTruthy())
  confirm(screenOf(view))
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha']))
  view.unmount()
  first.resolve(reply(204))
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha', 'beta']))
})

test('118 RC118.5: a 401 on the first restart sends no second one, even unmounted', async () => {
  const first = deferred()
  const { bff, view } = await open({
    running: ['alpha', 'beta'],
    run: (id) => (id === 'alpha' ? first.promise : reply(204)),
  })
  rename(screenOf(view))
  await waitFor(() => expect(groupOf(screenOf(view))).toBeTruthy())
  confirm(screenOf(view))
  await waitFor(() => expect(restarts(bff)).toEqual(['alpha']))
  view.unmount()
  first.resolve(reply(401, { key: 'session-required', args: [] }))
  await new Promise((r) => setTimeout(r, 50))
  expect(restarts(bff)).toEqual(['alpha'])
})

function screenOf(view: { container: HTMLElement }): HTMLElement {
  return view.container.querySelector('main') as HTMLElement
}
