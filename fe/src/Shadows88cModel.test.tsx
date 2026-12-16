// Brief 88, slice 88c (fe/briefs/88-shadows.md, criteria 88.22 to 88.24): the
// model profile page says where each Shadow of the model is set, and its Delete
// waits while a Shadow exists. The test name cites the criterion.
//
// Not pinned here (jsdom draws no boxes and applies no sheet): the visible line
// of 88.23 against a floating tip (the UX check's model-profile-shadows state).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  INSTANCES,
  MODEL_PROFILE_ID,
  modelProfileDoc,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const MODEL = MODEL_PROFILE_ID
const MODEL_READ = `/api/profiles/model/${MODEL}`

const PROFILE_NAMES = {
  server: {},
  instance: { coder: 'Coder', edge: 'Edge' },
  model: { [MODEL]: 'Qwen3-27B' },
}

/** One Shadow of the model, as GET /api/profiles/model/{id} lists it (88.22). */
function shadow(
  profile: string,
  profileName: string,
  id: string,
  name: string,
) {
  return { profile, profileName, id, name }
}

const TWO_OF_CODER = [
  shadow('coder', 'Coder', '5e6f7a8b', 'Qwen3-27B'),
  shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01'),
]
const THREE = [...TWO_OF_CODER, shadow('edge', 'Edge', '4a5b6c7d', 'Qwen3-27B')]

beforeEach(() => startAt(`#/profiles/model/${MODEL}`))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page's read of the model, with `shadows` (or none of them when undefined). */
async function page(
  shadows: unknown,
  options: BffOptions = {},
  usedBy: string[] = [],
) {
  const bff = fakeBff({
    instances: INSTANCES,
    profileNames: PROFILE_NAMES,
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc({}, { revision: 'r1', usedBy, shadows }),
        enabled: undefined,
      }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await screen.findByRole('heading', { level: 1, name: MODEL })
  await waitFor(() =>
    expect(main.querySelector('p.intro'), 'the placement note').not.toBeNull(),
  )
  await quiet(bff)
  return { bff, main }
}

function deleteButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('model-profile-delete') })
}

function folded(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

// ── 88.23: Delete waits while a Shadow exists (failure path first) ──────

test('88.23 (92.10: the reason is visually hidden, not a line): a model with Shadows has its Delete disabled, the reason named and described, and a press sends nothing', async () => {
  const { bff, main } = await page(TWO_OF_CODER, {}, ['coder'])
  const del = deleteButton(main)
  expect(del.getAttribute('aria-disabled'), 'Delete is disabled').toBe('true')
  const reason = document.getElementById(
    del.getAttribute('aria-describedby') ?? '',
  )
  expect(reason, 'the Delete is described by its reason').not.toBeNull()
  expect(folded(reason), 'the reason is the brief words').toBe(
    en('model-profile-delete-blocked'),
  )
  expect(
    reason!.classList.contains('visually-hidden'),
    '92.10: the reason is a visually hidden description, not a line of the bar',
  ).toBe(true)
  const lines = [...main.querySelectorAll('p')].filter(
    (p) =>
      p.textContent === en('model-profile-delete-blocked') &&
      !p.classList.contains('visually-hidden'),
  )
  expect(lines, '92.10: no visible line holds the reason').toHaveLength(0)
  fireEvent.click(del)
  await quiet(bff)
  expect(bff.to('DELETE', MODEL_READ), 'nothing sent').toHaveLength(0)
})

test('88.23: a 409 model-profile-assigned on Delete names the words of the Shadows and reads the record again', async () => {
  const { bff, main } = await page([], {
    modelProfileDelete: () =>
      reply(409, { key: 'model-profile-assigned', args: [MODEL, 'Coder'] }),
  })
  const reads = bff.to('GET', MODEL_READ).length
  fireEvent.click(deleteButton(main))
  const group = await within(main).findByRole('group', {
    name: en('model-profile-delete-question', MODEL),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await within(group).findByText(
    en('api-model-profile-assigned', MODEL, 'Coder'),
  )
  await waitFor(() =>
    expect(
      bff.to('GET', MODEL_READ).length,
      'the record is read again after the 409',
    ).toBeGreaterThan(reads),
  )
})

// ── 88.22: the placement note names each Shadow ─────────────────────────

test('88.22: with Shadows the placement note gives one list item per Shadow, in the reply order, each linked to its instance profile', async () => {
  const { main } = await page(THREE, {}, ['coder', 'edge'])
  const link = await waitFor(() => {
    const a = main.querySelector<HTMLAnchorElement>(
      'ul a[href="#/profiles/instance/coder"]',
    )
    expect(a, 'the list links coder').not.toBeNull()
    return a!
  })
  const list = link.closest('ul')!
  expect(
    [...list.querySelectorAll(':scope > li')].map((li) => folded(li)),
    'one item per Shadow, in the order of the reply',
  ).toEqual([
    en('model-profile-shadows-item', 'Coder', 'Qwen3-27B'),
    en('model-profile-shadows-item', 'Coder', 'Qwen3-27B_cp01'),
    en('model-profile-shadows-item', 'Edge', 'Qwen3-27B'),
  ])
  expect(folded(main.querySelector('p.intro'))).toContain(
    en('model-profile-placement-elsewhere'),
  )
})

test('88.22: with no Shadow the placement note says no instance profile serves the model and links the instance profiles list', async () => {
  const { main } = await page([], {}, [])
  expect(folded(main.querySelector('p.intro'))).toBe(
    en('model-profile-placement-none', en('nav-instance-profiles')),
  )
  expect(main.querySelector('p.intro a')?.getAttribute('href')).toBe(
    '#/profiles/instance',
  )
})

test('88.22: a reply with no shadows (an older bff) reads as no Shadow and the page still renders', async () => {
  const { main } = await page(undefined, {}, [])
  expect(folded(main.querySelector('p.intro'))).toBe(
    en('model-profile-placement-none', en('nav-instance-profiles')),
  )
})

test('88.22: the placement note is not a list when no Shadow exists', async () => {
  const { main } = await page([], {}, [])
  expect(
    main.querySelector('p.intro + ul, p.intro ~ ul'),
    'no list under the note',
  ).toBeNull()
})
