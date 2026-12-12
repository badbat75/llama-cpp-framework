// Brief 73 (fe/briefs/73-gpu-memory-from-observer.md, GM73.3): no production
// source of the web UI or its UX check names the retired /api/node fields
// `memoryReason` and `memoryReadAt` (M7a took them out of the bff).
import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { expect, test } from 'vitest'

const src = import.meta.dirname
const ux = join(src, '..', 'ux')

/** Every file under `dir`, as absolute paths. */
function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? walk(join(dir, entry.name)) : [join(dir, entry.name)],
  )
}

const isTest = (file: string) =>
  /\.test\.tsx?$/.test(file) || relative(src, file).startsWith('test/')

const production = [
  ...walk(src).filter((file) => !isTest(file)),
  join(ux, 'stub.py'),
  join(ux, 'check.js'),
]

test('GM73.3: the scan reaches the sources it is meant to (not vacuous)', () => {
  const names = production.map((file) => relative(src, file))
  expect(names).toContain('node.ts')
  expect(names).toContain('NodePage.tsx')
  expect(names).toContain(join('..', 'ux', 'stub.py'))
  expect(names).toContain(join('..', 'ux', 'check.js'))
  expect(names.some((n) => n.endsWith('.test.tsx'))).toBe(false)
})

test.each(['memoryReason', 'memoryReadAt'])(
  'GM73.3: no production source names %s',
  (field) => {
    const named = production
      .filter((file) => readFileSync(file, 'utf8').includes(field))
      .map((file) => relative(src, file))
    expect(named, `files naming ${field}`).toEqual([])
  },
)
