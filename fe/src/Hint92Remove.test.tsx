// Brief 92 (fe/briefs/92-disabled-button-hints.md, section 2, "The Remove of an
// instance", criteria 92.1 to 92.9): the instance page's Remove, switched off
// while the instance runs, shows its reason as a tip on the button instead of a
// line under the row. The tip is the list trash can's (Hint.tsx: useHint,
// HintTip), so the box and its handlers are the same shape. The reason stays
// the Remove's description on a visually hidden element. The test name cites
// the criterion.
//
// Not pinned here (jsdom draws no boxes and applies no sheet): the tip's place
// at 320 px and 1280 px, the Remove's place in the row (92.4a, 92.8), the look
// (92.13). Those are the UX check's (fe/ux/check.js, the designer's).
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { en, fakeBff, quiet, startAt, type Instance } from './test/bff.ts'
import { instanceHref } from './route.ts'

const STOPPED: Instance = {
  id: 'lab',
  engine: 'llama.cpp',
  state: 'inactive',
  port: 9090,
  serverProfile: 'lab',
  removable: true,
}
const RUNNING: Instance = { ...STOPPED, state: 'active' }
const REASON = en('instance-remove-stop-first')

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The instance page of `list[0]`, with its run buttons drawn. */
async function page(list: Instance[] = [RUNNING]) {
  startAt(instanceHref(list[0]!.id))
  const bff = fakeBff({ instances: list })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-stop') })
  return { bff, main }
}

/** The Remove, found by its name: it is switched off, so it is not disabled. */
function removeOf(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('instance-remove') })
}

/** The tip on the page, once it is shown (92.1: it is the Remove's own box's). */
async function tipOf(): Promise<HTMLElement> {
  await waitFor(() =>
    expect(
      document.querySelector('.hint-tip'),
      'the tip is shown',
    ).not.toBeNull(),
  )
  return document.querySelector('.hint-tip') as HTMLElement
}

/** The tip now, or null: no waiting, for the "gone" pins. */
function tipNow(): Element | null {
  return document.querySelector('.hint-tip')
}

// ── 92.1 and 92.2: the tip replaces the line; the reason stays the description

test('92.1: the switched-off Remove of a running instance shows its reason as a tip on hover, the tip the Remove’s next sibling in the box', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  expect(remove.getAttribute('aria-disabled'), 'switched off').toBe('true')
  fireEvent.mouseOver(remove)
  const tip = await tipOf()
  expect(tip.textContent, 'the tip holds the key’s words').toBe(REASON)
  const box = remove.closest('.hint-box')
  expect(box, '92.1: the Remove stands in a hint box').not.toBeNull()
  expect(tip.parentElement, 'the tip is in the Remove’s box').toBe(box)
  expect(
    tip.previousElementSibling,
    'the tip follows the Remove in the box',
  ).toBe(remove)
})

test('92.2: the reason is the Remove’s description, on a visually hidden element with the same id and the same words', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  const id = (remove.getAttribute('aria-describedby') ?? '').trim()
  expect(id, 'the Remove names its reason').not.toBe('')
  const reason = document.getElementById(id)
  expect(reason, 'the description resolves').not.toBeNull()
  expect(reason!.textContent, 'the words of the key').toBe(REASON)
  expect(
    reason!.classList.contains('visually-hidden'),
    '92.2: the reason is visually hidden, not a line',
  ).toBe(true)
})

test('92.2: with no tip open, no visible text of the page carries the reason: the line under the row is gone', async () => {
  const { main } = await page()
  expect(tipNow(), 'no tip at rest').toBeNull()
  const visible = [...main.querySelectorAll('p')].filter(
    (p) => p.textContent === REASON && !p.classList.contains('visually-hidden'),
  )
  expect(visible, '92.2: no visible line holds the reason').toHaveLength(0)
})

test('92.3: the tip is aria-hidden, has no role, and its showing announces nothing: no live region changes', async () => {
  const { bff, main } = await page()
  const remove = removeOf(main)
  // The page's first read settles first: its boot status line arrives about
  // 300 ms after the buttons, so a snapshot before it would count it as news.
  await quiet(bff)
  // Every live region of the page, not one: the run status and the alerts.
  const statuses = () =>
    within(main)
      .queryAllByRole('status')
      .map((el) => el.textContent)
  const before = statuses()
  fireEvent.mouseOver(remove)
  const tip = await tipOf()
  expect(
    tip.getAttribute('aria-hidden'),
    '92.3: the tip is hidden from the tree',
  ).toBe('true')
  expect(tip.getAttribute('role'), '92.15: no tooltip role').toBeNull()
  expect(statuses(), '92.3: the status lines say nothing new').toEqual(before)
})

// ── 92.4: how a pointer-opened tip closes (no Escape for Remove) ─────────

test('92.4: a tip opened by the pointer closes when the pointer leaves the box for the page', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  fireEvent.mouseOver(remove)
  await tipOf()
  fireEvent.mouseOut(remove, { relatedTarget: document.body })
  await waitFor(() => expect(tipNow(), 'the tip is gone').toBeNull())
})

test('92.4: Escape does not close a tip the pointer opened on the Remove (user ruling 2026-12-16: no Escape for Remove)', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  fireEvent.mouseOver(remove)
  await tipOf()
  fireEvent.keyDown(remove, { key: 'Escape' })
  expect(tipNow(), 'the hover tip stays after Escape').not.toBeNull()
})

test('92.4: Escape does not close a tip the keyboard focus opened on the Remove: the focus stays, and so does the tip', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  remove.focus()
  fireEvent.focus(remove)
  await tipOf()
  fireEvent.keyDown(remove, { key: 'Escape' })
  expect(
    tipNow(),
    'the focus tip stays after Escape (92.4: Escape only closes a tap tip)',
  ).not.toBeNull()
  expect(main.contains(document.activeElement), 'the focus did not move').toBe(
    true,
  )
})

test('92.4: a tip opened by focus closes when the focus leaves the Remove', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  fireEvent.focus(remove)
  await tipOf()
  fireEvent.blur(remove)
  await waitFor(() => expect(tipNow(), 'the tip is gone').toBeNull())
})

// ── 92.5: the pointer crosses from the Remove onto its tip ───────────────

test('92.5: the pointer moves from the Remove onto its tip and the tip stays; it closes when the pointer leaves both', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  fireEvent.mouseOver(remove)
  const tip = await tipOf()
  fireEvent.mouseOut(remove, { relatedTarget: tip })
  expect(tipNow(), 'still shown while the pointer is on it').not.toBeNull()
  fireEvent.mouseOut(tip, { relatedTarget: document.body })
  await waitFor(() => expect(tipNow(), 'gone once it leaves both').toBeNull())
})

// ── 92.6: the keyboard ───────────────────────────────────────────────────

test('92.6: the switched-off Remove is focusable, and focus shows the tip; the focus leaving hides it', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  expect(remove.hasAttribute('disabled'), 'it keeps the focus (2.1.1)').toBe(
    false,
  )
  remove.focus()
  fireEvent.focus(remove)
  const tip = await tipOf()
  expect(tip.textContent, 'focus shows the words').toBe(REASON)
  fireEvent.blur(remove)
  await waitFor(() => expect(tipNow(), 'focus left: gone').toBeNull())
})

// ── 92.7: the polled state makes Remove act ──────────────────────────────

test('92.7: when the polled state lets Remove act, an open tip goes with the switch-off and the description; a stopped instance shows no tip on hover; running again brings it back', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await page()
  const remove = removeOf(main)
  fireEvent.mouseOver(remove)
  await tipOf()
  bff.setInstances([STOPPED])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6000)
  })
  await waitFor(() =>
    expect(
      removeOf(main).getAttribute('aria-disabled'),
      'stopped: it acts',
    ).toBeNull(),
  )
  expect(tipNow(), '92.7: the open tip is gone').toBeNull()
  expect(
    removeOf(main).getAttribute('aria-describedby'),
    '92.7: no description',
  ).toBeNull()
  fireEvent.mouseOver(removeOf(main))
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0)
  })
  expect(tipNow(), '92.7: no tip opens on a Remove that acts').toBeNull()
  bff.setInstances([RUNNING])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6000)
  })
  await waitFor(() =>
    expect(
      removeOf(main).getAttribute('aria-disabled'),
      'running: off again',
    ).toBe('true'),
  )
  fireEvent.mouseOver(removeOf(main))
  await tipOf()
})

// ── 92.8 (guard): the Remove keeps its place, the last verb of the row ───

test('92.8: the Remove stays inside the run row, the last verb of it, with the danger class (its box or the Remove itself, the row holds both)', async () => {
  const { main } = await page()
  const row = main.querySelector('.run-actions')
  expect(row, 'the run row').not.toBeNull()
  const remove = removeOf(main)
  expect(row!.contains(remove), 'the Remove is in the row').toBe(true)
  expect(
    remove.classList.contains('run-remove'),
    'drawn as the danger verb',
  ).toBe(true)
  const last = [...row!.querySelectorAll('button')].at(-1)
  expect(last, 'the Remove is the last button of the row').toBe(remove)
})

// ── 92.9: a tap is the touch path; it never acts ─────────────────────────

test('92.9: a tap on the switched-off Remove shows its tip, opens no Confirm and sends nothing', async () => {
  const { bff, main } = await page()
  const remove = removeOf(main)
  fireEvent.click(remove)
  await tipOf()
  expect(main.querySelector('#confirm-cancel'), 'no Confirm opens').toBeNull()
  expect(
    bff.calls.filter((c) => c.method === 'DELETE'),
    'nothing sent',
  ).toHaveLength(0)
})

test('92.9: a second tap keeps the tip shown; a pointer down outside the box hides it', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  fireEvent.click(remove)
  await tipOf()
  fireEvent.click(remove)
  expect(tipNow(), 'the second tap keeps it').not.toBeNull()
  fireEvent.pointerDown(document.body)
  await waitFor(() => expect(tipNow(), 'a tap elsewhere hides it').toBeNull())
})

test('92.9: Escape closes a tip a tap opened', async () => {
  const { main } = await page()
  const remove = removeOf(main)
  fireEvent.click(remove)
  await tipOf()
  fireEvent.keyDown(document, { key: 'Escape' })
  await waitFor(() => expect(tipNow(), 'Escape closes the tap tip').toBeNull())
})

// ── 92.4a and the fallback (user's rule: Escape and a click outside close a tip
// that covers content): the Remove's tip opens at the verb's inline end, where
// it covers nothing, and then Escape keeps it; where that side has no room (320
// px), it falls back below the row over the page's text, and then Escape closes
// it. jsdom lays nothing out: the Remove's rect and the tip's width are stubbed.

describe('92.4a: where the Remove’s tip sits decides what Escape does', () => {
  /** The Remove's rect (its class run-remove), the tip's width, the viewport. */
  function layout(control: { left: number; right: number }, width: number) {
    const rect = (left: number, right: number) => ({
      top: 100,
      bottom: 130,
      left,
      right,
      width: right - left,
      height: 30,
      x: left,
      y: 100,
      toJSON: () => ({}),
    })
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
      function (this: HTMLElement) {
        if (this.classList.contains('run-remove'))
          return rect(control.left, control.right) as DOMRect
        if (this.classList.contains('hint-tip')) return rect(0, 120) as DOMRect
        return rect(0, 0) as DOMRect
      },
    )
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(
      function (this: HTMLElement) {
        return this.classList.contains('hint-tip') ? 120 : 0
      },
    )
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
      function (this: HTMLElement) {
        return this.classList.contains('hint-tip') ? 30 : 0
      },
    )
    vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(width)
    vi.spyOn(window, 'innerHeight', 'get').mockReturnValue(800)
  }

  afterEach(() => {
    vi.restoreAllMocks()
  })

  test('92.4a: the tip at the end (1280 px, room beside the Remove) stays on Escape from a pointer tip', async () => {
    layout({ left: 1000, right: 1100 }, 1280)
    const { main } = await page()
    const remove = removeOf(main)
    fireEvent.mouseOver(remove)
    await tipOf()
    fireEvent.keyDown(remove, { key: 'Escape' })
    expect(
      tipNow(),
      'the end tip covers nothing: Escape keeps it',
    ).not.toBeNull()
  })

  test('92.4a: the tip falls back below the row (320 px, no room at the end) and Escape closes a pointer tip', async () => {
    layout({ left: 200, right: 310 }, 320)
    const { main } = await page()
    const remove = removeOf(main)
    fireEvent.mouseOver(remove)
    await tipOf()
    fireEvent.keyDown(remove, { key: 'Escape' })
    await waitFor(() =>
      expect(
        tipNow(),
        'the fallback tip covers content: Escape closes it',
      ).toBeNull(),
    )
  })

  test('92.4a: the tip falls back below the row (320 px) and Escape closes a keyboard focus tip', async () => {
    layout({ left: 200, right: 310 }, 320)
    const { main } = await page()
    const remove = removeOf(main)
    remove.focus()
    fireEvent.focus(remove)
    await tipOf()
    fireEvent.keyDown(remove, { key: 'Escape' })
    await waitFor(() =>
      expect(tipNow(), 'the fallback focus tip: Escape closes it').toBeNull(),
    )
  })

  test('92.4a: the fallback tip (320 px) closes on a pointerdown outside the box', async () => {
    layout({ left: 200, right: 310 }, 320)
    const { main } = await page()
    const remove = removeOf(main)
    fireEvent.mouseOver(remove)
    await tipOf()
    fireEvent.pointerDown(document.body)
    await waitFor(() =>
      expect(tipNow(), 'a click outside closes the fallback tip').toBeNull(),
    )
  })
})
