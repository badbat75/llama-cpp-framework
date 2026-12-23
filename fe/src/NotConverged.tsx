// The rows a write answered with `notConverged` (fe/briefs/30-not-converged.md,
// N2.1, N3.2 and N3.4). On a section's page each row is one notice, the
// instance's name and its reason's words in one span (N3.4). In the Save bar
// the rows are one notice naming every instance once, a name the list has
// linking to its page (N3.2). The text is in strings/en_US.json.
import { Icon } from './Icon.tsx'
import { instanceHref } from './route.ts'
import { reasonWords, type NotConvergedRow } from './unfit.ts'
import { t } from './strings.ts'

/** The name of an instance id; an id the list does not name reads `unknown`
 * (30 N2.10). An empty `unknown` tells whether the list names it. */
type NameOf = (id: string, unknown?: string) => string

/** The rows of one section's write: no rows, no box; else one `role="alert"`
 * box of a notice per row, in the answer's order (30 N2.1, N3.4). */
export function NotConvergedRows({
  rows,
  nameOf,
}: {
  rows: NotConvergedRow[]
  nameOf: NameOf
}) {
  if (rows.length === 0) return null
  const name = (id: string) => nameOf(id, t('name-unread'))
  return (
    <div role="alert">
      {rows.map((row, i) => (
        <p key={i} className="notice">
          <Icon name="triangle-alert" />
          <span>
            {t(
              'unfit-row',
              name(row.instance),
              reasonWords({ key: row.key, args: row.args }, name),
            )}
          </span>
        </p>
      ))}
    </div>
  )
}

/** The rows of a save in the Save bar: no rows, no box; else one `role="alert"`
 * box holding one notice that names each instance once, in the answer's order
 * (30 N3.2). A name the list has is a link to its page; one it has not is
 * plain text (name-unread). */
export function NotConvergedBar({
  rows,
  nameOf,
  modelChanged,
}: {
  rows: NotConvergedRow[]
  nameOf: NameOf
  /** The save changed the configuration's model (CM128.12). */
  modelChanged?: boolean
}) {
  if (rows.length === 0) return null
  const ids = [...new Set(rows.map((row) => row.instance))]
  const names = ids.map((id) =>
    nameOf(id, '') === '' ? (
      <span key={id}>{nameOf(id, t('name-unread'))}</span>
    ) : (
      <a key={id} href={instanceHref(id)}>
        {nameOf(id)}
      </a>
    ),
  )
  // The bar's text has one slot for the names; the slot splits it around them.
  const SLOT = '\u0000'
  const [before, after] = (
    modelChanged === true ? t('unfit-bar-model', SLOT) : t('unfit-bar', SLOT)
  ).split(SLOT)
  return (
    <div role="alert" className="not-converged-rows">
      <p className="notice">
        <Icon name="triangle-alert" />
        <span>
          {before}
          {names.flatMap((node, i) => (i === 0 ? [node] : [', ', node]))}
          {after}
        </span>
      </p>
    </div>
  )
}
