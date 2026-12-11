// fe/src/SaveSectionRevisionLO5.test.tsx
// Slice LO5: the Network page's two literal saves (the Web UI section, which
// asks first, and the Instances port range) send the setting row's `revision`
// as `expected` when the row has one, else its `value` as today. A converted
// Bind row carries `value: null`, so sending `value` made the manager answer
// Changed and the save never landed (fe/src/SaveSection.tsx, the two PUTs).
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
  navigate,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/network'
const PUT_WEB = '/api/settings/web.listen'
const PUT_RANGE = '/api/settings/node.engine-ports'

/** The defaults each row carries, as the bff answers them. */
const DEFAULTS: Record<string, string> = {
  'web.listen': '127.0.0.1:23601',
  'gateway.listen': '127.0.0.1:23600',
  'node.engine-ports': '23620-23699',
  'node.models-dir': '/var/lib/private-ai/models',
}

/** The fixture with each row's `default`, and the rows named in `over` changed. */
function withRows(
  over: Record<string, Record<string, unknown>> = {},
): Record<string, unknown> {
  const settings: Record<string, Record<string, unknown>> = {}
  for (const [id, row] of Object.entries(SETTINGS.settings))
    settings[id] = { ...row, default: DEFAULTS[id], ...over[id] }
  return { ...SETTINGS, settings }
}

beforeEach(() => {
  startAt('#/')
})

afterEach(() => {
  cleanup()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app signed in, then moved to the Network page as a visitor moves. */
async function loaded(options: BffOptions) {
  const bff = fakeBff(options)
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  return { bff, main }
}

/** The element of a field by its id; a missing one fails by name. */
function byId<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no element #${id}`)
  return el as T
}

/** The Web UI's Save opens the question; Move in the question sends the PUT. */
async function webMove(target: string) {
  const input = byId<HTMLInputElement>('settings-web-control')
  fireEvent.change(input, { target: { value: target } })
  byId('settings-web-save').focus()
  fireEvent.click(byId('settings-web-save'))
  await waitFor(() =>
    expect(document.getElementById('settings-web-confirm')).not.toBeNull(),
  )
  const move = within(byId('settings-web-confirm')).getByRole('button', {
    name: en('settings-web-move-confirm'),
  })
  move.focus()
  fireEvent.click(move)
}

/** The Instances range's Save, after the field holds `value`. */
function rangeSave(value: string) {
  const input = byId<HTMLInputElement>('settings-range-control')
  fireEvent.change(input, { target: { value } })
  byId('settings-range-save').focus()
  fireEvent.click(byId('settings-range-save'))
}

// ── LO5: the request's expected ─────────────────────────────────────────

test('LO5.1: a Web UI save of a row with revision r1 and value null sends expected r1', async () => {
  const { bff } = await loaded({
    settings: withRows({
      'web.listen': {
        value: null,
        effective: '127.0.0.1:23601',
        revision: 'r1',
      },
    }),
    settingsPut: () => reply(204),
  })
  // The row is ticked (value null, the default): untick it, then save.
  fireEvent.click(byId('settings-web-box'))
  await webMove('0.0.0.0:23611')
  await waitFor(() => expect(bff.to('PUT', PUT_WEB)).toHaveLength(1))
  expect(bff.to('PUT', PUT_WEB)[0]!.body).toEqual({
    value: '0.0.0.0:23611',
    expected: 'r1',
  })
})

test.each([
  ['the Web UI', 'web'],
  ['the Instances range', 'range'],
])(
  'LO5.2: a row with no revision sends its value as expected (%s)',
  async (_name, which) => {
    const web = which === 'web'
    const { bff } = await loaded({
      settings: withRows(
        web
          ? {
              'web.listen': {
                value: '0.0.0.0:23601',
                effective: '0.0.0.0:23601',
              },
            }
          : {
              'node.engine-ports': {
                value: '23620-23699',
                effective: '23620-23699',
              },
            },
      ),
      settingsPut: () => reply(204),
    })
    if (web) await webMove('0.0.0.0:23611')
    else rangeSave('23630-23640')
    const path = web ? PUT_WEB : PUT_RANGE
    await waitFor(() => expect(bff.to('PUT', path)).toHaveLength(1))
    expect(bff.to('PUT', path)[0]!.body).toEqual({
      value: web ? '0.0.0.0:23611' : '23630-23640',
      expected: web ? '0.0.0.0:23601' : '23620-23699',
    })
  },
)

test('LO5.3: the Instances range save of a row with revision r1 and value null sends expected r1', async () => {
  const { bff } = await loaded({
    settings: withRows({
      'node.engine-ports': {
        value: null,
        effective: '23620-23699',
        revision: 'r1',
      },
    }),
    settingsPut: () => reply(204),
  })
  // The box is ticked (value null): untick it, then type and save.
  fireEvent.click(byId('settings-range-box'))
  rangeSave('23630-23640')
  await waitFor(() => expect(bff.to('PUT', PUT_RANGE)).toHaveLength(1))
  expect(bff.to('PUT', PUT_RANGE)[0]!.body).toEqual({
    value: '23630-23640',
    expected: 'r1',
  })
})
