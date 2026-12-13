// Brief 52 (fe/briefs/52-live-gpu-memory.md, criterion 52.12): the UX states of
// the node page's live memory, in fe/ux/stub.py (the replies) and fe/ux/check.js
// (the markers each state proves at 1280 and 320 px). Brief 79
// (fe/briefs/79-node-gpu-memory.md, criterion NM.12) revises the same states:
// the card meters sit in the GPU blocks, the texts read used of total, and a
// failed live read is one sentence. The check itself runs with
// `npm --prefix fe/ux run check`; these pins read its sources.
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

/** The stub's card table (GM73.5), one text with the white space dropped so the
 * pin does not depend on how Python lays the figures out. */
const cardTable = () =>
  stubPart('METRICS_CARDS = {', '\ndef ').replace(/\s+/g, '')

/** The cards of one `node=` state: from its key to the next state's key. */
function cardsOf(key: string): string {
  const cards = cardTable()
  const from = cards.indexOf(`"${key}":`)
  expect(from, `METRICS_CARDS has the state ${key}`).toBeGreaterThan(-1)
  const rest = cards.slice(from + key.length + 3)
  const next = rest.search(/"(ok|live|mixed|readfailed|long)":/)
  return next === -1 ? rest : rest.slice(0, next)
}

describe('52.12 (GM73.5, GM73.6): fe/ux/stub.py node states', () => {
  test('GM73.6: the table has the five node= states', () => {
    for (const key of ['ok', 'live', 'mixed', 'readfailed', 'long'])
      cardsOf(key)
  })

  test('GM73.6: node=ok has three cards, each with memory-no-source and no figure', () => {
    const ok = cardsOf('ok')
    expect(count(ok, '"reason":"memory-no-source"'), 'three reasons').toBe(3)
    expect(ok).not.toContain('totalMib')
  })

  test('GM73.6: node=live is the two R9700s by PCI address (32624 total, 2210 and 30100 used) and the iGPU 0000:80:00.0 (2048 total, 391 used)', () => {
    const live = cardsOf('live')
    expect(live).toContain('"pci":"0000:03:00.0"')
    expect(live).toContain('"pci":"0000:07:00.0"')
    expect(live).toContain('"pci":"0000:80:00.0"')
    expect(live).toContain('"totalMib":32624,"usedMib":2210')
    expect(live).toContain('"totalMib":32624,"usedMib":30100')
    expect(live).toContain('"totalMib":2048,"usedMib":391')
    expect(live).toMatch(/"reason":(null|None)/)
  })

  test('GM73.6: node=mixed has one reading (32624 total, 18210 used) and two cards with memory-no-source', () => {
    const mixed = cardsOf('mixed')
    expect(mixed).toContain('"totalMib":32624,"usedMib":18210')
    expect(count(mixed, '"reason":"memory-no-source"')).toBe(2)
    expect(stub).toContain('"mixed": NODE_MIXED')
  })

  test('GM73.6: node=readfailed has three cards, each memory-read-failed', () => {
    const failed = cardsOf('readfailed')
    expect(count(failed, '"reason":"memory-read-failed"')).toBe(3)
    expect(failed).not.toContain('totalMib')
    expect(stub).toContain('"readfailed": NODE_READFAILED')
  })

  test('GM73.6: node=long has 32 cards of 32624 total and 16000 used', () => {
    const long = cardsOf('long')
    expect(long).toContain('32624')
    expect(long).toContain('16000')
    expect(long, 'built for 32 rows').toMatch(/32/)
  })

  test('GM73.5: the node documents and GPU rows carry no memory field', () => {
    for (const part of [
      stubPart('GPUS = [\n', 'NODE_BY_STATE'),
      stubPart('NODE = {', 'NODE_DOWN = {'),
    ]) {
      expect(part).not.toContain('"memory"')
      expect(part).not.toContain('"memoryReason"')
      expect(part).not.toContain('"memoryReadAt"')
    }
  })
})

describe('52.12 (amended by MT.27 and 79 NM.12): fe/ux/check.js node memory states', () => {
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

  test('MT.27 (79 NM.6, NM.12): node-gpu-memory (probe) keeps the probe line before its rows and reads them in the used words; node-gpu-memory-live no longer has the live line and proves its three block meters', () => {
    const block = state('node-gpu-memory')
    expect(block, 'the probe reads the node').toContain('probe=node')
    expect(block, 'the probe line, as the words before {0}').toContain(
      "S['node-gpu-memory-probed'].split('{0}')[0]",
    )
    expect(
      block,
      'the rows read used of total, the widest at 2524 of 32624',
    ).toContain("S['node-memory-used'].split('{1}')[0].replace('{0}', '2524')")
    expect(block).toContain('selector: \'[role="meter"]\'')
    expect(state('node-gpu-memory-live')).toContain(
      "set: 'session=admin&node=live&metrics=live'",
    )
    expect(state('node-gpu-memory-live')).not.toContain(
      "S['node-gpu-memory-live']",
    )
    expect(
      state('node-gpu-memory-live'),
      'the GPUs heading, up after Usage (79 NM.1)',
    ).toContain("{ selector: 'h2', text: S['node-gpus'] }")
    expect(
      state('node-gpu-memory-live'),
      'one meter in each of the three blocks (79 NM.2)',
    ).toContain('selector: \'dl.assets [role="meter"]\', count: 3')
  })

  test('52.12 (79 NM.12): node-gpu-memory-mixed (node=mixed) has one meter in the blocks and two no-source sentences in their dds', () => {
    const block = state('node-gpu-memory-mixed')
    expect(block).toContain('node=mixed')
    expect(
      block,
      'the one card with a reading has its meter in its block',
    ).toContain('selector: \'dl.assets [role="meter"]\', count: 1')
    expect(block, 'the no-source sentence in each of the two blocks').toContain(
      "selector: 'dd',\n        text: S['node-gpu-memory-no-source'],\n        count: 2",
    )
  })

  test('52.12 (79 NM.7, NM.12): node-gpu-memory-read-failed (node=readfailed, probe) has the one combined sentence and no live-failed sentence', () => {
    const block = state('node-gpu-memory-read-failed')
    expect(block).toContain('node=readfailed')
    expect(block).toContain('probe=node')
    expect(block, 'the one sentence, its words before {0}').toContain(
      "text: S['node-gpu-memory-probed-read-failed'].split('{0}')[0]",
    )
    expect(block, 'the failure sentence alone is gone').toContain(
      "text: S['node-gpu-memory-live-failed'],\n        absent: true",
    )
  })

  test('MT.27 (79 NM.12): node-long (metrics=long) has 34 meters, 32 of them in the blocks: the CPU, the RAM and one per row with a reading', () => {
    const block = state('node-long')
    expect(block).toContain('metrics=long')
    expect(block).toContain('selector: \'[role="meter"]\', count: 34')
    expect(block, 'one meter in each of the 32 blocks').toContain(
      'selector: \'dl.assets [role="meter"]\', count: 32',
    )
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
