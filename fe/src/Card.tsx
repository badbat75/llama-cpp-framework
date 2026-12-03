// A card of a form (fe/DESIGN.md, section 5.2): a section with an h3 and an
// optional intro. A collapsible card (fe/briefs/23-collapsible-cards.md, 23 K.1)
// holds a toggle in its h3, with the card's About after it, and keeps its intro
// and fields in a body that is `hidden` while the card is closed.
import type { ReactNode } from 'react'
import { Icon } from './Icon.tsx'
import { t } from './strings.ts'

/** A closed card's count of its changed fields, after its title (17 U17e.7). */
export function ChangedCount({ count }: { count: number }) {
  if (count <= 0) return null
  return (
    <>
      {' '}
      <span className="card-changed">{t('card-changed', `${count}`)}</span>
    </>
  )
}

export default function Card({
  title,
  intro,
  headingId,
  headingExtra,
  open,
  onToggle,
  changes,
  bodyId,
  children,
}: {
  title: string
  intro?: string
  /** A page whose jump list reaches this card gives the heading its id: that
   * is the jump target, and the heading carries the tabindex -1 that keeps it
   * out of the Tab path. Absent on a card no jump list reaches: its heading
   * gets no id and no tabindex. */
  headingId?: string
  /** A control beside the heading, in the row the heading stands in (22 D4.31
   * review A2, 2026-11-27: the card's About sits next to its title, the way a
   * field's About follows its label). The row is a box of its own, since a card
   * lays its children in a column: it is only there when there is something to
   * stand beside the heading, so a card without it keeps the heading as the
   * card's own first child. */
  headingExtra?: ReactNode
  /** Collapsible: whether the body shows, what the toggle does and the body's
   * id. A card with no `onToggle` renders as it always has. */
  open?: boolean
  onToggle?: () => void
  /** The fields of a closed card that hold an edit not saved (17 U17e.7): its
   * toggle then reads the count after the title. An open card shows none. */
  changes?: number
  bodyId?: string
  children: ReactNode
}) {
  if (onToggle !== undefined) {
    const expanded = open === true
    const count = expanded ? 0 : (changes ?? 0)
    return (
      <section className="card">
        {/* The heading is named by the toggle alone: the card's About inside it
            is a control of its own and not a part of the card's title. */}
        <h3
          id={headingId}
          tabIndex={headingId === undefined ? undefined : -1}
          aria-labelledby={`${bodyId}-toggle`}
        >
          <button
            type="button"
            id={`${bodyId}-toggle`}
            aria-expanded={expanded}
            aria-controls={bodyId}
            onClick={onToggle}
          >
            <span>{title}</span>
            <ChangedCount count={count} />
            <Icon name="chevron-down" />
          </button>
          {headingExtra}
        </h3>
        <div id={bodyId} hidden={!expanded}>
          {intro !== undefined && <p className="intro">{intro}</p>}
          {children}
        </div>
      </section>
    )
  }
  const heading = (
    <h3 id={headingId} tabIndex={headingId === undefined ? undefined : -1}>
      {title}
    </h3>
  )
  return (
    <section className="card">
      {headingExtra === undefined ? (
        heading
      ) : (
        <div className="card-heading">
          {heading}
          {headingExtra}
        </div>
      )}
      {intro !== undefined && <p className="intro">{intro}</p>}
      {children}
    </section>
  )
}
