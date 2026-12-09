// Brief 52 (fe/briefs/52-live-gpu-memory.md, criterion 52.1): the reader of
// GET /api/node takes each GPU row's `memory` and `memoryReason` and the
// reply's `memoryReadAt`, forgivingly: a value that is no reading is read as
// no reading, and a reply from an older bff reads as rows with no reading.
import { afterEach, expect, test, vi } from 'vitest'
import { readNode } from './node.ts'
import { fakeBff, GPUS, NODE } from './test/bff.ts'

afterEach(() => vi.unstubAllGlobals())

const READ_AT = '2026-12-09T09:14:03Z'

test('52.1: a row keeps its memory as {totalMib, usedMib} and its reason as sent, and the reply keeps memoryReadAt as sent', async () => {
  fakeBff({
    node: {
      ...NODE,
      memoryReadAt: READ_AT,
      gpus: [
        {
          ...GPUS[0],
          memory: { totalMib: 32624, usedMib: 30100 },
          memoryReason: null,
        },
        { ...GPUS[1], memory: null, memoryReason: 'memory-no-source' },
      ],
    },
  })
  const { node } = await readNode()
  expect(node, 'the node is read').not.toBeNull()
  expect(node, 'the reply moment as sent').toMatchObject({
    memoryReadAt: READ_AT,
  })
  expect(node!.gpus, 'both rows, in the reply order').toMatchObject([
    { pci: '0000:03:00.0', memory: { totalMib: 32624, usedMib: 30100 } },
    { pci: '0000:0a:00.0', memory: null, memoryReason: 'memory-no-source' },
  ])
})

test('52.1: a memory that is no reading (a negative total, a used figure as text, a missing used, an array, null inside) reads as null, and the row stays', async () => {
  const bad: unknown[] = [
    { totalMib: -1, usedMib: 0 },
    { totalMib: 32624, usedMib: '30100' },
    { totalMib: 32624 },
    ['32624', '30100'],
    { totalMib: null, usedMib: null },
  ]
  for (const memory of bad) {
    fakeBff({
      node: {
        ...NODE,
        memoryReadAt: READ_AT,
        gpus: [{ ...GPUS[0], memory, memoryReason: null }],
      },
    })
    const { node } = await readNode()
    expect(node?.gpus, `memory ${JSON.stringify(memory)}`).toMatchObject([
      { memory: null, memoryReason: null },
    ])
    expect(node?.gpus, 'the row is kept').toHaveLength(1)
    vi.unstubAllGlobals()
  }
})

test('52.1: a memoryReadAt that is no text reads as null, and a reason that is no text reads as null', async () => {
  fakeBff({
    node: {
      ...NODE,
      memoryReadAt: 1786266843,
      gpus: [{ ...GPUS[0], memory: null, memoryReason: 42 }],
    },
  })
  const { node } = await readNode()
  expect(node, 'the moment that is no text').toMatchObject({
    memoryReadAt: null,
  })
  expect(node?.gpus, 'the reason that is no text').toMatchObject([
    { memoryReason: null },
  ])
})

test('52.1: a reply from an older bff, with no memory fields, reads every row as having no reading', async () => {
  fakeBff({ node: NODE })
  const { node } = await readNode()
  expect(node?.gpus, 'the rows').toHaveLength(GPUS.length)
  expect(node?.gpus, 'no reading in any row').toMatchObject(
    GPUS.map(() => ({ memory: null, memoryReason: null })),
  )
  expect(node, 'no moment of reading').toMatchObject({ memoryReadAt: null })
})

test('52.1: the manager-down reply reads memoryReadAt null and gpus null', async () => {
  fakeBff({
    node: {
      ...NODE,
      os: null,
      vulkan: null,
      gpus: null,
      memoryReadAt: null,
      nodeInfo: { key: 'client-unavailable', args: [] },
    },
  })
  const { node } = await readNode()
  expect(node, 'the host is still read').not.toBeNull()
  expect(node, 'gpus stays null').toMatchObject({
    gpus: null,
    memoryReadAt: null,
  })
})
