// fe/src/SettingsGatewaySwitchFigures133b.test.tsx
// Brief 133 (fe/briefs/133-switching-figures-and-session-timeout.md), slice
// 133b: Settings > Gateway, the nine switching figures. "133.n" is the brief's
// criterion n. The wire carries whole seconds (held: a count). Not here:
// 133.27 and .28 (layout: the UX check's `settings-gateway-switching*` states);
// 133.29's intro is pinned by briefs 68 and 75's literals.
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
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  before,
  en,
  fakeBff,
  gatewayRow,
  navigate,
  quiet,
  reply,
  settingsWith,
  startAt,
  type BffOptions,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const PUT = '/api/settings/gateway'
const gw = section(en('settings-gateway-settings-title'))

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

/** `line` is a file line in seconds that shows as `shown`. */
type Fig = {
  member: string
  id: string
  key: string
  unit: 'min' | 's' | 'requests'
  min: number
  max: number
  def: string
  defSeconds: number
  line: number
  shown: string
}
const fig = (
  member: string,
  id: string,
  unit: Fig['unit'],
  min: number,
  max: number,
  def: string,
  line: number,
  shown: string,
): Fig => ({
  member,
  id,
  key: `settings-gateway-${id}`,
  unit,
  min,
  max,
  def,
  defSeconds: unit === 'min' ? Number(def) * 60 : Number(def),
  line,
  shown,
})
const STAY = fig('switchStay', 'switch-stay', 'min', 0, 1440, '2', 300, '5')
const IDLE = fig('switchIdle', 'switch-idle', 's', 0, 3600, '0', 45, '45')
const WAIT = fig('switchWait', 'switch-wait', 'min', 1, 60, '15', 1800, '30')
const HELD = fig(
  'switchHeld',
  'switch-held',
  'requests',
  1,
  256,
  '16',
  40,
  '40',
)
const COOLING = fig(
  'switchCooling',
  'switch-cooling',
  'min',
  1,
  1440,
  '10',
  1200,
  '20',
)
const CLOSE = fig('switchClose', 'switch-close', 's', 5, 60, '5', 20, '20')
const STOP = fig('switchStop', 'switch-stop', 's', 340, 510, '340', 400, '400')
const START = fig(
  'switchStart',
  'switch-start',
  's',
  60,
  670,
  '670',
  500,
  '500',
)
const RETRY = fig(
  'switchRetryAfter',
  'switch-retry-after',
  's',
  1,
  3600,
  '30',
  90,
  '90',
)
const SIGHT = [STAY, IDLE, WAIT, HELD]
const FOLDED = [COOLING, CLOSE, STOP, START, RETRY]
const ALL = [...SIGHT, ...FOLDED]

const unitWord = (f: Fig) =>
  f.unit === 'requests' ? en('settings-gateway-unit-requests') : f.unit

type Lines = Record<string, number | string>

/** The page's read with the file's switching lines `lines`, in seconds. */
function body(
  lines: Lines = {},
  state = 'inactive',
  revision = 'g1',
  bind = 'localhost',
): SettingsBody {
  const row = gatewayRow({ revision }) as unknown as Record<string, unknown>
  for (const [member, value] of Object.entries(lines))
    row[member] = { value, effective: Number(value) }
  return settingsWith(
    {
      'gateway.listen': { bind, port: 23600, revision: 'l1' },
      gateway: row as Partial<SettingRow>,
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
  return { bff }
}

const el = (id: string) => document.getElementById(id) as HTMLInputElement
const input = (f: Fig) => el(`gateway-settings-${f.id}-control`)
const box = (f: Fig) => el(`gateway-settings-${f.id}-box`)
const field = (f: Fig) => gw.getByRole('group', { name: en(f.key) })
const fold = () =>
  document.getElementById('gateway-settings-switch-more') as HTMLDetailsElement
const summary = () => fold().querySelector('summary')!
const toggleFold = () => fireEvent.click(summary())
const save = () => el('gateway-settings-save')
const clickSave = () => {
  save().focus()
  fireEvent.click(save())
}
const dirty = () => save().getAttribute('aria-disabled') !== 'true'
function type(f: Fig, value: string) {
  if (box(f).checked) fireEvent.click(box(f))
  fireEvent.change(input(f), { target: { value } })
}
function typeInFlight(value: string) {
  fireEvent.click(el('gateway-settings-in-flight-box'))
  fireEvent.change(el('gateway-settings-in-flight-control'), {
    target: { value },
  })
}
const describedBy = (e: Element) =>
  (e.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)
const puts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', PUT) as { body: { value: Record<string, unknown> } }[]
async function sent(bff: Parameters<typeof puts>[0]) {
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  return puts(bff)[0]!.body.value
}
const ok = { settingsPut: () => reply(204) }
/** First read `first`, every later one `later`. */
function reads(first: SettingsBody, later: () => Response): BffOptions {
  let n = 0
  return {
    settings: () => {
      n += 1
      return n === 1 ? reply(200, first) : later()
    },
  }
}

// ── 133.12: the read ────────────────────────────────────────────────────

test.each(ALL)(
  '133.12: a gateway row without $member fails the page read',
  async (f) => {
    const settings = body()
    delete (settings.settings.gateway as unknown as Record<string, unknown>)[
      f.member
    ]
    fakeBff({ settings })
    render(<App />)
    await screen.findByRole('button', { name: en('session-sign-out') })
    navigate('#/settings/gateway')
    await screen.findByText(en('settings-failed'))
  },
)

test('133.12: a switching member whose effective is a string fails the page read', async () => {
  const settings = body()
  ;(
    settings.settings.gateway as unknown as Record<string, unknown>
  ).switchHeld = { value: null, effective: '16' }
  fakeBff({ settings })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await screen.findByText(en('settings-failed'))
})

test('133.12: a line sent as a digits string reads as its number', async () => {
  await loaded({ settings: body({ switchStay: '300' }) })
  expect(box(STAY).checked).toBe(false)
  expect(input(STAY).value).toBe('5')
  expect(dirty()).toBe(false)
})

// ── 133.13: the group ───────────────────────────────────────────────────

test('133.13: the h3, the intro, four fields and a details with five, after the keepalive line and before the Save', async () => {
  await loaded()
  const title = gw.getByRole('heading', {
    level: 3,
    name: en('settings-gateway-switch-title'),
  })
  const intro = gw.getByText(en('settings-gateway-switch-intro'))
  const keepalive = document.getElementById('gateway-settings-keepalive-time')!
  const end = save().closest('.section-end')!
  expect(before(keepalive, title), 'after the keepalive line').toBe(true)
  expect(before(title, intro), 'the intro after the h3').toBe(true)
  const order = [intro, ...SIGHT.map(field), fold(), end]
  for (let i = 1; i < order.length; i++)
    expect(before(order[i - 1]!, order[i]!), `order at ${i}`).toBe(true)
  expect(fold().tagName).toBe('DETAILS')
  expect(summary().textContent?.trim()).toBe(en('settings-gateway-switch-more'))
  for (const f of SIGHT) expect(fold().contains(field(f)), f.id).toBe(false)
  const inside = Array.from(fold().querySelectorAll('input[id$="-control"]'))
  expect(inside.map((i) => i.id)).toEqual(
    FOLDED.map((f) => `gateway-settings-${f.id}-control`),
  )
})

test.each(ALL)(
  '133.13: $member has its box labelled with the default, its unit and its hint',
  async (f) => {
    await loaded()
    const group = within(field(f))
    // 133 review A5: the count's default says no unit, "default (16)".
    const def = f.unit === 'requests' ? f.def : `${f.def} ${f.unit}`
    expect(
      group.getByRole('checkbox', {
        name: en('settings-default-is', def),
      }),
    ).toBe(box(f))
    expect(input(f).getAttribute('inputmode')).toBe('numeric')
    expect(el(`gateway-settings-${f.id}-unit`).textContent).toBe(unitWord(f))
    expect(describedBy(input(f))).toContain(`gateway-settings-${f.id}-unit`)
    for (const line of en(`${f.key}-hint`).split('\n'))
      expect(field(f).textContent, 'the hint').toContain(line)
  },
)

test.each(ALL)(
  '133.13: with no line $member ticks the box and shows the default, disabled',
  async (f) => {
    await loaded()
    expect(box(f).checked).toBe(true)
    expect(input(f).disabled).toBe(true)
    expect(input(f).value).toBe(f.def)
  },
)

// ── 133.14: ticking shows the default ───────────────────────────────────

test.each(ALL)(
  '133.14: over a line, $member shows the line, and ticking the box shows the default',
  async (f) => {
    await loaded({ settings: body({ [f.member]: f.line }) })
    expect(box(f).checked).toBe(false)
    expect(input(f).value).toBe(f.shown)
    expect(dirty()).toBe(false)
    fireEvent.click(box(f))
    expect(input(f).disabled).toBe(true)
    expect(input(f).value).toBe(f.def)
  },
)

// ── 133.15, 133.16: the fold ────────────────────────────────────────────

test('133.15: the fold is closed at arrival when none of the five has a line, lines in the four in sight or not', async () => {
  await loaded({
    settings: body({
      switchStay: 300,
      switchIdle: 45,
      switchWait: 1800,
      switchHeld: 40,
    }),
  })
  expect(fold().open).toBe(false)
  for (const f of FOLDED)
    expect(input(f), `${f.id} stays in the document`).toBeTruthy()
})

test.each(FOLDED)(
  '133.15: a line of $member opens the fold at arrival',
  async (f) => {
    await loaded({ settings: body({ [f.member]: f.line }) })
    expect(fold().open).toBe(true)
  },
)

test('133.15: once open the page does not close the fold, a Save that removes the line included', async () => {
  const { bff } = await loaded({
    ...ok,
    ...reads(body({ switchClose: 20 }), () =>
      reply(200, body({}, 'inactive', 'g2')),
    ),
  })
  fireEvent.click(box(CLOSE))
  clickSave()
  expect(await sent(bff)).toEqual({ switchClose: null })
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
  expect(fold().open).toBe(true)
})

test('133.15: a value typed in the fold stays and is sent after the person closes it', async () => {
  const { bff } = await loaded(ok)
  toggleFold()
  type(RETRY, '60')
  toggleFold()
  expect(fold().open).toBe(false)
  clickSave()
  expect(await sent(bff)).toEqual({ switchRetryAfter: 60 })
})

test('133.16: an error in a folded field opens the fold before the focus moves to it', async () => {
  await loaded(ok)
  toggleFold()
  type(START, '59')
  toggleFold()
  let openAtFocus: boolean | null = null
  input(START).addEventListener('focus', () => (openAtFocus = fold().open))
  clickSave()
  await waitFor(() => expect(document.activeElement).toBe(input(START)))
  expect(openAtFocus).toBe(true)
  expect(fold().open).toBe(true)
})

test('133.16: a clash in a folded field opens the fold before the focus moves to it', async () => {
  await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    ...reads(body(), () =>
      reply(200, body({ switchStop: 450 }, 'inactive', 'g2')),
    ),
  })
  toggleFold()
  type(STOP, '400')
  toggleFold()
  let openAtFocus: boolean | null = null
  input(STOP).addEventListener('focus', () => (openAtFocus = fold().open))
  clickSave()
  await waitFor(() => expect(document.activeElement).toBe(input(STOP)))
  expect(openAtFocus).toBe(true)
})

// ── 133.17, 133.20: minutes to seconds, only what changed ───────────────

test.each([
  [STAY, '3', 180],
  [STAY, '0', 0],
  [STAY, '1440', 86400],
  [WAIT, '1', 60],
  [WAIT, '60', 3600],
  [COOLING, '1440', 86400],
  [IDLE, '0', 0],
  [IDLE, '3600', 3600],
  [HELD, '256', 256],
  [CLOSE, '60', 60],
  [STOP, '510', 510],
  [START, '60', 60],
  [RETRY, '1', 1],
])(
  '133.17, .20: $0.member typed as $1 sends $2 seconds, or the figure it names, and nothing else',
  async (f, text, seconds) => {
    const { bff } = await loaded(ok)
    type(f, text)
    clickSave()
    // IDLE's 0 is its default typed: a line all the same.
    expect(await sent(bff)).toEqual({ [f.member]: seconds })
  },
)

test('133.17: the number a whole-minute line shows, typed again, is no change', async () => {
  await loaded({ settings: body({ switchStay: 300 }) })
  type(STAY, '6')
  expect(dirty()).toBe(true)
  type(STAY, '5')
  expect(dirty()).toBe(false)
})

test('133.17: after a write whose read-back fails the section is clean over what it sent in minutes', async () => {
  await loaded({
    ...ok,
    ...reads(body(), () => reply(503, { key: 'client-unavailable', args: [] })),
  })
  type(STAY, '5')
  clickSave()
  await gw.findByText(en('save-saved'))
  expect(input(STAY).value).toBe('5')
  expect(dirty()).toBe(false)
})

test('133.20: a ticked box over a line sends null, an untouched line nothing', async () => {
  const { bff } = await loaded({
    ...ok,
    settings: body({ switchHeld: 40, switchStay: 300 }),
  })
  fireEvent.click(box(HELD))
  clickSave()
  expect(await sent(bff)).toEqual({ switchHeld: null })
})

// ── 133.18: a line of no whole minutes ──────────────────────────────────

const exact = (s: number) =>
  en('settings-gateway-affinity-ttl-exact', String(s))

test.each([
  [STAY, 90, '2'],
  [STAY, 20, '1'],
  [WAIT, 90, '2'],
  [COOLING, 150, '3'],
])(
  '133.18: a $0.member line of $1 s shows $2 min and names the seconds, clean',
  async (f, seconds, shown) => {
    await loaded({ settings: body({ [f.member]: seconds }) })
    expect(input(f).value).toBe(shown)
    expect(gw.getByText(exact(seconds))).toBeTruthy()
    expect(dirty()).toBe(false)
  },
)

test('133.18: a Save of another field does not send the 90 s line', async () => {
  const { bff } = await loaded({ ...ok, settings: body({ switchStay: 90 }) })
  typeInFlight('8')
  clickSave()
  expect(await sent(bff)).toEqual({ inFlight: 8 })
})

test('133.18: typing the shown number over a 90 s line is a change, sent in seconds', async () => {
  const { bff } = await loaded({ ...ok, settings: body({ switchStay: 90 }) })
  fireEvent.change(input(STAY), { target: { value: '3' } })
  fireEvent.change(input(STAY), { target: { value: '2' } })
  expect(gw.queryByText(exact(90))).toBeNull()
  expect(dirty()).toBe(true)
  clickSave()
  expect(await sent(bff)).toEqual({ switchStay: 120 })
})

// ── 133.19: the page's checks ───────────────────────────────────────────

test.each(
  ALL.flatMap((f) =>
    [String(f.min - 1), String(f.max + 1), '1.5', ''].map(
      (bad) => [f, bad] as const,
    ),
  ),
)(
  '133.19: $0.member typed as "$1" shows its error, focuses it and sends nothing',
  async (f, bad) => {
    const { bff } = await loaded(ok)
    type(f, bad)
    clickSave()
    await within(field(f)).findByText(
      bad === ''
        ? en('field-error-required')
        : en('field-error-number', String(f.min), String(f.max)),
    )
    expect(input(f).getAttribute('aria-invalid')).toBe('true')
    await waitFor(() => expect(document.activeElement).toBe(input(f)))
    expect(gw.getByText(en('save-invalid'))).toBeTruthy()
    expect(puts(bff)).toHaveLength(0)
  },
)

test('133.19: the keepalive figures are checked before the nine', async () => {
  await loaded(ok)
  type(STAY, '2000')
  fireEvent.click(el('gateway-settings-keepalive-count-box'))
  fireEvent.change(el('gateway-settings-keepalive-count-control'), {
    target: { value: '0' },
  })
  clickSave()
  await waitFor(() =>
    expect(document.activeElement).toBe(
      el('gateway-settings-keepalive-count-control'),
    ),
  )
  expect(input(STAY).getAttribute('aria-invalid')).toBe('true')
})

test('133.19: among the nine the focus goes to the first in the table order', async () => {
  await loaded(ok)
  type(RETRY, '0')
  type(HELD, '0')
  clickSave()
  await waitFor(() => expect(document.activeElement).toBe(input(HELD)))
  expect(input(RETRY).getAttribute('aria-invalid')).toBe('true')
})

// ── 133.21, 133.22: no restart ──────────────────────────────────────────

const note = () => document.getElementById('gateway-settings-restart-note')
function expectVerb(kind: 'switch' | 'restart') {
  expect(save().textContent).toBe(
    en(
      kind === 'switch'
        ? 'settings-gateway-settings-save'
        : 'settings-gateway-settings-save-restart',
    ),
  )
  expect(note()?.textContent).toBe(
    en(
      kind === 'switch'
        ? 'settings-gateway-switch-save-note'
        : 'settings-gateway-restart-note',
    ),
  )
  expect(describedBy(save())).toContain('gateway-settings-restart-note')
  expect(before(note()!, save())).toBe(true)
}

test('133.21: while the gateway runs and only switching figures are dirty the Save says it restarts nothing', async () => {
  await loaded({ settings: body({}, 'active') })
  expectVerb('restart')
  type(STAY, '5')
  expectVerb('switch')
  typeInFlight('8')
  expectVerb('restart')
  fireEvent.click(el('gateway-settings-in-flight-box'))
  expectVerb('switch')
  fireEvent.change(el('gateway-settings-port-control'), {
    target: { value: '23610' },
  })
  expectVerb('restart')
  fireEvent.change(el('gateway-settings-port-control'), {
    target: { value: '23600' },
  })
  fireEvent.click(box(STAY))
  expectVerb('restart')
})

test('133.21, .22: a switching figure dirty with the keepalive switch keeps the restart, note and status', async () => {
  await loaded({
    ...ok,
    ...reads(body({}, 'active'), () =>
      reply(200, body({ switchStay: 300 }, 'active', 'g2')),
    ),
  })
  type(STAY, '5')
  fireEvent.click(el('gateway-settings-keepalive-box'))
  fireEvent.click(el('gateway-settings-keepalive-control'))
  expectVerb('restart')
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-restarting'))
})

test.each([
  [
    'switching figures alone on a running gateway',
    'active',
    false,
    'settings-gateway-switch-saved',
  ],
  [
    'another figure too',
    'active',
    true,
    'settings-gateway-settings-saved-restarting',
  ],
  [
    'a stopped gateway',
    'inactive',
    false,
    'settings-gateway-settings-saved-stopped',
  ],
])('133.22: %s: the status after the Save', async (_n, state, more, key) => {
  await loaded({
    ...ok,
    ...reads(body({}, state), () =>
      reply(200, body({ switchStay: 300 }, state, 'g2')),
    ),
  })
  type(STAY, '5')
  if (more) typeInFlight('8')
  clickSave()
  await gw.findByText(en(key))
})

// ── 133.23: refused ─────────────────────────────────────────────────────

test.each(ALL)(
  '133.23: a 422 naming $member says the server range and value, with units, under its field',
  async (f) => {
    const args = [f.member, '61', '3601', '99999']
    await loaded({
      settingsPut: () =>
        reply(422, { key: 'gateway-switch-invalid', args, field: f.member }),
    })
    if (FOLDED.includes(f)) toggleFold()
    type(f, String(f.max))
    if (FOLDED.includes(f)) toggleFold()
    clickSave()
    const u = f.unit === 'requests' ? unitWord(f) : 's'
    await within(field(f)).findByText(
      en('api-gateway-switch-invalid', `61 ${u}`, `3601 ${u}`, `99999 ${u}`),
    )
    await waitFor(() => expect(document.activeElement).toBe(input(f)))
    if (FOLDED.includes(f)) expect(fold().open).toBe(true)
    expect(input(f).value).toBe(String(f.max))
  },
)

test('133.23: a refusal of an unknown member falls to the section alert', async () => {
  await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'gateway-switch-invalid',
        args: ['switchNew', '1', '2', '3'],
        field: 'switchNew',
      }),
  })
  type(STAY, '5')
  clickSave()
  const alert = await gw.findByRole('alert')
  expect(alert.textContent).toBe(en('api-other', 'gateway-switch-invalid'))
})

// ── 133.24: changed elsewhere ───────────────────────────────────────────

const conflict = {
  settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
}

test.each([
  [STAY, 300, '5 min'],
  [STAY, 90, '90 s'],
  [IDLE, 45, '45 s'],
  [HELD, 40, 'requests'],
])(
  '133.24: a $0.member changed to $1 elsewhere reads $2 in the clash line, the alert naming it',
  async (f, line, words) => {
    await loaded({
      ...conflict,
      ...reads(body(), () =>
        reply(200, body({ [f.member]: line }, 'inactive', 'g2')),
      ),
    })
    type(f, '7')
    clickSave()
    const shown =
      words === 'requests' ? `${line} ${unitWord(f)}` : (words as string)
    await within(field(f)).findByText(en('field-changed-elsewhere', shown))
    expect(input(f).value).toBe('7')
    expect(gw.getByText(en('save-rebased-clash', en(f.key)))).toBeTruthy()
    fireEvent.click(
      within(field(f)).getByRole('button', {
        name: en('field-use-elsewhere-for', en(f.key)),
      }),
    )
    expect(input(f).value).toBe(
      f === STAY ? (line === 300 ? '5' : '2') : String(line),
    )
  },
)

test('133.24, .17: a fresh line equal in seconds to the typed minutes is no clash', async () => {
  await loaded({
    ...conflict,
    ...reads(body(), () =>
      reply(200, body({ switchStay: 300 }, 'inactive', 'g2')),
    ),
  })
  type(STAY, '5')
  clickSave()
  await gw.findByText(en('save-rebased-clean'))
  expect(within(field(STAY)).queryByText(/Changed elsewhere/)).toBeNull()
})

test('133.24: an untouched switching field takes the fresh value silently', async () => {
  await loaded({
    ...conflict,
    ...reads(body(), () =>
      reply(200, body({ switchStay: 300 }, 'inactive', 'g2')),
    ),
  })
  typeInFlight('8')
  clickSave()
  await waitFor(() => expect(input(STAY).value).toBe('5'))
  expect(box(STAY).checked).toBe(false)
  expect(within(field(STAY)).queryByText(/Changed elsewhere/)).toBeNull()
})

/** Types another figure and then the shown one back: the user's edit (.18). */
function retype(f: Fig, shown: string) {
  fireEvent.change(input(f), { target: { value: '9' } })
  fireEvent.change(input(f), { target: { value: shown } })
}

test("133.18, .24: the shown number retyped over a 90 s line stays the user's edit after a 409 for another change", async () => {
  const { bff } = await loaded({
    ...conflict,
    ...reads(body({ switchStay: 90 }), () =>
      reply(200, body({ switchStay: 90, switchHeld: 40 }, 'inactive', 'g2')),
    ),
  })
  retype(STAY, '2')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await quiet(bff)
  expect(input(STAY).value).toBe('2')
  expect(gw.queryByText(en('save-rebased-clean')), 'never clean').toBeNull()
  expect(dirty(), 'still to be saved as 120 s').toBe(true)
})

test.each([
  [90, 300, '5 min'],
  [90, 100, '100 s'],
  [300, 90, '90 s'],
])(
  '133.18, .24: over a %i s line changed elsewhere to %i s, a typed 2 shows the clash line under the field',
  async (line, fresh, words) => {
    const { bff } = await loaded({
      ...conflict,
      ...reads(body({ switchStay: line }), () =>
        reply(200, body({ switchStay: fresh }, 'inactive', 'g2')),
      ),
    })
    retype(STAY, '2')
    clickSave()
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    await quiet(bff)
    expect(gw.getByText(en('save-rebased-clash', en(STAY.key)))).toBeTruthy()
    expect(
      within(field(STAY)).getByText(en('field-changed-elsewhere', words)),
    ).toBeTruthy()
    expect(input(STAY).value).toBe('2')
    expect(dirty()).toBe(true)
  },
)

// ── 133.25: the wait is too short ───────────────────────────────────────

const short = (...f: Fig[]) =>
  en(
    'settings-gateway-switch-short-wait',
    f.map((one) => en(one.key)).join(', '),
  )
const shortNotice = () => gw.queryByText(/^Longer than the longest wait:/)
function expectNotice(text: string) {
  const notice = shortNotice()!.closest('.notice')!
  expect(notice.textContent).toBe(text)
  expect(notice.querySelector('svg')).toBeTruthy()
  expect(
    notice.closest('[role="status"], [role="alert"], [aria-live]'),
  ).toBeNull()
  expect(before(field(WAIT), notice), 'after field 3').toBe(true)
  expect(before(notice, field(HELD)), 'before field 4').toBe(true)
  expect(notice.id).not.toBe('')
  for (const f of [STAY, IDLE, WAIT]) {
    const control = input(f).disabled ? box(f) : input(f)
    expect(describedBy(control), f.id).toContain(notice.id)
  }
}

test('133.25: the Notice names the figures longer than the wait, and follows typing', async () => {
  await loaded()
  expect(shortNotice()).toBeNull()
  type(WAIT, '1')
  expectNotice(short(STAY))
  type(IDLE, '61')
  expectNotice(short(STAY, IDLE))
  type(STAY, '1')
  expectNotice(short(IDLE))
  type(IDLE, '60')
  expect(shortNotice(), 'equal is not longer').toBeNull()
})

test('133.25: no Notice while one of the three is not readable', async () => {
  await loaded()
  type(WAIT, '1')
  expect(shortNotice()).toBeTruthy()
  type(IDLE, 'x')
  expect(shortNotice()).toBeNull()
})

test.each([
  [90, 60, true],
  [90, 120, false],
])(
  '133.25: a stay line of %i s and a wait line of %i s compare in seconds, not in the minutes shown',
  async (stay, wait, shows) => {
    await loaded({ settings: body({ switchStay: stay, switchWait: wait }) })
    expect(input(STAY).value).toBe('2')
    expect(shortNotice() !== null).toBe(shows)
  },
)

test('133.25: the Notice blocks no Save', async () => {
  const { bff } = await loaded(ok)
  type(WAIT, '1')
  expect(shortNotice()).toBeTruthy()
  clickSave()
  expect(await sent(bff)).toEqual({ switchWait: 60 })
})

// ── 133.26: the public confirm (amended by the design review, M1) ───────

const PUBLIC = () => body({}, 'inactive', 'g1', 'localhost, eno1')
async function onPublicAddress() {
  const { bff } = await loaded({ ...ok, settings: PUBLIC() })
  await gw.findByRole('checkbox', { name: /eno1/ })
  return bff
}
const question = () => gw.queryByText(en('bind-public-question'))

test.each([
  ['a switching figure', () => type(STAY, '5'), { switchStay: 300 }],
  ['another figure', () => typeInFlight('8'), { inFlight: 8 }],
  [
    'the keepalive switch',
    () => {
      fireEvent.click(el('gateway-settings-keepalive-box'))
      fireEvent.click(el('gateway-settings-keepalive-control'))
    },
    { keepalive: false },
  ],
])(
  '133.26 (133 review M1): a Save of %s alone on a public address does not ask',
  async (_n, edit, value) => {
    const bff = await onPublicAddress()
    edit()
    clickSave()
    expect(question()).toBeNull()
    expect(await sent(bff)).toEqual(value)
  },
)

test('133.26 (133 review M1): a changed Port with a switching figure on a public address still asks', async () => {
  const bff = await onPublicAddress()
  fireEvent.change(el('gateway-settings-port-control'), {
    target: { value: '23610' },
  })
  type(STAY, '5')
  clickSave()
  expect(question()).toBeTruthy()
  expect(puts(bff)).toHaveLength(0)
  fireEvent.click(
    gw.getByRole('button', { name: en('settings-gateway-confirm-save') }),
  )
  expect(await sent(bff)).toEqual({
    bind: 'localhost, eno1',
    port: 23610,
    switchStay: 300,
  })
})

// ── 133 review M6: the space above the note with the fold closed ─────────

test('133.27 (133 review M6): the section end follows the fold and keeps --space-4 above', async () => {
  await loaded({ settings: body({}, 'active') })
  const end = save().closest('.section-end')!
  expect(end.previousElementSibling, 'right after the details').toBe(fold())
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  expect(css).toMatch(
    /details:has\(>\s*fieldset\.field\)\s*\+\s*\.section-end\s*\{[^}]*margin-top:\s*var\(--space-4\)/,
  )
})

// ── 133.30: the texts elsewhere ─────────────────────────────────────────

test('133.30: the three texts elsewhere name where the times are set', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(file['switching-when-idle']).toBe(
    'A client asked for {0}: this instance stops once it has finished answering, after the times set in Settings > Gateway.',
  )
  expect(file['on-request-effect-wait']).toBe(
    'The running instance first finishes what it is answering, and runs for a minimum time. A request for another waits for a limited time, then the client is told to try again later; steady use can cause that. Both times are set in Settings > Gateway.',
  )
  expect(file['on-request-turns-hint']).toContain(
    'it runs for at least the time set in Settings > Gateway (2 minutes by default), and goes on',
  )
  expect(file['on-request-turns-hint']).toContain(
    'The new request waits for a limited time, set there too (15 minutes by default), then its client is told to try again later.',
  )
})
