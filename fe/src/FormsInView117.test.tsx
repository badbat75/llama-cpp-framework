// Brief 117 (fe/briefs/117-forms-in-view.md), FV117.1 to FV117.5. Names: `117 FV117.n:`.
// Every form that opens in place calls `revealForm` once per opening, on its own
// `form`, with `{ block: 'nearest' }`, and carries `.form-in-place`. jsdom has no
// layout, so the spy is on `scrollIntoView` and the stylesheet is read as text. The
// outcome on screen (24 px under the form) is the UX probe `form-in-view`.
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
import { revealForm } from './revealForm.ts'
import { instanceProfileHref } from './route.ts'
import {
  deferred,
  en,
  fakeBff,
  navigate,
  reply,
  SETTINGS,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
  type SettingsBody,
} from './test/bff.ts'

const nearest = { block: 'nearest' }

let dialogs: ReturnType<typeof stubDialog>
let spy: ReturnType<typeof vi.fn>

function install() {
  spy = vi.fn()
  for (const proto of [Element.prototype, HTMLElement.prototype])
    Object.defineProperty(proto, 'scrollIntoView', {
      configurable: true,
      writable: true,
      value: spy,
    })
}

beforeEach(() => {
  dialogs = stubDialog()
  startAt('#/')
  install()
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  for (const proto of [Element.prototype, HTMLElement.prototype])
    delete (proto as { scrollIntoView?: unknown }).scrollIntoView
  startAt('')
})

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

// ── FV117.1: the helper ────────────────────────────────────────────────────

test('117 FV117.1: revealForm calls scrollIntoView once on the form with { block: nearest } and no other option', () => {
  const form = document.createElement('form')
  revealForm(form)
  expect(spy).toHaveBeenCalledTimes(1)
  expect(spy.mock.contexts[0]).toBe(form)
  expect(spy).toHaveBeenCalledWith(nearest)
})

test('117 FV117.1: revealForm does not throw on null, or on an element without scrollIntoView (jsdom)', () => {
  expect(() => revealForm(null)).not.toThrow()
  for (const proto of [Element.prototype, HTMLElement.prototype])
    delete (proto as { scrollIntoView?: unknown }).scrollIntoView
  expect(() => revealForm(document.createElement('form'))).not.toThrow()
})

// ── FV117.3: the class and its rule ────────────────────────────────────────

test('117 FV117.3: index.css has one .form-in-place rule that holds at every width, with scroll-margin-bottom: var(--space-5)', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const hits = [
    ...css.matchAll(/(^|\})\s*([^{}@]*\.form-in-place[^{}]*)\{([^{}]*)\}/g),
  ]
  expect(hits, 'one rule names .form-in-place').toHaveLength(1)
  expect(hits[0]![2]!.trim()).toBe('.form-in-place')
  expect(hits[0]![3]!.replace(/\s+/g, ' ').trim()).toBe(
    'scroll-margin-bottom: var(--space-5);',
  )
  const at = css.indexOf(hits[0]![2]!)
  const media = css.lastIndexOf('@media', at)
  const close = css.lastIndexOf('}\n}', at)
  expect(
    media < 0 || close > media,
    'the rule is not inside an @media block',
  ).toBe(true)
})

// ── Helpers shared by the six forms ────────────────────────────────────────

type Opening = {
  main: HTMLElement
  /** The control that opens the form. */
  opener: () => HTMLElement
  /** The form once it is open. */
  form: () => Promise<HTMLElement>
  /** Called when the opening's own read has settled (New instance). */
  settle?: () => Promise<void>
}

const SERVERS: ServerProfile[] = [
  { id: 'default', engine: 'llama.cpp', port: 8080, tags: [], instance: null },
]
const IPOOL: InstanceProfile[] = [
  { id: 'lab', name: 'Lab profile', server: 'default', models: [], usedBy: [] },
]
const RUNNING: Instance = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'active',
  port: 8080,
  serverProfile: 'default',
  removable: false,
}

async function onOverview(options: BffOptions = {}): Promise<Opening> {
  startAt('#/')
  fakeBff({
    serverProfiles: SERVERS,
    instanceProfiles: IPOOL,
    instances: [RUNNING],
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('list')
  return {
    main,
    opener: () => {
      const all = [...main.querySelectorAll<HTMLElement>('.ot-add')]
      expect(all, 'the list ends with one +').toHaveLength(1)
      return all[0]!
    },
    form: () =>
      within(main).findByRole('form', { name: en('instances-new-title') }),
  }
}

async function onList(
  hash: string,
  ready: string,
  opener: string,
  title: string,
  options: BffOptions,
): Promise<Opening> {
  startAt(hash)
  fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: en(ready) })
  await waitFor(() =>
    expect(within(main).getByRole('button', { name: en(opener) })).toBeTruthy(),
  )
  return {
    main,
    opener: () => within(main).getByRole('button', { name: en(opener) }),
    form: () => within(main).findByRole('form', { name: en(title) }),
  }
}

const onServerProfiles = () =>
  onList(
    '#/profiles/server',
    'server-profiles-title',
    'server-profiles-new',
    'server-profiles-new-title',
    { serverProfiles: SERVERS },
  )

const onInstanceProfiles = () =>
  onList(
    '#/profiles/instance',
    'instance-profiles-title',
    'instance-profiles-new',
    'instance-profiles-new-title',
    { instanceProfiles: IPOOL, serverProfiles: SERVERS },
  )

const onModelProfiles = () =>
  onList(
    '#/profiles/model',
    'model-profiles-title',
    'model-profiles-new',
    'model-profiles-new-title',
    {
      modelProfiles: [
        {
          id: 'Qwen3-27B',
          engine: 'llama.cpp',
          engineAvailable: true,
          enabled: true,
          model: '/m/q.gguf',
        } as ModelProfile,
      ],
    },
  )

const KEY = {
  id: '3f2a9c01',
  name: 'laptop',
  created: 1765378800,
  createdBy: 'emiliano',
}

async function onGateway(settings: SettingsBody = SETTINGS): Promise<Opening> {
  fakeBff({ settings, gatewayKeys: () => reply(200, { keys: [KEY] }) })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  return {
    main,
    opener: () =>
      main.querySelector<HTMLElement>('#gateway-keys-new') as HTMLElement,
    form: () =>
      within(main).findByRole('form', { name: en('gateway-keys-new') }),
  }
}

const PROFILE = '8af019de'
const LISTED = '1ffa699d'
const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder' },
  model: { [LISTED]: 'Qwen4' },
}

async function onShadow(): Promise<Opening> {
  startAt(instanceProfileHref(PROFILE))
  fakeBff({
    instanceProfiles: [
      { id: PROFILE, server: 'default', models: [LISTED], usedBy: [] },
    ],
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [{ id: LISTED, keys: 0 }],
        usedBy: [],
        revision: 'r1',
      }),
    serverProfiles: [{ id: 'default', tags: [], port: 8080 }],
    modelProfiles: [
      {
        id: LISTED,
        engine: 'llama.cpp',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: `/m/${LISTED}.gguf`,
      },
    ],
    profileNames: NAMES,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await waitFor(() =>
    expect(main.querySelector(`#model-${LISTED}-another`)).not.toBeNull(),
  )
  return {
    main,
    opener: () => main.querySelector<HTMLElement>(`#model-${LISTED}-another`)!,
    form: () =>
      within(main).findByRole('form', {
        name: en('instance-profile-shadow-another-title', 'Qwen4'),
      }),
  }
}

const forms: [string, () => Promise<Opening>][] = [
  ['New instance', onOverview],
  ['New server profile', onServerProfiles],
  ['New instance profile', onInstanceProfiles],
  ['New model profile', onModelProfiles],
  ['New API key', () => onGateway()],
  ['Add another Shadow', onShadow],
]

// ── FV117.2, FV117.3, FV117.5: one call per opening, on the form ───────────

test.each(forms)(
  '117 FV117.2: %s: the opening scrolls its own form into view once, nearest',
  async (_name, setup) => {
    const o = await setup()
    await new Promise((r) => setTimeout(r, 0))
    spy.mockClear()
    press(o.opener())
    const form = await o.form()
    await waitFor(() => expect(spy).toHaveBeenCalledTimes(1))
    expect(spy).toHaveBeenCalledWith(nearest)
    expect(spy.mock.contexts[0], 'on the form itself').toBe(form)
  },
)

test.each(forms)(
  '117 FV117.3: %s: the form carries the class form-in-place',
  async (_name, setup) => {
    const o = await setup()
    press(o.opener())
    const form = await o.form()
    expect(form.classList.contains('form-in-place')).toBe(true)
  },
)

test.each(forms)(
  '117 FV117.2: %s: a second press of the opener and a Cancel add no call; opening again calls once more',
  async (_name, setup) => {
    const o = await setup()
    await new Promise((r) => setTimeout(r, 0))
    spy.mockClear()
    press(o.opener())
    await o.form()
    await waitFor(() => expect(spy).toHaveBeenCalledTimes(1))
    // The opener toggles on most pages (the form closes) and only refocuses on the
    // Shadow's row: either way the press reveals nothing.
    press(o.opener())
    await new Promise((r) => setTimeout(r, 20))
    expect(spy, 'the opener pressed again').toHaveBeenCalledTimes(1)
    const open = o.main.querySelector('form.form-in-place, form')
    if (open !== null) {
      fireEvent.click(
        within(open as HTMLElement).getByRole('button', {
          name: en('create-cancel'),
        }),
      )
      await waitFor(() => expect(o.main.querySelector('form')).toBeNull())
    }
    expect(spy, 'closing').toHaveBeenCalledTimes(1)
    press(o.opener())
    await o.form()
    await waitFor(() => expect(spy).toHaveBeenCalledTimes(2))
  },
)

test.each(forms)(
  '117 FV117.2: %s: Cancel on the open form adds no call',
  async (_name, setup) => {
    const o = await setup()
    await new Promise((r) => setTimeout(r, 0))
    spy.mockClear()
    press(o.opener())
    const form = await o.form()
    await waitFor(() => expect(spy).toHaveBeenCalledTimes(1))
    fireEvent.click(
      within(form).getByRole('button', { name: en('create-cancel') }),
    )
    await waitFor(() => expect(o.main.querySelector('form')).toBeNull())
    expect(spy).toHaveBeenCalledTimes(1)
  },
)

test('117 FV117.2: New instance: no call while the instance profile read is pending, one when the pool lands', async () => {
  const gate = deferred()
  const o = await onOverview({ instanceProfiles: () => gate.promise })
  spy.mockClear()
  press(o.opener())
  const form = await o.form()
  await new Promise((r) => setTimeout(r, 20))
  expect(spy, 'nothing before the answer').not.toHaveBeenCalled()
  gate.resolve(reply(200, { rows: IPOOL }))
  await within(form).findByRole('combobox', {
    name: en('instance-new-instance-profile'),
  })
  await waitFor(() => expect(spy).toHaveBeenCalledTimes(1))
  expect(spy).toHaveBeenCalledWith(nearest)
  expect(spy.mock.contexts[0]).toBe(form)
})

test('117 FV117.2: New instance: a failed pool read also reveals the form, once', async () => {
  const gate = deferred()
  const o = await onOverview({ instanceProfiles: () => gate.promise })
  spy.mockClear()
  press(o.opener())
  const form = await o.form()
  expect(spy).not.toHaveBeenCalled()
  gate.resolve(reply(500, { key: 'request-failed', args: [] }))
  await waitFor(() => expect(spy).toHaveBeenCalledTimes(1))
  await new Promise((r) => setTimeout(r, 20))
  expect(spy).toHaveBeenCalledTimes(1)
  expect(spy.mock.contexts[0]).toBe(form)
})

// ── New API key: the warning's press ───────────────────────────────────────

const open68 = (): SettingsBody => ({
  ...SETTINGS,
  settings: {
    ...SETTINGS.settings,
    'gateway.listen': { ...SETTINGS.settings['gateway.listen']! },
  },
  gateway: { installed: true, enabled: true, state: 'active', open: 'network' },
})

test('117 FV117.2: New API key from the warning: the Name scroll of 68 NK.5 first, then the form, two calls in all', async () => {
  const o = await onGateway(open68())
  spy.mockClear()
  const create = o.main.querySelector<HTMLElement>(
    'button#settings-gateway-open-create',
  )
  expect(create, 'the warning offers Create a key').not.toBeNull()
  press(create!)
  const form = await o.form()
  await waitFor(() => expect(spy).toHaveBeenCalledTimes(2))
  const [first, second] = spy.mock.contexts as Element[]
  expect(first?.id, 'the Name field first (68 NK.5)').toBe('gateway-key-name')
  expect(second, 'then the form').toBe(form)
  expect(spy.mock.calls[1]).toEqual([nearest])
})

test('117 FV117.2: New API key from its own + makes one call, on the form, and none on the Name field', async () => {
  const o = await onGateway(open68())
  spy.mockClear()
  press(o.opener())
  const form = await o.form()
  await waitFor(() => expect(spy).toHaveBeenCalledTimes(1))
  expect(spy.mock.contexts[0]).toBe(form)
})

// ── Add a model profile (brief 115) keeps its call and gets the class ──────

test('117 FV117.3: the Add a model profile form carries form-in-place and is revealed once (brief 115)', async () => {
  startAt(instanceProfileHref(PROFILE))
  fakeBff({
    instanceProfiles: [
      { id: PROFILE, server: 'default', models: [LISTED], usedBy: [] },
    ],
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [{ id: LISTED, keys: 0 }],
        usedBy: [],
        revision: 'r1',
      }),
    serverProfiles: [{ id: 'default', tags: [], port: 8080 }],
    modelProfiles: [],
    profileNames: NAMES,
  })
  render(<App />)
  const main = screen.getByRole('main')
  const plus = await within(main).findByRole('button', {
    name: en('instance-profile-models-add'),
  })
  await new Promise((r) => setTimeout(r, 20))
  spy.mockClear()
  press(plus)
  const form = await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  expect(form.classList.contains('form-in-place')).toBe(true)
  expect(spy).toHaveBeenCalledTimes(1)
  expect(spy.mock.contexts[0]).toBe(form)
  expect(document.activeElement, 'focus stays on the + (83.1)').toBe(plus)
})
