// Brief 114 (fe/briefs/114-step-33-leftovers.md) part 1, S114.1 and S114.2: a
// Shadow row whose own `name` is '' or missing is labelled `name-unread` (never
// an empty link), still links to its entry by id, and raises the page's
// names-failed line with Read again. Names: `114 S114.n:`.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref, instanceProfileModelHref } from './route.ts'
import {
  en,
  fakeBff,
  quiet,
  reply,
  startAt,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'coder'
const SOURCE = '1ffa699d' // named Qwen3-27B, so only the own name is unread
const SHADOW = '5e6f7a8b'
const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]
const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder' },
  model: { [SOURCE]: 'Qwen3-27B' },
}
const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE], usedBy: [] },
]
const MODELS: ModelProfile[] = [
  {
    id: SOURCE,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [PROFILE],
    model: `/m/${SOURCE}.gguf`,
  },
]

beforeEach(() => startAt(instanceProfileHref(PROFILE)))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The page with one Shadow row whose entry is `entry` (its `name` as the test gives it). */
async function page(entry: Record<string, unknown>) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    modelProfiles: MODELS,
    profileNames: NAMES,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [
          {
            id: SHADOW,
            shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
            keys: 0,
            ...entry,
          },
        ],
        usedBy: [],
        revision: 'r1',
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  await quiet(bff)
  return { bff, main }
}

for (const [label, entry] of [
  ["name ''", { name: '' }],
  ['name missing', {}],
] as const) {
  test(`114 S114.1 and S114.2: a Shadow with ${label} reads name-unread as its link to the entry, and the page raises names-failed with Read again`, async () => {
    const { main } = await page(entry)
    const link = main.querySelector<HTMLAnchorElement>(`#model-${SHADOW}-link`)
    expect(link, 'the row keeps its link by the Shadow id').not.toBeNull()
    expect(link!.textContent, 'never an empty link').toBe(en('name-unread'))
    expect(link!.getAttribute('href')).toBe(
      instanceProfileModelHref(PROFILE, SHADOW),
    )
    expect(
      within(main).getByRole('button', { name: en('read-again') }),
      'the names-failed line offers Read again',
    ).toBeDefined()
    expect(within(main).getByText(en('names-failed'))).toBeDefined()
  })
}

test('114 S114.1 (guard): a Shadow with its own name shows it and raises no names-failed line', async () => {
  const { main } = await page({ name: 'Qwen3-27B_cp01' })
  expect(main.querySelector(`#model-${SHADOW}-link`)?.textContent).toBe(
    'Qwen3-27B_cp01',
  )
  expect(
    within(main).queryByRole('button', { name: en('read-again') }),
  ).toBeNull()
})
