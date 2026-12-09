// Brief 50 (CM7f review, the designer's check50c): focusControl, after its
// scrolls and the focus, scrolls the page so the field that holds the refusal's
// error line clears the Save bar by --space-3 (the Save bar grew with the alert
// and the scroll padding did not). Unit test: the rects are mocked, scrollBy is
// spied, and --space-3 is 12px, set inline on the root and read through
// getComputedStyle by the code.
//
// The Save bar grows two frames after the focus (a network read adds the
// models-folder count line), so the field grows after focusControl returned.
// jsdom has no ResizeObserver: the tests stub window.ResizeObserver with a fake
// whose callback they fire by hand. After a growth the rects are the post-scroll
// ones: each scroll moves every rect up by the scrolled distance.
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { focusControl } from './formFocus.ts'

const SPACE_3 = 12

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

/** A picker's field with its control and error line, and the Save bar, laid
 *  out by the rects the test gives (the page's y, the viewport at rest). */
function layout(controlTop: number, fieldBottom: number, barTop: number) {
  document.body.innerHTML = `
    <main>
      <div class="source-picker">
        <div class="field">
          <input id="pick" />
          <p class="field-error">Pick a file.</p>
        </div>
      </div>
    </main>
    <div class="save-bar"></div>`
  const control = document.getElementById('pick')!
  const field = control.closest('.field')!
  const bar = document.querySelector('.save-bar')!
  vi.spyOn(control, 'getBoundingClientRect').mockReturnValue(
    rect(controlTop, controlTop + 20),
  )
  vi.spyOn(field, 'getBoundingClientRect').mockReturnValue(
    rect(controlTop - 8, fieldBottom),
  )
  vi.spyOn(bar, 'getBoundingClientRect').mockReturnValue(
    rect(barTop, barTop + 60),
  )
  return control as HTMLInputElement
}

/** The field has grown by the network read: the control and the field's rects
 *  become the given ones (the post-scroll positions), the bar stays where it is. */
function grow(
  control: HTMLInputElement,
  controlTop: number,
  fieldBottom: number,
) {
  const field = control.closest('.field')!
  vi.mocked(control.getBoundingClientRect).mockReturnValue(
    rect(controlTop, controlTop + 20),
  )
  vi.mocked(field.getBoundingClientRect).mockReturnValue(
    rect(controlTop - 8, fieldBottom),
  )
}

/** The vertical distances of the window.scrollBy calls, in order. */
function scrolledBy(spy: ReturnType<typeof vi.fn>): number[] {
  return spy.mock.calls.map((args: unknown[]) => {
    const first = args[0]
    if (typeof first === 'object' && first !== null)
      return (first as ScrollToOptions).top ?? 0
    return Number(args[1] ?? 0)
  })
}

interface FakeObserver {
  callback: ResizeObserverCallback
  observe: ReturnType<typeof vi.fn>
  disconnect: ReturnType<typeof vi.fn>
  /** Runs the observer's callback, as the browser does after a size change. */
  fire(): void
}

/** Stubs window.ResizeObserver with a fake that records every observer made. */
function stubResizeObserver(): FakeObserver[] {
  const made: FakeObserver[] = []
  class FakeResizeObserver {
    observe = vi.fn()
    disconnect = vi.fn()
    constructor(callback: ResizeObserverCallback) {
      made.push({
        callback,
        observe: this.observe,
        disconnect: this.disconnect,
        fire: () => {
          callback([], this as unknown as ResizeObserver)
        },
      })
    }
  }
  window.ResizeObserver = FakeResizeObserver as unknown as typeof ResizeObserver
  return made
}

let scrollBy: ReturnType<typeof vi.fn>
let scrollIntoView: typeof Element.prototype.scrollIntoView
let observers: FakeObserver[]
let savedResizeObserver: typeof ResizeObserver | undefined

beforeEach(() => {
  document.documentElement.style.setProperty('--space-3', `${SPACE_3}px`)
  scrollBy = vi.fn()
  window.scrollBy = scrollBy as unknown as typeof window.scrollBy
  scrollIntoView = Element.prototype.scrollIntoView
  Element.prototype.scrollIntoView = vi.fn()
  savedResizeObserver = window.ResizeObserver
  observers = stubResizeObserver()
})

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  Element.prototype.scrollIntoView = scrollIntoView
  document.documentElement.style.removeProperty('--space-3')
  if (savedResizeObserver === undefined)
    Reflect.deleteProperty(window, 'ResizeObserver')
  else window.ResizeObserver = savedResizeObserver
})

test('50.7 review D1 (scroll): a field below the Save bar scrolls the page by the difference, to --space-3 above the bar', () => {
  // The bar starts at 500; its top less 12 is 488; the field ends at 560: 72.
  const control = layout(480, 560, 500)
  focusControl(control)
  expect(scrolledBy(scrollBy), 'one scroll by the difference').toEqual([72])
})

test('50.7 review D1 (scroll cap): a field taller than the space scrolls only as far as the control top, which stays at y 0 or below', () => {
  // The field ends at 600: the difference is 112, but the control's top is 100.
  const control = layout(100, 600, 500)
  focusControl(control)
  expect(scrolledBy(scrollBy), 'capped at the control top').toEqual([100])
})

test('50.7 review D1 (no scroll): a field already above the bar is not scrolled', () => {
  const control = layout(300, 400, 500)
  focusControl(control)
  expect(scrolledBy(scrollBy), 'no scroll').toEqual([])
})

test('50.7 review D1 (growth): when the field grows after the focus, the page scrolls again by the new overlap', () => {
  // First measure: 72 (as above), so the control sits at 408 and the field ends
  // at 488. The count line adds 26 px: the field ends at 514, 26 under the bar's
  // --space-3 line at 488.
  const control = layout(480, 560, 500)
  focusControl(control)
  const [observer] = observers
  expect(
    observer,
    'an observer watches the field after the focus',
  ).toBeDefined()
  grow(control, 408, 514)
  observer!.fire()
  expect(
    scrolledBy(scrollBy),
    'the first scroll, then the new overlap',
  ).toEqual([72, 26])
})

test('50.7 review D1 (growth cap): the second scroll stops at the control top', () => {
  // After the first scroll the control sits at 408; the field grows to end at
  // 600, an overlap of 112 that the control top (20) caps.
  const control = layout(480, 560, 500)
  focusControl(control)
  const [observer] = observers
  expect(
    observer,
    'an observer watches the field after the focus',
  ).toBeDefined()
  grow(control, 20, 600)
  observer!.fire()
  expect(scrolledBy(scrollBy), 'capped at the control top').toEqual([72, 20])
})

test('50.7 review D1 (growth, blur): after the focus leaves the control, a growth does not scroll and the observer is disconnected', () => {
  const control = layout(480, 560, 500)
  focusControl(control)
  const [observer] = observers
  expect(
    observer,
    'an observer watches the field after the focus',
  ).toBeDefined()
  expect(document.activeElement, 'the control holds the focus').toBe(control)
  control.blur()
  expect(
    observer!.disconnect,
    'disconnected when the focus leaves',
  ).toHaveBeenCalled()
  grow(control, 408, 514)
  observer!.fire()
  expect(scrolledBy(scrollBy), 'no scroll after the blur').toEqual([72])
})

test('50.7 review D1 (growth, window): after 1 s from the focus, a growth does not scroll and the observer is disconnected', () => {
  vi.useFakeTimers()
  const control = layout(480, 560, 500)
  focusControl(control)
  const [observer] = observers
  expect(
    observer,
    'an observer watches the field after the focus',
  ).toBeDefined()
  vi.advanceTimersByTime(1000)
  expect(
    observer!.disconnect,
    'disconnected when the window ends',
  ).toHaveBeenCalled()
  grow(control, 408, 514)
  observer!.fire()
  expect(scrolledBy(scrollBy), 'no scroll after the window').toEqual([72])
})

test('50.7 review D1 (no ResizeObserver): without one in the window, focusControl makes its first measure only and does not throw', () => {
  Reflect.deleteProperty(window, 'ResizeObserver')
  const control = layout(480, 560, 500)
  expect(() => focusControl(control)).not.toThrow()
  expect(document.activeElement, 'the control holds the focus').toBe(control)
  expect(scrolledBy(scrollBy), 'the first measure only').toEqual([72])
})

test('50.7 review D1 (guard, initial callback): the observer fires once after observe() with nothing grown, and the page does not scroll again', () => {
  // A browser runs the callback once when observation starts. The rects are the
  // ones after the first scroll (the control at 408, the field ending at 488,
  // 12 above the bar), so there is no overlap: no second scroll.
  const control = layout(480, 560, 500)
  focusControl(control)
  const [observer] = observers
  expect(
    observer,
    'an observer watches the field after the focus',
  ).toBeDefined()
  grow(control, 408, 488)
  observer!.fire()
  expect(scrolledBy(scrollBy), 'still the first scroll only').toEqual([72])
})

test('50.7 review D1 (guard, repeated focus): a second focusControl within 1 s disconnects every earlier observer once the window ends', () => {
  vi.useFakeTimers()
  const control = layout(480, 560, 500)
  focusControl(control)
  vi.advanceTimersByTime(500)
  focusControl(control)
  // A second field, on its own, focused before the first window ends.
  const other = document.createElement('input')
  const otherField = document.createElement('div')
  otherField.className = 'field'
  otherField.appendChild(other)
  document.querySelector('main')!.appendChild(otherField)
  focusControl(other)
  expect(observers.length, 'an observer made per focus').toBeGreaterThanOrEqual(
    2,
  )
  vi.advanceTimersByTime(1000)
  for (const [index, made] of observers.entries())
    expect(
      made.disconnect,
      `observer ${index} disconnected after the window`,
    ).toHaveBeenCalled()
})

// CM7g (brief 50, the designer's open note): after ANY refused save, the focused
// control and its error line end above the Save bar's top minus --space-3. The
// generic path below is a control with a `.field` ancestor outside a picker box:
// focusControl must measure the Save bar and scroll by the overlap too.

/** A plain field (no picker box) with its control and error line, and the Save
 *  bar, laid out by the rects the test gives. */
function layoutField(controlTop: number, fieldBottom: number, barTop: number) {
  document.body.innerHTML = `
    <main>
      <div class="field">
        <input id="plain" />
        <p class="field-error">Not one of the listed values.</p>
      </div>
    </main>
    <div class="save-bar"></div>`
  const control = document.getElementById('plain')!
  const field = control.closest('.field')!
  const bar = document.querySelector('.save-bar')!
  vi.spyOn(control, 'getBoundingClientRect').mockReturnValue(
    rect(controlTop, controlTop + 20),
  )
  vi.spyOn(field, 'getBoundingClientRect').mockReturnValue(
    rect(controlTop - 8, fieldBottom),
  )
  vi.spyOn(bar, 'getBoundingClientRect').mockReturnValue(
    rect(barTop, barTop + 60),
  )
  return control as HTMLInputElement
}

test('CM7g (generic path): a control outside a picker box, whose field ends under the Save bar, scrolls the page by the overlap', () => {
  // The bar starts at 500; its top less 12 is 488; the field ends at 560: 72.
  const control = layoutField(480, 560, 500)
  focusControl(control)
  expect(scrolledBy(scrollBy), 'one scroll by the overlap').toEqual([72])
})

test('CM7g (generic path, cap): the scroll of a plain field stops at the control top', () => {
  // The field ends at 600: the overlap is 112, but the control's top is 100.
  const control = layoutField(100, 600, 500)
  focusControl(control)
  expect(scrolledBy(scrollBy), 'capped at the control top').toEqual([100])
})

test('CM7g (generic path, growth): a plain field that grows after the focus scrolls again by the new overlap', () => {
  const control = layoutField(480, 560, 500)
  focusControl(control)
  const [observer] = observers
  expect(
    observer,
    'an observer watches the field after the focus',
  ).toBeDefined()
  grow(control, 408, 514)
  observer!.fire()
  expect(
    scrolledBy(scrollBy),
    'the first scroll, then the new overlap',
  ).toEqual([72, 26])
})

test('CM7g (guard): a control with no field and no picker box is only focused, with no scroll', () => {
  document.body.innerHTML = `<main><input id="bare" /></main><div class="save-bar"></div>`
  const control = document.getElementById('bare') as HTMLInputElement
  vi.spyOn(control, 'getBoundingClientRect').mockReturnValue(rect(480, 500))
  focusControl(control)
  expect(document.activeElement, 'the control holds the focus').toBe(control)
  expect(scrolledBy(scrollBy), 'no scroll').toEqual([])
})

test('CM7g (generic path, above the view): a plain field refused above the viewport is scrolled into view, as a native focus would', () => {
  // The field's top is -48 and its control's top -40: above the viewport. The
  // Save bar at 500 is clear of it, so no overlap scroll applies; the field must
  // still be brought into view, with scrollIntoView block nearest.
  const control = layoutField(-40, 20, 500)
  const field = control.closest('.field') as HTMLElement
  const intoView = vi.spyOn(field, 'scrollIntoView')
  focusControl(control)
  expect(intoView, 'the field scrolled into view').toHaveBeenCalledWith({
    block: 'nearest',
  })
})
