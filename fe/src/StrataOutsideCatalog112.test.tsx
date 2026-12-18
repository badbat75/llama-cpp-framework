// Brief 112 (fe/briefs/112-small-advice.md) part C, SA112.6 to SA112.9: a scan
// build that is custom, cannot start and misses nothing (a build outside
// Strata's catalog) draws a short card: its own status, one notice, Found and
// the Prepare/Cancel row. Names: `112 SA112.n:`. Green guards are marked.
import { cleanup, fireEvent, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { en, stubDialog } from './test/bff.ts'
import { declOf, parts, rulesOf } from './test/css.ts'
import {
  addCard,
  build,
  scanBody,
  type Found,
  type Missing,
} from './test/prepare99.tsx'

let dialogs: ReturnType<typeof stubDialog>
beforeEach(() => {
  dialogs = stubDialog()
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
})

const MODEL: Found = {
  role: 'model',
  name: 'qwen.gguf',
  path: '/var/lib/private-ai/models/qwen.gguf',
  bytes: 1000,
}
const SHARD: Missing = { name: 'shard2.gguf', role: 'shard2', bytes: null }
const OUTSIDE = () =>
  build({ custom: true, canStart: false, missing: [], files: [MODEL] })
const OUTSIDE_STATUS = () => en('prepare-scanned-outside', 'Qwen 3 27B')
const startOf = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('prepare-start') })

/** The catalog the scan serves (brief 116): two titles, one holding `, `. */
const CATALOG = ['Qwen3.6 27B, Unsloth UD-Q8_K_XL', 'Gemma 4 31B']

/** Passed as the catalog, the reply carries no `catalog` key at all. */
const ABSENT = Symbol('no catalog key')

async function outsideCard(extra = {}, catalog: unknown = CATALOG) {
  const r = await addCard({
    strataScan: () =>
      scanBody([OUTSIDE()], [], catalog === ABSENT ? undefined : catalog),
    ...extra,
  })
  await within(r.main).findByText(OUTSIDE_STATUS())
  return r
}

test('112 SA112.7: the status reads prepare-scanned-outside with the title, in the live status, and prepare-scanned is not drawn', async () => {
  const { main } = await outsideCard()
  expect(
    within(main).getByText(OUTSIDE_STATUS()).closest('[role="status"]'),
  ).not.toBeNull()
  expect(
    within(main).queryByText(en('prepare-scanned', 'Qwen 3 27B')),
  ).toBeNull()
})

test('112 SA112.7: prepare-custom and prepare-cannot-start are not drawn', async () => {
  const { main } = await outsideCard()
  expect(within(main).queryByText(en('prepare-custom'))).toBeNull()
  expect(within(main).queryByText(en('prepare-cannot-start'))).toBeNull()
})

test('116 CL116.7: with titles one div.notice holds a p with prepare-outside-catalog, a p with the list intro, a ul of the titles whole, then a p whose Model profiles words link to #/profiles/model, and no Scan again button', async () => {
  const { main } = await outsideCard()
  const first = within(main).getByText(en('prepare-outside-catalog'))
  expect(first.tagName).toBe('P')
  const notice = first.closest('div.notice') as HTMLElement
  expect(notice, 'a div.notice').not.toBeNull()
  const inner = first.parentElement!
  expect(
    Array.from(inner.children).map((c) => c.tagName),
    'p, p, ul, p in one inner div',
  ).toEqual(['P', 'P', 'UL', 'P'])
  expect(inner.children[1]!.textContent).toBe(
    en('prepare-outside-catalog-list'),
  )
  expect(
    Array.from(inner.querySelectorAll('li')).map((li) => li.textContent),
    'the titles in the reply order, a title with a comma whole',
  ).toEqual(CATALOG)
  const second = inner.children[3] as HTMLElement
  expect(second.textContent).toBe(en('prepare-outside-catalog-next'))
  const link = within(second).getByRole('link', {
    name: en('prepare-models-link'),
  })
  expect(link.getAttribute('href')).toBe('#/profiles/model')
  expect(
    within(main).queryByRole('button', { name: en('prepare-scan-again') }),
  ).toBeNull()
  expect(notice.getAttribute('role'), 'static text, not an alert').toBeNull()
})

test('113 RA113.5: the notice sits after the title and before Found; no button is described by it and the row holds only Cancel', async () => {
  const { main } = await outsideCard()
  const notice = within(main)
    .getByText(en('prepare-outside-catalog'))
    .closest('div.notice')!
  const found = within(main).getByText(en('prepare-found'))
  expect(
    notice.compareDocumentPosition(found) & Node.DOCUMENT_POSITION_FOLLOWING,
    'Found comes after the notice',
  ).toBeTruthy()
  for (const el of main.querySelectorAll('[aria-describedby]')) {
    const ids = (el.getAttribute('aria-describedby') ?? '').split(/\s+/)
    expect(
      ids.some((id) => id !== '' && document.getElementById(id) === notice),
      'no element is described by the notice',
    ).toBe(false)
  }
  const row = main.querySelector('.save-actions')
  expect(
    Array.from(row!.querySelectorAll('button')).map((b) => b.textContent),
    'the row holds Cancel alone',
  ).toEqual([en('confirm-cancel')])
  expect(
    within(main).queryByRole('button', { name: en('prepare-start') }),
  ).toBeNull()
})

test('112 SA112.8: the card draws no MTP or picture reader switch, no size line, no name field and no adds-to line; Found stays', async () => {
  const { main } = await outsideCard()
  expect(
    within(main).queryByRole('switch', { name: en('prepare-mtp') }),
  ).toBeNull()
  expect(
    within(main).queryByRole('switch', { name: en('prepare-vision') }),
  ).toBeNull()
  expect(within(main).queryByLabelText(en('prepare-name'))).toBeNull()
  expect(within(main).queryByText(/will be written/)).toBeNull()
  expect(within(main).queryByText(/is added to/)).toBeNull()
  expect(within(main).getByText('qwen.gguf')).toBeDefined()
})

test('113 RA113.5: no Prepare button is drawn; Cancel is enabled and closes the card', async () => {
  const { main } = await outsideCard()
  expect(
    within(main).queryByRole('button', { name: en('prepare-start') }),
  ).toBeNull()
  const cancel = within(main).getByRole('button', {
    name: en('confirm-cancel'),
  })
  expect((cancel as HTMLButtonElement).disabled).toBe(false)
  fireEvent.click(cancel)
  await waitFor(() =>
    expect(within(main).queryByText(OUTSIDE_STATUS())).toBeNull(),
  )
})

test('112 SA112.8: with several builds the status stays prepare-scanned-many, and picking one that can start brings the options back', async () => {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([OUTSIDE(), build({ title: 'Qwen 3 8B', family: 'qwen3-8b' })]),
  })
  await within(main).findByText(en('prepare-scanned-many', '2'))
  expect(within(main).getByText(en('prepare-outside-catalog'))).toBeDefined()
  expect(
    within(main).queryByRole('switch', { name: en('prepare-mtp') }),
  ).toBeNull()
  expect(
    within(main).queryByRole('button', { name: en('prepare-start') }),
    'Prepare absent with the outside build picked',
  ).toBeNull()
  const pick = within(main)
    .getAllByRole('radio')
    .find((r) => r.closest('label')?.textContent?.includes('Qwen 3 8B'))!
  pick.focus()
  fireEvent.click(pick)
  await within(main).findByRole('switch', { name: en('prepare-mtp') })
  expect(within(main).queryByText(en('prepare-outside-catalog'))).toBeNull()
  expect(within(main).getByLabelText(en('prepare-name'))).toBeDefined()
  // 113 RA113.4: Prepare is back, enabled, and the focus stays on the radio picked.
  const start = startOf(main)
  expect(start.getAttribute('aria-disabled')).not.toBe('true')
  const second = within(main)
    .getAllByRole('radio')
    .find((r) => r.closest('label')?.textContent?.includes('Qwen 3 8B'))!
  expect(document.activeElement).toBe(second)
  // Picking the outside build takes it away again.
  const first = within(main)
    .getAllByRole('radio')
    .find((r) => r.closest('label')?.textContent?.includes('Qwen 3 27B'))!
  first.focus()
  fireEvent.click(first)
  await within(main).findByText(en('prepare-outside-catalog'))
  expect(
    within(main).queryByRole('button', { name: en('prepare-start') }),
  ).toBeNull()
  expect(document.activeElement).toBe(first)
})

test("112 SA112.6 (guard): a build with missing files keeps today's card: prepare-scanned, prepare-custom, the missing notice", async () => {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([
        build({
          custom: true,
          canStart: false,
          files: [MODEL],
          missing: [SHARD],
        }),
      ]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(within(main).getByText(en('prepare-custom'))).toBeDefined()
  expect(within(main).getByText(en('prepare-missing', '1'))).toBeDefined()
  expect(within(main).queryByText(en('prepare-outside-catalog'))).toBeNull()
  expect(
    within(main).getByRole('switch', { name: en('prepare-mtp') }),
  ).toBeDefined()
})

test("112 SA112.6 (guard): a non-custom build that cannot start keeps today's card with prepare-cannot-start and its options", async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ custom: false, canStart: false })]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(within(main).getByText(en('prepare-cannot-start'))).toBeDefined()
  expect(within(main).queryByText(en('prepare-outside-catalog'))).toBeNull()
  expect(
    within(main).getByRole('switch', { name: en('prepare-mtp') }),
  ).toBeDefined()
})

for (const [label, catalog] of [
  ['an empty catalog', []],
  ['no catalog key', ABSENT],
  ['blank and non-string entries only', ['', '  ', 7, null]],
] as const) {
  test(`116 CL116.8: ${label} says prepare-outside-catalog then prepare-outside-catalog-next-none with its link, and no list, no list intro, no names`, async () => {
    const { main } = await outsideCard({}, catalog)
    const first = within(main).getByText(en('prepare-outside-catalog'))
    const inner = first.parentElement!
    expect(Array.from(inner.children).map((c) => c.tagName)).toEqual(['P', 'P'])
    const second = inner.children[1] as HTMLElement
    expect(second.textContent).toBe(en('prepare-outside-catalog-next-none'))
    expect(
      within(second)
        .getByRole('link', { name: en('prepare-models-link') })
        .getAttribute('href'),
    ).toBe('#/profiles/model')
    expect(inner.querySelector('ul')).toBeNull()
    expect(
      within(main).queryByText(en('prepare-outside-catalog-list')),
    ).toBeNull()
  })
}

test('116 CL116.6: blank and non-string entries are dropped and the order kept', async () => {
  const { main } = await outsideCard({}, ['B', '', 5, 'A'])
  const first = within(main).getByText(en('prepare-outside-catalog'))
  expect(
    Array.from(first.parentElement!.querySelectorAll('li')).map(
      (li) => li.textContent,
    ),
  ).toEqual(['B', 'A'])
})

test("116 CL116.7: no list-style: none rule of the card reaches the notice's list: every one names the card's direct child (> ul)", () => {
  const rules = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  ).filter(
    (r) =>
      /^none$/.test((declOf(r.body, 'list-style') ?? '').trim()) &&
      parts(r.selector).some((p) => p.includes('.strata-prepare')),
  )
  expect(
    rules.length,
    'the Found list keeps its no-marker rule',
  ).toBeGreaterThan(0)
  for (const r of rules)
    for (const part of parts(r.selector).filter((p) =>
      p.includes('.strata-prepare'),
    ))
      expect(part, 'scoped to the direct child list').toContain(
        '.strata-prepare > ul',
      )
})
