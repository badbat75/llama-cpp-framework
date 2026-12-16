// Brief 92 (fe/briefs/92-disabled-button-hints.md, section 2, "Touch and the
// model profile's Delete", criteria 92.9 to 92.11, and 92.4b for the page's
// bar): the model profile page's Delete, when configurations still list the
// model (the Shadows), shows its reason as a tip on the Delete instead of a line
// of the Save bar. The reason stays the Delete's description on a visually
// hidden paragraph with the same id. The names-failed branch keeps its visible
// status line (92.11). The test name cites the criterion.
//
// The tests marked "guard" pin what SaveBar already does (the tip on hover, its
// Escape and its pointer-down dismiss); they are green the day they are written,
// and say so in the brief's review. Not pinned here (jsdom draws no boxes): the
// Configurations note's place at 320 px, and the tip's look (the UX check).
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

const MODEL = MODEL_PROFILE_ID
const MODEL_READ = `/api/profiles/model/${MODEL}`
const REASON = en('model-profile-delete-blocked')

const PROFILE_NAMES = {
  server: {},
  instance: { coder: 'Coder', edge: 'Edge' },
  model: { [MODEL]: 'Qwen3-27B' },
}

/** Two Shadows of the model, both in the instance profile `coder`. */
const TWO = [
  { profile: 'coder', profileName: 'Coder', id: '5e6f7a8b', name: 'Qwen3-27B' },
  {
    profile: 'coder',
    profileName: 'Coder',
    id: '9c0d1e2f',
    name: 'Qwen3-27B_cp01',
  },
]

beforeEach(() => startAt(`#/profiles/model/${MODEL}`))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page of the model, read with `doc` (the Shadows of `TWO` by default). */
async function page(
  options: BffOptions = {},
  doc: Record<string, unknown> = {},
) {
  const bff = fakeBff({
    instances: INSTANCES,
    profileNames: PROFILE_NAMES,
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc(
          {},
          { revision: 'r1', usedBy: [], shadows: TWO, ...doc },
        ),
        enabled: undefined,
      }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  // The h1 is the model's name, or its id when the names did not load (92.11).
  await screen.findByRole('heading', { level: 1 })
  await waitFor(() =>
    expect(main.querySelector('p.intro'), 'the placement note').not.toBeNull(),
  )
  await quiet(bff)
  return { bff, main }
}

function deleteOf(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('model-profile-delete') })
}

/** The tip of the Delete's box, once it is shown. */
async function tipOf(del: HTMLElement): Promise<HTMLElement> {
  const box = del.closest('.hint-box')
  expect(
    box,
    '22 D4.13: the Delete stands in the box that owns the tip',
  ).not.toBeNull()
  await waitFor(() =>
    expect(box!.querySelector('.hint-tip'), 'the tip is shown').not.toBeNull(),
  )
  return box!.querySelector('.hint-tip') as HTMLElement
}

function tipNow(del: HTMLElement): Element | null {
  return del.closest('.hint-box')?.querySelector('.hint-tip') ?? null
}

// ── 92.10: the reason is no visible line of the bar ──────────────────────

test('92.10: a model with configurations shows no visible line of its reason in the Save bar', async () => {
  const { main } = await page()
  expect(deleteOf(main).getAttribute('aria-disabled'), 'switched off').toBe(
    'true',
  )
  const visible = [...main.querySelectorAll('p')].filter(
    (p) => p.textContent === REASON && !p.classList.contains('visually-hidden'),
  )
  expect(visible, '92.10: no visible paragraph holds the reason').toHaveLength(
    0,
  )
})

test('92.10: the Delete is described by a visually hidden paragraph with the id model-profile-delete-blocked and the brief’s words', async () => {
  const { main } = await page()
  const del = deleteOf(main)
  expect(del.getAttribute('aria-describedby'), 'the id the Delete names').toBe(
    'model-profile-delete-blocked',
  )
  const reason = document.getElementById('model-profile-delete-blocked')
  expect(reason, 'the description resolves').not.toBeNull()
  expect(reason!.textContent, 'the words of the key').toBe(REASON)
  expect(
    reason!.classList.contains('visually-hidden'),
    '92.10: the paragraph is visually hidden, not a line',
  ).toBe(true)
})

test('92.10: hovering the Delete shows the same words as its tip, the tip the Delete’s next sibling in the box', async () => {
  const { main } = await page()
  const del = deleteOf(main)
  fireEvent.mouseOver(del)
  const tip = await tipOf(del)
  expect(tip.textContent, 'the tip holds the key’s words').toBe(REASON)
  expect(tip.previousElementSibling, 'the tip follows the Delete').toBe(del)
})

// ── 92.9: a tap shows the tip and does nothing else ──────────────────────

test('92.9: a tap on the switched-off Delete shows its tip, opens no confirm and sends nothing', async () => {
  const { bff, main } = await page()
  const del = deleteOf(main)
  fireEvent.click(del)
  await tipOf(del)
  expect(
    main.querySelector('#model-profile-delete-confirm'),
    'no confirm opens',
  ).toBeNull()
  expect(bff.to('DELETE', MODEL_READ), 'nothing sent').toHaveLength(0)
})

// ── 92.4b: the page's tip closes with Escape and a pointer down outside ──

test('92.4b (guard): Escape closes the page Delete’s hover tip', async () => {
  const { main } = await page()
  const del = deleteOf(main)
  fireEvent.mouseOver(del)
  await tipOf(del)
  fireEvent.keyDown(del, { key: 'Escape' })
  await waitFor(() => expect(tipNow(del), 'Escape closes it').toBeNull())
})

test('92.4b (guard): a pointer down outside the box closes the page Delete’s hover tip', async () => {
  const { main } = await page()
  const del = deleteOf(main)
  fireEvent.mouseOver(del)
  await tipOf(del)
  fireEvent.pointerDown(document.body)
  await waitFor(() =>
    expect(tipNow(del), 'a click outside closes it').toBeNull(),
  )
})

// ── 92.11: the names-failed branch keeps its visible status line ─────────

test('92.11 (guard): when the names did not load, the Delete is described by the page’s visible status line, not a hidden paragraph', async () => {
  const { main } = await page({}, { name: null })
  const del = deleteOf(main)
  const id = del.getAttribute('aria-describedby') ?? ''
  expect(id, 'the Delete names a description').not.toBe('')
  const line = document.getElementById(id)
  expect(line, 'the description resolves').not.toBeNull()
  expect(
    line!.classList.contains('visually-hidden'),
    'a visible status line',
  ).toBe(false)
  expect(line!.textContent, 'the names-failed words').toBe(en('names-failed'))
})
