// The button that follows a failed list read (fe/briefs/24-ux-audit.md, 23
// A9.2): it repeats the page's read, the failure goes with the answer, and the
// focus lands on the page's h1 once the read has answered (the page's `onRead`
// puts the answer on screen first, so the h1 the focus goes to is the one of
// the list that is there). A second press while the read runs does nothing.
import { useRef } from 'react'
import { t } from './strings.ts'

/** The page's h1 takes the focus: the same heading the arrival moves it to. */
export function focusHeading() {
  document.getElementById('page-heading')?.focus()
}

export function ReadAgain({ onRead }: { onRead: () => Promise<void> }) {
  const reading = useRef(false)
  return (
    <button
      type="button"
      className="secondary"
      onClick={() => {
        if (reading.current) return
        reading.current = true
        // Each reader shows its own failure, so a rejection is dropped here.
        void onRead()
          .catch(() => undefined)
          .finally(() => {
            reading.current = false
          })
      }}
    >
      {t('read-again')}
    </button>
  )
}
