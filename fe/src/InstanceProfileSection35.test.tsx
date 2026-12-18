// Brief 35, the engines' port refusals (fe/briefs/35-port-refusals.md, section 5,
// criterion 35 P.6): the instance page's Instance profile section answers the
// switch's refusals with the text of each. A switch that would give the
// instance an address a framework component holds, or one an instance holds,
// names the holder in the section's alert, as the address save does (35 P.3 to
// P.5); the section keeps the profile it runs.
//
// The English of each new key is the brief's own sentence: the texts sit in the
// `EN` mirror of fe/src/test/bff.ts (the brief's section 2), and `en_US.json` is
// pinned to that mirror by `1a strings` and by 35 P.7.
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
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'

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

/** The instance profile pool: the one the instance runs, and another to switch to. */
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
]

const SERVERS: ServerProfile[] = [
  { id: 'default', engine: 'llama.cpp', port: 8580, tags: [], instance: null },
]

const PROFILE_PUT = '/api/instances/default/profile'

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

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The instance page, with its head read. */
async function instanceLoaded(options: BffOptions = {}) {
  const bff = fakeBff({
    instances: [ITEM],
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: /^/ })
  await flushTasks(6)
  return { bff, main }
}

/** The instance profile section of 26.13, found by its heading. */
async function profileSection(main: HTMLElement): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-title'),
  })
  const s = h2.closest('section') ?? h2.parentElement
  expect(s, 'the profile section holds its heading').not.toBeNull()
  // The selected option of the select: findByText would also match an option
  // that is not the one the instance runs.
  await waitFor(() => {
    const sel = within(s as HTMLElement).getByRole('combobox', {
      name: en('instance-profile-switch-label'),
    }) as HTMLSelectElement
    expect(sel.selectedOptions[0]?.textContent).toBe('Default profile')
  })
  return s as HTMLElement
}

function profileSelect(s: HTMLElement): HTMLSelectElement {
  return within(s).getByRole('combobox', {
    name: en('instance-profile-switch-label'),
  }) as HTMLSelectElement
}

function profileButton(s: HTMLElement): HTMLButtonElement {
  return within(s).getByRole('button', {
    name: en('instance-profile-switch'),
  }) as HTMLButtonElement
}

function sentPut(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.calls
    .filter((c) => c.method === 'PUT' && c.path === PROFILE_PUT)
    .map((c) => c.body)
}

/** The `role="alert"` of `root` holding `wanted`. */
function alertOf(root: HTMLElement, wanted: string): HTMLElement {
  const el = within(root).getByText(wanted)
  const alert = el.closest('[role="alert"]')
  expect(alert, `${wanted}: in a role="alert"`).not.toBeNull()
  return alert as HTMLElement
}

/** Switches the instance to the Coder profile and waits for the one write. */
async function switchToCoder(s: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  fireEvent.change(profileSelect(s), { target: { value: 'coder' } })
  press(profileButton(s))
  await waitFor(() => expect(sentPut(bff)).toHaveLength(1))
  await flushTasks(6)
}

/** The shared expectation of 35 P.6: the refusal's text is the section's alert,
 *  and the section keeps the profile the instance runs. */
async function expectSwitchRefused(
  answer: () => Response,
  sentence: string,
): Promise<void> {
  const { bff, main } = await instanceLoaded({ instanceProfileSwitch: answer })
  const s = await profileSection(main)
  await switchToCoder(s, bff)
  expect(alertOf(s, sentence).textContent, 'the section alert').toBe(sentence)
  expect(
    within(s)
      .getByRole('link', { name: en('instance-profile-open') })
      .getAttribute('href'),
    '114 S114.6: the select keeps the choice, so the open link leads to the shown profile',
  ).toBe('#/profiles/instance/coder')
}

// ── 35 P.6: the instance profile switch's port refusals ──────────────────

test('35 P.6a: a 409 bff-port-in-use on the profile switch says api-bff-port-in-use in the section alert and keeps the profile it runs', async () => {
  await expectSwitchRefused(
    () => reply(409, { key: 'bff-port-in-use', args: [] }),
    en('api-bff-port-in-use'),
  )
})

test('35 P.6b: a 409 gateway-port-in-use on the profile switch says api-gateway-port-in-use in the section alert and keeps the profile it runs', async () => {
  await expectSwitchRefused(
    () => reply(409, { key: 'gateway-port-in-use', args: [] }),
    en('api-gateway-port-in-use'),
  )
})

test('35 P.6c: a 409 address-in-use naming gpu-a on the profile switch says api-address-in-use naming gpu-a in the section alert and keeps the profile it runs', async () => {
  await expectSwitchRefused(
    () => reply(409, { key: 'address-in-use', args: ['gpu-a'] }),
    en('api-address-in-use', 'gpu-a'),
  )
})
