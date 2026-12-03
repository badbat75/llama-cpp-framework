// The Read again of a list's names (28 V2a.4). Its words go into the list's
// status line above the table, which is always in the page and empty while every
// name is read. A Read again that leaves nothing unread moves the focus to the
// page's h1, as the pool's Read again does.
import { useEffect, useRef, useState } from 'react'
import { focusHeading } from './ReadAgain.tsx'
import { useNames } from './names.ts'
import { t } from './strings.ts'

export function NamesFailed({ unread }: { unread: boolean }) {
  const names = useNames()
  // A Read again was pressed: the focus moves once the names are all read.
  const pressed = useRef(false)
  // The names value changes with every answered read, so a press is settled by
  // the answer whether or not a name is still unread.
  useEffect(() => {
    if (pressed.current && !unread) focusHeading()
    pressed.current = false
  }, [unread, names.names])
  if (!unread) return null
  return (
    <button
      type="button"
      className="secondary names-again"
      onClick={(event) => {
        // The press keeps the focus on the button until the read settles (28 V2b.1).
        event.currentTarget.focus()
        pressed.current = true
        // A read that failed again leaves no press behind: a later read from
        // another cause must not move the focus.
        void names.read().then((answered) => {
          if (!answered) pressed.current = false
        })
      }}
    >
      {t('read-again')}
    </button>
  )
}

/** The focus of a page's Read again (28 V2b.1, V2b.2, round 3). `ownUnread` is
 *  the page's own name, `unread` every name the page shows. The h1 takes the focus
 *  as soon as its own name is read and no reference is unread; a read that
 *  settles with a name still unread only clears the press, and the focus stays on
 *  the button (28 V2b.2, round 4 F2). `again` runs the reads. */
export function useReadAgainFocus(
  ownUnread: boolean,
  unread: boolean,
): (work: () => Promise<unknown>) => void {
  const pressed = useRef(false)
  const settled = useRef(false)
  const [round, setRound] = useState(0)
  useEffect(() => {
    if (!pressed.current) return
    if (!ownUnread && !unread) {
      pressed.current = false
      settled.current = false
      focusHeading()
    } else if (settled.current) {
      pressed.current = false
      settled.current = false
    }
  }, [round, ownUnread, unread])
  return (work) => {
    pressed.current = true
    void work().finally(() => {
      settled.current = true
      setRound((n) => n + 1)
    })
  }
}

/** The status line text: its own words, then the names' words: names-reading while a read runs and this line has a name unread, else names-failed when one is unread. */
export function statusWithNames(
  status: string,
  unread: boolean,
  reading = false,
): string {
  const names =
    unread && reading ? t('names-reading') : unread ? t('names-failed') : ''
  return [status, names].filter((s) => s !== '').join(' ')
}
