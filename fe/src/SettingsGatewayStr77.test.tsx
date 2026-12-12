// fe/src/SettingsGatewayStr77.test.tsx
// Brief 77 (fe/briefs/77-gateway-keepalive.md), slice KA1: the live defect of
// section 0.1, the criterion "77 KA.1". The real bff sends each gateway
// figure's `value` as a STRING, the file's line as text ("16", crates/core
// `gateway_row_json`); `figuresOf` refuses any `value` that is not a number,
// so Settings > Gateway fails to read on any node whose gateway.ini holds a
// limit line. KA.1: `value` may be null, absent, a number or a string; a
// string of whole digits reads as its number, any other string loads the
// field unticked holding the string as written and the Save's check marks it
// `field-error-number`; `effective` must still be a number. Only KA.1:
// nothing of KA.2 to KA.12.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  gatewayRow,
  navigate,
  reply,
  settingsWith,
  startAt,
  type BffOptions,
  type GatewayFigure,
  type GatewayRow,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const PUT = '/api/settings/gateway'
const gw = section(en('settings-gateway-settings-title'))

/** One figure as the real bff sends a figure whose line is text: `value` the
 * file's line as a string. The harness types `value` as a number (KA.1 is
 * the harness's blind spot too), so the cast lives here, in the test. */
const strFigure = (value: string, effective: number): GatewayFigure =>
  ({ value, effective }) as unknown as GatewayFigure

/** The page's read with one figure overridden: `over` the row's figures to
 * send as the bff does (a string `value` here), `state` the gateway's. */
function body(
  over: Partial<GatewayRow> = {},
  state = 'inactive',
): SettingsBody {
  return settingsWith(
    {
      'gateway.listen': {
        bind: 'localhost',
        port: 23600,
        revision: 'l1',
      },
      gateway: gatewayRow(over) as Partial<SettingRow>,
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
const inFlightBox = () => el('gateway-settings-in-flight-box')
const inFlightInput = () => el('gateway-settings-in-flight-control')
const ttlBox = () => el('gateway-settings-affinity-ttl-box')
const ttlInput = () => el('gateway-settings-affinity-ttl-control')
const exact = () =>
  document.getElementById('gateway-settings-affinity-ttl-exact')
const inFlightField = () =>
  gw.getByRole('group', { name: en('settings-gateway-in-flight') })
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
const describedBy = (e: Element) =>
  (e.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)
const puts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', PUT) as { body: { value: Record<string, unknown> } }[]
const sentValue = (bff: Parameters<typeof puts>[0]) => puts(bff)[0]!.body.value
const ok = { settingsPut: () => reply(204) }
const exactText = (s: number) =>
  en('settings-gateway-affinity-ttl-exact', String(s))

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

// ── 77 KA.1: figures read as the API sends them ──────────────────────────

test('77 KA.1: a figure whose value is the string "48" loads 48 unticked, the input showing 48', async () => {
  await loaded({ settings: body({ inFlight: strFigure('48', 48) }) })
  expect(inFlightBox().checked, 'the box is unticked').toBe(false)
  expect(inFlightInput().disabled, 'the input is enabled').toBe(false)
  expect(inFlightInput().value).toBe('48')
})

test('77 KA.1: an affinityTtl whose value is the string "90" shows 2 min and the exact line, as the number 90 does', async () => {
  await loaded({ settings: body({ affinityTtl: strFigure('90', 90) }) })
  expect(ttlBox().checked, 'the box is unticked').toBe(false)
  expect(ttlInput().value).toBe('2')
  const line = exact()!
  expect(line.tagName).toBe('P')
  expect(line.classList.contains('intro')).toBe(true)
  expect(line.textContent).toBe(exactText(90))
  const d = describedBy(ttlInput())
  expect(d[0], 'the unit first').not.toBe(line.id)
  expect(d.indexOf(line.id), 'the exact line after the unit').toBeGreaterThan(0)
  expect(dirty(), 'the loaded state is clean').toBe(false)
})

test('77 KA.1: a Save of another field sends no figure from a clean "48", the PUT holding only the changed member', async () => {
  const { bff } = await loaded({
    settings: body({ inFlight: strFigure('48', 48) }),
    ...ok,
  })
  // Body size moves so the Save runs; the in-flight field is untouched and
  // clean over its "48" line, so the figure is not sent.
  fireEvent.click(document.getElementById('gateway-settings-body-size-box')!)
  fireEvent.change(el('gateway-settings-body-size-control'), {
    target: { value: '64' },
  })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(Object.keys(sentValue(bff))).toEqual(['bodySize'])
})

test('77 KA.1: a value that is no number loads as written and the Save check marks it field-error-number, nothing sent', async () => {
  const { bff } = await loaded({
    settings: body({ inFlight: strFigure('abc', 48) }),
    ...ok,
  })
  expect(inFlightBox().checked, 'the box is unticked').toBe(false)
  expect(inFlightInput().value, 'the string loads as written').toBe('abc')
  clickSave()
  await within(inFlightField()).findByText(
    en('field-error-number', '1', '1024'),
  )
  expect(
    await gw.findByText(en('save-invalid')),
    'the section says the save is invalid',
  ).toBeTruthy()
  expect(puts(bff), 'nothing is sent').toHaveLength(0)
})

test('77 KA.1: a Save reads the settings again, the string values of the read-back load as numbers and the section stays clean over them', async () => {
  // The real bff sends each figure's `value` as a STRING (crates/core
  // `gateway_row_json`), the read-back of a Save included: every read answers
  // the file's lines as text. The read after the 204 carries the body size
  // the save wrote, as "48".
  let saved = false
  const { bff } = await loaded({
    settings: () =>
      reply(
        200,
        saved
          ? body({
              inFlight: strFigure('16', 16),
              bodySize: strFigure('48', 48),
            })
          : body({ inFlight: strFigure('16', 16) }),
      ),
    settingsPut: () => {
      saved = true
      return reply(204)
    },
  })
  expect(inFlightInput().value, 'the "16" line loads as 16').toBe('16')
  // Body size moves so the Save runs; the in-flight field is untouched and
  // clean over its "16" line.
  fireEvent.click(document.getElementById('gateway-settings-body-size-box')!)
  fireEvent.change(el('gateway-settings-body-size-control'), {
    target: { value: '64' },
  })
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  // The read-back landed: the fields hold the numbers the read sent, the
  // section turned clean over them and says it saved, no alert.
  await waitFor(() =>
    expect(el('gateway-settings-body-size-control').value).toBe('48'),
  )
  expect(inFlightInput().value).toBe('16')
  expect(inFlightBox().checked, 'the box is unticked').toBe(false)
  expect(
    el('gateway-settings-body-size-box').checked,
    'the box is unticked',
  ).toBe(false)
  expect(dirty(), 'the section is clean over the read-back').toBe(false)
  expect(gw.queryByRole('alert'), 'no alert').toBeNull()
  expect(gw.getByRole('status').textContent).toBe(
    en('settings-gateway-settings-saved-stopped'),
  )
})

test('77 KA.1: the string "007" loads as 7, clean', async () => {
  await loaded({
    settings: body({ inFlight: strFigure('007', 7) }),
  })
  expect(inFlightBox().checked, 'the box is unticked').toBe(false)
  expect(inFlightInput().value, 'the number without the leading zeros').toBe(
    '7',
  )
  expect(dirty(), 'the loaded state is clean').toBe(false)
})

// One case per figure name the page knows (FIGURE_NAMES, GatewayBindSection):
// the five figures of the `gateway` row today. The brief's "nine figures"
// counts the four keepalive members KA2 adds; the string rule reads them the
// same when they land. "12" sits inside every figure's bounds; the stickiness
// reads minutes, so the file's 12 seconds show as 1 min (75 AT.3).
const FIGURE_CASES: {
  name: 'inFlight' | 'queueLength' | 'queueWait' | 'bodySize' | 'affinityTtl'
  id: string
  shown: string
}[] = [
  { name: 'inFlight', id: 'in-flight', shown: '12' },
  { name: 'queueLength', id: 'queue-length', shown: '12' },
  { name: 'queueWait', id: 'queue-wait', shown: '12' },
  { name: 'bodySize', id: 'body-size', shown: '12' },
  { name: 'affinityTtl', id: 'affinity-ttl', shown: '1' },
]

test.each(FIGURE_CASES)(
  '77 KA.1: $name loads the digit string "12" as its number, unticked, the input showing $shown',
  async ({ name, id, shown }) => {
    await loaded({
      settings: body({ [name]: strFigure('12', 12) } as Partial<GatewayRow>),
    })
    const box = el(`gateway-settings-${id}-box`)
    const input = el(`gateway-settings-${id}-control`)
    expect(box.checked, 'the box is unticked').toBe(false)
    expect(input.disabled, 'the input is enabled').toBe(false)
    expect(input.value, 'the field shows the number').toBe(shown)
  },
)

test('77 KA.1: the string "abc" loads unticked as written and the section counts as changed, the Save enabled', async () => {
  await loaded({
    settings: body({ inFlight: strFigure('abc', 48) }),
  })
  expect(inFlightBox().checked, 'the box is unticked').toBe(false)
  expect(inFlightInput().value, 'the string loads as written').toBe('abc')
  // The existing GQ.6 rule: a line that is no number counts as changed, so
  // Save runs and its check marks the field.
  expect(dirty(), 'the section counts as changed').toBe(true)
})
