// Brief 52 (fe/briefs/52-live-gpu-memory.md, criterion 52.12): the UX states of
// the node page's live memory, in fe/ux/stub.py (the replies) and fe/ux/check.js
// (the markers each state proves at 1280 and 320 px). The check itself runs
// with `npm --prefix fe/ux run check`; these pins read its sources.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const uxDir = join(import.meta.dirname, '..', 'ux')
const stub = readFileSync(join(uxDir, 'stub.py'), 'utf8')
const check = readFileSync(join(uxDir, 'check.js'), 'utf8')

/** The text of stub.py from `start` up to the next `end` (or the file's end). */
function stubPart(start: string, end?: string): string {
  const from = stub.indexOf(start)
  expect(from, `stub.py has ${start}`).toBeGreaterThan(-1)
  const to = end === undefined ? -1 : stub.indexOf(end, from + start.length)
  return to === -1 ? stub.slice(from) : stub.slice(from, to)
}

/** The state of check.js named `name`: from its `name:` to the next state's
 * closing brace. */
function state(name: string): string {
  const from = check.indexOf(`name: '${name}',`)
  expect(from, `check.js has the state ${name}`).toBeGreaterThan(-1)
  return check.slice(from, check.indexOf('\n  },', from))
}

function count(text: string, needle: string): number {
  return text.split(needle).length - 1
}

describe('52.12: fe/ux/stub.py node states', () => {
  test('52.12: node=ok (the default) has no moment of reading and every row a no-source reason, so the page is in probe mode', () => {
    const gpus = stubPart('GPUS = [\n', '# Brief 52 (52.12): node=live')
    expect(count(gpus, '"memory": None'), 'every row has no memory').toBe(3)
    expect(
      count(gpus, '"memoryReason": "memory-no-source"'),
      'every row says no source',
    ).toBe(3)
    expect(
      stubPart('NODE = {', 'NODE_DOWN = {'),
      'the host has no moment of reading',
    ).toContain('"memoryReadAt": None')
  })

  test('52.12: node=live is the two R9700s by PCI address (32624 total, 2210 and 30100 used) and the iGPU 0000:80:00.0 (2048 total, 391 used), read at 2026-12-09T09:14:03Z', () => {
    const live = stubPart('LIVE_GPUS = [\n', 'MIXED_GPUS = [')
    expect(live).toContain('"pci": "0000:03:00.0"')
    expect(live).toContain('"pci": "0000:07:00.0"')
    expect(live).toContain('"totalMib": 32624, "usedMib": 2210')
    expect(live).toContain('"totalMib": 32624, "usedMib": 30100')
    expect(live).toContain('"pci": "0000:80:00.0"')
    expect(live).toContain('"AMD Radeon Graphics"')
    expect(live).toContain('"totalMib": 2048, "usedMib": 391')
    expect(
      stubPart('NODE_LIVE = {', 'NODE_MIXED = {'),
      'the moment of the reading',
    ).toContain('"memoryReadAt": "2026-12-09T09:14:03Z"')
  })

  test('52.12: node=mixed has one reading (32624 total, 18210 used) and two rows with memory-no-source', () => {
    const mixed = stubPart('MIXED_GPUS = [', 'READFAILED_GPUS = [')
    expect(mixed).toContain('"totalMib": 32624, "usedMib": 18210')
    expect(count(mixed, '"memoryReason": "memory-no-source"')).toBe(2)
    expect(stub).toContain('"mixed": NODE_MIXED')
  })

  test('52.12: node=readfailed has the three rows of the live node, each memory-read-failed, and no moment of reading', () => {
    const failed = stubPart('READFAILED_GPUS = [', 'NODE_BY_STATE')
    expect(count(failed, '"memoryReason": "memory-read-failed"')).toBe(3)
    expect(count(failed, '"memory": None')).toBe(3)
    expect(
      stubPart('NODE_READFAILED = {', '\n'),
      'no moment of reading',
    ).toContain('"memoryReadAt": None')
    expect(stub).toContain('"readfailed": NODE_READFAILED')
  })

  test('52.12: node=long gives each of its 32 rows a reading of 32624 total and 16000 used', () => {
    const long = stubPart('LONG_GPUS = [', 'NODE_LONG = {')
    expect(count(long, '"totalMib": 32624, "usedMib": 16000')).toBe(1)
    expect(
      stubPart('NODE_LONG = {', 'UNFIT_MODEL'),
      'the moment of the reading',
    ).toContain('"memoryReadAt"')
  })
})

describe('52.12 (amended by MT.27): fe/ux/check.js node memory states', () => {
  const MEMORY_STATES = [
    'node-gpu-memory',
    'node-gpu-memory-live',
    'node-gpu-memory-mixed',
    'node-gpu-memory-read-failed',
  ]

  test.each(MEMORY_STATES)(
    'MT.27: %s expects the h2 Usage, not the retired GPU memory heading, and takes its figures from a metrics= state',
    (name) => {
      const block = state(name)
      expect(block).toContain("{ selector: 'h2', text: S['node-usage-title'] }")
      expect(block).not.toContain("S['node-gpu-memory-title']")
      expect(block, 'the live figures come from the metrics route').toMatch(
        /set: '[^']*[&']metrics=\w+/,
      )
    },
  )

  test('MT.27: node-gpu-memory (probe) keeps the probe line before its rows; node-gpu-memory-live no longer has the live line', () => {
    const block = state('node-gpu-memory')
    expect(block, 'the probe reads the node').toContain('probe=node')
    expect(block, 'the probe line, as the words before {0}').toContain(
      "S['node-gpu-memory-probed'].split('{0}')[0]",
    )
    expect(block).toContain('selector: \'[role="meter"]\'')
    expect(state('node-gpu-memory-live')).toContain(
      "set: 'session=admin&node=live&metrics=live'",
    )
    expect(state('node-gpu-memory-live')).not.toContain(
      "S['node-gpu-memory-live']",
    )
  })

  test('52.12: node-gpu-memory-mixed (node=mixed) has two no-source sentences', () => {
    const block = state('node-gpu-memory-mixed')
    expect(block).toContain('node=mixed')
    expect(block).toContain(
      "text: S['node-gpu-memory-no-source'],\n        count: 2",
    )
  })

  test('52.12: node-gpu-memory-read-failed (node=readfailed, probe) has the live-failed sentence', () => {
    const block = state('node-gpu-memory-read-failed')
    expect(block).toContain('node=readfailed')
    expect(block).toContain('probe=node')
    expect(block).toContain("text: S['node-gpu-memory-live-failed']")
  })

  test('MT.27: node-long (metrics=long) has 34 meters: the CPU, the RAM and one per row with a reading', () => {
    const block = state('node-long')
    expect(block).toContain('metrics=long')
    expect(block).toContain('selector: \'[role="meter"]\', count: 34')
  })
})

describe('MT.27: fe/ux/stub.py answers the metrics route by its switch', () => {
  test.each(['live', 'nosample', 'nvidia', 'down', 'long'])(
    'metrics=%s is a state of the stub, and the route is served',
    (value) => {
      expect(stub).toContain('/api/node/metrics')
      expect(stub).toContain(`"${value}"`)
    },
  )

  test('MT.27: metrics=live is read at 2026-12-12T09:14:03Z with ram 65536 / 21000 and cpu 250, and metrics defaults to live', () => {
    expect(stub).toContain('2026-12-12T09:14:03Z')
    expect(stub).toContain('"busyPermille": 250')
    expect(stub).toContain('"totalMib": 65536, "usedMib": 21000')
    expect(stub).toMatch(/"metrics": "live"/)
  })
})
