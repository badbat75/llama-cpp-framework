// The cards of a long form fold behind a toggle in their h3 (fe/briefs/
// 23-collapsible-cards.md, 23 K.1 to K.9): which are closed is the page's, kept
// per page kind in `localStorage['pai-cards:<page>']` as the ids of the closed
// cards in page order. Storage is a convenience: a missing, unreadable or badly
// shaped value, and a read or write that throws, mean the defaults. The two
// buttons of the group above the cards open or close every card at once.
import { useState } from 'react'
import { flushSync } from 'react-dom'
import { Icon } from './Icon.tsx'
import { t } from './strings.ts'

/** The list of ids stored under `key`, null when there is none to be read. */
export function readList(key: string): string[] | null {
  try {
    const raw = localStorage.getItem(key)
    if (raw === null) return null
    const value: unknown = JSON.parse(raw)
    return Array.isArray(value) &&
      value.every((one): one is string => typeof one === 'string')
      ? value
      : null
  } catch {
    return null
  }
}

export function writeList(key: string, ids: string[]) {
  try {
    localStorage.setItem(key, JSON.stringify(ids))
  } catch {
    // The layout is a convenience: the page works without a memory.
  }
}

/** The closed cards the page starts with: what is stored, or the defaults. An
 * id the page does not know is ignored. */
function readClosed(key: string, ids: string[], defaults: string[]): string[] {
  const value = readList(key)
  return value === null ? defaults : ids.filter((id) => value.includes(id))
}

export type CardMemory = {
  isOpen: (id: string) => boolean
  toggle: (id: string) => void
  /** Opens a card, to be called inside the commit that moves the focus. */
  show: (id: string) => void
  /** Opens a card in a commit of its own, before a focus move. */
  open: (id: string) => void
  expandAll: () => void
  collapseAll: () => void
  /** What the last Expand all or Collapse all said, until a card's own toggle. */
  status: string
}

/** The open and closed cards of a page: `ids` in page order, `defaults` the
 * ones closed on a first arrival. */
export function useCardMemory(
  page: string,
  ids: string[],
  defaults: string[],
): CardMemory {
  const key = `pai-cards:${page}`
  const [closed, setClosed] = useState(() => readClosed(key, ids, defaults))
  const [status, setStatus] = useState('')

  /** Puts the closed set in order and stores it. */
  const keep = (next: string[]): string[] => {
    const ordered = ids.filter((id) => next.includes(id))
    writeList(key, ordered)
    return ordered
  }

  const show = (id: string) =>
    setClosed((now) => keep(now.filter((c) => c !== id)))

  return {
    isOpen: (id) => !closed.includes(id),
    toggle: (id) => {
      setStatus('')
      setClosed((now) =>
        keep(now.includes(id) ? now.filter((c) => c !== id) : [...now, id]),
      )
    },
    show,
    open: (id) => flushSync(() => show(id)),
    expandAll: () => {
      setClosed(keep([]))
      setStatus(t('cards-all-expanded'))
    },
    collapseAll: () => {
      setClosed(keep(ids))
      setStatus(t('cards-all-collapsed'))
    },
    status,
  }
}

/** Expand all and Collapse all, and the polite line that says what they did. */
export function CardControls({ memory }: { memory: CardMemory }) {
  return (
    <div
      role="group"
      aria-label={t('cards-controls-label')}
      className="cards-controls"
    >
      <button type="button" className="secondary" onClick={memory.expandAll}>
        <Icon name="chevron-down" />
        {t('cards-expand-all')}
      </button>
      <button type="button" className="secondary" onClick={memory.collapseAll}>
        <Icon name="chevron-down" />
        {t('cards-collapse-all')}
      </button>
      <p role="status" className="visually-hidden">
        {memory.status}
      </p>
    </div>
  )
}
