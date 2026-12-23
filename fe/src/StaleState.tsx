// The stale-state line of the polled pages (fe/briefs/63-stale-state.md,
// decision 1): one rule, one line, one string. The pages differ in cadence
// and in what their session answers do, so each names the reads that count
// and places the line; the rule (when the line shows and when it clears) and
// the shape (the Notice of DESIGN.md 5.2 in a region a screen reader hears
// once per stale period) live here.
import { useCallback, useRef, useState } from 'react'
import { Icon } from './Icon.tsx'
import { t } from './strings.ts'

/** How long after the last good answer a failed read must come before the
 * line shows: the number and its reason are in fe/briefs/63-stale-state.md,
 * decision 2; it is also the GET's time limit (`api.ts` GET_LIMIT_MS), so a
 * read that hangs until it is aborted shows the line as it fails. */
export const STALE_AFTER_MS = 15_000

/** The stale-state rule, one piece of state per page: the moment of the last
 * good answer, and the line's showing. Call `good` on every good answer (the
 * moment the state on screen was read) and `failed` on every failed read: a
 * failed read that ends 15 000 ms or more after the last good answer shows
 * the line with that moment, the failures that follow keep the same line (it
 * is said once), and the next good answer clears it silently (brief 63
 * decisions 2, 3, 6, 7). The page's session answers keep their own handling:
 * a sign-out or a view change takes the line with the page. */
export function useStaleState() {
  const [stale, setStale] = useState<Date | null>(null)
  // The last good answer's moment, the mount moment before the first one:
  // built once, on the first render only, so later renders do not build a
  // Date they discard.
  const lastGood = useRef<Date | null>(null)
  if (lastGood.current === null) lastGood.current = new Date()
  const showing = useRef(false)
  const good = useCallback(() => {
    lastGood.current = new Date()
    if (showing.current) {
      showing.current = false
      setStale(null)
    }
  }, [])
  const failed = useCallback(() => {
    if (showing.current) return
    const last = lastGood.current
    if (last === null) return
    const age = Date.now() - last.getTime()
    if (age >= STALE_AFTER_MS) {
      showing.current = true
      setStale(last)
    }
  }, [])
  // Takes the line down and keeps the last good answer's moment: a page whose
  // reads were switched off and are on again (brief 124 GS124.6).
  const forget = useCallback(() => {
    showing.current = false
    setStale(null)
  }, [])
  return { stale, good, failed, forget }
}

/** The moment as the line shows it (brief 63 decision 10, as the node page's
 * and the keys card's moments are): the time alone when the moment falls on
 * today's local date, the date with the time otherwise, so a tab left open
 * overnight does not say "since 14:02" for yesterday's 14:02. */
function shown(since: Date): string {
  return since.toDateString() === new Date().toDateString()
    ? since.toLocaleTimeString(undefined, { timeStyle: 'medium' })
    : since.toLocaleString(undefined, {
        dateStyle: 'medium',
        timeStyle: 'short',
      })
}

/** The stale-state region of a polled page (brief 63 decisions 5, 6): the
 * Notice of DESIGN.md 5.2 in a wrapper always in the DOM, empty while the
 * state is fresh, so the line is announced when it appears and the failures
 * that follow do not announce it again. Not `role=alert` and no focus move:
 * nothing the user did failed, and the state may well still be right. The
 * string's one `{0}` is the `time` element, split as the node page's WithTime
 * splits its one. */
export function StaleLine({ since }: { since: Date | null }) {
  return (
    <div className="stale-state" role="status">
      {since !== null && (
        <p className="notice">
          <Icon name="triangle-alert" />
          <span>
            <StaleWords since={since} />
          </span>
        </p>
      )}
    </div>
  )
}

/** The stale line's words, with its moment in the `time` element. */
export function StaleWords({ since }: { since: Date }) {
  const [before, after] = t('stale-state').split('{0}')
  return (
    <>
      {before}
      <time dateTime={since.toISOString()}>{shown(since)}</time>
      {after}
    </>
  )
}
