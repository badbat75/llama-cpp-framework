// fe/src/SettingsGatewayKa77c.test.tsx
// Brief 77 (fe/briefs/77-gateway-keepalive.md), slice KA2c: the derived
// keepalive line of Settings > Gateway (KA.10), the three keepalive inputs'
// aria-describedby wiring to it (sectionNoteId, KA.10) and the section
// intro's new text (KA.11's intro part). KA2a and KA2b are committed: the
// fields, the read, the save. Not here: KA.12 (the UX check).
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  gatewayRow,
  navigate,
  settingsWith,
  startAt,
  type GatewayRow,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const gw = section(en('settings-gateway-settings-title'))

/** The Gateway page's read: the address on localhost, the `gateway` row with
 * the keepalive members at their defaults, the unit in `state`. */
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

async function loaded(state = 'inactive', over: Partial<GatewayRow> = {}) {
  fakeBff({ settings: body(over, state) })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await gw.findByRole('group', { name: en('bind-legend') })
}

const el = (id: string) => document.getElementById(id) as HTMLInputElement
const kaBox = () => el('gateway-settings-keepalive-box')
const kaOn = () => el('gateway-settings-keepalive-control')
const figBox = (id: string) => el(`gateway-settings-${id}-box`)
const figInput = (id: string) => el(`gateway-settings-${id}-control`)
const timeLine = () =>
  document.getElementById('gateway-settings-keepalive-time')

/** The derived line's text, the element's existence asserted first. */
function lineText(): string {
  const line = timeLine()
  expect(line, 'the derived line renders').not.toBeNull()
  return line!.textContent?.trim() ?? ''
}

/** Unticks the Default box and types a figure, as a user does. */
function setFig(id: string, value: string) {
  if (figBox(id).checked) fireEvent.click(figBox(id))
  fireEvent.change(figInput(id), { target: { value } })
}

/** Turns the switch off the way the criteria walk it: the Default box unticked
 * (On then shows the state in use, KA.4), then On unchecked. */
function switchOff() {
  if (kaBox().checked) fireEvent.click(kaBox())
  if (kaOn().checked) fireEvent.click(kaOn())
}

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

// ── 77 KA.10: the time to notice a vanished peer ──────────────────────────

test('77 KA.10: with every Default box ticked the line reads the figures in use, 60 s', async () => {
  await loaded()
  expect(
    lineText(),
    'idle 30 + interval 10 x count 3, the defaults in use',
  ).toBe(en('settings-gateway-keepalive-time', '60'))
})

test('77 KA.10: a ticked Default box counts its effective figure: idle unticked at 120 reads 150', async () => {
  await loaded()
  setFig('keepalive-idle', '120')
  expect(
    lineText(),
    '120 typed + the interval and count ticked at 10 and 3',
  ).toBe(en('settings-gateway-keepalive-time', '150'))
})

test('77 KA.10: a ticked figure counts the default, not the figure in use: interval line 45 ticked reads 60', async () => {
  await loaded('inactive', {
    keepaliveInterval: { value: 45, effective: 45 },
  })
  expect(lineText(), 'unticked: 30 + 45 x 3').toBe(
    en('settings-gateway-keepalive-time', '165'),
  )
  fireEvent.click(
    document.getElementById('gateway-settings-keepalive-interval-box')!,
  )
  expect(lineText(), '30 + 10 x 3').toBe(
    en('settings-gateway-keepalive-time', '60'),
  )
})

test('77 KA.10: typing the three figures updates the line live, 120 15 5 read 195', async () => {
  await loaded()
  setFig('keepalive-idle', '120')
  expect(lineText(), 'idle typed: 120 + 10 x 3').toBe(
    en('settings-gateway-keepalive-time', '150'),
  )
  setFig('keepalive-interval', '15')
  expect(lineText(), 'interval typed: 120 + 15 x 3').toBe(
    en('settings-gateway-keepalive-time', '165'),
  )
  setFig('keepalive-count', '5')
  expect(lineText(), 'count typed: 120 + 15 x 5').toBe(
    en('settings-gateway-keepalive-time', '195'),
  )
})

test('77 KA.10: a figure outside its bounds shows the incomplete line', async () => {
  await loaded()
  setFig('keepalive-idle', '5')
  expect(lineText(), '5 is below the idle bound of 10').toBe(
    en('settings-gateway-keepalive-time-incomplete'),
  )
})

test('77 KA.10: a non-numeric idle and a count above 127 read the incomplete line', async () => {
  await loaded()
  setFig('keepalive-idle', 'abc')
  expect(lineText(), 'abc is no whole number').toBe(
    en('settings-gateway-keepalive-time-incomplete'),
  )
  setFig('keepalive-count', '128')
  expect(lineText(), '128 is above the count bound of 127').toBe(
    en('settings-gateway-keepalive-time-incomplete'),
  )
})

test('77 KA.10: idle exactly 10 and count exactly 127 are valid and read the sum 1280', async () => {
  await loaded()
  setFig('keepalive-idle', '10')
  setFig('keepalive-count', '127')
  expect(lineText(), 'the two bounds hold: 10 + 10 x 127').toBe(
    en('settings-gateway-keepalive-time', '1280'),
  )
})

test('77 KA.10: keepalive off shows the off line', async () => {
  await loaded()
  switchOff()
  expect(lineText()).toBe(en('settings-gateway-keepalive-time-off'))
})

test('77 KA.10: off wins over an incomplete figure: idle 5 then On unchecked reads the off line', async () => {
  await loaded()
  setFig('keepalive-idle', '5')
  expect(
    lineText(),
    '5 is below the idle bound: the incomplete line first',
  ).toBe(en('settings-gateway-keepalive-time-incomplete'))
  switchOff()
  expect(lineText(), 'off now: the off line, not the incomplete one').toBe(
    en('settings-gateway-keepalive-time-off'),
  )
})

test('77 KA.10: the line is a p.intro after the count field and before the restart note, no live region', async () => {
  await loaded('active')
  const line = timeLine()
  expect(line, 'the derived line renders').not.toBeNull()
  expect(line!.tagName).toBe('P')
  expect(line!.classList.contains('intro')).toBe(true)
  const countField = figInput('keepalive-count').closest('fieldset')
  expect(countField, 'the count field').not.toBeNull()
  expect(
    countField!.compareDocumentPosition(line!) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'after the count field',
  ).not.toBe(0)
  const note = document.getElementById('gateway-settings-restart-note')
  expect(note, 'the gateway runs: the restart note shows').not.toBeNull()
  expect(
    line!.compareDocumentPosition(note!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before the restart note',
  ).not.toBe(0)
  expect(
    line!.closest('[aria-live], [role="status"], [role="alert"]'),
    'no live region',
  ).toBeNull()
})

test('77 KA.10: the three keepalive inputs name the line in their aria-describedby', async () => {
  await loaded()
  for (const id of [
    'keepalive-idle',
    'keepalive-interval',
    'keepalive-count',
  ]) {
    expect(
      figInput(id).getAttribute('aria-describedby')?.split(/\s+/),
      `${id} names the derived line`,
    ).toContain('gateway-settings-keepalive-time')
  }
})

// ── 77 KA.11: the intro ───────────────────────────────────────────────────

test("77 KA.11: the section intro is the brief's new text", async () => {
  await loaded()
  expect(
    gw.getByText(en('settings-gateway-settings-intro')),
    'the intro names the keepalive fields',
  ).toBeTruthy()
})
