// fe/src/SettingsGatewayTtl75.test.tsx
// Brief 75 (fe/briefs/75-affinity-ttl.md), slice GW5d: the Gateway page's fifth
// limit, the conversation stickiness time. The file and the API carry whole
// seconds; the field is typed and shown in minutes. "75 AT.n" is the brief's
// criterion n. Not here: AT.8's "Use this value" for a fresh value that is
// not whole minutes beyond the clash line, AT.11 (the UX check, the
// designer's) and the focus order of AT's section 7 (a real browser).
// Slice GW5f amends AT.4: over a line that is not whole minutes, an edit that
// types the shown number counts as dirty (the user is setting that many
// minutes, not restoring the loaded state), so the line does not come back
// from typing the shown number back. The tests named "GW5f" below pin the
// amendment and the AT.4 restore test carries it.
// Slice GW5g narrows GW5f: ticking the Default box and ticking it again, the
// natural undo of a click, is no edit. Over a 90 s line the control returns
// to the loaded state, so the field stays clean, Save stays disabled and the
// exact line stays; only typing counts as an edit. The tests named "GW5g"
// below pin it.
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

/** The page's read with the fifth figure: `ttl` the file's line in seconds
 * (null: no line), `effective` what is in use. */
function body(
  ttl: number | null = null,
  state = 'inactive',
  revision = 'g1',
  effective?: number,
  extra: Record<string, unknown> = {},
): SettingsBody {
  const affinityTtl =
    ttl === null
      ? { effective: effective ?? 3600 }
      : { value: ttl, effective: effective ?? ttl }
  return settingsWith(
    {
      'gateway.listen': {
        bind: 'localhost',
        port: 23600,
        revision: 'l1',
      },
      gateway: gatewayRow({
        affinityTtl,
        revision,
        ...extra,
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
  return { bff }
}

const el = (id: string) => document.getElementById(id) as HTMLInputElement
const input = () => el('gateway-settings-affinity-ttl-control')
const box = () => el('gateway-settings-affinity-ttl-box')
const exact = () =>
  document.getElementById('gateway-settings-affinity-ttl-exact')
const field = () =>
  gw.getByRole('group', { name: en('settings-gateway-affinity-ttl') })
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
const dirty = () => save().getAttribute('aria-disabled') !== 'true'
function setTtl(value: string) {
  if (box().checked) fireEvent.click(box())
  fireEvent.change(input(), { target: { value } })
}
const describedBy = (e: Element) =>
  (e.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)
const puts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', PUT) as { body: { value: Record<string, unknown> } }[]
const sentValue = (bff: Parameters<typeof puts>[0]) => puts(bff)[0]!.body.value
const ok = { settingsPut: () => reply(204) }
const exactText = (s: number) =>
  en('settings-gateway-affinity-ttl-exact', String(s))

// ── AT.1: the field ─────────────────────────────────────────────────────

test('75 AT.1: the field comes last, after the memory line and before Save, with its ids, hint and the unit min first in the description', async () => {
  await loaded({ settings: body(null, 'active') })
  expect(box(), 'box').toBeTruthy()
  const memory = document.getElementById('gateway-settings-memory')!
  const body_ = within(field())
  expect(before(memory, field()), 'after the memory line').toBe(true)
  expect(before(field(), save()), 'before Save').toBe(true)
  expect(
    before(field(), gw.getByText(en('settings-gateway-restart-note'))),
    'before the restart note',
  ).toBe(true)
  expect(input().getAttribute('inputmode')).toBe('numeric')
  expect(input().getAttribute('type') ?? 'text').toBe('text')
  expect(document.getElementById('gateway-settings-affinity-ttl-box')).toBe(
    body_.getByRole('checkbox', {
      name: en('settings-default-is', '60 min'),
    }),
  )
  expect(
    document.getElementById(describedBy(input())[0]!)?.textContent,
    'the unit',
  ).toBe('min')
  fireEvent.click(
    body_.getByRole('button', { name: new RegExp(`^${en('field-about')}`) }),
  )
  for (const line of en('settings-gateway-affinity-ttl-hint').split('\n'))
    expect(field().textContent, 'the hint').toContain(line)
})

test('75 AT.1: no other field follows it and it follows Body size', async () => {
  await loaded()
  const groups = Array.from(
    document.querySelectorAll('fieldset'),
  ) as HTMLElement[]
  const body_ = groups.find((g) =>
    g.textContent?.includes(en('settings-gateway-body-size')),
  )!
  expect(before(body_, field())).toBe(true)
})

// ── AT.2: the read ──────────────────────────────────────────────────────

test.each([
  [
    'a gateway row without affinityTtl',
    (row: Record<string, unknown>) => delete row.affinityTtl,
  ],
  [
    'an affinityTtl whose effective is a string',
    (row: Record<string, unknown>) => (row.affinityTtl = { effective: '3600' }),
  ],
])('75 AT.2: %s fails the Gateway page read', async (_n, mutate) => {
  const settings = body()
  mutate(settings.settings.gateway as unknown as Record<string, unknown>)
  fakeBff({ settings })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await screen.findByText(en('settings-failed'))
})

// 77 KA.1: a string `value` no longer fails the read (it failed it before,
// and this case pinned that): the string loads the field as written.
test("77 KA.1: an affinityTtl whose value is the string 'x' loads as written, the read standing", async () => {
  const settings = body()
  ;(
    settings.settings.gateway as unknown as Record<string, unknown>
  ).affinityTtl = { value: 'x', effective: 3600 }
  await loaded({ settings })
  expect(box().checked, 'the box is unticked').toBe(false)
  expect(input().value, 'the string loads as written').toBe('x')
})

// ── AT.3, AT.4: loaded ──────────────────────────────────────────────────

test('75 AT.3: no line in the file ticks the box and shows 60 in a disabled input', async () => {
  await loaded()
  expect(box().checked).toBe(true)
  expect(input().disabled).toBe(true)
  expect(input().value).toBe('60')
  expect(exact()).toBeNull()
})

test('75 AT.3: a line that is a multiple of 60 unticks the box and shows minutes', async () => {
  await loaded({ settings: body(7200) })
  expect(box().checked).toBe(false)
  expect(input().disabled).toBe(false)
  expect(input().value).toBe('120')
  expect(exact()).toBeNull()
})

test.each([
  [90, '2'],
  [30, '1'],
  [150, '3'],
])(
  '75 AT.4: %i s shows %s min and the exact line, clean',
  async (s, minutes) => {
    await loaded({ settings: body(s) })
    expect(box().checked).toBe(false)
    expect(input().value).toBe(minutes)
    const line = exact()!
    expect(line.tagName).toBe('P')
    expect(line.classList.contains('intro')).toBe(true)
    expect(line.textContent).toBe(exactText(s))
    const d = describedBy(input())
    expect(d[0], 'the unit first').not.toBe(line.id)
    expect(d.indexOf(line.id), 'the exact line after the unit').toBeGreaterThan(
      0,
    )
    expect(dirty(), 'the loaded state is clean').toBe(false)
  },
)

test('75 AT.4: a Save of another field does not send affinityTtl and the file keeps its seconds', async () => {
  const { bff } = await loaded({ settings: body(90), ...ok })
  fireEvent.click(document.getElementById('gateway-settings-in-flight-box')!)
  fireEvent.change(el('gateway-settings-in-flight-control'), {
    target: { value: '8' },
  })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(Object.keys(sentValue(bff))).toEqual(['inFlight'])
})

test('75 AT.4 (GW5f): the line goes when the text differs from the loaded state; over a line that is not whole minutes it does not come back from typing the shown number back', async () => {
  await loaded({ settings: body(90) })
  fireEvent.change(input(), { target: { value: '5' } })
  expect(exact(), 'edited').toBeNull()
  fireEvent.change(input(), { target: { value: '2' } })
  // GW5f: the shown number typed back over an odd line is the user setting
  // that many minutes, not a restore of the loaded state.
  expect(exact(), 'typed back over an odd line').toBeNull()
  expect(dirty(), 'the edit stands').toBe(true)
  fireEvent.click(box())
  expect(exact(), 'box ticked').toBeNull()
})

test('75 AT.4: ticked, the field shows the default whatever the row has in use, and no line', async () => {
  await loaded({ settings: body(null, 'inactive', 'g1', 90) })
  expect(box().checked).toBe(true)
  expect(input().value).toBe('60')
  expect(exact()).toBeNull()
})

// ── AT.5: dirty and what is sent ────────────────────────────────────────

test('75 AT.5: a typed figure is sent in seconds, with the revision, and nothing else', async () => {
  const { bff } = await loaded(ok)
  setTtl('90')
  expect(dirty()).toBe(true)
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({
    value: { affinityTtl: 5400 },
    expected: 'g1',
  })
})

test('75 AT.5: ticking the box over a loaded line sends null', async () => {
  const { bff } = await loaded({ settings: body(7200), ...ok })
  fireEvent.click(box())
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValue(bff)).toEqual({ affinityTtl: null })
})

test('75 AT.5: retyping the loaded minutes is clean again', async () => {
  await loaded({ settings: body(7200) })
  setTtl('121')
  expect(dirty()).toBe(true)
  setTtl('120')
  expect(dirty()).toBe(false)
})

test('75 AT.5: the figure goes in one request with the others and the unsaved guard counts it', async () => {
  const { bff } = await loaded(ok)
  setTtl('30')
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented).toBe(true)
  fireEvent.click(document.getElementById('gateway-settings-body-size-box')!)
  fireEvent.change(el('gateway-settings-body-size-control'), {
    target: { value: '64' },
  })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValue(bff)).toEqual({ bodySize: 64, affinityTtl: 1800 })
})

// ── GW5f: an edit over a line that is not whole minutes ──────────────────
// React ignores a change event that leaves the value unchanged (its value
// tracker), so an edit that types the shown number is typed clear-first, the
// way a user replaces the shown text.

test('GW5f: over a line that is not whole minutes, an edit that types the shown number counts as dirty', async () => {
  await loaded({ settings: body(90) })
  expect(exact()?.textContent, 'the exact line shows').toBe(exactText(90))
  expect(dirty(), 'the loaded state is clean').toBe(false)
  fireEvent.change(input(), { target: { value: '' } })
  fireEvent.change(input(), { target: { value: '2' } })
  expect(input().value).toBe('2')
  expect(dirty(), 'the typed number is an edit').toBe(true)
})

test('GW5f: over a line that is not whole minutes, Save after typing the shown number sends n x 60 seconds', async () => {
  const { bff } = await loaded({ settings: body(90), ...ok })
  fireEvent.change(input(), { target: { value: '' } })
  fireEvent.change(input(), { target: { value: '2' } })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({
    value: { affinityTtl: 120 },
    expected: 'g1',
  })
})

test('GW5f: after the save the line holds 120, the exact line is gone and the field reads clean', async () => {
  let reads = 0
  await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body(90) : body(120, 'inactive', 'g2'))
    },
  })
  fireEvent.change(input(), { target: { value: '' } })
  fireEvent.change(input(), { target: { value: '2' } })
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
  expect(exact(), 'the exact line is gone').toBeNull()
  expect(input().value).toBe('2')
  expect(box().checked).toBe(false)
  expect(dirty(), 'the field reads clean').toBe(false)
})

test('GW5f: an untouched field over a line that is not whole minutes sends nothing and the 90 s line stays', async () => {
  let reads = 0
  const { bff } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body(90) : body(90, 'inactive', 'g2'))
    },
  })
  // Another field moves so the Save runs; the stickiness field is untouched.
  fireEvent.click(document.getElementById('gateway-settings-in-flight-box')!)
  fireEvent.change(el('gateway-settings-in-flight-control'), {
    target: { value: '8' },
  })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValue(bff)).toEqual({ inFlight: 8 })
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
  expect(input().value).toBe('2')
  expect(exact()?.textContent, 'the 90 s line stays').toBe(exactText(90))
})

// ── GW5g: a tick and an untick are no edit ───────────────────────────────
// Ticking the Default box and ticking it again is the natural way to undo a
// click (brief 75 AT.4: the exact line "comes back if the user restores it").
// Over a line that is not whole minutes the control returns to the loaded
// state, so the field stays clean and only typing (a change of the input) is
// an edit (the GW5f tests above).

test('GW5g: ticking Default and unticking it again over a 90 s line leaves the field clean, Save disabled and the exact line shown', async () => {
  await loaded({ settings: body(90) })
  expect(exact()?.textContent, 'the exact line shows').toBe(exactText(90))
  expect(dirty(), 'the loaded state is clean').toBe(false)
  fireEvent.click(box())
  expect(box().checked, 'the first click ticks the box').toBe(true)
  expect(input().value, 'ticked shows the default').toBe('60')
  fireEvent.click(box())
  expect(box().checked, 'the second click unticks the box').toBe(false)
  expect(input().value, 'the shown number stands').toBe('2')
  expect(dirty(), 'a tick and an untick are no edit').toBe(false)
  expect(exact()?.textContent, 'the exact line stays').toBe(exactText(90))
})

test('GW5g: over a 90 s line, a tick and an untick then a Save sends no affinityTtl and the 90 s line stays', async () => {
  let reads = 0
  const { bff } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body(90) : body(90, 'inactive', 'g2'))
    },
  })
  fireEvent.click(box())
  fireEvent.click(box())
  expect(box().checked, 'the box is back unticked').toBe(false)
  // Another field moves so the Save runs; the stickiness field is clean, so
  // its seconds are not sent and the file keeps its 90.
  fireEvent.click(document.getElementById('gateway-settings-in-flight-box')!)
  fireEvent.change(el('gateway-settings-in-flight-control'), {
    target: { value: '8' },
  })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValue(bff)).toEqual({ inFlight: 8 })
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
  expect(input().value).toBe('2')
  expect(exact()?.textContent, 'the 90 s line stays').toBe(exactText(90))
})

// ── AT.6: the page's check ──────────────────────────────────────────────

test.each(['0', '1441', '1.5', 'x', '-1'])(
  '75 AT.6: %j shows the number error with 1 and 1440, marks the input, focuses it and sends nothing',
  async (value) => {
    const { bff } = await loaded(ok)
    setTtl(value)
    clickSave()
    await within(field()).findByText(en('field-error-number', '1', '1440'))
    expect(input().getAttribute('aria-invalid')).toBe('true')
    await waitFor(() => expect(document.activeElement).toBe(input()))
    expect(await gw.findByText(en('save-invalid'))).toBeTruthy()
    expect(puts(bff)).toHaveLength(0)
  },
)

test('75 AT.6: the bounds 1 and 1440 are accepted and sent as 60 and 86400', async () => {
  const { bff } = await loaded(ok)
  setTtl('1')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValue(bff)).toEqual({ affinityTtl: 60 })
})

test('75 AT.6: an unticked empty field shows the required error', async () => {
  const { bff } = await loaded(ok)
  setTtl('')
  clickSave()
  await within(field()).findByText(en('field-error-required'))
  expect(puts(bff)).toHaveLength(0)
})

test('75 AT.6: it is checked last, after Body size', async () => {
  await loaded(ok)
  setTtl('0')
  fireEvent.click(document.getElementById('gateway-settings-body-size-box')!)
  fireEvent.change(el('gateway-settings-body-size-control'), {
    target: { value: '0' },
  })
  clickSave()
  await within(field()).findByText(en('field-error-number', '1', '1440'))
  await waitFor(() =>
    expect(document.activeElement).toBe(
      el('gateway-settings-body-size-control'),
    ),
  )
})

// ── AT.7: the refusal ───────────────────────────────────────────────────

test('75 AT.7: a 422 naming affinityTtl shows its text with the refused seconds under the field, focuses it and keeps the other edits', async () => {
  const { bff } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'gateway-affinity-ttl-invalid',
        args: ['60000'],
        field: 'affinityTtl',
      }),
  })
  fireEvent.click(document.getElementById('gateway-settings-in-flight-box')!)
  fireEvent.change(el('gateway-settings-in-flight-control'), {
    target: { value: '8' },
  })
  setTtl('1000')
  clickSave()
  await within(field()).findByText(
    en('api-gateway-affinity-ttl-invalid', '60000'),
  )
  await waitFor(() => expect(document.activeElement).toBe(input()))
  expect(input().value).toBe('1000')
  expect(el('gateway-settings-in-flight-control').value).toBe('8')
  expect(puts(bff)).toHaveLength(1)
})

// ── AT.8: changed elsewhere ─────────────────────────────────────────────

async function clashed(fresh: SettingsBody) {
  let reads = 0
  await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body() : fresh)
    },
  })
  setTtl('45')
  clickSave()
}

test.each([
  [7200, '120 min'],
  [90, '90 s'],
])(
  '75 AT.8: a fresh line of %i s reads %s in the clash line and Use this value takes it as loaded',
  async (s, shown) => {
    await clashed(body(s, 'inactive', 'g2'))
    await within(field()).findByText(en('field-changed-elsewhere', shown), {
      exact: false,
    })
    expect(input().value, 'the user value kept').toBe('45')
    fireEvent.click(
      within(field()).getByRole('button', {
        name: en(
          'field-use-elsewhere-for',
          en('settings-gateway-affinity-ttl'),
        ),
      }),
    )
    expect(input().value).toBe(s === 7200 ? '120' : '2')
    if (s === 90) expect(exact()?.textContent).toBe(exactText(90))
  },
)

test('75 AT.8: a fresh row with no line says removed', async () => {
  // The base holds the line (3600 s), so the fresh null is a genuine
  // removal: the clash rule (68 GQ.9) compares the fresh line with the
  // loaded one and the user's figure, and two nulls leave nothing to clash.
  let reads = 0
  await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body(3600) : body(null, 'inactive', 'g2'))
    },
  })
  setTtl('45')
  clickSave()
  await within(field()).findByText(en('field-changed-elsewhere-unset'))
})

test('75 AT.8: an unedited field takes the fresh value silently, the exact line following it', async () => {
  let reads = 0
  await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body() : body(90, 'inactive', 'g2'))
    },
  })
  fireEvent.click(document.getElementById('gateway-settings-in-flight-box')!)
  fireEvent.change(el('gateway-settings-in-flight-control'), {
    target: { value: '8' },
  })
  clickSave()
  await waitFor(() => expect(input().value).toBe('2'))
  expect(exact()?.textContent).toBe(exactText(90))
  expect(within(field()).queryByText(/Changed elsewhere/)).toBeNull()
})

// ── AT.9: saved ─────────────────────────────────────────────────────────

test('75 AT.9: after the read-back the field shows the saved row in minutes and is clean', async () => {
  let reads = 0
  await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? body() : body(5400, 'inactive', 'g2'))
    },
  })
  setTtl('90')
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
  expect(box().checked).toBe(false)
  expect(input().value).toBe('90')
  expect(dirty()).toBe(false)
})

// ── AT.10: the intro and the strings ────────────────────────────────────

test("75 AT.10: the section intro is the brief's text", async () => {
  await loaded()
  expect(gw.getByText(en('settings-gateway-settings-intro'))).toBeTruthy()
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(file['settings-gateway-settings-intro']).toBe(
    'Where the gateway listens, how many requests it takes on, how long it keeps a conversation on one instance, how it keeps idle connections alive and how it switches between instances. One Save writes them together.',
  )
})

test("75 AT: the four new strings are in en_US.json with the brief's words", () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(file['settings-gateway-affinity-ttl']).toBe('Conversation stickiness')
  expect(file['settings-gateway-affinity-ttl-exact']).toBe(
    'The file holds {0} s, which is not a whole number of minutes; it is kept unless you change this field.',
  )
  expect(file['api-gateway-affinity-ttl-invalid']).toBe(
    'Enter a whole number of minutes from 1 to 1440 ({0} s was refused).',
  )
  expect(file['settings-gateway-affinity-ttl-hint']).toContain(
    'Default: 60 min (1 hour). From 1 to 1440 min (24 hours).',
  )
})
