// fe/src/SettingsGatewayKa77b.test.tsx
// Brief 77 (fe/briefs/77-gateway-keepalive.md), slice KA2b: the keepalive
// switch and the three keepalive figures on Settings > Gateway, part 2 (KA2a,
// committed: the page reads and shows them). Criteria "77 KA.n": KA.6 (dirty
// and what is sent), KA.7 (the page's check, the focus to "On" when the field
// is disabled), KA.8 (the 422 refusals and the FIGURE_REFUSAL entries), KA.9
// (the 409 clash lines and "Use this value") and the saved/read-back part of
// KA.11. Not here: KA.10 (the derived line) and KA.11's intro-text change
// (later slice), KA.12 (the UX check). Known wording point: unticking the
// Default box resets "On" to the effective value (KA.4's "keeps On as it
// showed", the code comment's wording), tested here as the code does it.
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
  type GatewaySwitch,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const PUT = '/api/settings/gateway'
const gw = section(en('settings-gateway-settings-title'))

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
const kaField = () => figGroup('settings-gateway-keepalive')
const idleGroup = () => figGroup('settings-gateway-keepalive-idle')
const describedBy = (e: Element) =>
  (e.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)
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
const puts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', PUT) as {
    body: { value: Record<string, unknown>; expected: string }
  }[]
const sent = (bff: Parameters<typeof puts>[0]) => puts(bff)[0]!.body

/** One figure as the real bff sends a figure whose line is text (77 KA.1):
 * `value` the file's line as a string. The harness types `value` as a number
 * (KA.1 is the harness's blind spot too), so the cast lives here, in the test,
 * as the KA.1 suites carry it. */
const strFigure = (value: string, effective: number): GatewayFigure =>
  ({ value, effective }) as unknown as GatewayFigure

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

/** A 409 on the save, then the read answering `fresh`; the first read is the
 * page's own, answering `first`. */
function clashed409(first: SettingsBody, fresh: SettingsBody) {
  let reads = 0
  return {
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: () => {
      reads += 1
      return reply(200, reads === 1 ? first : fresh)
    },
  }
}

const ok = { settingsPut: () => reply(204) }

/** The three figures of KA.3 as this slice tests them: the member the row and
 * the 422 name, the field's id and label, the bounds and a value outside, and
 * the refusal text's key. `good` is a value the page's check accepts, for the
 * 422 tests (the server judges again, principle 2). */
type KaFigure = {
  name: 'keepaliveIdle' | 'keepaliveInterval' | 'keepaliveCount'
  id: string
  label: string
  min: string
  max: string
  bad: string
  good: string
  refusal: string
}
const KA_FIGURES: KaFigure[] = [
  {
    name: 'keepaliveIdle',
    id: 'keepalive-idle',
    label: 'settings-gateway-keepalive-idle',
    min: '10',
    max: '7200',
    bad: '5',
    good: '45',
    refusal: 'api-gateway-keepalive-idle-invalid',
  },
  {
    name: 'keepaliveInterval',
    id: 'keepalive-interval',
    label: 'settings-gateway-keepalive-interval',
    min: '1',
    max: '300',
    bad: '0',
    good: '20',
    refusal: 'api-gateway-keepalive-interval-invalid',
  },
  {
    name: 'keepaliveCount',
    id: 'keepalive-count',
    label: 'settings-gateway-keepalive-count',
    min: '1',
    max: '127',
    bad: '0',
    good: '5',
    refusal: 'api-gateway-keepalive-count-invalid',
  },
]

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

// ── 77 KA.6: dirty and what is sent ──────────────────────────────────────

test('77 KA.6: unticking the Default box and unchecking On sends keepalive false alone', async () => {
  const { bff } = await loaded(ok)
  switchOff()
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(bff)).toEqual({ value: { keepalive: false }, expected: 'g1' })
})

test('77 KA.6: ticking the Default box back over a loaded false line sends keepalive null', async () => {
  const { bff } = await loaded({
    settings: body({ keepalive: { value: false, effective: false } }),
    ...ok,
  })
  fireEvent.click(kaBox())
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(bff)).toEqual({ value: { keepalive: null }, expected: 'g1' })
})

test('77 KA.6: typing 45 in the idle field sends keepaliveIdle 45 alone', async () => {
  const { bff } = await loaded(ok)
  setFig('keepalive-idle', '45')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(bff)).toEqual({ value: { keepaliveIdle: 45 }, expected: 'g1' })
})

test('77 KA.6: a figure edited while keepalive is off is still sent, with the switch', async () => {
  const { bff } = await loaded(ok)
  setFig('keepalive-idle', '45')
  switchOff()
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(bff)).toEqual({
    value: { keepalive: false, keepaliveIdle: 45 },
    expected: 'g1',
  })
})

test('77 KA.6: the switch alone enables Save and arms the leave prompt, ticking the Default box back cleans', async () => {
  await loaded()
  expect(save().getAttribute('aria-disabled'), 'clean at load').toBe('true')
  switchOff()
  expect(
    save().getAttribute('aria-disabled'),
    'the switch changed: Save runs',
  ).not.toBe('true')
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'the guard is armed').toBe(true)
  fireEvent.click(kaBox())
  expect(
    save().getAttribute('aria-disabled'),
    'ticked back over no line: clean again',
  ).toBe('true')
  const clean = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(clean)
  expect(clean.defaultPrevented, 'the guard is not armed').toBe(false)
})

// ── 77 KA.7: the page's check ────────────────────────────────────────────

test.each(KA_FIGURES)(
  '77 KA.7: $id holding $bad shows the number error with its bounds, marks the input, focuses it and sends nothing',
  async (f) => {
    const { bff } = await loaded(ok)
    setFig(f.id, f.bad)
    clickSave()
    await within(figGroup(f.label)).findByText(
      en('field-error-number', f.min, f.max),
    )
    expect(figInput(f.id).getAttribute('aria-invalid')).toBe('true')
    await waitFor(() =>
      expect(document.activeElement, 'focus').toBe(figInput(f.id)),
    )
    expect(await gw.findByText(en('save-invalid'))).toBeTruthy()
    expect(puts(bff)).toHaveLength(0)
  },
)

test('77 KA.7: an unticked empty keepalive figure shows the required error, focuses the input and sends nothing', async () => {
  const { bff } = await loaded(ok)
  setFig('keepalive-idle', '')
  clickSave()
  await within(idleGroup()).findByText(en('field-error-required'))
  await waitFor(() =>
    expect(document.activeElement, 'focus').toBe(figInput('keepalive-idle')),
  )
  expect(puts(bff)).toHaveLength(0)
})

test('77 KA.7: a keepalive figure disabled by keepalive off shows its error under the field, On focused with the error in its description', async () => {
  const { bff } = await loaded(ok)
  // On's own descriptions at load, the error id to come after them.
  const onDesc = describedBy(kaOn())
  setFig('keepalive-idle', '5')
  switchOff()
  clickSave()
  const error = await within(idleGroup()).findByText(
    en('field-error-number', '10', '7200'),
  )
  expect(figInput('keepalive-idle').disabled, 'the field is disabled').toBe(
    true,
  )
  expect(
    figInput('keepalive-idle').getAttribute('aria-invalid'),
    'the mark stays on the input',
  ).toBe('true')
  expect(document.activeElement, 'the focus goes to On').toBe(kaOn())
  const d = describedBy(kaOn())
  expect(d, 'On describes the error').toContain(error.id)
  expect(d.slice(0, onDesc.length), 'after its own descriptions').toEqual(
    onDesc,
  )
  expect(await gw.findByText(en('save-invalid'))).toBeTruthy()
  expect(puts(bff)).toHaveLength(0)
})

test('77 KA.7 (KA2b review): a keepalive figure error while the switch Default box is ticked and keepalive is off focuses the Default box, not On', async () => {
  const { bff } = await loaded({
    // The switch's Default box ticks over no line while the state in use is
    // off (KA.4): "On" is disabled. The idle line the manager refuses (KA.1)
    // loads unticked and as written, dirty, and the page's check runs on the
    // field even disabled (KA.7): the marks stay on its input, the focus goes
    // to the switch that enables it, which is the Default box while "On" is
    // disabled (DESIGN.md Error).
    settings: body({
      keepalive: { value: null, effective: false },
      keepaliveIdle: strFigure('abc', 30),
    }),
    ...ok,
  })
  expect(kaBox().checked, 'the switch Default box is ticked').toBe(true)
  expect(kaOn().disabled, 'On is disabled while the box ticks').toBe(true)
  clickSave()
  const error = await within(idleGroup()).findByText(
    en('field-error-number', '10', '7200'),
  )
  expect(figInput('keepalive-idle').disabled, 'the field is disabled').toBe(
    true,
  )
  expect(
    figInput('keepalive-idle').getAttribute('aria-invalid'),
    'the mark stays on the input',
  ).toBe('true')
  expect(
    document.activeElement,
    'the focus goes to the Default box, not On',
  ).toBe(kaBox())
  expect(describedBy(kaOn()), 'On describes the error').toContain(error.id)
  expect(await gw.findByText(en('save-invalid'))).toBeTruthy()
  expect(puts(bff)).toHaveLength(0)
})

// ── 77 KA.8: the refusal (422) ───────────────────────────────────────────

test.each(KA_FIGURES)(
  '77 KA.8: a 422 naming $name shows its text under $id with the refused value, focuses the input and keeps the other edits',
  async (f) => {
    const { bff } = await loaded({
      settingsPut: () =>
        reply(422, {
          key: f.refusal.replace('api-', ''),
          args: ['9'],
          field: f.name,
        }),
    })
    for (const other of KA_FIGURES) setFig(other.id, other.good)
    clickSave()
    await within(figGroup(f.label)).findByText(en(f.refusal, '9'))
    await waitFor(() =>
      expect(document.activeElement, 'focus').toBe(figInput(f.id)),
    )
    for (const other of KA_FIGURES)
      if (other.name !== f.name)
        expect(figInput(other.id).value, other.id).toBe(other.good)
    expect(puts(bff)).toHaveLength(1)
  },
)

test('77 KA.8: a 422 on a keepalive figure of a field keepalive disabled focuses On with the error in its description', async () => {
  const { bff } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'gateway-keepalive-idle-invalid',
        args: ['9'],
        field: 'keepaliveIdle',
      }),
  })
  setFig('keepalive-idle', '45')
  switchOff()
  clickSave()
  const error = await within(idleGroup()).findByText(
    en('api-gateway-keepalive-idle-invalid', '9'),
  )
  expect(
    figInput('keepalive-idle').getAttribute('aria-invalid'),
    'the mark stays on the input',
  ).toBe('true')
  await waitFor(() =>
    expect(document.activeElement, 'the focus goes to On').toBe(kaOn()),
  )
  expect(describedBy(kaOn()), 'On describes the error').toContain(error.id)
  expect(puts(bff)).toHaveLength(1)
})

test('77 KA.8: a 422 naming the keepalive switch shows its text under the switch, focused and marked on On while On is enabled', async () => {
  const { bff } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'gateway-keepalive-invalid',
        args: ['yes'],
        field: 'keepalive',
      }),
  })
  // An idle edit makes the section dirty today too, so the save runs and the
  // refusal lands wherever it lands; the keepalive box unticked enables On.
  setFig('keepalive-idle', '45')
  fireEvent.click(kaBox())
  clickSave()
  await within(kaField()).findByText(en('api-gateway-keepalive-invalid', 'yes'))
  await waitFor(() => expect(document.activeElement, 'the focus').toBe(kaOn()))
  expect(kaOn().getAttribute('aria-invalid')).toBe('true')
  expect(puts(bff)).toHaveLength(1)
})

test('77 KA.8: a 422 naming the keepalive switch shows its text under the switch, focused and marked on the Default box while it is ticked', async () => {
  const { bff } = await loaded({
    settingsPut: () =>
      reply(422, {
        key: 'gateway-keepalive-invalid',
        args: ['yes'],
        field: 'keepalive',
      }),
  })
  // The keepalive box stays ticked, On disabled: the marks go to the box.
  setFig('keepalive-idle', '45')
  clickSave()
  await within(kaField()).findByText(en('api-gateway-keepalive-invalid', 'yes'))
  await waitFor(() => expect(document.activeElement, 'the focus').toBe(kaBox()))
  expect(kaBox().getAttribute('aria-invalid')).toBe('true')
  expect(puts(bff)).toHaveLength(1)
})

test('77 KA.8 (KA2b review): a 422 naming a keepalive figure while the switch Default box is ticked and keepalive is off focuses the Default box, not On', async () => {
  const { bff } = await loaded({
    settings: body({ keepalive: { value: null, effective: false } }),
    settingsPut: () =>
      reply(422, {
        key: 'gateway-keepalive-idle-invalid',
        args: ['9'],
        field: 'keepaliveIdle',
      }),
  })
  // With keepalive off every figure field is disabled: the port is the edit
  // that makes the section dirty, and the refusal lands wherever it lands.
  // The marks stay on the figure's input and the focus goes to the switch
  // that enables it, the Default box while "On" is disabled (KA.7, KA.8).
  fireEvent.change(el('gateway-settings-port-control'), {
    target: { value: '23601' },
  })
  clickSave()
  const error = await within(idleGroup()).findByText(
    en('api-gateway-keepalive-idle-invalid', '9'),
  )
  expect(kaBox().checked, 'the switch Default box is ticked').toBe(true)
  expect(kaOn().disabled, 'On is disabled while the box ticks').toBe(true)
  expect(
    figInput('keepalive-idle').getAttribute('aria-invalid'),
    'the mark stays on the input',
  ).toBe('true')
  expect(
    document.activeElement,
    'the focus goes to the Default box, not On',
  ).toBe(kaBox())
  expect(describedBy(kaOn()), 'On describes the error').toContain(error.id)
  expect(puts(bff)).toHaveLength(1)
})

// ── 77 KA.9: changed elsewhere (409) ─────────────────────────────────────

test('77 KA.9: an edited keepalive figure that changed elsewhere shows the clash line with figure and unit, and Use this value takes it', async () => {
  const { bff } = await loaded(
    clashed409(
      body(),
      body({ keepaliveIdle: { value: 45, effective: 45 }, revision: 'g2' }),
    ),
  )
  setFig('keepalive-idle', '12')
  clickSave()
  const line = await within(idleGroup()).findByText(
    en('field-changed-elsewhere', '45 s'),
  )
  expect(line.textContent).toBe(en('field-changed-elsewhere', '45 s'))
  expect(
    (
      await gw.findByText(
        en('save-rebased-clash', en('settings-gateway-keepalive-idle')),
      )
    ).getAttribute('role'),
  ).toBe('alert')
  await waitFor(() =>
    expect(document.activeElement, 'first clashing control').toBe(
      figInput('keepalive-idle'),
    ),
  )
  const use = within(idleGroup()).getByRole('button', {
    name: en('field-use-elsewhere-for', en('settings-gateway-keepalive-idle')),
  })
  expect(figInput('keepalive-idle').value, 'the user value kept').toBe('12')
  fireEvent.click(use)
  expect(
    figBox('keepalive-idle').checked,
    'the fresh line unticks the box',
  ).toBe(false)
  expect(figInput('keepalive-idle').value, 'the fresh figure').toBe('45')
  expect(puts(bff)).toHaveLength(1)
})

test.each([
  {
    load: {} as Partial<GatewayRow>,
    user: 'off',
    userOn: false,
    fresh: { value: true, effective: true } as GatewaySwitch,
    word: 'option-on',
  },
  {
    load: {
      keepalive: { value: null, effective: false },
    } as Partial<GatewayRow>,
    user: 'on',
    userOn: true,
    fresh: { value: false, effective: false } as GatewaySwitch,
    word: 'option-off',
  },
])(
  '77 KA.9: the switch edited to $user that changed elsewhere shows the clash line $word and Use this value takes the fresh state',
  async (c) => {
    const { bff } = await loaded(
      clashed409(body(c.load), body({ keepalive: c.fresh, revision: 'g2' })),
    )
    // The Default box unticked (On enabled over the state in use), then On
    // takes the other state: the switch is edited either way.
    fireEvent.click(kaBox())
    fireEvent.click(kaOn())
    clickSave()
    const line = await within(kaField()).findByText(
      en('field-changed-elsewhere', en(c.word)),
    )
    expect(line.textContent).toBe(en('field-changed-elsewhere', en(c.word)))
    expect(
      (
        await gw.findByText(
          en('save-rebased-clash', en('settings-gateway-keepalive')),
        )
      ).getAttribute('role'),
    ).toBe('alert')
    expect(kaOn().checked, 'the user state kept').toBe(c.userOn)
    const use = within(kaField()).getByRole('button', {
      name: en('field-use-elsewhere-for', en('settings-gateway-keepalive')),
    })
    fireEvent.click(use)
    expect(kaBox().checked, 'the fresh line unticks the box').toBe(false)
    expect(kaOn().disabled, 'On is enabled').toBe(false)
    expect(kaOn().checked, 'On shows the fresh line').toBe(c.fresh.value)
    expect(
      within(kaField()).queryByText(/Changed elsewhere/),
      'the line goes',
    ).toBeNull()
    expect(puts(bff)).toHaveLength(1)
  },
)

test('77 KA.9: the unedited switch takes the fresh value silently and the three figures follow its disabled state', async () => {
  const { bff } = await loaded(
    clashed409(
      body(),
      body({
        keepalive: { value: false, effective: false },
        keepaliveIdle: { value: 45, effective: 45 },
        revision: 'g2',
      }),
    ),
  )
  setFig('keepalive-idle', '45')
  clickSave()
  await waitFor(() =>
    expect(kaBox().checked, 'the fresh switch lands').toBe(false),
  )
  expect(kaOn().disabled, 'On is enabled over the line').toBe(false)
  expect(kaOn().checked, 'On shows the fresh line, off').toBe(false)
  expect(figInput('keepalive-idle').value, 'the edited figure stands').toBe(
    '45',
  )
  expect(
    figInput('keepalive-idle').disabled,
    'the figures follow the fresh switch',
  ).toBe(true)
  expect(
    within(kaField()).queryByText(/Changed elsewhere/),
    'no clash line on the switch',
  ).toBeNull()
  expect(
    within(idleGroup()).queryByText(/Changed elsewhere/),
    'no clash line on the figure',
  ).toBeNull()
  expect(puts(bff)).toHaveLength(1)
})

test('77 KA.9: the switch edited over a fresh row with no line shows the unset clash line and Use this value ticks the Default box', async () => {
  const { bff } = await loaded(
    clashed409(
      body({ keepalive: { value: false, effective: false } }),
      body({ keepalive: { value: null, effective: true }, revision: 'g2' }),
    ),
  )
  // The loaded line is off; checking On edits the switch.
  fireEvent.click(kaOn())
  clickSave()
  await within(kaField()).findByText(en('field-changed-elsewhere-unset'))
  const use = within(kaField()).getByRole('button', {
    name: en('field-use-elsewhere-for', en('settings-gateway-keepalive')),
  })
  fireEvent.click(use)
  expect(kaBox().checked, 'the fresh row has no line: the box ticks').toBe(true)
  expect(kaOn().disabled, 'On is disabled').toBe(true)
  expect(kaOn().checked, 'On shows the state in use').toBe(true)
  expect(
    within(kaField()).queryByText(/Changed elsewhere/),
    'the line goes',
  ).toBeNull()
  expect(puts(bff)).toHaveLength(1)
})

test('77 KA.9 (KA2b review): the switch edited to the line the fresh row already holds shows no clash line and rebases silently', async () => {
  const { bff } = await loaded(
    clashed409(
      body({ keepalive: { value: true, effective: true } }),
      body({ keepalive: { value: false, effective: false }, revision: 'g2' }),
    ),
  )
  // The loaded line is on; the user turns it off: the switch is edited. The
  // fresh row holds the line off, the state the user set: it differs from the
  // old line but equals the user's, so nothing clashes (KA.9), the user's
  // state stands and the section is clean over the rebase.
  fireEvent.click(kaOn())
  clickSave()
  expect(
    await gw.findByText(en('save-rebased-clean')),
    'the silent rebase landed',
  ).toBeTruthy()
  expect(
    within(kaField()).queryByText(/Changed elsewhere/),
    'no clash line on the switch',
  ).toBeNull()
  expect(gw.queryByRole('alert'), 'no clash alert').toBeNull()
  expect(kaBox().checked, 'the box stays unticked').toBe(false)
  expect(kaOn().disabled, 'On is enabled').toBe(false)
  expect(kaOn().checked, 'On shows the state the user set').toBe(false)
  expect(save().getAttribute('aria-disabled'), 'nothing left to save').toBe(
    'true',
  )
  expect(puts(bff)).toHaveLength(1)
})

// ── 77 KA.11: saving, saved (the read-back part) ─────────────────────────

test('77 KA.11: a saved switch reads back as KA.4 loads it and the section is clean over the four', async () => {
  let reads = 0
  const { bff } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? body()
          : body({
              keepalive: { value: false, effective: false },
              revision: 'g2',
            }),
      )
    },
  })
  switchOff()
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
  expect(kaBox().checked, 'the saved line unticks the box').toBe(false)
  expect(kaOn().disabled, 'On is enabled').toBe(false)
  expect(kaOn().checked, 'On shows the saved line, off').toBe(false)
  expect(
    figBox('keepalive-idle').checked,
    'idle has no line: the box ticks',
  ).toBe(true)
  expect(figInput('keepalive-idle').value, 'shows the figure in use').toBe('30')
  expect(figInput('keepalive-interval').value).toBe('10')
  expect(figInput('keepalive-count').value).toBe('3')
  expect(save().getAttribute('aria-disabled'), 'clean over the read-back').toBe(
    'true',
  )
  expect(gw.queryByRole('alert'), 'no alert').toBeNull()
  expect(puts(bff)).toHaveLength(1)
})
