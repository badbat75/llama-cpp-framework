// Brief 92, criterion 92.4a (fe/briefs/92-disabled-button-hints.md, section 2):
// `HintTip` takes one optional placement, `side="end"`: the tip sits beside the
// control, at its inline end, on the control's centre line, with no gap, so the
// pointer crosses nothing; when that side has no room for the tip's width, it
// falls back to the default placement (below the control, or above it near the
// bottom edge). jsdom lays nothing out, so the rects and the tip's size are
// stubbed here, as ListDeleteTip.test.tsx stubs them (22 D4.17). The test name
// cites the criterion.
import { cleanup, render } from '@testing-library/react'
import { useRef } from 'react'
import { afterEach, expect, test, vi } from 'vitest'
import { HintTip } from './Hint.tsx'

const TIP_WIDTH = 120
const TIP_HEIGHT = 30

/** The control's rect: 30 px tall, from top 100 to bottom 130. */
function controlAt(left: number, right: number) {
  return { top: 100, bottom: 130, left, right, width: right - left, height: 30 }
}

/** Stubs the control's rect (the button marked `data-anchor`) and the tip's
 *  size (the span of `.hint-tip`); every other element measures nothing. */
function stubLayout(control: ReturnType<typeof controlAt>) {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: HTMLElement) {
      const r = this.dataset.anchor === 'yes' ? control : null
      return (r ?? {
        top: 0,
        bottom: 0,
        left: 0,
        right: 0,
        width: 0,
        height: 0,
      }) as DOMRect
    },
  )
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.classList.contains('hint-tip') ? TIP_WIDTH : 0
    },
  )
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return this.classList.contains('hint-tip') ? TIP_HEIGHT : 0
    },
  )
  vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(1280)
  vi.spyOn(window, 'innerHeight', 'get').mockReturnValue(800)
}

/** A control and its tip, as a Remove's box holds them. */
function Host({
  side,
  onPlace,
}: {
  side?: 'end'
  onPlace?: (beside: boolean) => void
}) {
  const tip = useRef<HTMLSpanElement>(null)
  const anchor = useRef<HTMLButtonElement>(null)
  return (
    <>
      <button ref={anchor} type="button" data-anchor="yes">
        Remove
      </button>
      <HintTip
        tipRef={tip}
        anchorRef={anchor}
        reason="words"
        side={side}
        onPlace={onPlace}
      />
    </>
  )
}

function tipOf(): HTMLElement {
  const tip = document.querySelector<HTMLElement>('.hint-tip')
  expect(tip, 'the tip is drawn').not.toBeNull()
  return tip!
}

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

test('92.4a: side="end" places the tip beside the control, at its inline end, on its centre line, with no gap', () => {
  stubLayout(controlAt(200, 240))
  render(<Host side="end" />)
  const tip = tipOf()
  expect(tip.style.left, 'the tip starts where the control ends').toBe('240px')
  expect(
    tip.style.top,
    'on the control’s centre line: the tip’s centre is the control’s',
  ).toBe('100px')
})

test('92.4a: side="end" falls back to the default placement when the end has no room for the tip’s width', () => {
  // right 1270 + 120 wide passes the 1272 px edge (8 px gutter): no room at the end.
  stubLayout(controlAt(1100, 1270))
  render(<Host side="end" />)
  const tip = tipOf()
  expect(tip.style.left, 'not beside the control: the default left edge').toBe(
    '1100px',
  )
  expect(tip.style.top, 'and below it: the default top edge').toBe('130px')
})

test('92.4a: without side the placement is the default one, below the control, whatever the end has', () => {
  stubLayout(controlAt(200, 240))
  render(<Host />)
  const tip = tipOf()
  expect(tip.style.left, 'the default left edge of the control').toBe('200px')
  expect(tip.style.top, 'below the control').toBe('130px')
})

// The placement reported to the owner (`onPlace`): Escape closes a tip that covers
// content, so the owner learns whether the tip sits beside the control (92.4a).

test('92.4a: onPlace reports true when side="end" puts the tip beside the control', () => {
  stubLayout(controlAt(200, 240))
  const onPlace = vi.fn()
  render(<Host side="end" onPlace={onPlace} />)
  expect(onPlace, 'reported at least once').toHaveBeenCalled()
  expect(onPlace.mock.lastCall?.[0], 'the last placement is beside').toBe(true)
})

test('92.4a: onPlace reports false when side="end" has no room and the tip falls back', () => {
  stubLayout(controlAt(1100, 1270))
  const onPlace = vi.fn()
  render(<Host side="end" onPlace={onPlace} />)
  expect(onPlace, 'reported at least once').toHaveBeenCalled()
  expect(onPlace.mock.lastCall?.[0], 'the last placement is the fallback').toBe(
    false,
  )
})

test('92.4a: onPlace reports false without side: the default placement covers the control below', () => {
  stubLayout(controlAt(200, 240))
  const onPlace = vi.fn()
  render(<Host onPlace={onPlace} />)
  expect(onPlace, 'reported at least once').toHaveBeenCalled()
  expect(onPlace.mock.lastCall?.[0], 'the last placement is not beside').toBe(
    false,
  )
})
