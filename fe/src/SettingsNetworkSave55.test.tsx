// fe/src/SettingsNetworkSave55.test.tsx
// Brief 55 (fe/briefs/55-network-saves.md), slice NS4c: the Network page's
// Instances port range, saved on its own with its own Save button, and the
// default it shows. 68 GQ5a moved the Gateway address to Settings > Gateway:
// its cases left this file for SettingsGatewayLimits68.test.tsx and the amended
// BindChoice66a.test.tsx. "55 NS4c.n" is the brief's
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
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/network'
const GET = '/api/settings'
const PUT_RANGE = '/api/settings/node.engine-ports'

/** The default each row carries, as the bff answers it (55 NS4c.1). */
const DEFAULTS: Record<string, string> = {
  'web.listen': '127.0.0.1:8590',
  'gateway.listen': '127.0.0.1:23600',
  'node.engine-ports': '23620-23699',
  'node.models-dir': '/var/lib/private-ai/models',
}

/** The Gateway's row once its address is a Bind choice (brief 66 P1): localhost
 * at port 23600, the revision the save sends back as `expected`. */
const GATEWAY_ROW = {
  bind: 'localhost',
  port: 23600,
  value: null,
  effective: null,
  revision: 'r1',
}

/** The fixture with each row's `default` as the bff answers it. `undefined`
 * in `over` leaves the key out, as an older bff answers. */
function withRows(
  over: Record<string, Record<string, unknown>> = {},
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  const settings: Record<string, Record<string, unknown>> = {}
  for (const [id, row] of Object.entries(SETTINGS.settings))
    settings[id] = {
      ...row,
      default: DEFAULTS[id],
      ...(id === 'gateway.listen' ? GATEWAY_ROW : {}),
      ...over[id],
    }
  return { ...SETTINGS, settings, ...extra }
}

/** The fields by the ids `DefaultBoxField` derives from the setting's id. */
const IDS = { range: 'settings-range' } as const
const LABEL = { range: 'settings-port-range' } as const
const SAVE = { range: 'settings-range-save' } as const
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

const INSTANCES = () => en('settings-instances-title')

// 57 NS5d: the Web UI's field is named Address too, so the group is the one
// of the section that holds it.
const groupOf = (main: HTMLElement, w: Which): HTMLElement => {
  void w
  const title = INSTANCES()
  const fields =
    sections(main)
      .find((s) => s.h2.textContent?.trim() === title)
      ?.after.filter((e) => e.tagName === 'FIELDSET') ?? []
  // 68 GQ.11: the gateway's section left this page; the range is the only one.
  const field = fields[0]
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

/** Makes a field dirty the way a user does: the range by unticking its
 * default box and typing a range. */
function makeDirty(w: Which, value: string) {
  fireEvent.click(box('range'))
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
    ).toEqual([en('settings-web-title'), INSTANCES()])
  },
)

test('55 NS4c.1: a row whose default is not a string, null or absent fails the read as settings-failed', async () => {
  const { main } = await open({
    settings: withRows({ 'node.engine-ports': { default: 5 } }),
  })
  expect(
    await within(main).findByText(en('settings-failed')),
    'the read fails',
  ).toBeTruthy()
  expect(main.querySelectorAll('h2').length, 'no sections').toBe(0)
})

// ── NS4c.2: the fields as loaded ────────────────────────────────────────

test('55 NS4c.2: the Instances holds one fieldset named by its legend: a checkbox named default, then a mono text input named by the legend; no list', async () => {
  const { main } = await loaded()
  expect(
    sectionOf(main, INSTANCES()).after[0]?.classList.contains('intro'),
  ).toBe(true)
  expect(
    sectionOf(main, INSTANCES()).after.some((e) => e.tagName === 'DL'),
    'no list',
  ).toBe(false)
  const group = groupOf(main, 'range')
  expect(group.tagName, 'a fieldset').toBe('FIELDSET')
  const checkbox = within(group).getByRole('checkbox', {
    name: en('field-default'),
  })
  const input = within(group).getByRole('textbox', { name: en(LABEL.range) })
  expect(input.classList.contains('mono'), 'mono').toBe(true)
  expect(
    checkbox.compareDocumentPosition(input) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the box before the input',
  ).toBeTruthy()
})

test('55 NS4c.2: a range row with value null ticks the box and disables the input showing the default', async () => {
  const { main } = await loaded()
  expect(box('range').checked, 'range box ticked').toBe(true)
  expect(text('range').disabled, 'range input disabled').toBe(true)
  expect(text('range').value, 'range shows its default').toBe('23620-23699')
  expect(main).toBeTruthy()
})

// ── NS4c.3: clean and dirty ─────────────────────────────────────────────

test('55 NS4c.3: the Instances box at its base is clean; unticking it makes the range dirty', async () => {
  const { main } = await loaded()
  expect(saveOf(main, 'range').getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(box('range'))
  expect(saveOf(main, 'range').getAttribute('aria-disabled')).not.toBe('true')
})

test('55 NS4c.3: while a section is dirty the page arms the browser leave prompt and asks the app dialog on leaving; clean again it does not', async () => {
  const { main } = await loaded()
  makeDirty('range', '23630-23640')
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'dirty: beforeunload prevented').toBe(true)
  navigate('#/about')
  const d = await screen.findByRole('dialog', { name: en('discard-title') })
  expect(dialogs.opened, 'opened with showModal()').toContain(d)
  fireEvent.click(within(d).getByRole('button', { name: en('discard-keep') }))
  makeDirty('range', '23620-23699')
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

// ── NS4c.5: the request ─────────────────────────────────────────────────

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
            bind: 'localhost',
            port: 23605,
            revision: 'r2',
          },
        },
    { gateway: { installed: true, enabled: true, state } },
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

// ── NS4c.7: a refusal under its field ───────────────────────────────────

const REFUSALS: Array<[Which, string, string[], string]> = [
  // 57 NS5d: settings-port-held-bff is retired; the bff text is shared.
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
    makeDirty(w, '23630-23640')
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

// ── NS4c.8: other failures, in the section's alert ──────────────────────

const ALERTS: Array<[Which, number, string, string, boolean]> = [
  ['range', 503, 'client-unavailable', en('api-client-unavailable'), false],
  ['range', 504, 'client-timeout', en('write-timeout'), true],
  ['range', 502, 'client-service-failed', en('request-failed'), false],
  ['range', 500, 'client-other', en('request-failed'), false],
]

test.each(ALERTS)(
  '55 NS4c.8: %s section, a write answered %i %s, shows its text in the section alert',
  async (w, status, key, expected, reread) => {
    const { bff, main } = await loaded({
      settingsPut: () => reply(status, { key, args: [] }),
    })
    makeDirty(w, '23630-23640')
    save(main, w)
    const alert = await within(groupOf(main, w)).findByText(expected)
    expect(alert.getAttribute('role'), 'the alert').toBe('alert')
    expect(alert.id, 'not a field error').not.toBe(`${IDS[w]}-error`)
    expect(text(w).getAttribute('aria-invalid')).not.toBe('true')
    expect(statusOf(main, w).textContent, 'the status emptied').toBe('')
    await quiet(bff)
    expect(bff.to('GET', GET), 'the read again').toHaveLength(reread ? 2 : 1)
    expect(text(w).value, 'the typed value kept').toBe('23630-23640')
  },
)

// ── NS4c.9: changed elsewhere (409) ─────────────────────────────────────

// ── NS4c.10: keyboard and screen reader ─────────────────────────────────

test('55 NS4c.10 (amended by 68 GQ.11): the Instances section has two tab stops, its box then Save', async () => {
  const { main } = await loaded()
  const focusable = Array.from(
    groupOf(main, 'range').querySelectorAll<HTMLElement>('input, button'),
  ).filter((e) => !(e as HTMLInputElement).disabled)
  const range = [...focusable, saveOf(main, 'range')]
  expect(range[0], 'the range box first').toBe(box('range'))
  expect(range[range.length - 1], 'Save last').toBe(saveOf(main, 'range'))
})
