// Brief 86, slice 86b (fe/briefs/86-instance-profile-follow-ups.md, 86.6 to
// 86.9 and the strings of 86.8): the Placement cell of the instance profile
// page's Models table reads the entry's context, its GPUs and the count of its
// other keys, from the `values` the bff now gives each row (86a, 86.1).
//
// The cell's English is the brief's, written here as literals so the tests
// pin the words the brief gives, not whatever the strings file holds. The
// fixtures are the rows of 86.11: `values` of ctx-size, device, tensor-split,
// parallel and batch-size, with the rows the fallbacks of 86.7 need.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  fakeBff,
  instanceProfileReadBody,
  quiet,
  reply,
  startAt,
  stubDialog,
  type InstanceProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
const SERVER = 'default'
const MODEL = 'Qwen3-27B'

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [MODEL], usedBy: ['default'] },
]

/** 86.11's row: ctx-size, device of two ids, and three other keys. */
const FULL: Record<string, string> = {
  'ctx-size': '32768',
  device: 'CUDA0,ROCm0',
  'tensor-split': '3,1',
  parallel: '2',
  'batch-size': '2048',
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt(instanceProfileHref(PROFILE))
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** Opens the page with one model row, reads it and returns its Placement cell. */
async function placementOf(models: unknown[]): Promise<HTMLElement> {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models,
        usedBy: ['default'],
        revision: 'r1',
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  const table = await within(main).findByRole('table')
  const row = [...table.querySelectorAll<HTMLElement>('tbody tr')].find((r) =>
    [...r.querySelectorAll('a')].some((a) => a.textContent === MODEL),
  )
  expect(row, `the row of ${MODEL}`).toBeDefined()
  // Brief 90.9: the Placement cell is the third column, after Configuration and Model.
  return row!.querySelectorAll('td')[2] as HTMLElement
}

/** A row built the way the bff builds it, from its values. */
function rowOf(values: Record<string, string>) {
  return instanceProfileReadBody([{ id: MODEL, values }]).models
}

/** The cell's text as a sighted reader gets it: the screen-reader-only commas
 *  left out, the dots and the device commas kept. */
function visibleText(cell: HTMLElement): string {
  const copy = cell.cloneNode(true) as HTMLElement
  copy.querySelectorAll('.visually-hidden').forEach((el) => el.remove())
  // Brief 87.7: the dot's separator is a no-break space; read it as a space.
  return (copy.textContent ?? '')
    .replace(/\u00a0/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

/** The cell's text as a screen reader speaks it: the aria-hidden dots left out. */
function spokenText(cell: HTMLElement): string {
  const copy = cell.cloneNode(true) as HTMLElement
  copy.querySelectorAll('[aria-hidden="true"]').forEach((el) => el.remove())
  return (copy.textContent ?? '')
    .replace(/\u00a0/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

// ── 86.6: the three parts, in order ─────────────────────────────────────

test('86.6: the cell reads the context, the GPUs, then the count of the other keys, joined by a dot', async () => {
  const cell = await placementOf(rowOf(FULL))
  expect(visibleText(cell)).toBe('ctx 32768 · CUDA0, ROCm0 · 2 more')
})

test('86.6: a row with only ctx-size reads the context alone', async () => {
  const cell = await placementOf(rowOf({ 'ctx-size': '32768' }))
  expect(visibleText(cell)).toBe('ctx 32768')
})

test('86.6: a device with one other key reads the GPUs, then "1 more", with no context part', async () => {
  const cell = await placementOf(rowOf({ device: 'CUDA0', parallel: '2' }))
  expect(visibleText(cell)).toBe('CUDA0 · 1 more')
})

test('86.6: each device id is trimmed and kept as written, joined by ", "', async () => {
  const cell = await placementOf(rowOf({ device: ' CUDA0 ,ROCm0 ' }))
  expect(visibleText(cell)).toBe('CUDA0, ROCm0')
})

test('86.6: an empty id between two commas is dropped, not shown as a gap', async () => {
  const cell = await placementOf(rowOf({ device: 'CUDA0,,ROCm0' }))
  expect(visibleText(cell)).toBe('CUDA0, ROCm0')
})

test('86.6: the context and the count, with no GPUs, read "ctx 32768 · 2 more"', async () => {
  const cell = await placementOf(
    rowOf({ 'ctx-size': '32768', parallel: '2', 'batch-size': '2048' }),
  )
  expect(visibleText(cell)).toBe('ctx 32768 · 2 more')
})

test('86.6: tensor-split alone beside a device is not counted: the cell reads the GPUs only', async () => {
  const cell = await placementOf(
    rowOf({ device: 'CUDA0', 'tensor-split': '3,1' }),
  )
  expect(visibleText(cell)).toBe('CUDA0')
})

// ── 86.7: the fallbacks ─────────────────────────────────────────────────

test('86.7: an entry with keys but neither ctx-size nor device says the count in words, not "N more"', async () => {
  const cell = await placementOf(
    rowOf({ parallel: '2', 'batch-size': '2048', 'tensor-split': '3,1' }),
  )
  expect(visibleText(cell)).toBe('3 settings')
})

test('86.7: one key with neither ctx-size nor device reads "1 setting"', async () => {
  const cell = await placementOf(rowOf({ parallel: '2' }))
  expect(visibleText(cell)).toBe('1 setting')
})

test('86.7: a reply whose rows carry no values (an older bff) reads the count in words', async () => {
  const cell = await placementOf([{ id: MODEL, keys: 3 }])
  expect(visibleText(cell)).toBe('3 settings')
})

test('86.7: an entry with no keys reads the muted llama.cpp defaults line', async () => {
  const cell = await placementOf(rowOf({}))
  expect(visibleText(cell)).toBe("llama.cpp's defaults")
  expect(
    cell.querySelector('.muted'),
    'the defaults line is muted',
  ).not.toBeNull()
})

test('86.7: an empty device falls back to the count', async () => {
  const cell = await placementOf(rowOf({ device: '' }))
  expect(visibleText(cell)).toBe('1 setting')
})

test('86.7: a device of only separators and blanks falls back to the count', async () => {
  const cell = await placementOf(rowOf({ device: ' , ' }))
  expect(visibleText(cell)).toBe('1 setting')
})

// ── 86.9: the screen reader ─────────────────────────────────────────────

test('86.9: the dots are aria-hidden and a screen reader hears "ctx 32768, CUDA0, ROCm0, 2 more"', async () => {
  const cell = await placementOf(rowOf(FULL))
  expect(spokenText(cell)).toBe('ctx 32768, CUDA0, ROCm0, 2 more')
})

// ── 86.8: the strings ───────────────────────────────────────────────────

test('86.8: the strings file holds the three new placement parts with the brief English', () => {
  const file = strings as Record<string, string>
  expect(file['instance-profile-placement-ctx']).toBe('ctx {0}')
  expect(file['instance-profile-placement-more']).toBe('{0} more')
  expect(file['instance-profile-placement-more-one']).toBe('1 more')
})
