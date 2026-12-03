// Scroll kept on Back and Forward (fe/briefs/17-ux-pass.md, section U17d).
// The key of the history entry the page is at, and the restoring of a
// scroll position over the page's arrival (a skeleton, then content).

/** Stops a restoring after this long, however the page grew. */
const KEEP_MS = 5_000

/** Any of these from the reader ends a restoring: the scroll is theirs now. */
const STOPS = ['wheel', 'touchstart', 'pointerdown', 'keydown'] as const

/** The key of the history entry the page is at; null without the Navigation API. */
export function currentEntryKey(): string | null {
  const nav: Navigation | undefined = window.navigation
  return nav?.currentEntry?.key ?? null
}

/**
 * Scrolls the page to `y` now, and again each time `main` changes size, until
 * the page is tall enough to hold `y`. It stops at the first wheel, touch,
 * pointer press or key, after 5 s, or when the caller calls the returned
 * function, and `onEnd` (if given) is called then. Every listener and observer
 * goes with it.
 */
export function holdScroll(y: number, onEnd?: () => void): () => void {
  let observer: ResizeObserver | null = null
  let live = true
  const timer = window.setTimeout(() => stop(), KEEP_MS)

  const stop = () => {
    if (!live) return
    live = false
    window.clearTimeout(timer)
    for (const type of STOPS) window.removeEventListener(type, stop)
    observer?.disconnect()
    onEnd?.()
  }

  const settle = () => {
    window.scrollTo(0, y)
    if (document.documentElement.scrollHeight - window.innerHeight >= y) stop()
  }

  for (const type of STOPS) {
    window.addEventListener(type, stop, { passive: true })
  }
  const main = document.getElementById('main')
  if (main !== null && typeof ResizeObserver !== 'undefined') {
    observer = new ResizeObserver(settle)
    observer.observe(main)
  }
  settle()
  return stop
}
