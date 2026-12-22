// Brief 123 (fe/briefs/123-small-leftovers.md), slice 123b: the model profile
// page gives no contradictory advice to a profile with no engine. Names:
// `123b SL123.n:`. SL123.10 (the list's introduction) and the changed words are
// pinned by `1a strings` and by the tests that read `model-profiles-intro`.
// SL123.9 (the room under "Downloaded from") is geometry: the UX check's.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  DOCUMENT_ID,
  ENGINES_TWO,
  before,
  en,
  fakeBff,
  profileDocument,
  quiet,
  reply,
  startAt,
  strataForm,
} from './test/bff.ts'

const ID = DOCUMENT_ID
const NO_ENGINE = { 'llama.cpp': null, strata: null }

beforeEach(() => startAt(`#/profiles/model/${ID}`))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
  localStorage.clear()
})

async function open(extra: Record<string, unknown>) {
  const bff = fakeBff({
    engines: ENGINES_TWO,
    profileNames: { server: {}, instance: {}, model: { [ID]: 'Swift-Qwen4' } },
    modelDocument: () => reply(200, profileDocument(extra)),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    name: en('model-profile-tags'),
  })
  await quiet(bff)
  const usedBy = main.querySelector<HTMLElement>(
    'section[aria-labelledby="model-profile-used-by-title"]',
  )!
  return { main, usedBy }
}

test('123b SL123.7: a profile with no engine and no configuration says only that no instance profile serves it, with no link', async () => {
  const { usedBy } = await open({ forms: NO_ENGINE })
  expect([...usedBy.children].map((c) => c.tagName)).toEqual(['H2', 'P'])
  const intro = usedBy.querySelector('p.intro')
  expect(intro?.textContent).toBe(en('model-profile-used-by-none'))
  expect(usedBy.querySelector('a')).toBeNull()
})

test('123b SL123.7: a profile with one form and no configuration keeps the sentence that sends to Instance profiles', async () => {
  const { usedBy } = await open({
    forms: { 'llama.cpp': null, strata: strataForm() },
  })
  expect(usedBy.querySelector('p.intro')?.textContent).toBe(
    en('model-profile-placement-none', en('nav-instance-profiles')),
  )
  expect(usedBy.querySelector('a')?.getAttribute('href')).toBe(
    '#/profiles/instance',
  )
})

test('123b SL123.7: a profile with no engine and a configuration keeps its table', async () => {
  const { usedBy } = await open({
    forms: NO_ENGINE,
    shadows: [
      {
        profile: 'coder',
        profileName: 'Coder',
        id: '5e6f7a8b',
        name: 'Swift-Qwen4',
      },
    ],
  })
  expect(usedBy.querySelectorAll('table.used-by tbody tr')).toHaveLength(1)
  expect(usedBy.textContent).not.toContain(en('model-profile-used-by-none'))
})

test('123b SL123.8: "Model profiles" in the no-engine Notice links to the list in the same tab, in one span beside the icon', async () => {
  const { main } = await open({ forms: NO_ENGINE })
  const notice = main.querySelector<HTMLElement>('p.notice')!
  expect(notice.textContent).toBe(
    en('model-profile-no-engine-notice', en('nav-model-profiles')),
  )
  const link = within(notice).getByRole('link', {
    name: en('nav-model-profiles'),
  })
  expect(link.getAttribute('href')).toBe('#/profiles/model')
  expect(link.getAttribute('target')).toBeNull()
  // The Notice is a flex row: the icon, then the words and the link together.
  expect([...notice.children].map((c) => c.tagName.toLowerCase())).toEqual([
    'svg',
    'span',
  ])
  expect(link.parentElement).toBe(notice.children[1])
  const expand = within(main).getByRole('button', {
    name: en('cards-expand-all'),
  })
  expect(before(link, expand), 'the link comes before Expand all').toBe(true)
})
