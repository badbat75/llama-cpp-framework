// PLAN step 31 "Unpinned": two behaviours the Shadows slice left unpinned, pinned
// as the code does them today (no behaviour change): (a) a configuration row with
// no `shadowOf` key (an older bff), (b) the entry summary of a non-Shadow entry
// while the model profile names are still unread.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref, instanceProfileModelHref } from './route.ts'
import {
  fakeBff,
  en,
  held,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'coder'
const SOURCE = '1ffa699d' // named Qwen3-27B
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

beforeEach(() => startAt(''))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The page's read of PROFILE: one entry keyed by its model id, no `shadowOf`, no name. */
function bareDoc(): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [{ id: SOURCE, keys: 0 }],
    usedBy: [],
    revision: 'r1',
  }
}

test('31 (a): a configuration row with no shadowOf key is named and linked by its model id through the names store, as an entry of the model', async () => {
  startAt(instanceProfileHref(PROFILE))
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    modelProfiles: MODELS,
    profileNames: NAMES,
    instanceProfile: () => reply(200, bareDoc()),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  const link = main.querySelector<HTMLAnchorElement>(`#model-${SOURCE}-link`)
  expect(link, 'the row is keyed by the model id').not.toBeNull()
  expect(link!.textContent, 'its label is the model profile name').toBe(
    'Qwen3-27B',
  )
  expect(link!.getAttribute('href')).toBe(
    instanceProfileModelHref(PROFILE, SOURCE),
  )
  const row = link!.closest('tr')!
  expect(text(row)).toContain('Model: Qwen3-27B')
  expect(
    row.querySelector(`#model-${SOURCE}-minus`),
    'the row keeps its minus',
  ).not.toBeNull()
  expect(
    within(main).queryByRole('button', { name: en('read-again') }),
    'no names-failed line: the name is read',
  ).toBeNull()
})

/** The entry page of `entry` while the names read is held; returns the summary reader. */
async function unreadEntry(
  extra: Record<string, unknown>,
  heading: string,
  hash: string,
) {
  startAt(hash)
  const h = held()
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    profileNames: () => h.answer(),
    instanceProfile: () => reply(200, bareDoc()),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          { profile: PROFILE, model: SOURCE, ...extra },
        ),
      ),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: heading })
  await quiet(bff)
  const summary = () =>
    text(main.querySelector('#instance-profile-entry-summary'))
  return { h, bff, main, summary }
}

/** Every blank of the summary reads its id while the names are unread. */
const UNREAD_SUMMARY = `A configuration of ${SOURCE} in the instance profile ${PROFILE}, on the server profile default.`

test('31 (b): the entry summary of a non-Shadow entry while the names are unread names its model, instance profile and server profile by their ids, never empty (as 88.19 does for a Shadow), the heading staying the generic one, and names them once read', async () => {
  const { h, main, bff, summary } = await unreadEntry(
    {},
    'Configuration',
    instanceProfileModelHref(PROFILE, SOURCE),
  )
  expect(summary(), 'the ids stand in for the unread names').toBe(
    UNREAD_SUMMARY,
  )
  expect(summary()).not.toMatch(/of\s+in |profile ,|, ,|profile \./)
  h.resolve(reply(200, NAMES))
  await within(main).findByRole('heading', { level: 1, name: 'Qwen3-27B' })
  await quiet(bff)
  expect(summary()).toBe(
    'A configuration of Qwen3-27B in the instance profile Coder, on the server profile Default.',
  )
})

test('31 (b): the same for a Shadow entry: the original, the instance profile and the server profile by their ids while the names are unread', async () => {
  const SHADOW = '5e6f7a8b'
  const { h, summary, bff } = await unreadEntry(
    {
      name: 'Qwen3-27B_cp01',
      shadowOf: { id: SOURCE, name: null },
    },
    'Qwen3-27B_cp01',
    instanceProfileModelHref(PROFILE, SHADOW),
  )
  expect(summary(), 'the ids stand in for the unread names').toBe(
    UNREAD_SUMMARY,
  )
  h.resolve(reply(200, NAMES))
  await quiet(bff)
  expect(summary()).toBe(
    'A configuration of Qwen3-27B in the instance profile Coder, on the server profile Default.',
  )
})
