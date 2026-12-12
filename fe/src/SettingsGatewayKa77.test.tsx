// fe/src/SettingsGatewayKa77.test.tsx
// Brief 77 (fe/briefs/77-gateway-keepalive.md), slice KA2a: the four
// keepalive fields at the end of the Address and limits section. Criteria
// "77 KA.n": KA.2 (the read: the `gateway` row must carry the four members,
// `figuresOf` refusing a missing member or a wrong shape), KA.3 (the fields
// after the stickiness field, their ids, labels, hints, units and bounds),
// KA.4 (loaded) and KA.5 (keepalive off disables the three figures with
// native `disabled`, values kept). Not here: KA.1 (built:
// SettingsGatewayStr77.test.tsx), KA.6 to KA.12 (dirty and what is sent, the
// check's focus and the alert, the 422, the 409, the derived line, the UX
// check: later slices).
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
  before,
  en,
  fakeBff,
  gatewayRow,
  navigate,
  settingsWith,
  startAt,
  type BffOptions,
  type GatewayFigure,
  type GatewayRow,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const gw = section(en('settings-gateway-settings-title'))

/** One figure as the real bff sends a figure whose line is text (77 KA.1). */
const strFigure = (value: string, effective: number): GatewayFigure =>
  ({ value, effective }) as unknown as GatewayFigure

/** The Gateway page's read: the address on localhost, the `gateway` row with
 * `over`'s members, the unit in `state`. */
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

/** The read with one hand-shaped `gateway` row (77 KA.2: a member missing or
 * of a wrong shape). The row replaces the default one whole: `settingsWith`
 * merges each row over `SETTINGS.settings['gateway']`, a complete row, which
 * would revive a member this row lacks. */
function bodyWithRow(row: unknown): SettingsBody {
  const base = settingsWith(
    {
      'gateway.listen': {
        bind: 'localhost',
        port: 23600,
        revision: 'l1',
      },
    },
    { gateway: { installed: true, enabled: false, state: 'inactive' } },
  )
  return {
    ...base,
    settings: { ...base.settings, gateway: row as SettingRow },
  }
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
const kaBox = () => el('gateway-settings-keepalive-box')
const kaOn = () => el('gateway-settings-keepalive-control')
const figBox = (id: string) => el(`gateway-settings-${id}-box`)
const figInput = (id: string) => el(`gateway-settings-${id}-control`)
const figGroup = (labelKey: string) =>
  gw.getByRole('group', { name: en(labelKey) })
const aboutOf = (group: HTMLElement) =>
  within(group).getByRole('button', {
    name: new RegExp(`^${en('field-about')}`),
  })
const describedBy = (e: Element) =>
  (e.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)
const save = () =>
  gw.getByRole('button', {
    name: new RegExp(
      `^(${en('settings-gateway-settings-save')}|${en('settings-gateway-settings-save-restart')})$`,
    ),
  })

/** The three figures of KA.3, in the order the section shows them. The unit
 * `s` is a literal; the count's is the word `probes`, a string as
 * `settings-gateway-unit-requests` is. `bad` sits outside the bounds. */
type KaFigure = {
  id: string
  label: string
  hint: string
  unit: string
  min: string
  max: string
  bad: string
}
const KA_FIGURES: KaFigure[] = [
  {
    id: 'keepalive-idle',
    label: 'settings-gateway-keepalive-idle',
    hint: 'settings-gateway-keepalive-idle-hint',
    unit: 's',
    min: '10',
    max: '7200',
    bad: '5',
  },
  {
    id: 'keepalive-interval',
    label: 'settings-gateway-keepalive-interval',
    hint: 'settings-gateway-keepalive-interval-hint',
    unit: 's',
    min: '1',
    max: '300',
    bad: '0',
  },
  {
    id: 'keepalive-count',
    label: 'settings-gateway-keepalive-count',
    hint: 'settings-gateway-keepalive-count-hint',
    unit: 'probes',
    min: '1',
    max: '127',
    bad: '0',
  },
]
const unitText = (f: KaFigure) =>
  f.unit === 'probes' ? en('settings-gateway-unit-probes') : f.unit

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

// ── 77 KA.2: the read ────────────────────────────────────────────────────

const KA_MEMBERS = [
  'keepalive',
  'keepaliveIdle',
  'keepaliveInterval',
  'keepaliveCount',
] as const

test('77 KA.2: a gateway row without one of the four keepalive members fails the read', async () => {
  for (const member of KA_MEMBERS) {
    const row: Record<string, unknown> = {
      ...(gatewayRow() as unknown as Record<string, unknown>),
    }
    delete row[member]
    cleanup()
    startAt('#/')
    fakeBff({ settings: bodyWithRow(row) })
    render(<App />)
    await screen.findByRole('button', { name: en('session-sign-out') })
    navigate('#/settings/gateway')
    await waitFor(
      () =>
        expect(
          screen.queryByText(en('settings-failed')),
          `a gateway row without ${member} fails the read`,
        ).not.toBeNull(),
      { timeout: 3000 },
    )
  }
})

test('77 KA.2: a keepalive whose effective is not a boolean fails the read', async () => {
  fakeBff({
    settings: bodyWithRow(
      gatewayRow({
        keepalive: {
          effective: 'true',
        } as unknown as GatewayRow['keepalive'],
      }),
    ),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await screen.findByText(en('settings-failed'))
})

test('77 KA.2: a keepalive whose value is a number fails the read', async () => {
  fakeBff({
    settings: bodyWithRow(
      gatewayRow({
        keepalive: {
          value: 1,
          effective: true,
        } as unknown as GatewayRow['keepalive'],
      }),
    ),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await screen.findByText(en('settings-failed'))
})

test('77 KA.2: a keepalive figure of a shape KA.1 refuses fails the read', async () => {
  // KA.1's rule reads the four alike: `effective` must still be a number.
  fakeBff({
    settings: bodyWithRow(
      gatewayRow({
        keepaliveIdle: { effective: '30' } as unknown as GatewayFigure,
      }),
    ),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await screen.findByText(en('settings-failed'))
})

// ── 77 KA.3: the fields and their order ──────────────────────────────────

test('77 KA.3: the Keepalive field is a fieldset named Keepalive with its About, the Default box then the On checkbox', async () => {
  await loaded()
  const group = figGroup('settings-gateway-keepalive')
  const box = within(group).getByRole('checkbox', {
    name: en('field-default'),
  }) as HTMLInputElement
  const on = within(group).getByRole('checkbox', {
    name: en('settings-gateway-keepalive-on'),
  }) as HTMLInputElement
  expect(box.id).toBe('gateway-settings-keepalive-box')
  expect(on.id).toBe('gateway-settings-keepalive-control')
  expect(before(box, on), 'the Default box comes before On').toBe(true)
  const about = aboutOf(group)
  fireEvent.click(about)
  for (const line of en('settings-gateway-keepalive-hint').split('\n'))
    expect(group.textContent, 'the hint').toContain(line)
})

test.each(KA_FIGURES)(
  '77 KA.3: the $id field: a Default box and a numeric input named by its label, the unit first in the description, its About hint',
  async (f) => {
    await loaded()
    const group = figGroup(f.label)
    const box = figBox(f.id)
    const input = figInput(f.id)
    expect(box.checked, 'ticked: no line in the file').toBe(true)
    expect(
      box.disabled,
      'the Default box is enabled while keepalive is on',
    ).toBe(false)
    expect(input.disabled, 'disabled while ticked').toBe(true)
    expect(input.getAttribute('inputmode')).toBe('numeric')
    expect(input.getAttribute('aria-labelledby')).toBe(
      `gateway-settings-${f.id}-label`,
    )
    const first = document.getElementById(describedBy(input)[0]!)
    expect(first?.textContent, 'the unit is the first description').toBe(
      unitText(f),
    )
    const about = aboutOf(group)
    fireEvent.click(about)
    for (const line of en(f.hint).split('\n'))
      expect(group.textContent, 'the hint').toContain(line)
  },
)

test('77 KA.3: the four fields come after the stickiness field and its exact line, in the order Keepalive, idle, interval, count, before the restart note and Save', async () => {
  // A stickiness line of 90 s: not whole minutes, so its exact line shows.
  await loaded({
    settings: body({ affinityTtl: { value: 90, effective: 90 } }, 'active'),
  })
  const exact = document.getElementById('gateway-settings-affinity-ttl-exact')
  const keepalive = figGroup('settings-gateway-keepalive')
  const idle = figGroup('settings-gateway-keepalive-idle')
  const interval = figGroup('settings-gateway-keepalive-interval')
  const count = figGroup('settings-gateway-keepalive-count')
  const note = document.getElementById('gateway-settings-restart-note')
  expect(exact, 'the stickiness exact line shows').toBeTruthy()
  expect(note, 'the restart note shows while the gateway runs').toBeTruthy()
  expect(before(exact!, keepalive), 'after the exact line').toBe(true)
  expect(before(keepalive, idle), 'Keepalive before idle').toBe(true)
  expect(before(idle, interval), 'idle before interval').toBe(true)
  expect(before(interval, count), 'interval before count').toBe(true)
  expect(before(count!, note!), 'count before the restart note').toBe(true)
  expect(before(note!, save()), 'the restart note before Save').toBe(true)
})

test.each(KA_FIGURES)(
  '77 KA.3: $bad is outside the $id bounds and Save shows the number error from $min to $max',
  async (f) => {
    await loaded()
    const box = figBox(f.id)
    const input = figInput(f.id)
    if (box.checked) fireEvent.click(box)
    fireEvent.change(input, { target: { value: f.bad } })
    save().focus()
    fireEvent.click(save())
    await within(figGroup(f.label)).findByText(
      en('field-error-number', f.min, f.max),
    )
  },
)

// ── 77 KA.4: loaded ──────────────────────────────────────────────────────

test('77 KA.4: no keepalive line ticks the Default box and leaves On disabled showing effective', async () => {
  await loaded()
  expect(kaBox().checked, 'the box is ticked').toBe(true)
  expect(kaOn().disabled, 'On is disabled').toBe(true)
  expect(kaOn().checked, 'On shows effective').toBe(true)
})

test('77 KA.4: On shows the effective state, not a fixed on: an absent value with effective false leaves it unchecked', async () => {
  // The value absent as well as null (KA.4: "value null or absent").
  await loaded({
    settings: body({ keepalive: { effective: false } }),
  })
  expect(kaBox().checked, 'the box is ticked').toBe(true)
  expect(kaOn().disabled, 'On is disabled').toBe(true)
  expect(kaOn().checked, 'On shows effective, off').toBe(false)
})

test.each([true, false])(
  '77 KA.4: a keepalive line of %s unticks the Default box and leaves On enabled showing it',
  async (value) => {
    await loaded({
      settings: body({ keepalive: { value, effective: value } }),
    })
    expect(kaBox().checked, 'the box is unticked').toBe(false)
    expect(kaOn().disabled, 'On is enabled').toBe(false)
    expect(kaOn().checked, 'On shows the line').toBe(value)
  },
)

test('77 KA.4: unticking the Default box keeps On as it showed, ticking it again shows effective', async () => {
  await loaded()
  expect(kaOn().disabled, 'On starts disabled').toBe(true)
  fireEvent.click(kaBox())
  expect(kaBox().checked, 'the box is unticked').toBe(false)
  expect(kaOn().disabled, 'On is enabled').toBe(false)
  expect(kaOn().checked, 'On keeps what it showed').toBe(true)
  fireEvent.click(kaBox())
  expect(kaBox().checked, 'the box is ticked again').toBe(true)
  expect(kaOn().disabled, 'On is disabled again').toBe(true)
  expect(kaOn().checked, 'On shows effective').toBe(true)
})

test('77 KA.4: the three figures load as the five: no line ticks the box and shows the figure in use, a line unticks it and fills the input, in seconds', async () => {
  await loaded({
    settings: body({ keepaliveIdle: { value: 120, effective: 120 } }),
  })
  expect(figBox('keepalive-idle').checked, 'the line unticks the box').toBe(
    false,
  )
  expect(
    figBox('keepalive-idle').disabled,
    'the box is enabled while keepalive is on',
  ).toBe(false)
  expect(figInput('keepalive-idle').value, 'the input holds the line').toBe(
    '120',
  )
  expect(
    figInput('keepalive-idle').disabled,
    'unticked: the input is enabled',
  ).toBe(false)
  expect(
    figBox('keepalive-interval').checked,
    'no line: the box is ticked',
  ).toBe(true)
  expect(figInput('keepalive-interval').value, 'shows effective').toBe('10')
  expect(
    figInput('keepalive-interval').disabled,
    'ticked: the input is disabled',
  ).toBe(true)
  expect(figBox('keepalive-count').checked, 'no line: the box is ticked').toBe(
    true,
  )
  expect(figInput('keepalive-count').value).toBe('3')
  expect(
    figInput('keepalive-count').disabled,
    'ticked: the input is disabled',
  ).toBe(true)
})

// ── 77 KA.5: off disables the three ──────────────────────────────────────

test('77 KA.5: keepalive off disables the three fields with the state and text they held, their About toggles operable', async () => {
  await loaded({
    settings: body({
      keepalive: { value: false, effective: false },
      keepaliveIdle: strFigure('120', 120),
    }),
  })
  expect(kaOn().disabled, 'On is enabled').toBe(false)
  expect(kaOn().checked, 'On shows the line, off').toBe(false)
  for (const f of KA_FIGURES) {
    expect(figBox(f.id).disabled, `${f.id}: the Default box`).toBe(true)
    expect(figInput(f.id).disabled, `${f.id}: the input`).toBe(true)
    expect(
      (aboutOf(figGroup(f.label)) as HTMLButtonElement).disabled,
      `${f.id}: the About toggle`,
    ).toBe(false)
  }
  expect(
    figBox('keepalive-idle').checked,
    'idle keeps its unticked state',
  ).toBe(false)
  expect(figInput('keepalive-idle').value, 'idle keeps its line').toBe('120')
  expect(figBox('keepalive-interval').checked, 'interval keeps its tick').toBe(
    true,
  )
  expect(figInput('keepalive-interval').value).toBe('10')
  expect(figBox('keepalive-count').checked, 'count keeps its tick').toBe(true)
  expect(figInput('keepalive-count').value).toBe('3')
})

test('77 KA.5: checking On enables the three fields with the state and text they held', async () => {
  await loaded({
    settings: body({
      keepalive: { value: false, effective: false },
      keepaliveIdle: strFigure('120', 120),
    }),
  })
  fireEvent.click(kaOn())
  expect(kaOn().checked, 'On is checked').toBe(true)
  for (const f of KA_FIGURES) {
    expect(figBox(f.id).disabled, `${f.id}: the box`).toBe(false)
  }
  expect(figInput('keepalive-idle').disabled, 'the idle input is enabled').toBe(
    false,
  )
  expect(figInput('keepalive-idle').value).toBe('120')
  expect(
    figBox('keepalive-idle').checked,
    'idle keeps its unticked state',
  ).toBe(false)
  expect(figInput('keepalive-interval').value).toBe('10')
  expect(
    figInput('keepalive-interval').disabled,
    'ticked: the input stays disabled',
  ).toBe(true)
  expect(figInput('keepalive-count').value).toBe('3')
  expect(
    figInput('keepalive-count').disabled,
    'ticked: the input stays disabled',
  ).toBe(true)
})
