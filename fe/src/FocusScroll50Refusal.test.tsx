// CM7g (brief 50, the designer's open note): after ANY refused save at 320 x 568,
// the focused control and its error line end above the Save bar's top minus
// --space-3. This page test drives a 422 that names an n-gram field of the model
// profile page: the focus must go through the Save-bar measure of focusControl
// (formFocus.ts), so the page scrolls by the overlap. jsdom draws no boxes, so
// the rects are stubbed by element: the bar at 500, the field ending at 560, its
// control at 480 (--space-3 is 12px, so the overlap is 560 - 488 = 72).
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
import strings from './strings/en_US.json'
import { fieldId } from './ModelProfileCards.tsx'
import {
  type BffOptions,
  MODEL_PROFILE_ID,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
} from './test/bff.ts'

const NMATCH = 'spec-ngram-mod-n-match'
const CONTROL_ID = `${fieldId(NMATCH)}-control`

function rect(top: number, bottom: number): DOMRect {
  return {
    top,
    bottom,
    left: 0,
    right: 100,
    width: 100,
    height: bottom - top,
    x: 0,
    y: top,
    toJSON() {},
  } as DOMRect
}

let scrollBy: ReturnType<typeof vi.fn>

beforeEach(() => {
  document.documentElement.style.setProperty('--space-3', '12px')
  scrollBy = vi.fn()
  window.scrollBy = scrollBy as unknown as typeof window.scrollBy
  startAt(`#/profiles/model/${MODEL_PROFILE_ID}`)
})

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
  document.documentElement.style.removeProperty('--space-3')
  startAt('')
})

test('CM7g (page, n-gram 422): a refusal naming an n-gram field scrolls the page so its error line clears the Save bar', async () => {
  fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'spec-type': 'ngram-mod', [NMATCH]: '101' },
          { revision: 'r1' },
        ),
      ),
    modelProfileSave: () =>
      reply(422, {
        key: 'not-one-of',
        args: [NMATCH, 'weird', 'ok'],
        field: NMATCH,
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(
      document.getElementById(CONTROL_ID),
      'the n-match control',
    ).not.toBeNull(),
  )
  const control = document.getElementById(CONTROL_ID)!
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      if (this.classList.contains('save-bar')) return rect(500, 560)
      if (this.classList.contains('field') && this.contains(control))
        return rect(472, 560)
      if (this === control) return rect(480, 500)
      return rect(0, 0)
    },
  )
  fireEvent.change(control, { target: { value: '102' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(document.activeElement).toBe(control))
  expect(
    scrollBy.mock.calls.map(
      (args: unknown[]) => (args[0] as ScrollToOptions).top,
    ),
    'scrolled by the overlap above the bar',
  ).toEqual([72])
})

// CM7g (designer's UX run, PLAN case): the three n-gram refusal paths that still
// called a plain .focus(). Each must reach focusControl, so the field's
// scrollIntoView({block:'nearest'}) and the Save-bar measure run (72 px above
// the bar, as in the test above). The focused element is the one the page
// focused, read as document.activeElement when the rects are asked.
const S = (key: string, ...args: string[]): string =>
  (strings as Record<string, string>)[key]!.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )

/** The model profile page with `values` read and the Speculative card open. */
async function speculativePage(
  values: Record<string, string>,
  options: BffOptions = {},
) {
  startAt(`#/profiles/model/${MODEL_PROFILE_ID}`)
  fakeBff({
    modelProfile: () => reply(200, modelProfileDoc(values, { revision: 'r1' })),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  const heading = await within(main).findByRole('heading', {
    level: 3,
    name: en('model-profile-speculative-decoding'),
  })
  const toggle = heading.querySelector('button')!
  if (toggle.getAttribute('aria-expanded') === 'false') fireEvent.click(toggle)
  await within(main).findByRole('group', { name: 'ngram-mod' })
  return main
}

/** The In use checkbox of an n-gram group (`draft with <type>`). */
function boxOf(main: HTMLElement, type: string): HTMLInputElement {
  return within(
    within(within(main).getByRole('group', { name: type })).getByRole('group', {
      name: S('model-profile-ngram-in-use'),
    }),
  ).getByRole('checkbox', {
    name: S('model-profile-ngram-use-toggle', type),
  }) as HTMLInputElement
}

/** Stubs the rects by what holds the focus at measure time: the bar at 500, the
 *  focused element's field ending at 560, the focused element at 480. Also spies
 *  on scrollIntoView and window.scrollBy. */
function stubFocusedLayout() {
  const scrollBy = vi.fn()
  window.scrollBy = scrollBy as unknown as typeof window.scrollBy
  const intoView = vi.fn()
  Element.prototype.scrollIntoView = intoView
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      const focused = document.activeElement
      if (this.classList.contains('save-bar')) return rect(500, 560)
      if (focused !== null && this === focused) return rect(480, 500)
      if (
        focused !== null &&
        this.classList.contains('field') &&
        this.contains(focused)
      )
        return rect(472, 560)
      return rect(0, 0)
    },
  )
  return { scrollBy, intoView }
}

test('CM7g (page, spec-type 422): a refusal of spec-type focuses its box through focusControl, scrolling the field into view and above the Save bar', async () => {
  const main = await speculativePage(
    { 'spec-type': 'ngram-mod' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['spec-type', 'ngram-foo', 'ngram-mod'],
          field: 'spec-type',
        }),
    },
  )
  const { scrollBy, intoView } = stubFocusedLayout()
  fireEvent.change(document.getElementById(`${fieldId('temp')}-control`)!, {
    target: { value: '0.5' },
  })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(
      document.activeElement?.closest('.field') ?? null,
      'the box',
    ).not.toBeNull(),
  )
  expect(intoView, 'the field scrolled into view').toHaveBeenCalledWith({
    block: 'nearest',
  })
  expect(
    scrollBy.mock.calls.map(
      (args: unknown[]) => (args[0] as ScrollToOptions).top,
    ),
    'scrolled by the overlap above the bar',
  ).toEqual([72])
})

test('CM7g (page, unticked group, check before Save): a failing field of an unticked n-gram group focuses its box through focusControl, scrolling it above the Save bar', async () => {
  const main = await speculativePage({
    'spec-type': 'ngram-mod',
    'spec-ngram-mod-n-min': '2',
  })
  fireEvent.change(
    document.getElementById(`${fieldId('spec-ngram-mod-n-min')}-control`)!,
    { target: { value: '2000' } },
  )
  fireEvent.click(boxOf(main, 'ngram-mod'))
  const { scrollBy, intoView } = stubFocusedLayout()
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(document.activeElement).toBe(boxOf(main, 'ngram-mod')),
  )
  expect(intoView, 'the box scrolled into view').toHaveBeenCalledWith({
    block: 'nearest',
  })
  expect(
    scrollBy.mock.calls.map(
      (args: unknown[]) => (args[0] as ScrollToOptions).top,
    ),
    'scrolled by the overlap above the bar',
  ).toEqual([72])
})

test('CM7g (page, unticked group, 422): a refusal of a field of an unticked n-gram group focuses its box through focusControl, scrolling it above the Save bar', async () => {
  const main = await speculativePage(
    { 'spec-type': 'ngram-simple', 'spec-ngram-mod-n-match': '101' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['spec-ngram-mod-n-match', 'weird', 'ok'],
          field: 'spec-ngram-mod-n-match',
        }),
    },
  )
  const { scrollBy, intoView } = stubFocusedLayout()
  fireEvent.change(document.getElementById(`${fieldId('temp')}-control`)!, {
    target: { value: '0.5' },
  })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(document.activeElement).toBe(boxOf(main, 'ngram-mod')),
  )
  expect(intoView, 'the box scrolled into view').toHaveBeenCalledWith({
    block: 'nearest',
  })
  expect(
    scrollBy.mock.calls.map(
      (args: unknown[]) => (args[0] as ScrollToOptions).top,
    ),
    'scrolled by the overlap above the bar',
  ).toEqual([72])
})
