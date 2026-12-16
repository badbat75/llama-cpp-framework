// Brief 85, part B (slice 85b, fe/briefs/85-duplicate-entry.md, criterion 85.6):
// the entry page has no copy control, its hint links to the list instead. The
// Duplicate became "Add another Shadow" (brief 88, slice 88b, pinned in
// Shadows88b.test.tsx); this test's positive control now looks for that button.
// The test name cites the criterion.
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref, instanceProfileModelHref } from './route.ts'
import {
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  navigate,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
/** The original model the Shadow serves, and its name in the names store. */
const SOURCE = '1ffa699d'
const SOURCE_NAME = 'Qwen3-27B'
/** The Shadow of SOURCE the page lists, and the entry page addresses (88.14). */
const SHADOW = '5e6f7a8b'
const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Office' },
  model: { [SOURCE]: SOURCE_NAME },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE], usedBy: [] },
]

/** The page's read: the profile holds the Shadow of SOURCE, over `over`. */
function doc(over: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [
      {
        id: SHADOW,
        name: SOURCE_NAME,
        shadowOf: { id: SOURCE, name: SOURCE_NAME },
        keys: 0,
      },
    ],
    usedBy: [],
    revision: 'r1',
    ...over,
  }
}

beforeEach(() => startAt(instanceProfileHref(PROFILE)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page on the profile, quiet. */
function fixture(options: BffOptions) {
  return fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc()),
    serverProfiles: SERVERS,
    profileNames: NAMES,
    ...options,
  })
}

async function loaded(options: BffOptions = {}) {
  const bff = fixture({
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          {
            profile: PROFILE,
            model: SOURCE,
            name: SOURCE_NAME,
            shadowOf: { id: SOURCE, name: SOURCE_NAME },
          },
        ),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  return { bff, main }
}

/** The "Add another Shadow of" button of the row, by its accessible name (88.12). */
function addAnotherButton(main: HTMLElement, name = SOURCE_NAME): HTMLElement {
  return within(main).getByRole('button', {
    name: en('instance-profile-shadow-another-row', name),
  })
}

test('85.6: the entry page has no Duplicate: its hint links to the list instead', async () => {
  const { main, bff } = await loaded()
  // The positive control: the list page has the "Add another Shadow of" button
  // this test then looks for on the entry page (88.12 replaces the Duplicate).
  addAnotherButton(main)
  navigate(instanceProfileModelHref(PROFILE, SHADOW))
  // The entry page's split paragraph is the one this test reads; its h1 is
  // 88.19's own pin, not this test's.
  await waitFor(() =>
    expect(
      document.getElementById('instance-profile-entry-split'),
    ).not.toBeNull(),
  )
  await quiet(bff)
  const split = document.getElementById('instance-profile-entry-split')
  expect(split, 'the entry page shows its split paragraph').not.toBeNull()
  expect(
    split?.textContent ?? '',
    'the hint names the list, where Add another Shadow is (88.20)',
  ).toContain(en('instance-profile-entry-duplicate-hint', 'Office'))
  expect(
    split?.querySelector(`a[href="${instanceProfileHref(PROFILE)}"]`),
    'the hint links the list',
  ).not.toBeNull()
  expect(
    within(main).queryByRole('button', {
      name: en('instance-profile-shadow-another-row', SOURCE_NAME),
    }),
    'no Add another Shadow on the entry page',
  ).toBeNull()
})
