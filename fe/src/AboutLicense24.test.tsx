// Brief 24 (fe/briefs/24-ux-audit.md, section 6, LIC2): the About page's list
// gains two rows after the operating system: License (a link to the FSF's AGPL
// page) and Source code (a link to the repository), each link named by its
// visible text and opening in a new tab; both only when the versions read
// succeeded. `en_US.json` gains exactly four keys.
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  NODE,
  VERSION_HOST,
  deferred,
  en,
  fakeBff,
  navigate,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

async function open(over: BffOptions = {}) {
  fakeBff({ version: VERSION_HOST, node: NODE, ...over })
  render(<App />)
  navigate('#/about')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('about-title'),
  })
  return main
}

const rowsOf = (main: HTMLElement): [string, HTMLElement][] =>
  [...main.querySelectorAll('dl.assets dt')].map((dt) => [
    (dt.textContent ?? '').trim(),
    dt.nextElementSibling as HTMLElement,
  ])

const LICENSE_URL = 'https://www.gnu.org/licenses/agpl-3.0.html'
const SOURCE_URL = 'https://github.com/badbat75/private-ai-framework'

test('24 LIC2.1: License then Source code follow the operating system row, in that order', async () => {
  const main = await open()
  await within(main).findByText(VERSION_HOST.version as string)
  const terms = rowsOf(main).map(([term]) => term)
  const os = terms.indexOf(en('system-os'))
  expect(os, 'the OS row is there').toBeGreaterThanOrEqual(0)
  expect(terms.slice(os + 1)).toEqual([en('about-license'), en('about-source')])
})

test('24 LIC2.3: each value is one link whose text is its visible name, to the FSF page and to the repository, opening in a new tab with noopener noreferrer', async () => {
  const main = await open()
  await within(main).findByText(VERSION_HOST.version as string)
  const rows = new Map(rowsOf(main))
  for (const [term, text, href] of [
    [en('about-license'), en('about-license-name'), LICENSE_URL],
    [en('about-source'), en('about-source-link'), SOURCE_URL],
  ] as const) {
    const link = rows.get(term)!.querySelector('a')
    expect(link, `${term}: a link`).not.toBeNull()
    expect(link!.textContent, `${term}: its text`).toBe(text)
    expect(link!.getAttribute('href'), `${term}: its href`).toBe(href)
    expect(link!.getAttribute('target'), `${term}: a new tab`).toBe('_blank')
    expect(
      (link!.getAttribute('rel') ?? '').split(/\s+/).sort(),
      `${term}: no opener, no referrer`,
    ).toEqual(['noopener', 'noreferrer'])
    expect(
      within(main).getByRole('link', { name: text }),
      `${term}: named by its visible text`,
    ).toBe(link)
  }
})

test('24 LIC2.1: the rows are absent while the read is open and after a failed read, which keeps its one sentence', async () => {
  const gate = deferred()
  const loading = await open({ version: () => gate.promise })
  expect(within(loading).queryAllByRole('link')).toHaveLength(0)
  expect(within(loading).queryAllByText(en('about-license'))).toHaveLength(0)
  cleanup()
  startAt('#/')
  const failed = await open({
    version: () => reply(500, { key: 'client-other', args: [] }),
  })
  await within(failed).findByText(en('about-failed'))
  expect(within(failed).queryAllByText(en('about-license'))).toHaveLength(0)
  expect(within(failed).queryAllByText(en('about-source'))).toHaveLength(0)
  expect(within(failed).queryAllByRole('link')).toHaveLength(0)
  await waitFor(() => expect(failed.querySelector('dl')).toBeNull())
})

test('24 LIC2.2: en_US.json holds the four keys of LIC2 with the English of the brief and no other about-license or about-source key', () => {
  const table: Record<string, string> = strings
  const want: [string, string][] = [
    ['about-license', 'License'],
    ['about-license-name', 'GNU AGPL v3 or later'],
    ['about-source', 'Source code'],
    ['about-source-link', 'github.com/badbat75/private-ai-framework'],
  ]
  expect(
    want.filter(([key, text]) => table[key] !== text).map(([key]) => key),
    'keys missing or with other text',
  ).toEqual([])
  expect(
    Object.keys(table)
      .filter((k) => /^about-(license|source)/.test(k))
      .sort(),
  ).toEqual(want.map(([k]) => k).sort())
})
