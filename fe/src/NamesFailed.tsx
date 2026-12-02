// The Read again of a list's names (28 V2a.4). Its words go into the list's
// status line above the table, which is always in the page and empty while every
// name is read. A Read again that leaves nothing unread moves the focus to the
// page's h1, as the pool's Read again does.
import { useEffect, useRef } from 'react'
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
      onClick={() => {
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

/** The list's status line text: its own words, then the names-failed words when a name is unread. */
export function statusWithNames(status: string, unread: boolean): string {
  return [status, unread ? t('names-failed') : '']
    .filter((s) => s !== '')
    .join(' ')
}
