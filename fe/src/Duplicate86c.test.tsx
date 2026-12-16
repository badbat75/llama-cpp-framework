// Brief 86, part C (fe/briefs/86-instance-profile-follow-ups.md, criterion 86.16):
// an entry page opened plainly has an empty status slot right before its Summary.
// The other criteria of this file were retired by brief 88 (slice 88b: the
// Duplicate, its unlisted row and its arrival line are gone). The test name cites
// the criterion.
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
  fakeBff,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  type InstanceProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
/** The listed model the tests duplicate, and its name in the names store. */
const SOURCE = '1ffa699d'
const SOURCE_NAME = 'Qwen3-27B'
/** A second listed model, for the other row's Duplicate of 86.15. */
const OTHER = '3c8d52be'
const OTHER_NAME = 'Gemma3-4B'
const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Office' },
  model: { [SOURCE]: SOURCE_NAME, [OTHER]: OTHER_NAME },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE, OTHER], usedBy: [] },
]

/** The page's read: the profile lists SOURCE and OTHER. */
function doc(): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [
      { id: SOURCE, keys: 0 },
      { id: OTHER, keys: 0 },
    ],
    usedBy: [],
    revision: 'r1',
  }
}

beforeEach(() => startAt(instanceProfileHref(PROFILE)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

test('86.16: a plain open of an entry page has an empty status slot right before the Summary', async () => {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc()),
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          { profile: PROFILE, server: 'default' },
        ),
      ),
  })
  startAt(instanceProfileModelHref(PROFILE, SOURCE))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: SOURCE_NAME })
  await waitFor(() =>
    expect(
      document.getElementById('instance-profile-entry-summary'),
    ).not.toBeNull(),
  )
  await quiet(bff)
  const summary = document.getElementById('instance-profile-entry-summary')!
  const slot = summary.previousElementSibling as HTMLElement | null
  expect(slot, 'a slot comes right before the Summary').not.toBeNull()
  expect(slot!.getAttribute('role'), 'the slot is a status').toBe('status')
  expect(slot!.children, 'the slot holds no notice').toHaveLength(0)
  expect(slot!.textContent, 'the slot is empty').toBe('')
})
