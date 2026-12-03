// Brief 28, slice V2f, the Server profiles list at 320 px (fe/briefs/28-names.md,
// section 3, 28 V2f.1). The markup half of V2f.1: below 480 px the name cell
// shows the tags as a muted second line, and the DOM holds the line and the
// Tags cell both, the stylesheet deciding which one is shown (the CSS half is
// NamesPagesV2fCss.test.ts). Test names cite the criterion first, `28 V2f.n`.
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { before, fakeBff, startAt, type ServerProfile } from './test/bff.ts'

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app at the Server profiles list, with the rows the test names; resolves
 *  once the first row's name link is on the page. */
async function open(rows: ServerProfile[]): Promise<HTMLElement> {
  startAt('#/profiles/server')
  fakeBff({ serverProfiles: rows })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(main.querySelector('table.server-profiles tbody a')).not.toBeNull(),
  )
  return main
}

/** The row whose name link has this text, found by its link. */
function rowNamed(main: HTMLElement, name: string): HTMLTableRowElement {
  const link = within(main).getByRole('link', { name })
  const row = link.closest('tr')
  expect(row, `the row of ${name}`).not.toBeNull()
  return row!
}

/** The name cell of a row: its first cell. */
function nameCell(row: HTMLElement): HTMLElement {
  return row.querySelector('td:first-child') as HTMLElement
}

const WITH_TAGS: ServerProfile = {
  id: 'a1b2c3d4',
  name: 'Edge rig',
  tags: ['edge', 'v2'],
  port: 8080,
  instance: null,
  usedBy: [],
}
const NO_TAGS: ServerProfile = {
  id: '9a8b7c6d',
  name: 'Night box',
  tags: [],
  port: 9931,
  instance: null,
  usedBy: [],
}

// ── 28 V2f.1 ────────────────────────────────────────────────────────────

test('28 V2f.1: a row with tags has a muted line after its name link, the words of its Tags cell joined with ", "; the Tags cell keeps them too', async () => {
  const main = await open([WITH_TAGS, NO_TAGS])
  const row = rowNamed(main, 'Edge rig')
  const link = within(nameCell(row)).getByRole('link', { name: 'Edge rig' })
  const line = nameCell(row).querySelector('span.muted')
  expect(
    line,
    '28 V2f.1: the name cell holds a span.muted line with the tags below 480 px',
  ).not.toBeNull()
  expect(
    line!.textContent,
    'the words of the Tags cell, joined with ", "',
  ).toBe('edge, v2')
  expect(
    before(link, line!),
    'the line comes after the name link, as the second line of the cell',
  ).toBe(true)
  expect(
    (row.children[1] as HTMLElement).textContent,
    'the Tags cell still holds the tags: the DOM keeps both copies, the sheet decides which shows',
  ).toBe('edge, v2')
})

test('28 V2f.1: a row with no tags has no line in its name cell', async () => {
  const main = await open([WITH_TAGS, NO_TAGS])
  const row = rowNamed(main, 'Night box')
  expect(
    nameCell(row).querySelector('.muted'),
    'a free row with no tags shows no second line (28 V2f.1: "A row with no tags has no line")',
  ).toBeNull()
})

test('28 V2f.1: the line holds the tags the read keeps, not the raw reply: a tag that is not a string is dropped from it, as from the Tags cell', async () => {
  const main = await open([
    {
      ...WITH_TAGS,
      tags: ['edge', 7, null, 'v2'] as unknown as string[],
    },
  ])
  const row = rowNamed(main, 'Edge rig')
  expect(nameCell(row).querySelector('span.muted')?.textContent).toBe(
    'edge, v2',
  )
})

test('28 V2f.1: a tags value that is not a list reads as no tags, so the row has no line and the page still renders the row', async () => {
  const main = await open([
    { ...WITH_TAGS, tags: 'edge' as unknown as string[] },
  ])
  const row = rowNamed(main, 'Edge rig')
  expect(
    nameCell(row).querySelector('.muted'),
    'a non-list tags read as none (17a.4), so no line',
  ).toBeNull()
  expect(within(row).getByRole('link', { name: 'Edge rig' })).toBeTruthy()
})

test('28 V2f.1: a 32-character tag is one whole word of the line, not cut in the text the page holds', async () => {
  const tag = 'x'.repeat(32)
  const main = await open([{ ...WITH_TAGS, tags: [tag] }])
  const row = rowNamed(main, 'Edge rig')
  expect(nameCell(row).querySelector('span.muted')?.textContent).toBe(tag)
})
