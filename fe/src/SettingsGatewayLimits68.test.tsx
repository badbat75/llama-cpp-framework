// fe/src/SettingsGatewayLimits68.test.tsx
// Brief 68 (fe/briefs/68-gateway-settings.md), slice GQ5a: the gateway's address
// moves from Settings > Network to Settings > Gateway, where one Save writes
// the address, the port and the four limits (in flight, queue length, queue
// wait, body size). "68 GQ.n" is the brief's criterion n. Not here: GQ.12 (the
// UX check, the designer's), GQ.13 and the memory line's RAM Notice (GQ5b), and
// the poll that stops on a 401 or 403 while the section is dirty (GQ.10's last
// sentence: fake-timer territory, stated unproven). The address half of the
// section (Bind choice, reach line, confirm) is pinned by the amended
// BindChoice66a.test.tsx.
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
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  before,
  en,
  fakeBff,
  gatewayRow,
  held,
  navigate,
  reply,
  settingsWith,
  startAt,
  stubDialog,
  type BffOptions,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const GET = '/api/settings'
const PUT = '/api/settings/gateway'
const gw = section(en('settings-gateway-settings-title'))

type Name = 'inFlight' | 'queueLength' | 'queueWait' | 'bodySize'
type Spec = {
  name: Name
  id: string
  label: string
  hint: string
  unit: string
  min: number
  max: number
  def: number
  refusal: string
}
const FIELDS: Spec[] = [
  {
    name: 'inFlight',
    id: 'in-flight',
    label: 'settings-gateway-in-flight',
    hint: 'settings-gateway-in-flight-hint',
    unit: 'requests',
    min: 1,
    max: 1024,
    def: 32,
    refusal: 'api-gateway-in-flight-invalid',
  },
  {
    name: 'queueLength',
    id: 'queue-length',
    label: 'settings-gateway-queue-length',
    hint: 'settings-gateway-queue-length-hint',
    unit: 'requests',
    min: 0,
    max: 4096,
    def: 256,
    refusal: 'api-gateway-queue-length-invalid',
  },
  {
    name: 'queueWait',
    id: 'queue-wait',
    label: 'settings-gateway-queue-wait',
    hint: 'settings-gateway-queue-wait-hint',
    unit: 's',
    min: 1,
    max: 3600,
    def: 30,
    refusal: 'api-gateway-queue-wait-invalid',
  },
  {
    name: 'bodySize',
    id: 'body-size',
    label: 'settings-gateway-body-size',
    hint: 'settings-gateway-body-size-hint',
    unit: 'MiB',
    min: 1,
    max: 1024,
    def: 32,
    refusal: 'api-gateway-body-size-invalid',
  },
]
const F = Object.fromEntries(FIELDS.map((f) => [f.name, f])) as Record<
  Name,
  Spec
>
const unitText = (f: Spec) =>
  f.unit === 'requests' ? en('settings-gateway-unit-requests') : f.unit

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Figures = Partial<Record<Name, number | null>>

/** The Gateway page's read: the address (localhost, so a save asks no public
 * confirm), the `gateway` row with `fig` set as the file's lines, its revision,
 * and the unit in `state`. */
function body(
  fig: Figures = {},
  state = 'inactive',
  revision = 'g1',
  listen: Partial<SettingRow> = {},
): SettingsBody {
  const one = (f: Spec) =>
    fig[f.name] == null
      ? { effective: f.def }
      : { value: fig[f.name], effective: fig[f.name]! }
  return settingsWith(
    {
      'gateway.listen': {
        bind: 'localhost',
        port: 23600,
        revision: 'l1',
        ...listen,
      },
      gateway: gatewayRow({
        inFlight: one(F.inFlight),
        queueLength: one(F.queueLength),
        queueWait: one(F.queueWait),
        bodySize: one(F.bodySize),
        revision,
      }) as Partial<SettingRow>,
    },
    { gateway: { installed: true, enabled: state === 'active', state } },
  )
}

async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({ settings: body(), ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await gw.findByRole('group', { name: en('bind-legend') })
  return { bff, main: screen.getByRole('main') }
}

const el = (id: string) => document.getElementById(id) as HTMLInputElement
const input = (n: Name) => el(`gateway-settings-${F[n].id}-control`)
const box = (n: Name) => el(`gateway-settings-${F[n].id}-box`)
const field = (n: Name) => gw.getByRole('group', { name: en(F[n].label) })
const port = () =>
  gw.getByRole('textbox', { name: en('settings-port') }) as HTMLInputElement
const save = () =>
  gw.getByRole('button', {
    name: new RegExp(
      `^(${en('settings-gateway-settings-save')}|${en('settings-gateway-settings-save-restart')})$`,
    ),
  })
const clickSave = () => {
  save().focus()
  fireEvent.click(save())
}
/** Unticks the Default box and types a figure, as a user does. */
function set(n: Name, value: string) {
  if (box(n).checked) fireEvent.click(box(n))
  fireEvent.change(input(n), { target: { value } })
}
const describedBy = (e: Element) =>
  (e.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)
const puts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', PUT) as {
    body: { value: Record<string, unknown>; expected: string }
  }[]
const sent = (bff: Parameters<typeof puts>[0]) => puts(bff)[0]!.body

// ── GQ.1: the move ──────────────────────────────────────────────────────

test('68 GQ.1: the section sits after the Value list and before the keys card, h2 then intro', async () => {
  const { main } = await loaded()
  const dl = main.querySelector('dl.assets')!
  const h2 = screen.getByRole('heading', {
    level: 2,
    name: en('settings-gateway-settings-title'),
  })
  const intro = gw.getByText(en('settings-gateway-settings-intro'))
  const keys = document.getElementById('gateway-keys-title')!
  expect(before(dl, h2), 'after the list').toBe(true)
  expect(before(h2, intro), 'intro after the heading').toBe(true)
  expect(before(intro, keys), 'before the keys card').toBe(true)
})

test('68 GQ.1: the ids carry the gateway-settings prefix', async () => {
  await loaded()
  const ids = [
    'gateway-settings-mode-all',
    'gateway-settings-box-0',
    'gateway-settings-port-control',
    'gateway-settings-save',
    ...FIELDS.flatMap((f) => [
      `gateway-settings-${f.id}-box`,
      `gateway-settings-${f.id}-control`,
    ]),
  ]
  expect(ids.filter((id) => document.getElementById(id) === null)).toEqual([])
})

test('68 GQ.1: the Value list loses the Address row, the Change on Network link and the exposure line', async () => {
  const { main } = await loaded({
    settings: body({}, 'inactive', 'g1', { bind: 'all' }),
  })
  expect(
    Array.from(main.querySelectorAll('dl.assets dt')).map((d) =>
      d.textContent?.trim(),
    ),
  ).toEqual([en('settings-source'), 'Client base URL'])
  expect(document.getElementById('settings-gateway-address-change')).toBeNull()
  // The retired key's text, as a literal: the key left the strings file.
  expect(main.textContent ?? '').not.toContain(
    'Reachable from other machines, over plain HTTP: the keys clients send cross the network unencrypted.',
  )
})

test('68 GQ.1: the section is absent when the gateway is not installed', async () => {
  const bff = fakeBff({
    settings: settingsWith(
      {},
      { gateway: { installed: false, enabled: false, state: 'inactive' } },
    ),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await screen.findByText(en('settings-gateway-not-installed'))
  expect(
    screen.queryByRole('heading', {
      name: en('settings-gateway-settings-title'),
    }),
  ).toBeNull()
  expect(bff).toBeDefined()
})

test('68 GQ.1: an unconverted address shows the Notice naming gateway.ini and the literal in the section', async () => {
  await loaded({
    settings: body({}, 'inactive', 'g1', {
      bind: null,
      legacy: '10.1.2.3:23600',
      port: 23600,
      urls: [],
    }),
  })
  expect(
    gw.getByText(en('settings-bind-legacy', 'gateway.ini', '10.1.2.3:23600')),
  ).toBeTruthy()
})

test.each([
  ['a missing gateway row', () => settingsWith({})],
  [
    'a gateway row whose figure is not an object',
    () => settingsWith({ gateway: { inFlight: 5 } as never }),
  ],
])('68 GQ.1: %s fails the Gateway page read', async (_n, make) => {
  const settings = make()
  if (_n === 'a missing gateway row') delete settings.settings.gateway
  fakeBff({ settings })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await screen.findByText(en('settings-failed'))
})

// ── GQ.2: the four fields ───────────────────────────────────────────────

test.each(FIELDS)(
  '68 GQ.2: $name is a numeric text input with a Default box, its unit in the description and its About hint',
  async (f) => {
    await loaded()
    const group = field(f.name)
    const checkbox = within(group).getByRole('checkbox', {
      name: en(
        'settings-default-is',
        f.unit === 'requests' ? String(f.def) : `${f.def} ${f.unit}`,
      ),
    }) as HTMLInputElement
    expect(checkbox.checked, 'ticked: no line in the file').toBe(true)
    const i = input(f.name)
    expect(i.disabled, 'disabled while ticked').toBe(true)
    expect(i.value, 'shows the figure in use').toBe(String(f.def))
    expect(i.getAttribute('inputmode')).toBe('numeric')
    const first = document.getElementById(describedBy(i)[0]!)
    expect(first?.textContent, 'the unit is the first description').toBe(
      unitText(f),
    )
    const about = within(group).getByRole('button', {
      name: new RegExp(`^${en('field-about')}`),
    })
    fireEvent.click(about)
    for (const line of en(f.hint).split('\n'))
      expect(group.textContent, 'the hint').toContain(line)
  },
)

test('68 GQ.2: the four fields come in the order in flight, queue length, queue wait, body size', async () => {
  await loaded()
  const order = FIELDS.map((f) => field(f.name))
  for (let k = 1; k < order.length; k++)
    expect(before(order[k - 1]!, order[k]!), `field ${k}`).toBe(true)
})

test('68 GQ.2: a figure with a line in the file unticks its box and fills the input, the others stay default', async () => {
  await loaded({ settings: body({ inFlight: 8, queueLength: 0 }) })
  expect(box('inFlight').checked).toBe(false)
  expect(input('inFlight').value).toBe('8')
  expect(input('inFlight').disabled).toBe(false)
  expect(box('queueLength').checked).toBe(false)
  expect(input('queueLength').value, 'zero is a value, not unset').toBe('0')
  expect(box('queueWait').checked).toBe(true)
  expect(box('bodySize').checked).toBe(true)
})

// ── GQ.3: the live lines ────────────────────────────────────────────────

test('68 GQ.3: the no-queue line shows only while the queue length holds 0, in the input description', async () => {
  await loaded()
  const text = en('settings-gateway-queue-off')
  expect(gw.queryByText(text), 'default 256: none').toBeNull()
  set('queueLength', '0')
  const line = gw.getByText(text)
  expect(line.classList.contains('intro')).toBe(true)
  expect(describedBy(input('queueLength'))).toContain(line.id)
  set('queueLength', '5')
  expect(gw.queryByText(text), 'back above 0').toBeNull()
})

const memory = () => document.getElementById('gateway-settings-memory')
/** The designer's review (2026-12-12): a figure and its unit never break. */
const nb = (words: string) => words.replace(' ', '\u00a0')

test.each([
  ['32', '32', '1 GiB'],
  ['10', '50', '500 MiB'],
  ['48', '32', '1.5 GiB'],
  ['1024', '1024', '1 TiB'],
])(
  '68 GQ.3: %s requests of %s MiB read %s in the memory line',
  async (inFlight, bodySize, words) => {
    await loaded()
    set('inFlight', inFlight)
    set('bodySize', bodySize)
    expect(memory()?.textContent?.trim()).toBe(
      en('settings-gateway-memory', nb(words), inFlight, bodySize),
    )
  },
)

test('68 GQ.3: ticked boxes count their figure in use: the defaults read 1 GiB', async () => {
  await loaded()
  expect(memory()?.textContent?.trim()).toBe(
    en('settings-gateway-memory', nb('1 GiB'), '32', '32'),
  )
})

test('68 GQ.3: the memory line is a p.intro in both inputs descriptions and no live region', async () => {
  await loaded()
  const m = memory()!
  expect(m.tagName).toBe('P')
  expect(m.classList.contains('intro')).toBe(true)
  expect(describedBy(input('inFlight'))).toContain(m.id)
  expect(describedBy(input('bodySize'))).toContain(m.id)
  expect(m.closest('[aria-live], [role="status"], [role="alert"]')).toBeNull()
})

test.each([
  ['inFlight', ''],
  ['inFlight', '0'],
  ['bodySize', '1025'],
  ['bodySize', 'abc'],
] as [Name, string][])(
  '68 GQ.3: %s holding %j shows the incomplete line',
  async (n, value) => {
    await loaded()
    set(n, value)
    expect(memory()?.textContent?.trim()).toBe(
      en('settings-gateway-memory-incomplete'),
    )
  },
)

// ── GQ.4: the restart note and the verb ─────────────────────────────────

test.each(['active', 'activating', 'reloading'])(
  '68 GQ.4: with the gateway %s a note sits before Save, in its description, and Save says restart',
  async (state) => {
    await loaded({ settings: body({}, state) })
    const note = el('gateway-settings-restart-note')
    expect(note.textContent?.trim()).toBe(en('settings-gateway-restart-note'))
    expect(note.classList.contains('intro')).toBe(true)
    expect(before(note, save())).toBe(true)
    expect(describedBy(save())).toContain(note.id)
    expect(save().textContent?.trim()).toBe(
      en('settings-gateway-settings-save-restart'),
    )
  },
)

test('68 GQ.4: with the gateway stopped there is no note and Save is the plain verb, a secondary section-save button', async () => {
  await loaded()
  expect(document.getElementById('gateway-settings-restart-note')).toBeNull()
  expect(save().textContent?.trim()).toBe(en('settings-gateway-settings-save'))
  expect(save().classList.contains('secondary')).toBe(true)
  expect(save().classList.contains('section-save')).toBe(true)
})

// ── GQ.5: dirty and what is sent ────────────────────────────────────────

test('68 GQ.5: a clean section has Save aria-disabled and a click sends nothing', async () => {
  const { bff } = await loaded()
  expect(save().getAttribute('aria-disabled')).toBe('true')
  clickSave()
  expect(puts(bff)).toHaveLength(0)
})

test('68 GQ.5: unticking a Default box makes the section dirty, retyping the base value makes it clean again', async () => {
  await loaded({ settings: body({ queueWait: 12 }) })
  expect(save().getAttribute('aria-disabled')).toBe('true')
  set('queueWait', '13')
  expect(save().getAttribute('aria-disabled')).not.toBe('true')
  set('queueWait', '12')
  expect(save().getAttribute('aria-disabled')).toBe('true')
})

test('68 GQ.5: a changed figure alone sends only that member, with the gateway row revision', async () => {
  const { bff } = await loaded({ settingsPut: () => reply(204) })
  set('queueLength', '0')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(bff)).toEqual({ value: { queueLength: 0 }, expected: 'g1' })
})

test('68 GQ.5: ticking the Default box of a figure the file set sends null for it', async () => {
  const { bff } = await loaded({
    settings: body({ inFlight: 8, bodySize: 4 }),
    settingsPut: () => reply(204),
  })
  fireEvent.click(box('inFlight'))
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(bff).value).toEqual({ inFlight: null })
})

test('68 GQ.5: the address and the port go together when either changed, and no figure with them', async () => {
  const { bff } = await loaded({ settingsPut: () => reply(204) })
  fireEvent.change(port(), { target: { value: '23601' } })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(bff).value).toEqual({ bind: 'localhost', port: 23601 })
  expect(bff.to('PUT', '/api/settings/gateway.listen'), 'never listen').toEqual(
    [],
  )
})

test('68 GQ.5: an address change and two figures go in one request', async () => {
  const { bff } = await loaded({ settingsPut: () => reply(204) })
  fireEvent.change(port(), { target: { value: '23602' } })
  set('inFlight', '64')
  set('queueWait', '90')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)).toHaveLength(1)
  expect(sent(bff).value).toEqual({
    bind: 'localhost',
    port: 23602,
    inFlight: 64,
    queueWait: 90,
  })
})

test('68 GQ.5: while the section is dirty the browser leave prompt is armed, clean again it is not', async () => {
  await loaded()
  set('bodySize', '64')
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'dirty').toBe(true)
  fireEvent.click(box('bodySize'))
  const clean = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(clean)
  expect(clean.defaultPrevented, 'clean').toBe(false)
})

// ── GQ.6: the page's checks ─────────────────────────────────────────────

test.each([
  ['inFlight', '0'],
  ['inFlight', '1025'],
  ['queueLength', '4097'],
  ['queueLength', '-1'],
  ['queueWait', '3601'],
  ['bodySize', '1025'],
  ['bodySize', '1.5'],
] as [Name, string][])(
  '68 GQ.6: %s holding %j shows the number error with the bounds, marks the input, focuses it and sends nothing',
  async (n, value) => {
    const { bff } = await loaded({ settingsPut: () => reply(204) })
    set(n, value)
    clickSave()
    const message = en('field-error-number', String(F[n].min), String(F[n].max))
    await within(field(n)).findByText(message)
    expect(input(n).getAttribute('aria-invalid')).toBe('true')
    await waitFor(() => expect(document.activeElement, 'focus').toBe(input(n)))
    expect(await gw.findByText(en('save-invalid'))).toBeTruthy()
    expect(puts(bff)).toHaveLength(0)
  },
)

test('68 GQ.6: an unticked empty figure shows the required error', async () => {
  const { bff } = await loaded({ settingsPut: () => reply(204) })
  set('queueWait', '')
  clickSave()
  await within(field('queueWait')).findByText(en('field-error-required'))
  expect(puts(bff)).toHaveLength(0)
})

test('68 GQ.6: every error is marked at once and the focus goes to the first in page order', async () => {
  await loaded({ settingsPut: () => reply(204) })
  set('bodySize', '0')
  set('queueLength', '5000')
  fireEvent.change(port(), { target: { value: '80a' } })
  clickSave()
  await within(field('bodySize')).findByText(
    en('field-error-number', '1', '1024'),
  )
  await gw.findByText(en('field-error-port'))
  await within(field('queueLength')).findByText(
    en('field-error-number', '0', '4096'),
  )
  await waitFor(() =>
    expect(document.activeElement, 'the Port comes first').toBe(port()),
  )
})

// ── GQ.7: saving and saved ──────────────────────────────────────────────

test('68 GQ.7: while the write runs the status says Saving and Save is aria-disabled, the controls stay editable', async () => {
  const pending = held()
  const { bff } = await loaded({ settingsPut: (init) => pending.answer(init) })
  set('inFlight', '64')
  clickSave()
  await gw.findByText(en('save-saving'))
  expect(save().getAttribute('aria-disabled')).toBe('true')
  expect(input('inFlight').disabled).toBe(false)
  pending.resolve(reply(204))
  await waitFor(() => expect(bff.to('GET', GET).length).toBeGreaterThan(1))
})

/** The write answers 204; the read after it answers `after`. */
function savedWith(after: SettingsBody) {
  let reads = 0
  return {
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body() : after)
    },
  }
}

test('68 GQ.7: a 204 reads the settings once, the read becomes the base, and a running gateway says it is restarting', async () => {
  const { bff } = await loaded(
    savedWith(body({ inFlight: 64 }, 'active', 'g2')),
  )
  set('inFlight', '64')
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-restarting'))
  expect(bff.to('GET', GET), 'one read after the write').toHaveLength(2)
  expect(save().getAttribute('aria-disabled'), 'clean').toBe('true')
  expect(box('inFlight').checked).toBe(false)
})

test('68 GQ.7: a stopped gateway says it uses the new settings when it starts', async () => {
  await loaded(savedWith(body({ inFlight: 64 }, 'inactive', 'g2')))
  set('inFlight', '64')
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
})

test('68 GQ.7: the next save sends the revision the read brought', async () => {
  const { bff } = await loaded(
    savedWith(body({ inFlight: 64 }, 'inactive', 'g2')),
  )
  set('inFlight', '64')
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
  set('inFlight', '65')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect(puts(bff)[1]!.body.expected).toBe('g2')
})

test('68 GQ.7: a read that fails after the 204 keeps the sent values, says Saved and reads the row again', async () => {
  let reads = 0
  const { bff } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      if (reads === 2)
        return reply(503, { key: 'client-unavailable', args: [] })
      return reply(
        200,
        body(reads === 1 ? {} : { inFlight: 64 }, 'inactive', 'g2'),
      )
    },
  })
  set('inFlight', '64')
  clickSave()
  await gw.findByText(en('save-saved'))
  expect(input('inFlight').value, 'the sent value kept').toBe('64')
  await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(3))
})

// ── GQ.8: refusals ──────────────────────────────────────────────────────

test.each(FIELDS)(
  '68 GQ.8: a 422 naming $name shows its text under that field, focuses it and keeps the other edits',
  async (f) => {
    const { bff } = await loaded({
      settingsPut: () =>
        reply(422, { key: 'gateway-refused', args: ['9'], field: f.name }),
    })
    for (const other of FIELDS) set(other.name, String(other.def + 1))
    clickSave()
    await within(field(f.name)).findByText(en('api-other', 'gateway-refused'))
    await waitFor(() => expect(document.activeElement).toBe(input(f.name)))
    for (const other of FIELDS)
      expect(input(other.name).value, other.name).toBe(String(other.def + 1))
    expect(puts(bff)).toHaveLength(1)
  },
)

test.each(FIELDS)(
  '68 GQ.8: the refusal key for $name reads its own text with the refused value',
  async (f) => {
    await loaded({
      settingsPut: () =>
        reply(422, {
          key: f.refusal.replace('api-', ''),
          args: ['99999'],
          field: f.name,
        }),
    })
    set(f.name, String(f.min + 1))
    clickSave()
    await within(field(f.name)).findByText(en(f.refusal, '99999'))
    await waitFor(() => expect(document.activeElement).toBe(input(f.name)))
  },
)

test('68 GQ.8: a 422 with no field shows gateway-setting-invalid in the section alert', async () => {
  await loaded({
    settingsPut: () => reply(422, { key: 'gateway-setting-invalid', args: [] }),
  })
  set('queueWait', '5')
  clickSave()
  const alert = await gw.findByText(en('api-gateway-setting-invalid'))
  expect(alert.getAttribute('role')).toBe('alert')
})

test('68 GQ.8: gateway-not-installed takes the page to the not-installed view', async () => {
  await loaded({
    settingsPut: () => reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  set('queueWait', '5')
  clickSave()
  await screen.findByText(en('settings-gateway-not-installed'))
  expect(
    screen.queryByRole('heading', {
      name: en('settings-gateway-settings-title'),
    }),
  ).toBeNull()
})

// ── GQ.9: changed elsewhere ─────────────────────────────────────────────

/** A 409, then the read answering `fresh`; the user changed in flight to 16
 * and queue wait to 45. */
async function clashed(fresh: SettingsBody) {
  let reads = 0
  const r = await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body() : fresh)
    },
  })
  set('inFlight', '16')
  set('queueWait', '45')
  clickSave()
  return r
}

test('68 GQ.9: a figure the user edited that changed elsewhere shows the clash line, a named Use this value, and the alert names it', async () => {
  await clashed(body({ inFlight: 64 }, 'inactive', 'g2'))
  const line = await within(field('inFlight')).findByText(
    en('field-changed-elsewhere', `64 ${en('settings-gateway-unit-requests')}`),
    { exact: false },
  )
  expect(line.textContent).toContain('64')
  const use = within(field('inFlight')).getByRole('button', {
    name: en('field-use-elsewhere-for', en('settings-gateway-in-flight')),
  })
  expect(input('inFlight').value, 'the user value kept').toBe('16')
  expect(
    (
      await gw.findByText(
        en('save-rebased-clash', en('settings-gateway-in-flight')),
      )
    ).getAttribute('role'),
  ).toBe('alert')
  await waitFor(() =>
    expect(document.activeElement, 'first clashing control').toBe(
      input('inFlight'),
    ),
  )
  fireEvent.click(use)
  expect(input('inFlight').value).toBe('64')
})

test('68 GQ.9: a figure the user did not edit takes the fresh value silently', async () => {
  await clashed(body({ bodySize: 8 }, 'inactive', 'g2'))
  await waitFor(() => expect(input('bodySize').value).toBe('8'))
  expect(box('bodySize').checked).toBe(false)
  expect(within(field('bodySize')).queryByText(/Changed elsewhere/)).toBeNull()
})

test('68 GQ.9: the fresh row equal to the user values leaves nothing to save and says so', async () => {
  await clashed(body({ inFlight: 16, queueWait: 45 }, 'inactive', 'g2'))
  await gw.findByText(en('save-rebased-clean'))
  expect(save().getAttribute('aria-disabled')).toBe('true')
})

test('68 GQ.9: a failed read after the 409 says so in the alert', async () => {
  let reads = 0
  await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: () => {
      reads += 1
      return reads === 1
        ? reply(200, body())
        : reply(503, { key: 'client-unavailable', args: [] })
    },
  })
  set('inFlight', '16')
  clickSave()
  await gw.findByText(en('settings-rebase-failed'))
})

// ── GQ.10: other failures ───────────────────────────────────────────────

test.each([
  [503, 'client-unavailable', 'api-client-unavailable', 1],
  [504, 'client-timeout', 'write-timeout', 2],
  [502, 'client-service-failed', 'settings-gateway-restart-failed', 2],
  [500, 'client-other', 'request-failed', 1],
])(
  '68 GQ.10: a write answered %i %s shows %s in the section alert, the values kept, %i reads',
  async (status, key, text, reads) => {
    const { bff } = await loaded({
      settingsPut: () => reply(status, { key, args: [] }),
    })
    set('queueLength', '7')
    clickSave()
    const alert = await gw.findByText(en(text))
    expect(alert.getAttribute('role')).toBe('alert')
    await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(reads))
    expect(input('queueLength').value).toBe('7')
  },
)

test('68 GQ.10: a 401 shows session-ended-retry with Sign in, the typed values kept', async () => {
  await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
  })
  set('queueLength', '7')
  clickSave()
  await gw.findByText(en('session-ended-retry'))
  expect(gw.getByRole('button', { name: en('session-sign-in') })).toBeTruthy()
  expect(input('queueLength').value).toBe('7')
})

test('68 GQ.10: a 403 ends the session', async () => {
  await loaded({
    settingsPut: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  set('queueLength', '7')
  clickSave()
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
})

// ── GQ.11: Settings > Network ───────────────────────────────────────────

test('68 GQ.11: Network holds Web UI then Instances only, and does not need the gateway.listen row', async () => {
  const settings = body()
  delete settings.settings['gateway.listen']
  fakeBff({ settings })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/network')
  await screen.findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  expect(
    Array.from(document.querySelectorAll('main h2')).map((h) =>
      h.textContent?.trim(),
    ),
  ).toEqual([en('settings-web-title'), en('settings-instances-title')])
})

test('68 GQ.11: the keys no code reads after the move are gone from en_US.json', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  for (const key of [
    'settings-gateway-intro',
    'settings-gateway-bind-saved-restarting',
    'settings-gateway-bind-saved-stopped',
    'settings-gateway-address-change',
  ])
    expect(key in file, key).toBe(false)
})

test('68 GQ5c: the section intro names the five settings and no file section (75 AT.10)', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(file['settings-gateway-settings-intro']).toBe(
    'Where the gateway listens, how many requests it takes on, how long it keeps a conversation on one instance, how it keeps idle connections alive and how it switches between instances. One Save writes them together.',
  )
})

// ── The review's defects (GQ5a1, GQ5a2) ─────────────────────────────────

describe('68 GQ review', () => {
  let dialogs: ReturnType<typeof stubDialog>
  beforeEach(() => {
    dialogs = stubDialog()
  })
  afterEach(() => {
    vi.useRealTimers()
    dialogs.restore()
  })

  const settle = async () => {
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
  }
  const leaveDialog = () =>
    screen.queryByRole('dialog', { name: en('discard-title') })

  test('D1 (GQ.5): an edited limit makes the app hold a nav click behind the discard dialog', async () => {
    await loaded()
    set('bodySize', '64')
    navigate('#/about')
    const d = await screen.findByRole('dialog', { name: en('discard-title') })
    expect(dialogs.opened).toContain(d)
  })

  test('D1 (GQ.5): an edited address makes the app hold a nav click too', async () => {
    await loaded()
    fireEvent.change(port(), { target: { value: '23611' } })
    navigate('#/about')
    await screen.findByRole('dialog', { name: en('discard-title') })
  })

  test('D1 (GQ.5): a clean section leaves at once', async () => {
    await loaded()
    set('bodySize', '64')
    fireEvent.click(box('bodySize'))
    navigate('#/about')
    await screen.findByRole('heading', { level: 1, name: en('about-title') })
    expect(leaveDialog()).toBeNull()
  })

  test('D1 (GQ.5): a save clears the hold, the next nav click leaves', async () => {
    const { bff } = await loaded(
      savedWith(body({ inFlight: 64 }, 'inactive', 'g2')),
    )
    set('inFlight', '64')
    clickSave()
    await gw.findByText(en('settings-gateway-settings-saved-stopped'))
    // The hold clears when the re-read lands as the new base: wait for it.
    await waitFor(() => expect(bff.to('GET', GET).length).toBeGreaterThan(1))
    await waitFor(() =>
      expect(save().getAttribute('aria-disabled')).toBe('true'),
    )
    navigate('#/about')
    await screen.findByRole('heading', { level: 1, name: en('about-title') })
    expect(leaveDialog()).toBeNull()
  })

  test.each(FIELDS)(
    'D2 (GQ.9): the clash line of $name keeps the unit',
    async (f) => {
      const fresh = f.max - 1
      let reads = 0
      await loaded({
        settingsPut: () =>
          reply(409, { key: 'node-setting-changed', args: [] }),
        settings: () => {
          reads += 1
          return reply(
            200,
            reads === 1 ? body() : body({ [f.name]: fresh }, 'inactive', 'g2'),
          )
        },
      })
      set(f.name, String(f.min + 1))
      clickSave()
      const line = await within(field(f.name)).findByText(
        en('field-changed-elsewhere', `${fresh} ${unitText(f)}`),
      )
      expect(line.textContent).toBe(
        en('field-changed-elsewhere', `${fresh} ${unitText(f)}`),
      )
    },
  )

  test('S1 (GQ.7): a 204 whose read fails makes the sent figures the base, so the next Save sends nothing', async () => {
    let reads = 0
    const { bff } = await loaded({
      settingsPut: () => reply(204),
      settings: () => {
        reads += 1
        return reads === 1
          ? reply(200, body())
          : reply(503, { key: 'client-unavailable', args: [] })
      },
    })
    set('inFlight', '64')
    clickSave()
    await gw.findByText(en('save-saved'))
    await waitFor(() => expect(bff.to('GET', GET).length).toBeGreaterThan(2))
    expect(input('inFlight').value).toBe('64')
    expect(save().getAttribute('aria-disabled'), 'clean').toBe('true')
    clickSave()
    await settle()
    expect(puts(bff), 'nothing sent again').toHaveLength(1)
  })

  test('S2: a value typed during the PUT into a field the submit saw clean survives the 409 rebase', async () => {
    const put = held()
    let reads = 0
    const { bff } = await loaded({
      settingsPut: (init) => put.answer(init),
      settings: () => {
        reads += 1
        return reply(
          200,
          reads === 1
            ? body()
            : body({ inFlight: 64, bodySize: 4 }, 'inactive', 'g2'),
        )
      },
    })
    set('inFlight', '16')
    clickSave()
    await gw.findByText(en('save-saving'))
    set('bodySize', '8')
    put.resolve(reply(409, { key: 'node-setting-changed', args: [] }))
    await waitFor(() => expect(bff.to('GET', GET).length).toBeGreaterThan(1))
    await gw.findByText(
      en('save-rebased-clash', en('settings-gateway-in-flight')),
    )
    expect(input('bodySize').value, 'typed value kept').toBe('8')
    expect(box('bodySize').checked).toBe(false)
  })

  test('S3 (GQ.7): the poll sends no read while the section saves and resumes after', async () => {
    const put = held()
    const bff = fakeBff({
      settings: body(),
      settingsPut: (init) => put.answer(init),
    })
    render(<App />)
    await screen.findByRole('button', { name: en('session-sign-out') })
    vi.useFakeTimers({
      toFake: [
        'setTimeout',
        'clearTimeout',
        'setInterval',
        'clearInterval',
        'Date',
      ],
    })
    navigate('#/settings/gateway')
    for (let i = 0; i < 10; i++) await settle()
    const step = async (ms: number) => {
      for (let left = ms; left > 0; left -= 500) {
        await act(async () => {
          await vi.advanceTimersByTimeAsync(Math.min(500, left))
        })
        await settle()
      }
    }
    set('inFlight', '64')
    clickSave()
    await settle()
    expect(save().getAttribute('aria-disabled')).toBe('true')
    const polls = () => bff.to('GET', '/api/gateway/enabled').length
    const before = polls()
    await step(20_000)
    expect(polls(), 'no poll while the PUT is held').toBe(before)
    put.resolve(reply(204))
    await settle()
    await step(12_000)
    expect(polls(), 'resumed after the save').toBeGreaterThan(before)
  })

  test('S4: a figure typed 05 over a loaded 5 is not dirty and sends nothing', async () => {
    const { bff } = await loaded({
      settings: body({ inFlight: 5 }),
      settingsPut: () => reply(204),
    })
    set('inFlight', '05')
    expect(save().getAttribute('aria-disabled')).toBe('true')
    clickSave()
    await settle()
    expect(puts(bff)).toHaveLength(0)
  })
})

// ── The second review (GQ5a5) ───────────────────────────────────────────

describe('68 GQ5a5 review', () => {
  const OPENCODE = {
    id: '0b71de44',
    name: 'opencode',
    created: 1765271520,
    createdBy: 'anna',
  }
  const settleAll = async () => {
    for (let i = 0; i < 4; i++)
      await act(async () => {
        await new Promise((resolve) => setImmediate(resolve))
      })
  }
  /** `b` with the unit's `open` set, as the manager's read carries it. */
  const withOpen = (b: SettingsBody, open: string): SettingsBody => ({
    ...b,
    gateway: { ...b.gateway, open } as SettingsBody['gateway'],
  })
  const createBtn = () =>
    document.getElementById('settings-gateway-open-create')
  const notBusy = () =>
    waitFor(() => expect(save().getAttribute('aria-disabled')).not.toBe('true'))

  test.each([
    ['all', 'localhost', 'loopback'],
    ['localhost', 'all', 'network'],
  ])(
    'D1 (NK.7): saved from %s to %s, the last key delete says the %s consequence (GQ5a5 review D1)',
    async (from, to, which) => {
      let written = false
      await loaded({
        settings: () =>
          reply(
            200,
            written
              ? body({}, 'inactive', 'g1', {
                  bind: to,
                  revision: 'l2',
                })
              : body({}, 'inactive', 'g1', { bind: from }),
          ),
        settingsPut: () => {
          written = true
          return reply(204)
        },
        gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
        gatewayKeyDelete: () => reply(204),
      })
      if (to === 'localhost') {
        fireEvent.click(gw.getByRole('radio', { name: en('bind-some') }))
        fireEvent.click(await gw.findByRole('checkbox', { name: 'localhost' }))
      } else {
        fireEvent.click(gw.getByRole('radio', { name: en('bind-all') }))
      }
      clickSave()
      // A public choice asks first; the verb sends it.
      const confirm = () =>
        gw.queryByRole('button', { name: en('settings-gateway-confirm-save') })
      await waitFor(() => expect(written || confirm() !== null).toBe(true))
      if (!written) fireEvent.click(confirm()!)
      await gw.findByText(en('settings-gateway-settings-saved-stopped'))
      expect(written, 'the address was written').toBe(true)
      fireEvent.click(
        await screen.findByRole('button', {
          name: en('gateway-key-delete-row', 'opencode'),
        }),
      )
      const group = await screen.findByRole('group', {
        name: en('gateway-key-delete-last-question', 'opencode', OPENCODE.id),
      })
      expect(group.querySelector('p.notice')?.textContent).toContain(
        en(`gateway-key-delete-last-${which}`),
      )
    },
  )

  test('D2b (NK.4): the read after a 204 sets open at once: the region shows the warning', async () => {
    let written = false
    const { bff } = await loaded({
      settings: () =>
        reply(
          200,
          written
            ? withOpen(body({ inFlight: 64 }, 'active', 'g2'), 'network')
            : withOpen(body({}, 'active'), 'no'),
        ),
      settingsPut: () => {
        written = true
        return reply(204)
      },
    })
    expect(createBtn(), 'no warning first').toBeNull()
    const polls = bff.to('GET', '/api/gateway/enabled').length
    set('inFlight', '64')
    clickSave()
    await waitFor(() => expect(createBtn()).not.toBeNull())
    expect(bff.to('GET', '/api/gateway/enabled'), 'not the poll').toHaveLength(
      polls,
    )
  })

  test('D2b (NK.4): the 409 rebase read sets open at once: the region shows the warning', async () => {
    let reads = 0
    const { bff } = await loaded({
      settings: () => {
        reads += 1
        return reply(
          200,
          reads === 1
            ? withOpen(body({}, 'active'), 'no')
            : withOpen(body({ inFlight: 64 }, 'active', 'g2'), 'network'),
        )
      },
      settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    })
    expect(createBtn(), 'no warning first').toBeNull()
    const polls = bff.to('GET', '/api/gateway/enabled').length
    set('inFlight', '16')
    clickSave()
    await waitFor(() => expect(createBtn()).not.toBeNull())
    expect(bff.to('GET', '/api/gateway/enabled'), 'not the poll').toHaveLength(
      polls,
    )
  })

  test('D3a (GQ.7): a figure typed while the PUT is held survives the 204 read-back', async () => {
    const put = held()
    let reads = 0
    await loaded({
      settingsPut: (init) => put.answer(init),
      settings: () => {
        reads += 1
        return reply(
          200,
          reads === 1 ? body() : body({ inFlight: 16 }, 'inactive', 'g2'),
        )
      },
    })
    set('inFlight', '16')
    clickSave()
    await gw.findByText(en('save-saving'))
    set('queueLength', '100')
    put.resolve(reply(204))
    await gw.findByText(en('settings-gateway-settings-saved-stopped'))
    await settleAll()
    expect(input('queueLength').value, 'typed value kept').toBe('100')
    expect(box('queueLength').checked, 'still unticked').toBe(false)
    expect(input('inFlight').value, 'the saved figure').toBe('16')
  })

  test('D3b (GQ.9): an address port typed while a figures-only PUT is held survives the 409 rebase', async () => {
    const put = held()
    let reads = 0
    const { bff } = await loaded({
      settingsPut: (init) => put.answer(init),
      settings: () => {
        reads += 1
        return reply(
          200,
          reads === 1
            ? body()
            : body({ inFlight: 64 }, 'inactive', 'g2', {
                port: 23605,
                revision: 'l2',
              }),
        )
      },
    })
    set('inFlight', '16')
    clickSave()
    await gw.findByText(en('save-saving'))
    fireEvent.change(port(), { target: { value: '23611' } })
    expect(port().value, 'typed during the PUT').toBe('23611')
    put.resolve(reply(409, { key: 'node-setting-changed', args: [] }))
    await waitFor(() => expect(bff.to('GET', GET).length).toBeGreaterThan(1))
    await notBusy()
    await settleAll()
    expect(port().value, 'typed port kept, not the fresh 23605').toBe('23611')
  })

  test('D3b (GQ.9): an interface ticked while a figures-only PUT is held survives the 409 rebase', async () => {
    const put = held()
    let reads = 0
    const { bff } = await loaded({
      settingsPut: (init) => put.answer(init),
      settings: () => {
        reads += 1
        return reply(
          200,
          reads === 1
            ? body({}, 'inactive', 'g1', { bind: 'localhost, wlan0' })
            : body({ inFlight: 64 }, 'inactive', 'g2', {
                bind: 'localhost, wlan0',
                port: 23605,
                revision: 'l2',
              }),
        )
      },
    })
    const eno1 = (await gw.findByRole('checkbox', {
      name: 'eno1',
    })) as HTMLInputElement
    expect(eno1.checked, 'not ticked at arrival').toBe(false)
    set('inFlight', '16')
    clickSave()
    await gw.findByText(en('save-saving'))
    fireEvent.click(eno1)
    expect(eno1.checked, 'ticked during the PUT').toBe(true)
    put.resolve(reply(409, { key: 'node-setting-changed', args: [] }))
    await waitFor(() => expect(bff.to('GET', GET).length).toBeGreaterThan(1))
    await notBusy()
    await settleAll()
    expect(
      (gw.getByRole('checkbox', { name: 'eno1' }) as HTMLInputElement).checked,
      'eno1 stays ticked',
    ).toBe(true)
  })
})

describe('68 GQ5a6 review', () => {
  const OPENCODE = {
    id: '0b71de44',
    name: 'opencode',
    created: 1765271520,
    createdBy: 'anna',
  }
  const createBtn = () =>
    document.getElementById('settings-gateway-open-create')
  /** The three paths that rebase through `rereadSaved()` and never call
   * `onSaved`: a 204 whose read-back fails, a 504 `client-timeout`, a 502
   * `client-service-failed`. */
  const PATHS: [string, () => ReturnType<typeof reply>, boolean][] = [
    ['a 204 whose read-back fails', () => reply(204), true],
    [
      'a client-timeout',
      () => reply(504, { key: 'client-timeout', args: [] }),
      false,
    ],
    [
      'a client-service-failed',
      () => reply(502, { key: 'client-service-failed', args: [] }),
      false,
    ],
  ]
  /** Saves localhost -> all; the first read is the page's, the read-back
   * (when `readBackFails`) answers 500, the next read answers `all` with
   * `open: network`. */
  async function savedToAll(
    put: () => ReturnType<typeof reply>,
    readBackFails: boolean,
  ) {
    let written = false
    let reads = 0
    const bff = await loaded({
      settings: () => {
        reads += 1
        if (!written) return reply(200, body({}, 'active', 'g1'))
        if (readBackFails && reads === 2) return reply(500)
        return reply(200, {
          ...body({}, 'active', 'g1', { bind: 'all', revision: 'l2' }),
          gateway: {
            ...body({}, 'active', 'g1').gateway,
            open: 'network',
          },
        } as SettingsBody)
      },
      settingsPut: () => {
        written = true
        return put()
      },
      gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
      gatewayKeyDelete: () => reply(204),
    })
    fireEvent.click(gw.getByRole('radio', { name: en('bind-all') }))
    clickSave()
    const confirm = () =>
      gw.queryByRole('button', { name: en('settings-gateway-confirm-save') })
    await waitFor(() => expect(written || confirm() !== null).toBe(true))
    if (!written) fireEvent.click(confirm()!)
    await waitFor(() => expect(written).toBe(true))
    await waitFor(() =>
      expect(reads).toBeGreaterThanOrEqual(3 - (readBackFails ? 0 : 1)),
    )
    return bff
  }

  test.each(PATHS)(
    'D1 (NK.7): after %s then a reread, the last key delete names the network consequence (GQ5a6 review)',
    async (_name, put, readBackFails) => {
      await savedToAll(put, readBackFails)
      fireEvent.click(
        await screen.findByRole('button', {
          name: en('gateway-key-delete-row', 'opencode'),
        }),
      )
      const group = await screen.findByRole('group', {
        name: en('gateway-key-delete-last-question', 'opencode', OPENCODE.id),
      })
      expect(group.querySelector('p.notice')?.textContent).toContain(
        en('gateway-key-delete-last-network'),
      )
    },
  )

  test.each(PATHS)(
    'D2 (NK.4): after %s then a reread, the keyless region shows its warning at once (GQ5a6 review)',
    async (_name, put, readBackFails) => {
      const bff = await savedToAll(put, readBackFails)
      const polls = bff.bff.to('GET', '/api/gateway/enabled').length
      await waitFor(() => expect(createBtn()).not.toBeNull())
      expect(
        bff.bff.to('GET', '/api/gateway/enabled'),
        'not the poll',
      ).toHaveLength(polls)
    },
  )
})

describe('68 GQ5a7 review', () => {
  /** The verb button of the public confirm. */
  const verb = () =>
    gw.queryByRole('button', { name: en('settings-gateway-confirm-save') })

  test('D1 (GQ.5): the confirm verb pressed twice while its PUT is held sends one PUT and shows the saved state once (GQ5a7 review)', async () => {
    const put = held()
    const { bff } = await loaded({
      settingsPut: (init) => put.answer(init),
    })
    fireEvent.click(gw.getByRole('radio', { name: en('bind-all') }))
    // Save opens the confirm only once the change has made the section dirty.
    await waitFor(() =>
      expect(save().getAttribute('aria-disabled')).not.toBe('true'),
    )
    clickSave()
    const button = await waitFor(() => {
      const found = verb()
      expect(found).not.toBeNull()
      return found!
    })
    fireEvent.click(button)
    fireEvent.click(button)
    await gw.findByText(en('save-saving'))
    // Let a second submit's fetch, if any, reach the fake.
    await act(async () => {})
    expect(puts(bff), 'one PUT while the first is in flight').toHaveLength(1)
    put.resolve(reply(204))
    await gw.findByText(en('settings-gateway-settings-saved-stopped'))
    expect(puts(bff), 'still one PUT after the answer').toHaveLength(1)
    gw.getByText(en('settings-gateway-settings-saved-stopped')) // throws on a second copy
  })

  test('D1b (GQ.5): the plain Save pressed twice while its PUT is held sends one PUT (GQ5a7 review)', async () => {
    const put = held()
    const { bff } = await loaded({
      settingsPut: (init) => put.answer(init),
    })
    set('inFlight', '16')
    const button = save()
    fireEvent.click(button)
    fireEvent.click(button)
    await gw.findByText(en('save-saving'))
    await act(async () => {})
    expect(puts(bff), 'one PUT while the first is in flight').toHaveLength(1)
    put.resolve(reply(204))
    await waitFor(() => expect(bff.to('GET', GET).length).toBeGreaterThan(1))
    expect(puts(bff), 'still one PUT after the answer').toHaveLength(1)
  })
})

// ── GQ5b: the memory line past the node's RAM (68 GQ.13) ────────────────
// Not pinned: the control column's placement (the designer's review of
// 2026-12-12) is CSS, which jsdom does not apply.

describe('68 GQ5b', () => {
  const DEVICES = '/api/node/devices'
  const MAX = 1024 * 1024 // 1024 x 1024 in MiB, 1 TiB
  const ram = (ramMib: unknown) => ({ probedAt: null, devices: [], ramMib })
  const OVER = (ramWords: string, inFlight = '1024', bodySize = '1024') =>
    en(
      'settings-gateway-memory-over-ram',
      nb('1 TiB'),
      inFlight,
      bodySize,
      nb(ramWords),
    )
  const max = () => {
    set('inFlight', '1024')
    set('bodySize', '1024')
  }

  test('GQ.13: a worst case past the RAM draws the same element as a Notice with the over-RAM text', async () => {
    await loaded({ devices: ram(65536) })
    const before = memory()!
    max()
    await waitFor(() =>
      expect(memory()!.classList.contains('notice')).toBe(true),
    )
    const m = memory()!
    expect(m, 'the same element').toBe(before)
    expect(m.tagName).toBe('P')
    expect(m.textContent?.trim()).toBe(OVER('64 GiB'))
    expect(m.querySelector('svg'), 'the triangle-alert icon').not.toBeNull()
    expect(m.querySelectorAll(':scope > span'), 'one span').toHaveLength(1)
    expect(m.classList.contains('intro'), 'a Notice, not an intro').toBe(false)
  })

  test('GQ.13: the Notice stays in both inputs descriptions and is no live region', async () => {
    await loaded({ devices: ram(65536) })
    max()
    await waitFor(() =>
      expect(memory()!.classList.contains('notice')).toBe(true),
    )
    const m = memory()!
    expect(describedBy(input('inFlight'))).toContain(m.id)
    expect(describedBy(input('bodySize'))).toContain(m.id)
    expect(m.closest('[aria-live], [role="status"], [role="alert"]')).toBeNull()
  })

  test('GQ.13: the worst case is greater than the RAM only strictly: equal is the plain line, one MiB less is the Notice', async () => {
    await loaded({ devices: ram(MAX) })
    max()
    await act(async () => {})
    expect(memory()!.classList.contains('notice'), 'equal').toBe(false)
    expect(memory()!.classList.contains('intro')).toBe(true)
    cleanup()
    startAt('#/')
    await loaded({ devices: ram(MAX - 1) })
    max()
    await waitFor(() =>
      expect(memory()!.classList.contains('notice')).toBe(true),
    )
  })

  test('GQ.13: the RAM is written in the same format, a GiB figure with the no-break space', async () => {
    await loaded({ devices: ram(1536) })
    set('inFlight', '64')
    set('bodySize', '32') // 2 GiB > 1.5 GiB
    await waitFor(() =>
      expect(memory()!.classList.contains('notice')).toBe(true),
    )
    expect(memory()!.textContent?.trim()).toBe(
      en(
        'settings-gateway-memory-over-ram',
        nb('2 GiB'),
        '64',
        '32',
        nb('1.5 GiB'),
      ),
    )
  })

  test('GQ.13: the memory line number and unit are joined by a no-break space', async () => {
    await loaded()
    set('inFlight', '48')
    set('bodySize', '32')
    expect(memory()!.textContent).toContain('1.5\u00a0GiB')
    expect(memory()!.textContent).not.toContain('1.5 GiB')
  })

  test.each([
    ['a failed read (a rejected fetch)', undefined],
    ['a 500', () => reply(500, { key: 'internal', args: [] })],
    ['a body without ramMib', { probedAt: null, devices: [] }],
    ['ramMib 0, the host has no figure', ram(0)],
    ['a ramMib that is not whole', ram(1.5)],
    ['a ramMib that is a string', ram('65536')],
  ] as [string, BffOptions['devices']][])(
    'GQ.13: %s leaves the plain line, nothing blocks',
    async (_n, devices) => {
      await loaded(devices === undefined ? {} : { devices })
      max()
      await act(async () => {})
      expect(memory()!.classList.contains('notice')).toBe(false)
      expect(memory()!.textContent?.trim()).toBe(
        en('settings-gateway-memory', nb('1 TiB'), '1024', '1024'),
      )
      expect(gw.queryByRole('alert'), 'no error of its own').toBeNull()
    },
  )

  test('GQ.13: while the read is pending the line is plain, then the Notice appears with no further edit', async () => {
    const read = held()
    await loaded({ devices: (init) => read.answer(init) })
    max()
    await act(async () => {})
    expect(memory()!.classList.contains('notice'), 'pending').toBe(false)
    read.resolve(reply(200, ram(65536)))
    await waitFor(() =>
      expect(memory()!.classList.contains('notice')).toBe(true),
    )
  })

  test('GQ.13: the RAM is read once at arrival, not with each edit nor by the poll', async () => {
    const { bff } = await loaded({ devices: ram(65536) })
    await waitFor(() => expect(bff.to('GET', DEVICES)).toHaveLength(1))
    max()
    set('inFlight', '10')
    set('bodySize', '50')
    await act(async () => {})
    expect(bff.to('GET', DEVICES), 'one read').toHaveLength(1)
  })

  test('GQ.13: back under the RAM the Notice returns to the plain line', async () => {
    await loaded({ devices: ram(65536) })
    max()
    await waitFor(() =>
      expect(memory()!.classList.contains('notice')).toBe(true),
    )
    set('inFlight', '32')
    set('bodySize', '32')
    expect(memory()!.classList.contains('notice')).toBe(false)
    expect(memory()!.textContent?.trim()).toBe(
      en('settings-gateway-memory', nb('1 GiB'), '32', '32'),
    )
  })

  test('GQ.13: an incomplete figure shows the incomplete line whatever the RAM', async () => {
    await loaded({ devices: ram(1) })
    await act(async () => {})
    set('inFlight', '')
    expect(memory()!.textContent?.trim()).toBe(
      en('settings-gateway-memory-incomplete'),
    )
    expect(memory()!.classList.contains('notice')).toBe(false)
  })

  test('GQ.13: nothing refuses the save past the RAM', async () => {
    const { bff } = await loaded({ devices: ram(65536) })
    max()
    await waitFor(() =>
      expect(memory()!.classList.contains('notice')).toBe(true),
    )
    clickSave()
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
  })

  test('GQ.13: a 401 of the RAM read ends the session as the poll does (GQ.10)', async () => {
    await loaded({
      devices: () => reply(401, { key: 'session-required', args: [] }),
    })
    await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  })

  test('GQ.13 (GQ5b2): a 403 session-not-administrator of the RAM read takes the revoked path', async () => {
    await loaded({
      devices: () => reply(403, { key: 'session-not-administrator', args: [] }),
    })
    await screen.findByRole('heading', { level: 1, name: en('signin-title') })
    expect(screen.getByText(en('session-revoked'))).toBeTruthy()
  })

  test('GQ.13 (GQ5b2): a 401 that lands after the section is left is dropped, no sign-out and no Notice', async () => {
    const read = held()
    await loaded({ devices: (init) => read.answer(init) })
    navigate('#/about')
    await waitFor(() =>
      expect(
        screen.queryByRole('group', { name: en('bind-legend') }),
      ).toBeNull(),
    )
    read.resolve(reply(401, { key: 'session-required', args: [] }))
    await act(async () => {
      await new Promise((r) => setImmediate(r))
    })
    expect(
      screen.queryByRole('heading', { level: 1, name: en('signin-title') }),
      'still signed in',
    ).toBeNull()
    expect(
      screen.getByRole('button', { name: en('session-sign-out') }),
    ).toBeTruthy()
    expect(screen.queryByText(en('session-revoked'))).toBeNull()
    expect(screen.queryByText(en('session-ended'))).toBeNull()
  })
})
