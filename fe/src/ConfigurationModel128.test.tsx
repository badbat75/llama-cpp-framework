// Brief 128 (fe/briefs/128-change-configuration-model.md), step 44 CM3: the
// configuration's page changes which model profile it serves, in the same save
// as its other settings. Names `128 CM128.n:`. Geometry, wrapping and target
// sizes (section 5) are the UX check's.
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
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beats, declOf, parts, rulesOf } from './test/css.ts'
import { instanceProfileModelHref } from './route.ts'
import {
  ENGINES_ONE,
  ENGINES_TWO,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const SERVER = 'office-server'
const ENTRY = 'a1b2c3d4'
const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${ENTRY}`
const NAME = 'Coder'
/** The saved model, two siblings, and their names. */
const A = 'qwen-a'
const B = 'qwen-b'
const C = 'qwen-c'
const NAMES: Record<string, string> = {
  [A]: 'Qwen-Q8',
  [B]: 'Qwen-Q10',
  [C]: 'alpha',
}
const BLOCKS: Record<string, number> = { [A]: 65, [B]: 49, [C]: 65 }
const FIELD = () => en('instance-profile-models-add-label')
const LLAMA_HELD = {
  'ctx-size': '32768',
  'tensor-split': '3,1',
  'n-gpu-layers': '40',
  'n-cpu-moe': '0',
  'override-tensor': 'exps=CPU',
  device: 'CUDA0,ROCm0',
}

type Values = Record<string, string | null>

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

const row = (id: string, engine = 'llama.cpp', name?: string | null) =>
  ({
    id,
    name: name === undefined ? (NAMES[id] ?? id) : name,
    engine,
    engineAvailable: true,
    usedBy: [],
    model: '',
  }) as ModelProfile

/** The model-info answer of one model: its layer count, else no facts. */
function modelInfo(
  blocks: number | undefined,
  extra: Record<string, unknown> = {},
) {
  return reply(200, {
    model: '/m/x.gguf',
    info: { blockCount: blocks, moe: false, ...extra },
    reason: null,
  })
}

type Setup = {
  /** Replaces the held values of the entry. */
  held?: Values
  /** The entry's n-th read: its extra members and values. */
  entry?: (n: number) => { extra?: Record<string, unknown>; values?: Values }
  /** The model-info reply of one model; undefined keeps the default. */
  info?: (id: string) => Response | Promise<Response> | undefined
  /** The model profile read of one model; undefined keeps the default. */
  document?: (id: string) => Response | Promise<Response> | undefined
  options?: BffOptions
  engine?: 'llama.cpp' | 'strata'
  /** Strata: the model profile's values per id. */
  models?: Record<string, Record<string, string>>
}

async function open(setup: Setup = {}) {
  const engine = setup.engine ?? 'llama.cpp'
  const none = Object.fromEntries(
    Object.keys(instanceProfileModelEntryDoc().values).map((k) => [k, null]),
  )
  const listed = { engine, engineAvailable: true }
  const held = setup.held ?? (engine === 'llama.cpp' ? LLAMA_HELD : {})
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  const bff = fakeBff({
    engines: ENGINES_TWO,
    instanceProfiles: [
      { ...listed, id: PROFILE, server: SERVER, models: [A], usedBy: [] },
    ],
    serverProfiles: [{ ...listed, id: SERVER, tags: [] }],
    modelProfiles: [row(A, engine), row(B, engine), row(C, engine)],
    profileNames: {
      server: { [SERVER]: 'Edge' },
      instance: { [PROFILE]: 'Office' },
      model: NAMES,
    },
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [
          { id: ENTRY, name: NAME, keys: 3, enabled: true, shadowOf: null },
        ],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: (_p, _m, n) => {
      const over = setup.entry?.(n) ?? {}
      return reply(
        200,
        instanceProfileModelEntryDoc(
          { ...none, ...held, ...over.values },
          {
            ...listed,
            profile: PROFILE,
            server: SERVER,
            model: ENTRY,
            name: NAME,
            shadowOf: { id: A, name: NAMES[A] },
            enabled: true,
            revision: `r-${n}`,
            ...over.extra,
          },
        ),
      )
    },
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-saved', running: [], notConverged: [] }),
    serverProfile: () =>
      reply(200, {
        ...listed,
        id: SERVER,
        values: engine === 'strata' ? { Backend: 'hip' } : {},
        revision: 'r-s1',
        usedBy: [],
        tags: [],
        backends: ['hip'],
      }),
    modelProfile: (id) =>
      setup.document?.(id) ??
      reply(
        200,
        modelProfileDoc(
          {},
          {
            ...listed,
            id,
            name: NAMES[id] ?? id,
            ...(setup.models ? { values: setup.models[id] ?? {} } : {}),
            shadows: [],
          },
        ),
      ),
    ...setup.options,
  })
  // The model-info route has no per-model option in the fake.
  const inner = globalThis.fetch
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url = input instanceof Request ? input.url : String(input)
      const m = /\/api\/profiles\/model\/([^/?]+)\/model-info/.exec(url)
      if (!m) return inner(input, init)
      const id = decodeURIComponent(m[1]!)
      return Promise.resolve(setup.info?.(id) ?? modelInfo(BLOCKS[id]))
    }),
  )
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  await quiet(bff)
  return { bff, main }
}

type Page = Awaited<ReturnType<typeof open>>

const select = (main: HTMLElement) =>
  within(main).getByRole('combobox', { name: FIELD() }) as HTMLSelectElement
const field = (main: HTMLElement) => select(main).closest('.field')!
const nameBox = (main: HTMLElement) =>
  within(main).getByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  }) as HTMLInputElement
const contextBox = (main: HTMLElement) =>
  within(main).getByRole('textbox', {
    name: en('model-profile-context-size'),
  }) as HTMLInputElement
const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })
const button = (main: HTMLElement, key: string) =>
  within(main).getByRole('button', { name: en(key) })
const off = (el: HTMLElement) =>
  el.hasAttribute('disabled') || el.getAttribute('aria-disabled') === 'true'
const described = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
const summary = (main: HTMLElement) =>
  main.querySelector('#instance-profile-entry-summary')!.textContent
const puts = (bff: Page['bff']) =>
  bff
    .to('PUT', ENTRY_PATH)
    .map((c) => (c.body as { values: Values; revision: string }).values)
/** Every visible line of the field that is a plain hint. */
const lines = (main: HTMLElement) =>
  [...field(main).querySelectorAll('p.field-hint')].map((p) => p.textContent)

async function pick(main: HTMLElement, id: string) {
  await waitFor(() =>
    expect(select(main).querySelector(`option[value="${id}"]`)).not.toBeNull(),
  )
  type(select(main), id)
}

/** A pick whose reads have landed: the kept or name line is up, Save is on. */
async function picked(page: Page, id: string) {
  await pick(page.main, id)
  await quiet(page.bff)
  await waitFor(() => expect(off(button(page.main, 'save-button'))).toBe(false))
}

const hint = () => en('instance-profile-entry-model-hint')
const nameLine = (name: string, to: string) =>
  en('instance-profile-entry-name-other-model', name, to, NAMES[A]!)
const keptLine = (to: string, settings: string) =>
  en('instance-profile-entry-model-kept', NAMES[A]!, to, settings)
const KEPT_ALL = () =>
  [
    `${en('model-profile-context-size')} 32768`,
    `${en('model-profile-gpu-distribution')} 3,1`,
    `${en('model-profile-gpu-layers')} 40`,
    en('model-profile-tensor-placement'),
  ].join(', ')
const layersLine = () => en('instance-profile-entry-model-layers', '49', '65')

// ── CM128.1, CM128.2: the field ─────────────────────────────────────────

test('128 CM128.1: Model profile is the first field, between the summary and the name, holding the saved model, with both hint sentences', async () => {
  const { main } = await open()
  const box = select(main)
  expect(box.value).toBe(A)
  expect(
    main
      .querySelector('#instance-profile-entry-summary')!
      .compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(
    box.compareDocumentPosition(nameBox(main)) &
      Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  const listed = en('instance-profile-entry-model-listed', 'llama.cpp')
  expect(lines(main)).toEqual([`${hint()} ${listed}`])
  expect(described(box)).toContain(`${hint()} ${listed}`)
})

test('128 CM128.1: on a llama.cpp-only node the hint has the first sentence alone', async () => {
  const { main } = await open({ options: { engines: ENGINES_ONE } })
  expect(lines(main)).toEqual([hint()])
})

test('128 CM128.1: a read with no shadowOf draws no field', async () => {
  const { main } = await open({
    entry: () => ({ extra: { shadowOf: undefined } }),
  })
  expect(within(main).queryByRole('combobox', { name: FIELD() })).toBeNull()
})

test('128 CM128.1: with the engine not installed the select is disabled', async () => {
  const { main } = await open({
    entry: () => ({ extra: { engineAvailable: false } }),
  })
  expect(select(main).matches(':disabled')).toBe(true)
})

test('128 CM128.2: the options are the profiles with a form on the engine and the saved one, named, sorted ignoring case with numbers as numbers', async () => {
  const { main } = await open({
    options: {
      modelProfiles: [
        row(B),
        row('strata-only', 'strata', 'Strata only'),
        row('*', 'llama.cpp', 'Star'),
        row('nameless', 'llama.cpp', null),
        // The saved model is offered even with no form on this engine.
        row(A, 'strata'),
        row(C),
        row('qwen-l', 'llama.cpp', 'qwen-q9'),
      ],
    },
  })
  await waitFor(() => expect(select(main).options.length).toBeGreaterThan(1))
  expect(
    [...select(main).options].map((o) => [o.value, o.textContent]),
  ).toEqual([
    [C, 'alpha'],
    [A, 'Qwen-Q8'],
    ['qwen-l', 'qwen-q9'],
    [B, 'Qwen-Q10'],
  ])
})

test('128 CM128.2: a failed list leaves the saved model alone, says so, and Read again reads only the list and keeps the focus on the select', async () => {
  let reads = 0
  const { bff, main } = await open({
    options: {
      modelProfiles: () =>
        ++reads === 1
          ? reply(503, { key: 'client-unavailable', args: [] })
          : reply(200, [
              { ...row(A), engines: [{ id: 'llama.cpp', available: true }] },
              { ...row(B), engines: [{ id: 'llama.cpp', available: true }] },
            ]),
    },
  })
  expect([...select(main).options].map((o) => o.value)).toEqual([A])
  expect(field(main).textContent).toContain(
    en('instance-profile-models-load-failed'),
  )
  const before = bff.calls.length
  const again = within(field(main) as HTMLElement).getByRole('button', {
    name: en('read-again'),
  })
  again.focus()
  fireEvent.click(again)
  await waitFor(() => expect(select(main).options).toHaveLength(2))
  await quiet(bff)
  expect(bff.calls.slice(before).map((c) => c.path)).toEqual([
    '/api/profiles/model',
  ])
  await waitFor(() => expect(document.activeElement).toBe(select(main)))
  expect(field(main).textContent).not.toContain(
    en('instance-profile-models-load-failed'),
  )
})

// ── CM128.3: picking reads first ────────────────────────────────────────

test('128 CM128.3: a pick shows at once, reads the picked profile, says Reading and holds Save until it lands', async () => {
  const gate = deferred()
  const page = await open({
    document: (id) => (id === B ? gate.promise : undefined),
  })
  const { main } = page
  await pick(main, B)
  expect(select(main).value).toBe(B)
  const reading = en('instance-profile-entry-copy-reading', NAMES[B]!)
  await within(field(main) as HTMLElement).findByText(reading)
  expect(off(button(main, 'save-button'))).toBe(true)
  fireEvent.click(button(main, 'save-button'))
  expect(puts(page.bff)).toEqual([])
  expect(field(main).textContent).not.toContain(nameLine(NAME, NAMES[B]!))
  gate.resolve(reply(200, modelProfileDoc({}, { id: B, name: NAMES[B] })))
  await within(field(main) as HTMLElement).findByText(
    keptLine(NAMES[B]!, KEPT_ALL()),
  )
  expect(off(button(main, 'save-button'))).toBe(false)
  expect(field(main).textContent).not.toContain(reading)
})

test.each([
  ['another pick', (main: HTMLElement) => type(select(main), C), C],
  ['the saved model', (main: HTMLElement) => type(select(main), A), A],
  [
    'Discard',
    (main: HTMLElement) => fireEvent.click(button(main, 'save-discard')),
    A,
  ],
])(
  '128 CM128.3: a read overtaken by %s is dropped when it lands',
  async (_n, overtake, holds) => {
    const gate = deferred()
    const { bff, main } = await open({
      document: (id) => (id === B ? gate.promise : undefined),
    })
    await pick(main, B)
    await within(main).findByText(
      en('instance-profile-entry-copy-reading', NAMES[B]!),
    )
    overtake(main)
    gate.resolve(reply(200, modelProfileDoc({}, { id: B, name: NAMES[B] })))
    await quiet(bff)
    expect(select(main).value).toBe(holds)
    expect(field(main).textContent).not.toContain(`suit ${NAMES[B]}`)
    expect(field(main).textContent).not.toContain('Reading')
  },
)

test('128 CM128.3: a picked profile that cannot be read puts the select back and shows the error on it', async () => {
  const { bff, main } = await open({
    document: (id) =>
      id === B
        ? reply(503, { key: 'client-unavailable', args: [] })
        : undefined,
  })
  await pick(main, B)
  const error = en('instance-profile-entry-model-unread', NAMES[B]!)
  await within(field(main) as HTMLElement).findByText(error)
  await quiet(bff)
  expect(select(main).value).toBe(A)
  expect(select(main).getAttribute('aria-invalid')).toBe('true')
  expect(described(select(main))).toContain(error)
})

test('128 CM128.3: a 401 of the picked profile read shows the Save bar alert with Sign in', async () => {
  const { main } = await open({
    document: (id) =>
      id === B ? reply(401, { key: 'session-required', args: [] }) : undefined,
  })
  await pick(main, B)
  await within(main).findByText(en('session-ended-retry'))
  expect(button(main, 'session-sign-in')).toBeDefined()
  expect(select(main).value).toBe(A)
})

test('128 CM128.3: a picked file whose facts cannot be read still picks', async () => {
  const page = await open({
    info: (id) => (id === B ? reply(503) : undefined),
  })
  await picked(page, B)
  expect(select(page.main).value).toBe(B)
  expect(lines(page.main)).toContain(keptLine(NAMES[B]!, KEPT_ALL()))
})

// ── CM128.4: the page follows the picked model ──────────────────────────

test('128 CM128.4: the model-drawn parts read the picked model, the h1 and summary keep the saved one, and picking back restores all with typed settings', async () => {
  const page = await open({
    info: (id) =>
      id === B
        ? modelInfo(49, { architecture: 'qwen9', architectureKnown: false })
        : undefined,
  })
  const { main } = page
  type(contextBox(main), '4096')
  const unknown = () =>
    main.textContent!.includes("does not know this model's architecture")
  const was = summary(main)
  expect(unknown()).toBe(false)
  await picked(page, B)
  expect(unknown()).toBe(true)
  expect(contextBox(main).value).toBe('4096')
  expect(summary(main)).toBe(was)
  expect(within(main).getByRole('heading', { level: 1 }).textContent).toBe(NAME)
  await picked(page, A)
  expect(unknown()).toBe(false)
  expect(contextBox(main).value).toBe('4096')
})

// ── CM128.5, 128.7, 128.8, 128.9: what the pick says ────────────────────

test('128 CM128.5: the kept line lists the settings the file holds, without auto, all, 0 or an edited one, and is in the description', async () => {
  const page = await open({ held: { ...LLAMA_HELD, 'n-gpu-layers': 'all' } })
  const { main } = page
  await picked(page, B)
  const settings = [
    `${en('model-profile-context-size')} 32768`,
    `${en('model-profile-gpu-distribution')} 3,1`,
    en('model-profile-tensor-placement'),
  ].join(', ')
  expect(lines(main)).toContain(keptLine(NAMES[B]!, settings))
  expect(described(select(main))).toContain(keptLine(NAMES[B]!, settings))
  type(contextBox(main), '4096')
  expect(lines(main)).toContain(
    keptLine(
      NAMES[B]!,
      settings.replace(`${en('model-profile-context-size')} 32768, `, ''),
    ),
  )
})

test('128 CM128.5 and 128.7: no setting left draws no kept line and no layers line', async () => {
  const page = await open({ held: { 'ctx-size': '0' } })
  await picked(page, B)
  expect(field(page.main).textContent).not.toContain('Kept from')
  expect(field(page.main).textContent).not.toContain(' layers; ')
})

test('128 CM128.7: layer counts that differ add one line after the kept line; equal counts add none', async () => {
  const page = await open()
  const { main } = page
  await picked(page, B)
  const all = lines(main)
  expect(all.indexOf(layersLine())).toBe(
    all.indexOf(keptLine(NAMES[B]!, KEPT_ALL())) + 1,
  )
  await picked(page, C)
  expect(lines(main)).toContain(keptLine(NAMES[C]!, KEPT_ALL()))
  expect(field(main).textContent).not.toContain(' layers; ')
})

test('128 CM128.8: the kept name is said under the name and in its description, until the name is edited', async () => {
  const page = await open()
  const { main } = page
  await picked(page, B)
  const line = nameLine(NAME, NAMES[B]!)
  const under = nameBox(main).closest('.field')!
  expect(under.textContent).toContain(line)
  expect(described(nameBox(main))).toContain(line)
  type(nameBox(main), 'Coder2')
  expect(under.textContent).not.toContain(line)
  expect(under.textContent).toContain(
    en('instance-profile-entry-name-warning', NAME, 'Coder2'),
  )
})

test('128 CM128.9: the pick is heard once from a hidden status in the field, emptied by the next edit', async () => {
  const page = await open()
  const { main } = page
  await picked(page, B)
  const heard = () =>
    [...field(main).querySelectorAll('[role="status"].visually-hidden')]
      .map((el) => el.textContent)
      .join('')
  await waitFor(() => expect(heard()).toContain(layersLine()))
  expect(heard()).toContain(keptLine(NAMES[B]!, KEPT_ALL()))
  expect(heard()).toContain(nameLine(NAME, NAMES[B]!))
  // The visible lines are not live.
  expect(
    within(field(main) as HTMLElement)
      .getAllByText(layersLine())
      .filter((el) => el.matches('p.field-hint'))
      .every((el) => el.closest('[aria-live], [role="status"]') === null),
  ).toBe(true)
  type(contextBox(main), '4096')
  expect(heard()).toBe('')
})

// ── CM128.10, 128.11: the save ──────────────────────────────────────────

test('128 CM128.10: a pick alone is dirty and sends same-as with the rest; after the 200 the page is the picked model with no read', async () => {
  const page = await open()
  const { bff, main } = page
  expect(off(button(main, 'save-button'))).toBe(true)
  await picked(page, B)
  fireEvent.click(button(main, 'save-button'))
  await within(main).findByText(en('save-saved'))
  expect(puts(bff)).toHaveLength(1)
  expect(puts(bff)[0]).toMatchObject({ 'same-as': B, 'ctx-size': '32768' })
  expect(puts(bff)[0]).not.toHaveProperty('display-name')
  await quiet(bff)
  expect(bff.to('GET', ENTRY_PATH)).toHaveLength(1)
  expect(select(main).value).toBe(B)
  expect(summary(main)).toContain(NAMES[B])
  expect(field(main).textContent).not.toContain('Kept from')
  expect(off(button(main, 'save-button'))).toBe(true)
  // The picked model is the saved one now: it is not sent again.
  type(contextBox(main), '4096')
  fireEvent.click(button(main, 'save-button'))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect(puts(bff)[1]).not.toHaveProperty('same-as')
})

test('128 CM128.10: picking the saved model back leaves the form clean, and Discard puts the saved model back', async () => {
  const page = await open()
  const { main } = page
  await picked(page, B)
  expect(off(button(main, 'save-button'))).toBe(false)
  await pick(main, A)
  await waitFor(() => expect(off(button(main, 'save-button'))).toBe(true))
  await picked(page, B)
  fireEvent.click(button(main, 'save-discard'))
  expect(select(main).value).toBe(A)
  expect(field(main).textContent).not.toContain('Kept from')
  expect(off(button(main, 'save-button'))).toBe(true)
})

test('128 CM128.11: a model change that leaves a running instance offers its restart and asks nothing', async () => {
  const page = await open({
    options: {
      instanceProfileModelSave: () =>
        reply(200, {
          revision: 'r-saved',
          running: ['default'],
          notConverged: [],
        }),
    },
  })
  await picked(page, B)
  fireEvent.click(button(page.main, 'save-button'))
  await within(page.main).findByRole('button', {
    name: en('restart-offer-button', 'default'),
  })
  expect(within(page.main).queryByRole('group', { name: /Restart/ })).toBeNull()
  expect(page.bff.to('POST', '/api/instances/default/restart')).toEqual([])
})

// ── CM128.12: it does not fit ───────────────────────────────────────────

test('128 CM128.12: a model change that does not fit says so in the bar, offers no restart for it, and keeps the reason under the select', async () => {
  const page = await open({
    options: {
      instanceProfileModelSave: () =>
        reply(200, {
          revision: 'r-saved',
          running: ['default', 'coder'],
          notConverged: [{ instance: 'default', key: 'zz-why', args: [] }],
        }),
    },
  })
  const { main } = page
  await picked(page, B)
  fireEvent.click(button(main, 'save-button'))
  await within(main).findByRole('button', {
    name: en('restart-offer-button', 'coder'),
  })
  const bar = main.querySelector<HTMLElement>('.save-bar')!
  expect(bar.textContent).toContain('The model served until now stays')
  expect(
    within(bar).queryByRole('button', {
      name: en('restart-offer-button', 'default'),
    }),
  ).toBeNull()
  const reason = en('unfit-other', 'zz-why')
  expect(bar.textContent).not.toContain(reason)
  const under = () =>
    [...field(main).querySelectorAll('p')].find((p) =>
      p.textContent!.includes(reason),
    )
  expect(under()?.textContent).toContain('its latest settings are not applied')
  expect(under()!.querySelector('svg')).not.toBeNull()
  expect(
    under()!.closest('[aria-live], [role="status"], [role="alert"]'),
  ).toBeNull()
  type(contextBox(main), '4096')
  expect(under()).toBeDefined()
  await pick(main, C)
  expect(under()).toBeUndefined()
})

// ── CM128.13: refusals ──────────────────────────────────────────────────

const refusing = (body: Record<string, unknown>): BffOptions => ({
  instanceProfileModelSave: () => reply(422, body),
})

async function refusedOnSelect(page: Page, text: string) {
  const { main } = page
  await picked(page, B)
  type(contextBox(main), '4096')
  fireEvent.click(button(main, 'save-button'))
  await within(field(main) as HTMLElement).findByText(text)
  expect(select(main).getAttribute('aria-invalid')).toBe('true')
  expect(described(select(main))).toContain(text)
  await waitFor(() => expect(document.activeElement).toBe(select(main)))
  expect(main.querySelector('.save-bar')!.textContent).not.toContain(text)
  expect(select(main).value).toBe(B)
  expect(contextBox(main).value).toBe('4096')
}

test.each([
  [
    'no-model-profile-named',
    { key: 'no-model-profile-named', args: [B], field: 'model' },
    () => en('api-no-model-profile-for-engine', 'llama.cpp'),
  ],
  [
    'a key with no row on the page',
    { key: 'not-one-of', args: ['spec-type', 'x', 'y'], field: 'spec-type' },
    () => en('api-not-one-of', 'spec-type', 'x', 'y'),
  ],
])(
  '128 CM128.13: a save with same-as refused for %s marks and focuses the select, and a pick clears it',
  async (_n, body, text) => {
    const page = await open({ options: refusing(body) })
    await refusedOnSelect(page, text())
    expect(page.main.querySelector('.save-bar')!.textContent).toContain(
      en('save-invalid'),
    )
    await pick(page.main, C)
    expect(select(page.main).getAttribute('aria-invalid')).not.toBe('true')
  },
)

// ── CM128.14: changed elsewhere ─────────────────────────────────────────

/** A 409 then the entry read again naming `fresh` as the model. */
function stale(fresh: string, extra: Setup = {}): Setup {
  return {
    entry: (n) =>
      n === 1 ? {} : { extra: { shadowOf: { id: fresh, name: NAMES[fresh] } } },
    options: {
      instanceProfileModelSave: () =>
        reply(409, { key: 'stale-revision', args: [] }),
    },
    ...extra,
  }
}

async function saveStale(page: Page) {
  fireEvent.click(button(page.main, 'save-button'))
  await waitFor(() => expect(page.bff.to('GET', ENTRY_PATH)).toHaveLength(2))
  await quiet(page.bff)
}

const clash = () => en('save-rebased-clash', FIELD())

test('128 CM128.14: the same model read again keeps the pick', async () => {
  const page = await open(stale(A))
  await picked(page, B)
  await saveStale(page)
  await within(page.main).findByText(en('save-rebased'))
  expect(select(page.main).value).toBe(B)
})

test('128 CM128.14: another model there and none picked here: the page takes it, reading it first, and names Model profile', async () => {
  const page = await open(stale(C))
  type(contextBox(page.main), '4096')
  await saveStale(page)
  await within(page.main).findByText(clash())
  expect(select(page.main).value).toBe(C)
  expect(summary(page.main)).toContain(NAMES[C])
  expect(
    page.bff.calls.some((c) => c.path === `/api/profiles/model/${C}`),
  ).toBe(true)
})

test('128 CM128.14: another model that cannot be read says save-rebase-failed', async () => {
  const page = await open(
    stale(C, {
      document: (id) =>
        id === C
          ? reply(503, { key: 'client-unavailable', args: [] })
          : undefined,
    }),
  )
  type(contextBox(page.main), '4096')
  await saveStale(page)
  await within(page.main).findByText(en('save-rebase-failed'))
  expect(select(page.main).value).toBe(A)
})

test('128 CM128.14: another model there and one picked here: the pick stays on top, named in the note', async () => {
  const page = await open(stale(C))
  await picked(page, B)
  await saveStale(page)
  await within(page.main).findByText(clash())
  expect(select(page.main).value).toBe(B)
  expect(summary(page.main)).toContain(NAMES[C])
})

test('128 CM128.14: a pick that is the fresh model is no edit any more', async () => {
  const page = await open(stale(B))
  await picked(page, B)
  await saveStale(page)
  await waitFor(() => expect(summary(page.main)).toContain(NAMES[B]))
  expect(select(page.main).value).toBe(B)
  expect(off(button(page.main, 'save-button'))).toBe(true)
})

test('128 CM128.14: the read after the Enabled switch takes a model changed elsewhere', async () => {
  const { main } = await open(stale(C))
  fireEvent.click(within(main).getByRole('switch'))
  await waitFor(() => expect(select(main).value).toBe(C))
  expect(summary(main)).toContain(NAMES[C])
})

// ── Strata: CM128.4, 128.6, 128.13 ──────────────────────────────────────

const SWIFT = { pack: '/p', native: '/n.gguf', mmproj: '/m.gguf' }
/** `qwen-b` is a nemochonk model with no projector, `qwen-c` an inkling2 one. */
const STRATA_MODELS: Record<string, Record<string, string>> = {
  [A]: SWIFT,
  [B]: { shape: 'nemochonk', pack: '/p2' },
  [C]: { ...SWIFT, shape: 'inkling2' },
}
const STRATA_HELD = {
  gpu: '0,1',
  'layer-split': '24',
  kv: 'q4_0',
  vision: 'cpu',
  'max-context': '8192',
  'expert-profile-learn': 'on',
}
const strataPage = (setup: Setup = {}) =>
  open({
    engine: 'strata',
    held: STRATA_HELD,
    models: STRATA_MODELS,
    ...setup,
  })
const group = (main: HTMLElement, key: string) =>
  within(main).getByRole('group', { name: en(key) })
const openCards = (main: HTMLElement) => {
  for (const toggle of main.querySelectorAll<HTMLElement>(
    'h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(toggle)
}
const removed = () => en('strata-shape-removed', 'nemochonk')

test('128 CM128.6: the settings the picked Strata model does not take are named, their rows say Save removes them, and Save sends null for each', async () => {
  const page = await strataPage()
  const { bff, main } = page
  openCards(main)
  await picked(page, B)
  openCards(main)
  // 131 UL131.3: after the kept line it says "the new model".
  const lead = en('instance-profile-entry-model-dropped-next', '')
    .replace(/\.$/, '')
    .trim()
  const dropped = lines(main).find((l) => l!.startsWith(lead))
  expect(dropped, 'the removed line').toBeDefined()
  for (const part of [
    `${en('strata-entry-layer-split')} 24`,
    `${en('strata-entry-kv')} q4_0`,
    en('strata-entry-vision-label'),
    en('strata-entry-learn'),
  ])
    expect(dropped).toContain(part)
  expect(dropped).not.toContain(en('strata-entry-context'))
  // Kept settings do not repeat a removed one.
  expect(lines(main)).toContain(
    keptLine(NAMES[B]!, `${en('strata-entry-context')} 8192`),
  )
  expect(group(main, 'strata-entry-layer-split').textContent).toContain(
    removed(),
  )
  expect(group(main, 'strata-entry-kv').textContent).toContain(removed())
  fireEvent.click(button(main, 'save-button'))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]).toEqual({
    'same-as': B,
    'layer-split': null,
    kv: null,
    vision: null,
    'expert-profile-learn': null,
  })
})

test('128 CM128.4 and 128.6: picking the old Strata model again brings every setting back', async () => {
  const page = await strataPage()
  const { main } = page
  openCards(main)
  await picked(page, B)
  expect(
    within(main).getByText(en('strata-shape-fewer', 'nemochonk')),
  ).toBeDefined()
  await pick(main, A)
  await quiet(page.bff)
  openCards(main)
  expect(main.textContent).not.toContain(removed())
  expect(main.textContent).not.toContain('Save removes')
  expect(
    within(group(main, 'strata-entry-layer-split')).getByRole('slider'),
  ).toHaveProperty('value', '24')
  expect(off(button(main, 'save-button'))).toBe(true)
})

test('128 CM128.6: a kv format the picked shape does not take says Save goes back to the default, and a format it takes is sent', async () => {
  const page = await strataPage({ held: { kv: 'q4_0' } })
  const { bff, main } = page
  openCards(main)
  await picked(page, C)
  openCards(main)
  const reset = en('strata-shape-kv-reset', 'inkling2', 'q4_0')
  expect(group(main, 'strata-entry-kv').textContent).toContain(reset)
  const kv = within(group(main, 'strata-entry-kv')).getByRole(
    'combobox',
  ) as HTMLSelectElement
  type(kv, 'fp16')
  expect(group(main, 'strata-entry-kv').textContent).not.toContain(reset)
  fireEvent.click(button(main, 'save-button'))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]).toEqual({ 'same-as': C, kv: 'fp16' })
})

async function strataRefused(body: Record<string, unknown>) {
  const page = await strataPage({
    held: { vision: 'cpu' },
    models: { [A]: SWIFT, [B]: SWIFT },
    options: refusing(body),
  })
  openCards(page.main)
  await picked(page, B)
  fireEvent.click(button(page.main, 'save-button'))
  return page
}

test('128 CM128.13: strata-model-key-missing for mmproj marks the Picture reader row with its own words', async () => {
  const { main } = await strataRefused({
    key: 'strata-model-key-missing',
    args: ['mmproj'],
  })
  const text = en('strata-entry-vision-no-file', NAMES[B]!)
  await waitFor(() =>
    expect(group(main, 'strata-entry-vision-label').textContent).toContain(
      text,
    ),
  )
  const row = within(group(main, 'strata-entry-vision-label')).getByRole(
    'combobox',
  )
  expect(row.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(row))
  expect(select(main).getAttribute('aria-invalid')).not.toBe('true')
})

test.each([
  [
    'strata-model-key-missing of another key',
    { key: 'strata-model-key-missing', args: ['pack'] },
    () => en('api-strata-model-key-missing', 'pack'),
  ],
  [
    'strata-expert-profile-save-twice',
    { key: 'strata-expert-profile-save-twice', args: [] },
    () => en('api-strata-expert-profile-save-twice', NAMES[B]!),
  ],
])('128 CM128.13: %s is shown on the select', async (_n, body, text) => {
  const { main } = await strataRefused(body)
  await within(field(main) as HTMLElement).findByText(text())
  expect(select(main).getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(select(main)))
})

// ── Review of CM3 ───────────────────────────────────────────────────────

test("128 CM128.14: a pick whose read fails after the switch's read moved the saved model falls back to that model, and Save sends no same-as (CM3 review D1)", async () => {
  const gate = deferred()
  const page = await open({
    entry: (n) =>
      n === 1 ? {} : { extra: { shadowOf: { id: C, name: NAMES[C] } } },
    document: (id) => (id === B ? gate.promise : undefined),
  })
  const { bff, main } = page
  await pick(main, B)
  fireEvent.click(within(main).getByRole('switch'))
  await waitFor(() => expect(summary(main)).toContain(NAMES[C]))
  expect(select(main).value).toBe(B)
  gate.resolve(reply(503, { key: 'client-unavailable', args: [] }))
  await within(field(main) as HTMLElement).findByText(
    en('instance-profile-entry-model-unread', NAMES[B]!),
  )
  await quiet(bff)
  expect(select(main).value).toBe(C)
  expect(off(button(main, 'save-button'))).toBe(true)
  type(contextBox(main), '4096')
  fireEvent.click(button(main, 'save-button'))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]).not.toHaveProperty('same-as')
})

test("128 CM128.14: a Save made while the switch's read still reads the moved model is not overwritten by it (CM3 review D2)", async () => {
  const gate = deferred()
  const page = await open({
    entry: (n) =>
      n === 1 ? {} : { extra: { shadowOf: { id: C, name: NAMES[C] } } },
    document: (id) => (id === C ? gate.promise : undefined),
  })
  const { bff, main } = page
  fireEvent.click(within(main).getByRole('switch'))
  await waitFor(() =>
    expect(bff.calls.some((c) => c.path === `/api/profiles/model/${C}`)).toBe(
      true,
    ),
  )
  type(contextBox(main), '4096')
  fireEvent.click(button(main, 'save-button'))
  await within(main).findByText(en('save-saved'))
  gate.resolve(reply(200, modelProfileDoc({}, { id: C, name: NAMES[C] })))
  await quiet(bff)
  type(contextBox(main), '2048')
  fireEvent.click(button(main, 'save-button'))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect(
    (bff.to('PUT', ENTRY_PATH)[1]!.body as { revision: string }).revision,
  ).toBe('r-saved')
})

test('128 CM128.6: an invalid value in a row the picked Strata model removes does not block Save, and blocks again on the first model (CM3 review D3)', async () => {
  const page = await strataPage({
    held: { gpu: '0,1', 'layer-split': '24' },
    info: () => reply(503),
  })
  const { bff, main } = page
  openCards(main)
  const split = () =>
    within(group(main, 'strata-entry-layer-split')).getByRole('textbox')
  type(split(), '1')
  await picked(page, B)
  await pick(main, A)
  await quiet(bff)
  fireEvent.click(button(main, 'save-button'))
  await within(main).findByText(en('save-invalid'))
  expect(puts(bff)).toEqual([])
  await picked(page, B)
  fireEvent.click(button(main, 'save-button'))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]).toEqual({ 'same-as': B, 'layer-split': null })
})

test('128 CM128.3: a failed read after a landed pick returns to that pick, not to the saved model (CM3 review D4)', async () => {
  const page = await open({
    document: (id) =>
      id === C
        ? reply(503, { key: 'client-unavailable', args: [] })
        : undefined,
  })
  const { bff, main } = page
  await picked(page, B)
  await pick(main, C)
  await within(field(main) as HTMLElement).findByText(
    en('instance-profile-entry-model-unread', NAMES[C]!),
  )
  await quiet(bff)
  expect(select(main).value).toBe(B)
  expect(lines(main)).toContain(keptLine(NAMES[B]!, KEPT_ALL()))
  fireEvent.click(button(main, 'save-button'))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]).toMatchObject({ 'same-as': B })
})

// ── Brief 131 (fe/briefs/131-web-ui-leftovers.md), part 1 ───────────────

/** The line that says Save removes settings, whichever of the two texts. */
const lossLine = (main: HTMLElement) =>
  [...field(main).querySelectorAll('p.field-hint')].find((p) =>
    p.textContent!.includes('so Save removes them'),
  )!

test('131 UL131.2: the Notice of the removed settings is in the text colour, not muted (design review, sheet cascade)', async () => {
  const page = await strataPage()
  const { main } = page
  openCards(main)
  await picked(page, B)
  const el = lossLine(main)
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  let winner: { part: string; color: string } | undefined
  for (const r of rulesOf(css).filter((r) => !r.inAt)) {
    const color = declOf(r.body, 'color')
    if (color === undefined) continue
    for (const part of parts(r.selector))
      if (
        !part.includes('::') &&
        el.matches(part) &&
        (winner === undefined || !beats(winner.part, part))
      )
        winner = { part, color }
  }
  expect(winner?.color).toBe('var(--text)')
})

test('131 UL131.2: the removed settings are a Notice with a hidden icon and the words in one span, last of the field lines, described and not live; the other lines stay plain', async () => {
  const page = await strataPage()
  const { main } = page
  openCards(main)
  await picked(page, B)
  const loss = lossLine(main)
  expect(loss.classList.contains('notice')).toBe(true)
  const icon = loss.querySelector('svg.icon')
  expect(icon, 'the triangle-alert icon').not.toBeNull()
  expect(icon!.getAttribute('aria-hidden')).toBe('true')
  expect([...loss.children].map((c) => c.tagName.toLowerCase())).toEqual([
    'svg',
    'span',
  ])
  expect(loss.querySelector('span')!.textContent).toBe(loss.textContent)
  const all = [...field(main).querySelectorAll('p.field-hint')]
  expect(all.at(-1)).toBe(loss)
  expect(all.filter((p) => p.classList.contains('notice'))).toEqual([loss])
  expect(described(select(main)).at(-1)).toBe(loss.textContent)
  expect(loss.closest('[aria-live], [role="status"]')).toBeNull()
})

test('131 UL131.3: after a kept line the removed line says "the new model", and the hidden status gets the same words', async () => {
  const page = await strataPage()
  const { main } = page
  openCards(main)
  await picked(page, B)
  const loss = lossLine(main).textContent!
  const [before] = en(
    'instance-profile-entry-model-dropped-next',
    '\u0000',
  ).split('\u0000')
  expect(loss.startsWith(before!)).toBe(true)
  expect(loss).not.toContain(NAMES[B])
  await waitFor(() =>
    expect(
      [...field(main).querySelectorAll('[role="status"].visually-hidden')]
        .map((el) => el.textContent)
        .join(''),
    ).toContain(loss),
  )
})

test('131 UL131.3: with no kept line the removed line names the picked model', async () => {
  const page = await strataPage({ held: { kv: 'q4_0', 'layer-split': '24' } })
  const { main } = page
  openCards(main)
  await picked(page, B)
  expect(field(main).textContent).not.toContain('Kept from')
  const [before] = en(
    'instance-profile-entry-model-dropped',
    NAMES[B]!,
    '\u0000',
  ).split('\u0000')
  expect(lossLine(main).textContent!.startsWith(before!)).toBe(true)
  expect(lossLine(main).classList.contains('notice')).toBe(true)
})
