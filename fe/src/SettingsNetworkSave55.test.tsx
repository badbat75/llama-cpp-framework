// fe/src/SettingsNetworkSave55.test.tsx
// Brief 55 (fe/briefs/55-network-saves.md), slice NS4c: the Network page's
// Gateway address and Instances port range, each saved on its own with its own
// Save button, and the default each one shows. "55 NS4c.n" is the brief's
// criterion n. NS4c.11 (layout: jsdom draws no boxes) and NS4c.12 (the UX check
// states of fe/ux/check.js, the designer's) are not here.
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
  before,
  en,
  fakeBff,
  held,
  navigate,
  quiet,
  reply,
  settled,
  SETTINGS,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/network'
const GET = '/api/settings'
const PUT_GATEWAY = '/api/settings/gateway.listen'
const PUT_RANGE = '/api/settings/node.engine-ports'

/** The default each row carries, as the bff answers it (55 NS4c.1). */
const DEFAULTS: Record<string, string> = {
  'web.listen': '127.0.0.1:8590',
  'gateway.listen': '127.0.0.1:23600',
  'node.engine-ports': '23620-23699',
  'node.models-dir': '/var/lib/private-ai/models',
}

/** The fixture with each row's `default` as the bff answers it. `undefined`
 * in `over` leaves the key out, as an older bff answers. */
function withRows(
  over: Record<string, Record<string, unknown>> = {},
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  const settings: Record<string, Record<string, unknown>> = {}
  for (const [id, row] of Object.entries(SETTINGS.settings))
    settings[id] = { ...row, default: DEFAULTS[id], ...over[id] }
  return { ...SETTINGS, settings, ...extra }
}

/** The fields by the ids `DefaultBoxField` derives from the setting's id. */
const IDS = { gateway: 'settings-gateway', range: 'settings-range' } as const
const LABEL = {
  gateway: 'settings-address',
  range: 'settings-port-range',
} as const
const SAVE = {
  gateway: 'settings-gateway-save',
  range: 'settings-range-save',
} as const
type Which = keyof typeof IDS

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  dialogs.restore()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app signed in, then moved to `hash` as a visitor moves. */
async function open(options: BffOptions = {}, hash = HASH) {
  const bff = fakeBff({ settings: withRows(), ...options })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(hash)
  const rerender = () => view.rerender(<App />)
  return { bff, main: screen.getByRole('main'), rerender }
}

/** The page once its read landed: the first section heading is there. */
async function loaded(options: BffOptions = {}) {
  const r = await open(options)
  await within(r.main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  return r
}

type Section = { h2: HTMLElement; after: Element[] }

/** Each h2 of main with the siblings that follow it up to the next h2. */
function sections(main: HTMLElement): Section[] {
  return Array.from(main.querySelectorAll('h2')).map((h2) => {
    const after: Element[] = []
    for (
      let el = h2.nextElementSibling;
      el !== null && el.tagName !== 'H2';
      el = el.nextElementSibling
    )
      after.push(el)
    return { h2: h2 as HTMLElement, after }
  })
}

const sectionOf = (main: HTMLElement, title: string): Section => {
  const s = sections(main).find((x) => x.h2.textContent?.trim() === title)
  if (!s) throw new Error(`no section ${title}`)
  return s
}

const GATEWAY = () => en('settings-gateway-title')
const INSTANCES = () => en('settings-instances-title')

// 57 NS5d: the Web UI's field is named Address too, so the group is the one
// of the section that holds it.
const groupOf = (main: HTMLElement, w: Which): HTMLElement => {
  const title = w === 'gateway' ? GATEWAY() : INSTANCES()
  const field = sections(main)
    .find((s) => s.h2.textContent?.trim() === title)
    ?.after.find((e) => e.tagName === 'FIELDSET')
  if (!field) throw new Error(`no field in ${title}`)
  return field as HTMLElement
}

/** The element of a field by its id; a missing one fails by name. */
function byId<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no element #${id}`)
  return el as T
}

const box = (w: Which) => byId<HTMLInputElement>(`${IDS[w]}-box`)
const text = (w: Which) => byId<HTMLInputElement>(`${IDS[w]}-control`)
const saveOf = (main: HTMLElement, w: Which) =>
  within(groupOf(main, w)).getByRole('button', { name: en(SAVE[w]) })
const statusOf = (main: HTMLElement, w: Which) =>
  within(groupOf(main, w)).getByRole('status')

/** A change of the input, as a user types it. */
const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })

/** Makes a field dirty the way a user does: the Gateway by typing, the range
 * by unticking its default box and typing a range. */
function makeDirty(w: Which, value: string) {
  if (w === 'range') fireEvent.click(box('range'))
  type(text(w), value)
}

/** Clicks Save with the focus on it first, as a keyboard user would. */
function save(main: HTMLElement, w: Which) {
  const button = saveOf(main, w)
  button.focus()
  fireEvent.click(button)
}

const puts = (
  bff: { to: (m: string, p: string) => { body: unknown }[] },
  path: string,
) => bff.to('PUT', path)

// ── NS4c.1: the default in the read ─────────────────────────────────────

test.each([
  ['a string', { default: '23620-23699' }],
  ['null', { default: null }],
  ['absent', { default: undefined }],
])(
  '55 NS4c.1 (guard, green before the slice): a row whose default is %s loads the page with its three sections',
  async (_name, over) => {
    const { main } = await loaded({
      settings: withRows({ 'node.engine-ports': over }),
    })
    expect(
      sections(main).map((s) => s.h2.textContent?.trim()),
      'the three sections',
    ).toEqual([en('settings-web-title'), GATEWAY(), INSTANCES()])
  },
)

test('55 NS4c.1: a row whose default is not a string, null or absent fails the read as settings-failed', async () => {
  const { main } = await open({
    settings: withRows({ 'gateway.listen': { default: 5 } }),
  })
  expect(
    await within(main).findByText(en('settings-failed')),
    'the read fails',
  ).toBeTruthy()
  expect(main.querySelectorAll('h2').length, 'no sections').toBe(0)
})

// ── NS4c.2: the fields as loaded ────────────────────────────────────────

test('55 NS4c.2: the Gateway and Instances each hold one fieldset named by its legend: a checkbox named default, then a mono text input named by the legend; no list', async () => {
  const { main } = await loaded()
  for (const [title, w] of [
    [GATEWAY(), 'gateway'],
    [INSTANCES(), 'range'],
  ] as const) {
    expect(sectionOf(main, title).after[0]?.classList.contains('intro')).toBe(
      true,
    )
    expect(
      sectionOf(main, title).after.some((e) => e.tagName === 'DL'),
      `${w}: no list`,
    ).toBe(false)
    const group = groupOf(main, w)
    expect(group.tagName, `${w}: a fieldset`).toBe('FIELDSET')
    const checkbox = within(group).getByRole('checkbox', {
      name: en('field-default'),
    })
    const input = within(group).getByRole('textbox', { name: en(LABEL[w]) })
    expect(input.classList.contains('mono'), `${w}: mono`).toBe(true)
    expect(
      checkbox.compareDocumentPosition(input) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `${w}: the box before the input`,
    ).toBeTruthy()
  }
})

test('55 NS4c.2: a row with value null ticks the box and disables the input showing the default; a row with a value unticks it and shows the value as sent', async () => {
  const { main } = await loaded()
  expect(box('range').checked, 'range box ticked').toBe(true)
  expect(text('range').disabled, 'range input disabled').toBe(true)
  expect(text('range').value, 'range shows its default').toBe('23620-23699')
  expect(box('gateway').checked, 'gateway box unticked').toBe(false)
  expect(text('gateway').disabled, 'gateway input enabled').toBe(false)
  expect(text('gateway').value, 'the value as sent').toBe('10.1.2.3:23600')
  expect(main).toBeTruthy()
})

test('55 NS4c.2: the loopback note, Save and an empty status sit inside the fieldset after the input, in that order', async () => {
  const { main } = await loaded({
    settings: withRows({
      'gateway.listen': {
        value: '127.0.0.1:23600',
        effective: '127.0.0.1:23600',
      },
    }),
  })
  const group = groupOf(main, 'gateway')
  const note = within(group).getByText(en('instance-address-local'))
  const button = saveOf(main, 'gateway')
  expect(before(text('gateway'), note), 'the note after the input').toBe(true)
  expect(before(note, button), 'Save after the note').toBe(true)
  expect(statusOf(main, 'gateway').textContent, 'the status is empty').toBe('')
  expect(before(button, statusOf(main, 'gateway')), 'status after Save').toBe(
    true,
  )
})

test('55 NS4c.2 (amended by 62 GE.7): with the gateway not installed there is no gateway section, so no field and no sentence', async () => {
  const { main } = await loaded({
    settings: withRows(
      {},
      { gateway: { installed: false, enabled: false, state: 'inactive' } },
    ),
  })
  // 57 NS5d: the Web UI's field is named Address too: look in the Gateway only.
  const gatewayField = sections(main)
    .find((s) => s.h2.textContent?.trim() === GATEWAY())
    ?.after.find((e) => e.tagName === 'FIELDSET')
  expect(gatewayField, 'no field in the Gateway section').toBeUndefined()
  // 62 GE.7: the section is gone, the sentence with it.
  expect(
    sections(main).map((s) => s.h2.textContent?.trim()),
    'no gateway section',
  ).not.toContain(GATEWAY())
  expect(
    within(main).queryByText(en('settings-gateway-not-installed')),
  ).toBeNull()
})

// ── NS4c.3: clean and dirty ─────────────────────────────────────────────

test('55 NS4c.3: clean, Save is aria-disabled and a click sends nothing; an edit makes it enabled', async () => {
  const { bff, main } = await loaded()
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).toBe('true')
  expect(saveOf(main, 'gateway').hasAttribute('disabled'), 'not disabled').toBe(
    false,
  )
  save(main, 'gateway')
  await quiet(bff)
  expect(puts(bff, PUT_GATEWAY), 'nothing sent').toHaveLength(0)
  type(text('gateway'), '10.1.2.3:23601')
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).not.toBe('true')
})

test('55 NS4c.3: the trimmed text equal to the base is clean; typed back to the base it is clean again', async () => {
  const { main } = await loaded()
  type(text('gateway'), '  10.1.2.3:23600 ')
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled'), 'trimmed').toBe(
    'true',
  )
  type(text('gateway'), '10.1.2.3:23601')
  type(text('gateway'), '10.1.2.3:23600')
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).toBe('true')
})

test('55 NS4c.3: ticking the Gateway box makes it dirty and shows the default; unticking brings back the text it held', async () => {
  const { main } = await loaded()
  fireEvent.click(box('gateway'))
  expect(text('gateway').disabled, 'disabled while ticked').toBe(true)
  expect(text('gateway').value, 'the default').toBe('127.0.0.1:23600')
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).not.toBe('true')
  fireEvent.click(box('gateway'))
  expect(text('gateway').value, 'the text held before').toBe('10.1.2.3:23600')
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).toBe('true')
})

test('55 NS4c.3: the Instances box at its base is clean; unticking it makes the range dirty', async () => {
  const { main } = await loaded()
  expect(saveOf(main, 'range').getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(box('range'))
  expect(saveOf(main, 'range').getAttribute('aria-disabled')).not.toBe('true')
})

test('55 NS4c.3: while a section is dirty the page arms the browser leave prompt and asks the app dialog on leaving; clean again it does not', async () => {
  const { main } = await loaded()
  type(text('gateway'), '10.1.2.3:23605')
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'dirty: beforeunload prevented').toBe(true)
  navigate('#/about')
  const d = await screen.findByRole('dialog', { name: en('discard-title') })
  expect(dialogs.opened, 'opened with showModal()').toContain(d)
  fireEvent.click(within(d).getByRole('button', { name: en('discard-keep') }))
  type(text('gateway'), '10.1.2.3:23600')
  const clean = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(clean)
  expect(clean.defaultPrevented, 'clean again: not prevented').toBe(false)
  expect(main).toBeTruthy()
})

test('55 NS4c.3: the Instances section alone, dirty, arms the browser leave prompt', async () => {
  await loaded()
  makeDirty('range', '23630-23640')
  const e = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(e)
  expect(e.defaultPrevented).toBe(true)
})

// ── NS4c.4: the page's one check ────────────────────────────────────────

test.each(['', '   '])(
  '55 NS4c.4: unticked with the text %j, Save sends nothing and shows settings-error-empty under the field, aria-invalid and described, focus on the input',
  async (value) => {
    const { bff, main } = await loaded({ settingsPut: () => reply(204) })
    type(text('gateway'), value)
    save(main, 'gateway')
    const alert = await within(groupOf(main, 'gateway')).findByRole('alert')
    expect(alert.textContent?.trim()).toBe(en('settings-error-empty'))
    expect(alert.id, 'the field error id').toBe('settings-gateway-error')
    expect(text('gateway').getAttribute('aria-invalid')).toBe('true')
    expect(
      text('gateway').getAttribute('aria-describedby')?.split(' '),
    ).toContain(alert.id)
    await waitFor(() =>
      expect(document.activeElement, 'focus on the input').toBe(
        text('gateway'),
      ),
    )
    await quiet(bff)
    expect(puts(bff, PUT_GATEWAY), 'nothing sent').toHaveLength(0)
  },
)

test.each([
  ['typing', (w: Which) => type(text(w), '10.1.2.3:23605')],
  ['ticking the box', (w: Which) => fireEvent.click(box(w))],
])(
  '55 NS4c.4: the empty error goes when the user edits by %s',
  async (_how, edit) => {
    const { main } = await loaded()
    type(text('gateway'), '')
    save(main, 'gateway')
    await within(groupOf(main, 'gateway')).findByRole('alert')
    edit('gateway')
    expect(within(groupOf(main, 'gateway')).queryByRole('alert')).toBeNull()
    expect(text('gateway').getAttribute('aria-invalid')).not.toBe('true')
  },
)

// ── NS4c.5: the request ─────────────────────────────────────────────────

test('55 NS4c.5: a dirty Save sends one PUT of the trimmed text and the base as expected, as JSON', async () => {
  let headers: HeadersInit | undefined
  const { bff, main } = await loaded({
    settingsPut: (init) => {
      headers = init?.headers
      return reply(204)
    },
  })
  type(text('gateway'), '  10.1.2.3:23605 ')
  save(main, 'gateway')
  await waitFor(() => expect(puts(bff, PUT_GATEWAY)).toHaveLength(1))
  await quiet(bff)
  expect(puts(bff, PUT_GATEWAY), 'one PUT').toHaveLength(1)
  expect(puts(bff, PUT_GATEWAY)[0]!.body).toEqual({
    value: '10.1.2.3:23605',
    expected: '10.1.2.3:23600',
  })
  expect(new Headers(headers).get('Content-Type')).toBe('application/json')
})

test('55 NS4c.5: the Instances range is sent to node.engine-ports, with the expected empty when the file had no line', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  makeDirty('range', '23630-23640')
  save(main, 'range')
  await waitFor(() => expect(puts(bff, PUT_RANGE)).toHaveLength(1))
  expect(puts(bff, PUT_RANGE)[0]!.body).toEqual({
    value: '23630-23640',
    expected: '',
  })
})

test('55 NS4c.5: a ticked box sends the empty string as value', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  fireEvent.click(box('gateway'))
  save(main, 'gateway')
  await waitFor(() => expect(puts(bff, PUT_GATEWAY)).toHaveLength(1))
  expect(puts(bff, PUT_GATEWAY)[0]!.body).toEqual({
    value: '',
    expected: '10.1.2.3:23600',
  })
})

test('55 NS4c.5: while the write runs the status says Saving, Save is aria-disabled, the fields stay editable and keep what is typed, and a second click sends nothing', async () => {
  const pending = held()
  const { bff, main } = await loaded({ settingsPut: pending.answer })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  await within(groupOf(main, 'gateway')).findByText(en('save-saving'))
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).toBe('true')
  expect(text('gateway').disabled, 'still editable').toBe(false)
  type(text('gateway'), '10.1.2.3:23607')
  save(main, 'gateway')
  await quiet(bff)
  expect(puts(bff, PUT_GATEWAY), 'the second click sent nothing').toHaveLength(
    1,
  )
  expect(text('gateway').value, 'what is typed kept').toBe('10.1.2.3:23607')
  pending.resolve(reply(204))
})

// ── NS4c.6: saved ───────────────────────────────────────────────────────

/** The read after a save: the gateway's state and its row's value in use. */
const afterSave = (state: string, range = false) =>
  withRows(
    range
      ? {
          'node.engine-ports': {
            value: '23630-23640',
            effective: '23630-23640',
          },
        }
      : {
          'gateway.listen': {
            value: '10.1.2.3:23605',
            effective: '10.1.2.3:23605',
          },
        },
    { gateway: { installed: true, enabled: true, state } },
  )

test.each([
  ['active', 'settings-gateway-saved-restarting'],
  ['activating', 'settings-gateway-saved-restarting'],
  ['reloading', 'settings-gateway-saved-restarting'],
  ['inactive', 'settings-gateway-saved-stopped'],
  ['failed', 'settings-gateway-saved-stopped'],
])(
  '55 NS4c.6: a Gateway save read back with state %s says the restart or the stop with the address in use',
  async (state, key) => {
    let n = 0
    const { bff, main } = await loaded({
      settingsPut: () => reply(204),
      settings: () => {
        n += 1
        return reply(200, n === 1 ? withRows() : afterSave(state))
      },
    })
    type(text('gateway'), '10.1.2.3:23605')
    save(main, 'gateway')
    const status = await within(groupOf(main, 'gateway')).findByText(
      en(key, '10.1.2.3:23605'),
    )
    expect(status).toBeTruthy()
    await quiet(bff)
    expect(bff.to('GET', GET), 'one read after the write').toHaveLength(2)
    expect(text('gateway').value, 'the value kept').toBe('10.1.2.3:23605')
    expect(
      saveOf(main, 'gateway').getAttribute('aria-disabled'),
      'clean now',
    ).toBe('true')
  },
)

test('55 NS4c.6: an Instances save says new instances take the ports from the range read back', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return reply(200, n === 1 ? withRows() : afterSave('active', true))
    },
  })
  makeDirty('range', '23630-23640')
  save(main, 'range')
  await within(groupOf(main, 'range')).findByText(
    en('settings-range-saved', '23630-23640'),
  )
})

test('55 NS4c.6: when the read after the save fails, the status says Saved and the sections stay', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return n === 1
        ? reply(200, withRows())
        : reply(503, { key: 'client-unavailable', args: [] })
    },
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  await within(groupOf(main, 'gateway')).findByText(en('save-saved'))
  expect(sections(main).map((s) => s.h2.textContent?.trim())).toEqual([
    en('settings-web-title'),
    GATEWAY(),
    INSTANCES(),
  ])
})

test('55 NS4c.6: after a save the focus stays on Save', async () => {
  let n = 0
  const r = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return reply(200, n === 1 ? withRows() : afterSave('active'))
    },
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(r.main, 'gateway')
  const button = saveOf(r.main, 'gateway')
  await within(groupOf(r.main, 'gateway')).findByText(
    en('settings-gateway-saved-restarting', '10.1.2.3:23605'),
  )
  await settled(r.rerender, () =>
    expect(document.activeElement, 'the focus on Save').toBe(button),
  )
})

test('55 NS4c.6: a save of the Gateway leaves what is typed in the Instances field as it is', async () => {
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      n += 1
      return reply(200, n === 1 ? withRows() : afterSave('active'))
    },
  })
  makeDirty('range', '23630-23640')
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  await within(groupOf(main, 'gateway')).findByText(
    en('settings-gateway-saved-restarting', '10.1.2.3:23605'),
  )
  expect(text('range').value, 'the range keeps its typed text').toBe(
    '23630-23640',
  )
  expect(box('range').checked, 'and its box').toBe(false)
})

// ── NS4c.7: a refusal under its field ───────────────────────────────────

const REFUSALS: Array<[Which, string, string[], string]> = [
  [
    'gateway',
    'node-listen-invalid',
    ['10.1.2.3:23605'],
    en('api-node-listen-invalid', '10.1.2.3:23605'),
  ],
  [
    'gateway',
    'node-port-in-engine-range',
    ['23650', '23620-23699'],
    en('api-node-port-in-engine-range', '23650', '23620-23699'),
  ],
  [
    'gateway',
    'node-listen-unavailable',
    ['10.1.2.3:23605'],
    en('api-node-listen-unavailable', '10.1.2.3:23605'),
  ],
  // 57 NS5d: settings-port-held-bff is retired; the bff text is shared.
  ['gateway', 'bff-port-in-use', [], en('api-bff-port-in-use')],
  [
    'gateway',
    'address-in-use',
    ['Edge'],
    en('settings-port-held-instance', 'Edge'),
  ],
  ['gateway', 'gateway-not-installed', [], en('api-gateway-not-installed')],
  [
    'gateway',
    'engine-ports-invalid',
    ['23700-23620'],
    en('api-engine-ports-invalid', '23700-23620'),
  ],
  [
    'gateway',
    'engine-ports-hold-component',
    ['23590-23610', 'private-ai-bff', '23601'],
    en(
      'api-engine-ports-hold-component',
      '23590-23610',
      en('settings-holder-bff'),
      '23601',
    ),
  ],
  [
    'gateway',
    'engine-ports-hold-component',
    ['23590-23610', 'private-ai-gateway', '23601'],
    en(
      'api-engine-ports-hold-component',
      '23590-23610',
      en('settings-holder-gateway'),
      '23601',
    ),
  ],
  ['gateway', 'something-new', ['x'], en('api-other', 'something-new')],
  [
    'range',
    'engine-ports-invalid',
    ['23700-23620'],
    en('settings-range-invalid', '23700-23620'),
  ],
  [
    'range',
    'engine-ports-hold-component',
    ['23590-23610', 'private-ai-bff', '23601'],
    en(
      'api-engine-ports-hold-component',
      '23590-23610',
      en('settings-holder-bff'),
      '23601',
    ),
  ],
]

test.each(REFUSALS)(
  '55 NS4c.7: %s section, a 422 %s with args %j, is shown under that field whatever field the reply names',
  async (w, key, args, expected) => {
    const { main } = await loaded({
      settingsPut: () => reply(422, { key, args, field: 'something' }),
    })
    makeDirty(w, w === 'gateway' ? '10.1.2.3:23605' : '23630-23640')
    save(main, w)
    const alert = await within(groupOf(main, w)).findByRole('alert')
    expect(alert.id, 'the field error id').toBe(`${IDS[w]}-error`)
    expect(alert.textContent?.trim()).toBe(expected)
    expect(text(w).getAttribute('aria-invalid')).toBe('true')
    expect(text(w).getAttribute('aria-describedby')?.split(' ')).toContain(
      alert.id,
    )
    await waitFor(() =>
      expect(document.activeElement, 'focus moved').toBe(text(w)),
    )
    expect(statusOf(main, w).textContent, 'the status emptied').toBe('')
  },
)

test('55 NS4c.7: a refusal while the default box is ticked focuses the box, with aria-invalid and the error id on the box', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(422, { key: 'node-listen-invalid', args: ['x'], field: 'x' }),
  })
  fireEvent.click(box('gateway'))
  save(main, 'gateway')
  const alert = await within(groupOf(main, 'gateway')).findByRole('alert')
  expect(text('gateway').disabled, 'the input is disabled while ticked').toBe(
    true,
  )
  // Brief 55 NS4c.7: the box when ticked, the input only when unticked.
  expect(box('gateway').getAttribute('aria-invalid')).toBe('true')
  expect(box('gateway').getAttribute('aria-describedby')?.split(' ')).toContain(
    alert.id,
  )
  expect(text('gateway').hasAttribute('aria-invalid'), 'not on the input').toBe(
    false,
  )
  await waitFor(() =>
    expect(document.activeElement, 'focus on the box').toBe(box('gateway')),
  )
})

test.each([
  ['typing', (w: Which) => type(text(w), '10.1.2.3:23606')],
  ['ticking the box', (w: Which) => fireEvent.click(box(w))],
])(
  '55 NS4c.7: a refusal goes when the user edits by %s',
  async (_how, edit) => {
    const { main } = await loaded({
      settingsPut: () =>
        reply(422, {
          key: 'node-listen-invalid',
          args: ['10.1.2.3:23605'],
          field: 'x',
        }),
    })
    type(text('gateway'), '10.1.2.3:23605')
    save(main, 'gateway')
    await within(groupOf(main, 'gateway')).findByRole('alert')
    edit('gateway')
    expect(within(groupOf(main, 'gateway')).queryByRole('alert')).toBeNull()
  },
)

// ── 64 LO.7: the loopback note while the section is dirty ───────────────

const LOOPBACK = {
  'gateway.listen': { value: '127.0.0.1:23600', effective: '127.0.0.1:23600' },
}

test('64 LO.7: a refusal leaves the section dirty, so the loopback note stays away while the field error shows', async () => {
  const { main } = await loaded({
    settings: withRows(LOOPBACK),
    settingsPut: () =>
      reply(422, {
        key: 'node-listen-invalid',
        args: ['10.1.2.3:23605'],
        field: 'x',
      }),
  })
  makeDirty('gateway', '10.1.2.3:23605')
  save(main, 'gateway')
  await within(groupOf(main, 'gateway')).findByRole('alert')
  expect(
    within(groupOf(main, 'gateway')).queryByText(en('instance-address-local')),
    'no note',
  ).toBeNull()
})

test('64 LO.7: a save that answers 204 makes the section clean; the note then follows the value the re-read gives', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? withRows(LOOPBACK)
          : withRows({
              'gateway.listen': {
                value: '127.0.0.1:23650',
                effective: '127.0.0.1:23650',
              },
            }),
      )
    },
  })
  makeDirty('gateway', '127.0.0.1:23650')
  expect(
    within(groupOf(main, 'gateway')).queryByText(en('instance-address-local')),
    'dirty: no note',
  ).toBeNull()
  save(main, 'gateway')
  await waitFor(() => expect(puts(bff, PUT_GATEWAY)).toHaveLength(1))
  await waitFor(() =>
    expect(
      within(groupOf(main, 'gateway')).getByText(en('instance-address-local')),
    ).toBeTruthy(),
  )
})

test('64 LO.7: with the saved line unset and the box ticked the note shows; unticking makes it dirty and the note goes; ticking again brings it back', async () => {
  const { main } = await loaded({
    settings: withRows({
      'gateway.listen': { value: null, effective: '127.0.0.1:23600' },
    }),
  })
  const note = () =>
    within(groupOf(main, 'gateway')).queryByText(en('instance-address-local'))
  expect(note(), 'clean: the note shows').not.toBeNull()
  fireEvent.click(box('gateway'))
  expect(note(), 'unticked: dirty, no note').toBeNull()
  fireEvent.click(box('gateway'))
  expect(note(), 'ticked again: clean, the note shows').not.toBeNull()
})

test('64 LO.7: the refusal Notice of the read stays while the section is dirty: it is about the file, not the value', async () => {
  const { main } = await loaded({
    settings: withRows({
      'gateway.listen': {
        value: '127.0.0.1:80',
        effective: '127.0.0.1:80',
        reason: { key: 'node-listen-invalid', args: ['127.0.0.1:80'] },
      },
    }),
  })
  makeDirty('gateway', '10.1.2.3:23605')
  expect(
    groupOf(main, 'gateway').querySelector('.notice')?.textContent?.trim(),
    'the Notice',
  ).toBe(en('api-node-listen-invalid', '127.0.0.1:80'))
})

// ── NS4c.8: other failures, in the section's alert ──────────────────────

const ALERTS: Array<[Which, number, string, string, boolean]> = [
  ['gateway', 503, 'client-unavailable', en('api-client-unavailable'), false],
  ['range', 503, 'client-unavailable', en('api-client-unavailable'), false],
  ['gateway', 504, 'client-timeout', en('write-timeout'), true],
  ['range', 504, 'client-timeout', en('write-timeout'), true],
  [
    'gateway',
    502,
    'client-service-failed',
    en('settings-gateway-restart-failed'),
    true,
  ],
  ['range', 502, 'client-service-failed', en('request-failed'), false],
  ['gateway', 500, 'client-other', en('request-failed'), false],
  ['range', 500, 'client-other', en('request-failed'), false],
]

test.each(ALERTS)(
  '55 NS4c.8: %s section, a write answered %i %s, shows its text in the section alert',
  async (w, status, key, expected, reread) => {
    const { bff, main } = await loaded({
      settingsPut: () => reply(status, { key, args: [] }),
    })
    makeDirty(w, w === 'gateway' ? '10.1.2.3:23605' : '23630-23640')
    save(main, w)
    const alert = await within(groupOf(main, w)).findByText(expected)
    expect(alert.getAttribute('role'), 'the alert').toBe('alert')
    expect(alert.id, 'not a field error').not.toBe(`${IDS[w]}-error`)
    expect(text(w).getAttribute('aria-invalid')).not.toBe('true')
    expect(statusOf(main, w).textContent, 'the status emptied').toBe('')
    await quiet(bff)
    expect(bff.to('GET', GET), 'the read again').toHaveLength(reread ? 2 : 1)
    expect(text(w).value, 'the typed value kept').toBe(
      w === 'gateway' ? '10.1.2.3:23605' : '23630-23640',
    )
  },
)

test('55 NS4c.8: a write unanswered for 120 s shows request-failed', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const pending = held()
  const { main } = await loaded({ settingsPut: pending.answer })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  await vi.advanceTimersByTimeAsync(120_000)
  expect(
    await within(groupOf(main, 'gateway')).findByText(en('request-failed')),
  ).toBeTruthy()
})

test('55 NS4c.8: a network failure shows request-failed in the section alert', async () => {
  const { main } = await loaded({
    settingsPut: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  expect(
    await within(groupOf(main, 'gateway')).findByText(en('request-failed')),
  ).toBeTruthy()
})

test('55 NS4c.8: a 401 shows session-ended-retry and a Sign in after it, the typed value kept', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  const group = groupOf(main, 'gateway')
  const alert = await within(group).findByText(en('session-ended-retry'))
  const signIn = within(group).getByRole('button', {
    name: en('session-sign-in'),
  })
  expect(before(alert, signIn), 'Sign in after the alert').toBe(true)
  expect(text('gateway').value).toBe('10.1.2.3:23605')
})

test('55 NS4c.8: Sign in opens the sign-in dialog in place; Cancel closes it, focus back on Sign in, nothing sent', async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  const signIn = await within(groupOf(main, 'gateway')).findByRole('button', {
    name: en('session-sign-in'),
  })
  fireEvent.click(signIn)
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  expect(dialogs.opened).toContain(d)
  fireEvent.click(within(d).getByRole('button', { name: en('signin-cancel') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(document.activeElement, 'focus back on Sign in').toBe(signIn)
  expect(bff.to('POST', '/api/session')).toHaveLength(0)
  expect(puts(bff, PUT_GATEWAY), 'nothing resent').toHaveLength(1)
})

test('55 NS4c.8: signed in again as the same user, the alert and Sign in go, the typed value is kept and the focus returns to Save', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  const signIn = await within(groupOf(main, 'gateway')).findByRole('button', {
    name: en('session-sign-in'),
  })
  fireEvent.click(signIn)
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  fireEvent.change(
    within(d).getByRole('textbox', { name: en('signin-username') }),
    {
      target: { value: 'alice' },
    },
  )
  fireEvent.change(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    {
      target: { value: 'hunter2' },
    },
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  await waitFor(() =>
    expect(
      within(groupOf(main, 'gateway')).queryByRole('alert'),
      'alert gone',
    ).toBeNull(),
  )
  expect(
    within(groupOf(main, 'gateway')).queryByRole('button', {
      name: en('session-sign-in'),
    }),
  ).toBeNull()
  expect(text('gateway').value).toBe('10.1.2.3:23605')
  await waitFor(() =>
    expect(document.activeElement, 'focus on Save').toBe(
      saveOf(main, 'gateway'),
    ),
  )
})

test('55 NS4c.8: signed in as another user, the page reads again', async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
    signIn: () => reply(200, { user: 'bob' }),
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  fireEvent.click(
    await within(groupOf(main, 'gateway')).findByRole('button', {
      name: en('session-sign-in'),
    }),
  )
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  fireEvent.change(
    within(d).getByRole('textbox', { name: en('signin-username') }),
    {
      target: { value: 'bob' },
    },
  )
  fireEvent.change(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    {
      target: { value: 'hunter2' },
    },
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(2))
})

test('55 NS4c.8: a 403 ends the session: the sign-in page answers in place of the Network page', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  expect(
    within(main).queryByRole('group', { name: en(LABEL.gateway) }),
  ).toBeNull()
})

test('55 NS4c.8: an edit that makes the section clean removes the alert that has no button, without moving the focus', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  await within(groupOf(main, 'gateway')).findByText(
    en('api-client-unavailable'),
  )
  text('gateway').focus()
  type(text('gateway'), '10.1.2.3:23600')
  expect(
    within(groupOf(main, 'gateway')).queryByRole('alert'),
    'gone',
  ).toBeNull()
  expect(document.activeElement, 'focus not moved').toBe(text('gateway'))
})

// ── NS4c.9: changed elsewhere (409) ─────────────────────────────────────

/** A save answered 409, then the read: `second` answers it. */
async function clashed(second: BffOptions['settings']) {
  let n = 0
  const r = await loaded({
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
    settings: (init) => {
      n += 1
      if (n === 1) return reply(200, withRows())
      return typeof second === 'function' ? second(init) : reply(200, second)
    },
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(r.main, 'gateway')
  return r
}

test('55 NS4c.9: a 409 reads again, the user value stays in the box and the input; the status said save-rebasing while it read', async () => {
  const second = held()
  const { bff, main } = await clashed(second.answer)
  await within(groupOf(main, 'gateway')).findByText(en('save-rebasing'))
  expect(bff.to('GET', GET), 'one read').toHaveLength(2)
  expect(text('gateway').value).toBe('10.1.2.3:23605')
  second.resolve(reply(200, withRows()))
  await waitFor(() =>
    expect(text('gateway').value, 'kept after the read').toBe('10.1.2.3:23605'),
  )
})

test('55 NS4c.9: a fresh value that differs gives the clash line with it in mono, a Use this value button, the box and input described by it, and the alert settings-rebased (no error)', async () => {
  const { main } = await clashed(
    withRows({
      'gateway.listen': { value: '0.0.0.0:23650', effective: '0.0.0.0:23650' },
    }),
  )
  const group = groupOf(main, 'gateway')
  const line = await waitFor(() => {
    const el = document.getElementById('settings-gateway-elsewhere')
    expect(el, 'the clash line').not.toBeNull()
    return el as HTMLElement
  })
  expect(
    line.querySelector('.mono')?.textContent,
    'the fresh value in mono',
  ).toBe('0.0.0.0:23650')
  within(group).getByRole('button', {
    name: en('field-use-elsewhere-for', en(LABEL.gateway)),
  })
  expect(
    text('gateway').getAttribute('aria-describedby')?.split(' '),
  ).toContain(line.id)
  expect(box('gateway').getAttribute('aria-describedby')?.split(' ')).toContain(
    line.id,
  )
  const alert = await within(group).findByRole('alert')
  expect(alert.textContent?.trim()).toBe(en('settings-rebased'))
  expect(alert.getAttribute('aria-invalid')).toBeNull()
})

test('55 NS4c.9: the user value equal to the fresh one makes the section clean, with settings-rebased-clean', async () => {
  const { main } = await clashed(
    withRows({
      'gateway.listen': {
        value: '10.1.2.3:23605',
        effective: '10.1.2.3:23605',
      },
    }),
  )
  await within(groupOf(main, 'gateway')).findByText(
    en('settings-rebased-clean'),
  )
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).toBe('true')
  expect(document.getElementById('settings-gateway-elsewhere')).toBeNull()
})

test('55 NS4c.9: a fresh null gives the clash line its unset words', async () => {
  const { main } = await clashed(
    withRows({
      'gateway.listen': { value: null, effective: '127.0.0.1:23600' },
    }),
  )
  await waitFor(() =>
    expect(
      document
        .getElementById('settings-gateway-elsewhere')
        ?.textContent?.trim(),
    ).toBe(en('field-changed-elsewhere-unset')),
  )
  expect(main).toBeTruthy()
})

test('55 NS4c.9: when reading again fails the alert says settings-rebase-failed and the base is unchanged, so Save stays enabled', async () => {
  const { main } = await clashed(() =>
    reply(503, { key: 'client-unavailable', args: [] }),
  )
  const group = groupOf(main, 'gateway')
  expect((await within(group).findByRole('alert')).textContent?.trim()).toBe(
    en('settings-rebase-failed'),
  )
  expect(saveOf(main, 'gateway').getAttribute('aria-disabled')).not.toBe('true')
})

test('55 NS4c.9: Use this value takes the fresh value into the box and input, removes the line and the alert, and focuses the box', async () => {
  const { main } = await clashed(
    withRows({
      'gateway.listen': { value: '0.0.0.0:23650', effective: '0.0.0.0:23650' },
    }),
  )
  const use = await within(groupOf(main, 'gateway')).findByRole('button', {
    name: en('field-use-elsewhere-for', en(LABEL.gateway)),
  })
  fireEvent.click(use)
  expect(text('gateway').value).toBe('0.0.0.0:23650')
  expect(document.getElementById('settings-gateway-elsewhere')).toBeNull()
  expect(within(groupOf(main, 'gateway')).queryByRole('alert')).toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(box('gateway')))
})

test('55 NS4c.9 (amended by 64 LO.7): the loopback note follows the fresh row: once the user takes the fresh value, a fresh loopback address shows it in the field', async () => {
  const { main } = await clashed(
    withRows({
      'gateway.listen': {
        value: '0.0.0.0:23650',
        effective: '127.0.0.1:23650',
      },
    }),
  )
  // The fresh read has landed when the clash line offers its button.
  const use = await within(groupOf(main, 'gateway')).findByRole('button', {
    name: en('field-use-elsewhere-for', en(LABEL.gateway)),
  })
  // 64 LO.7: the field still holds the user's own value, so the section is
  // dirty and the note waits; Use this value makes it clean again.
  expect(
    within(groupOf(main, 'gateway')).queryByText(en('instance-address-local')),
    'dirty: no note',
  ).toBeNull()
  fireEvent.click(use)
  await waitFor(() =>
    expect(
      within(groupOf(main, 'gateway')).getByText(en('instance-address-local')),
    ).toBeTruthy(),
  )
})

test('55 NS4c.9: an edit that makes a clashed section clean removes the clash line', async () => {
  const r = await clashed(
    withRows({
      'gateway.listen': { value: '0.0.0.0:23650', effective: '0.0.0.0:23650' },
    }),
  )
  await waitFor(() =>
    expect(
      document.getElementById('settings-gateway-elsewhere'),
    ).not.toBeNull(),
  )
  type(text('gateway'), '0.0.0.0:23650')
  expect(
    document.getElementById('settings-gateway-elsewhere'),
    'the line goes',
  ).toBeNull()
  expect(r.main).toBeTruthy()
})

test('55 NS4c.9: an edit that makes a clashed section clean and then dirty again does not bring the clash line back', async () => {
  const r = await clashed(
    withRows({
      'gateway.listen': { value: '0.0.0.0:23650', effective: '0.0.0.0:23650' },
    }),
  )
  await waitFor(() =>
    expect(
      document.getElementById('settings-gateway-elsewhere'),
    ).not.toBeNull(),
  )
  type(text('gateway'), '0.0.0.0:23650')
  expect(
    document.getElementById('settings-gateway-elsewhere'),
    'clean: the line goes',
  ).toBeNull()
  type(text('gateway'), '0.0.0.0:23651')
  expect(
    saveOf(r.main, 'gateway').getAttribute('aria-disabled'),
    'dirty again',
  ).not.toBe('true')
  expect(
    document.getElementById('settings-gateway-elsewhere'),
    'the old line stays gone',
  ).toBeNull()
})

test('55 NS4c.7: a 502 client-service-failed on the Gateway makes the sent value the base while the read runs', async () => {
  const pending = held()
  let n = 0
  const { main } = await loaded({
    settingsPut: () => reply(502, { key: 'client-service-failed', args: [] }),
    settings: (init) => {
      n += 1
      return n === 1 ? reply(200, withRows()) : pending.answer(init)
    },
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  await within(groupOf(main, 'gateway')).findByText(
    en('settings-gateway-restart-failed'),
  )
  expect(
    saveOf(main, 'gateway').getAttribute('aria-disabled'),
    'the sent value is the base: clean',
  ).toBe('true')
  expect(text('gateway').value, 'the value kept').toBe('10.1.2.3:23605')
  pending.resolve(reply(200, withRows()))
})

test('55 NS4c.8: a 401, then signing in as another user whose re-read fails, leaves the unsaved-changes guard disarmed', async () => {
  let n = 0
  const { bff, main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
    signIn: () => reply(200, { user: 'bob' }),
    settings: () => {
      n += 1
      return n === 1
        ? reply(200, withRows())
        : reply(503, { key: 'client-unavailable', args: [] })
    },
  })
  type(text('gateway'), '10.1.2.3:23605')
  save(main, 'gateway')
  fireEvent.click(
    await within(groupOf(main, 'gateway')).findByRole('button', {
      name: en('session-sign-in'),
    }),
  )
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  fireEvent.change(
    within(d).getByRole('textbox', { name: en('signin-username') }),
    {
      target: { value: 'bob' },
    },
  )
  fireEvent.change(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    {
      target: { value: 'hunter2' },
    },
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(2))
  await quiet(bff)
  const leave = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(leave)
  expect(leave.defaultPrevented, 'no prompt after the failed re-read').toBe(
    false,
  )
})

// ── NS4c.10: keyboard and screen reader ─────────────────────────────────

test('55 NS4c.10: the tab order of a section is the box, the input when enabled, then Save; nothing else takes focus', async () => {
  const { main } = await loaded()
  const focusable = (w: Which) =>
    Array.from(
      groupOf(main, w).querySelectorAll<HTMLElement>('input, button, a[href]'),
    ).filter((el) => !(el as HTMLInputElement).disabled)
  // Matched by element, so Save may carry its id (brief 55 section 5).
  const gateway = focusable('gateway')
  expect(gateway, 'the Gateway: box, input, Save').toHaveLength(3)
  expect(gateway[0], 'the box first').toBe(box('gateway'))
  expect(gateway[1], 'the input second').toBe(text('gateway'))
  expect(gateway[2], 'Save last').toBe(saveOf(main, 'gateway'))
  // The range's input is disabled while its box is ticked.
  const range = focusable('range')
  expect(range, 'the range: box, Save').toHaveLength(2)
  expect(range[0], 'the range box first').toBe(box('range'))
  expect(range[1], 'Save last').toBe(saveOf(main, 'range'))
})

test('55 NS4c.10: Enter in the input does not save: the button does', async () => {
  const { bff, main } = await loaded({ settingsPut: () => reply(204) })
  type(text('gateway'), '10.1.2.3:23605')
  fireEvent.keyDown(text('gateway'), { key: 'Enter', code: 'Enter' })
  await quiet(bff)
  expect(puts(bff, PUT_GATEWAY), 'nothing sent').toHaveLength(0)
  expect(main).toBeTruthy()
})
