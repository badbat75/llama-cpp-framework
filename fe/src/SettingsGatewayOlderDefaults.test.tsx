// The older figures of Settings > Gateway (briefs 68, 75, 77) name and show
// their default, as the switching figures do (brief 133, fe/DESIGN.md
// "Default box"): the box reads `default (<figure and unit>)`, a count without
// its unit, and ticked over a file's line the disabled field shows the
// default, never the figure in use. The row carries no default, so the figures
// here are the constants of crates/core/src/gateway_cfg.rs.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  gatewayRow,
  navigate,
  settingsWith,
  startAt,
  type SettingRow,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const gw = section(en('settings-gateway-settings-title'))

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

/** `line` is the file's line, in the file's unit, and `shown` what the field
 * reads for it; `def` is the default the field reads and `label` the box's
 * parenthesis. */
const FIELDS = [
  ['inFlight', 'in-flight', 48, '48', '32', '32'],
  ['queueLength', 'queue-length', 100, '100', '256', '256'],
  ['queueWait', 'queue-wait', 90, '90', '30', '30 s'],
  ['bodySize', 'body-size', 64, '64', '32', '32 MiB'],
  ['affinityTtl', 'affinity-ttl', 7200, '120', '60', '60 min'],
  ['keepaliveIdle', 'keepalive-idle', 45, '45', '30', '30 s'],
  ['keepaliveInterval', 'keepalive-interval', 15, '15', '10', '10 s'],
  ['keepaliveCount', 'keepalive-count', 5, '5', '3', '3'],
].map(([member, id, line, shown, def, label]) => ({
  member: member as string,
  id: id as string,
  line: line as number,
  shown: shown as string,
  def: def as string,
  label: label as string,
}))

/** The page over a file holding `lines`, every older figure's line unless
 * told otherwise. */
async function loaded(
  lines: Record<
    string,
    { value: number; effective: number }
  > = Object.fromEntries(
    FIELDS.map((f) => [f.member, { value: f.line, effective: f.line }]),
  ),
) {
  const bff = fakeBff({
    settings: settingsWith(
      {
        'gateway.listen': { bind: 'localhost', port: 23600, revision: 'l1' },
        gateway: gatewayRow(lines) as Partial<SettingRow>,
      },
      { gateway: { installed: true, enabled: false, state: 'inactive' } },
    ),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await gw.findByRole('group', { name: en('bind-legend') })
  return bff
}

const el = (id: string) => document.getElementById(id) as HTMLInputElement
const box = (id: string) => el(`gateway-settings-${id}-box`)
const input = (id: string) => el(`gateway-settings-${id}-control`)
const note = (id: string) =>
  document.getElementById(`gateway-settings-${id}`)!.textContent

test.each(FIELDS)(
  '$member: the box names the default ($label)',
  async ({ member, id, label }) => {
    await loaded()
    const group = gw.getByRole('group', {
      name: en(`settings-gateway-${id}`),
    })
    expect(
      within(group).queryByRole('checkbox', {
        name: en('settings-default-is', label),
      }),
      member,
    ).toBe(box(id))
  },
)

test.each(FIELDS)(
  '$member: ticked over a line the disabled field shows the default',
  async ({ id, shown, def }) => {
    await loaded()
    expect(input(id).value).toBe(shown)
    fireEvent.click(box(id))
    expect(input(id).disabled).toBe(true)
    expect(input(id).value, 'the default, not the figure in use').toBe(def)
    // Ticked by mistake loses nothing.
    fireEvent.click(box(id))
    expect(input(id).value).toBe(shown)
  },
)

test('the memory line counts the default under a ticked box, not the figure in use', async () => {
  await loaded()
  expect(note('memory')).toContain('3\u00a0GiB')
  fireEvent.click(box('in-flight'))
  fireEvent.click(box('body-size'))
  expect(note('memory')).toContain('1\u00a0GiB')
})

test('the keepalive time line counts the defaults under ticked boxes', async () => {
  await loaded()
  expect(note('keepalive-time')).toBe(
    en('settings-gateway-keepalive-time', '120'),
  )
  for (const id of ['keepalive-idle', 'keepalive-interval', 'keepalive-count'])
    fireEvent.click(box(id))
  expect(note('keepalive-time')).toBe(
    en('settings-gateway-keepalive-time', '60'),
  )
})

// The nine switching figures (brief 133): a tick and an untick give back what
// the field held. `line` is the file's line in seconds (or a count); a 90 s
// line in a minutes field reads `2` and must stay 90 s, so the field stays
// clean.
test.each([
  ['switchStay', 'switch-stay', 90, '2'],
  ['switchIdle', 'switch-idle', 45, '45'],
  ['switchWait', 'switch-wait', 90, '2'],
  ['switchHeld', 'switch-held', 40, '40'],
  ['switchCooling', 'switch-cooling', 90, '2'],
  ['switchClose', 'switch-close', 20, '20'],
  ['switchStop', 'switch-stop', 400, '400'],
  ['switchStart', 'switch-start', 500, '500'],
  ['switchRetryAfter', 'switch-retry-after', 90, '90'],
] as const)(
  '%s: a tick then an untick restores the text held before',
  async (member, id, line, shown) => {
    await loaded({ [member]: { value: line, effective: line } })
    const save = () => el('gateway-settings-save')
    fireEvent.click(box(id))
    fireEvent.click(box(id))
    expect(input(id).value, 'the line as loaded').toBe(shown)
    expect(save().getAttribute('aria-disabled'), 'still clean').toBe('true')

    fireEvent.change(input(id), { target: { value: '7' } })
    fireEvent.click(box(id))
    fireEvent.click(box(id))
    expect(input(id).value, 'the typed text').toBe('7')
  },
)

// The page keeps its own table of defaults (the row carries none): tie it to
// the Rust constants, so that one changed there does not leave the page behind.
test("every ticked field shows gateway_cfg.rs's default", async () => {
  const rust = readFileSync(
    join(import.meta.dirname, '../../crates/core/src/gateway_cfg.rs'),
    'utf8',
  )
  const older = [
    ['in-flight', 'IN_FLIGHT'],
    ['queue-length', 'QUEUE_LENGTH'],
    ['queue-wait', 'QUEUE_WAIT'],
    ['body-size', 'BODY_SIZE'],
    ['affinity-ttl', 'AFFINITY_TTL'],
    ['keepalive-idle', 'KEEPALIVE_IDLE'],
    ['keepalive-interval', 'KEEPALIVE_INTERVAL'],
    ['keepalive-count', 'KEEPALIVE_COUNT'],
  ].map(([id, name]) => {
    const found = new RegExp(`const DEFAULT_${name}: u32 = (\\d+);`).exec(rust)
    return [id!, Number(found?.[1])] as const
  })
  const switching = [
    ...rust.matchAll(/switch_key\("\w+", "(\w+)", (\d+),/g),
  ].map(
    ([, member, def]) =>
      [
        member!.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`),
        Number(def),
      ] as const,
  )
  expect(switching, 'the SWITCH_KEYS rows were found').toHaveLength(9)
  const minutes = [
    'affinity-ttl',
    'switch-stay',
    'switch-wait',
    'switch-cooling',
  ]
  await loaded()
  for (const [id, def] of [...older, ...switching]) {
    if (!box(id).checked) fireEvent.click(box(id))
    expect(input(id).value, id).toBe(
      String(minutes.includes(id) ? def / 60 : def),
    )
  }
})
