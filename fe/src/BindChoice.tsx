// The Bind choice, the shared control of the sections that set where a service
// listens (fe/briefs/66-bind-choice.md, slice 66a; fe/DESIGN.md 5.2 "Bind
// choice"): a fieldset named by its legend holding two radios, All interfaces
// and Only these, and under them a checkbox list, localhost first, then every
// non-loopback interface the manager lists, then a saved name the machine
// lacks. The reach line under the list follows the selection live, in the
// radios' description. This file also holds the pure helpers the sections
// share: the reading of the row fields the bff's listen rows carry (brief 66
// BL5s), the canonical bind a save sends, the choice words, and the public
// addresses a confirm names.
import { Fragment, type ReactNode } from 'react'
import { FieldError } from './Field.tsx'
import { t } from './strings.ts'

/** The mode of the choice: every interface, only the ticked ones, or neither
 * radio chosen (a value the manager has not converted, 2.4). */
export type BindMode = 'all' | 'only' | 'none'

/** One interface as GET /api/node/interfaces sends it (brief 66 BL5). */
export type BindInterface = {
  name: string
  up: boolean
  loopback: boolean
  addresses: { ip: string; scope: string }[]
}

/** One row of the checkbox list: its name, what it is, and the muted line
 * under it (the checkbox's description). */
export type BindRow = {
  /** The name the bind carries: `localhost` or the interface's name. */
  name: string
  /** The loopback row, a listed interface, or a saved name the list lacks. */
  kind: 'localhost' | 'iface' | 'missing'
  /** The line under the name; empty for a saved name of a failed read. */
  line: string
}

/** The listen row's Bind fields as the bff sends them (brief 66 BL5s): the
 * canonical bind, the port, the earlier literal, the revision and the addresses
 * the service answers on. A field of another shape reads as absent (null). */
export type BindFields = {
  bind: string | null
  port: number | null
  legacy: string | null
  revision: string
  urls: string[] | null
}

const text = (v: unknown): string | null => (typeof v === 'string' ? v : null)

/** The Bind fields of a settings row, every field of another shape null. */
export function bindFieldsOf(v: unknown): BindFields {
  const row =
    typeof v === 'object' && v !== null && !Array.isArray(v)
      ? (v as Record<string, unknown>)
      : {}
  const port =
    typeof row.port === 'number' && Number.isInteger(row.port) ? row.port : null
  let urls: string[] | null = null
  if (Array.isArray(row.urls))
    urls = row.urls.filter((one): one is string => typeof one === 'string')
  return {
    bind: text(row.bind),
    port,
    legacy: text(row.legacy),
    revision: text(row.revision) ?? '',
    urls,
  }
}

/** `v` read as the interface list GET /api/node/interfaces answers, null when
 * it is not a list of rows of that shape (2.3: a list the page cannot read is
 * a failed read). */
export function interfacesIn(v: unknown): BindInterface[] | null {
  if (!Array.isArray(v)) return null
  const list: BindInterface[] = []
  for (const row of v) {
    if (
      typeof row !== 'object' ||
      row === null ||
      typeof row.name !== 'string' ||
      typeof row.up !== 'boolean' ||
      typeof row.loopback !== 'boolean' ||
      !Array.isArray(row.addresses)
    )
      return null
    const addresses: { ip: string; scope: string }[] = []
    for (const one of row.addresses) {
      if (
        typeof one !== 'object' ||
        one === null ||
        typeof one.ip !== 'string' ||
        typeof one.scope !== 'string'
      )
        return null
      addresses.push({ ip: one.ip, scope: one.scope })
    }
    list.push({ name: row.name, up: row.up, loopback: row.loopback, addresses })
  }
  return list
}

/** The fixed localhost line, before the read answers or when it failed
 * (addresses, not strings, 2.1). */
const LOCALHOST_ADDRESSES = '127.0.0.1, ::1'

/** The localhost line of a read: the loopback interfaces' addresses, IPv4 then
 * IPv6; the fixed pair when the read lists no loopback address. */
function localhostLine(interfaces: BindInterface[] | null): string {
  if (interfaces === null) return LOCALHOST_ADDRESSES
  const addrs = interfaces
    .filter((one) => one.loopback)
    .flatMap((one) => one.addresses.map((a) => a.ip))
  const v4 = addrs.filter((ip) => !ip.includes(':'))
  const v6 = addrs.filter((ip) => ip.includes(':'))
  const joined = [...v4, ...v6].join(', ')
  return joined === '' ? LOCALHOST_ADDRESSES : joined
}

/** The line of one interface row: its addresses but the link-local ones, in
 * read order, the public marked, `down` in front, `no address now` when it has
 * none left (2.1). The Bootstrap interface field (brief 72) writes its rows
 * with it. */
export function ifaceLine(iface: BindInterface): string {
  const parts = iface.addresses
    .filter((a) => a.scope !== 'link-local')
    .map((a) => (a.scope === 'public' ? t('bind-address-public', a.ip) : a.ip))
  let body = parts.length === 0 ? t('bind-iface-no-address') : parts.join(', ')
  if (!iface.up) body = `${t('bind-iface-down')}; ${body}`
  return body
}

/** The rows of the list once the read answered: localhost, then the non-loopback
 * interfaces in the manager's order, then the saved names the list lacks (2.1,
 * BC.2, BC.5). */
export function listedRows(
  interfaces: BindInterface[],
  savedNames: string[],
): BindRow[] {
  const rows: BindRow[] = [
    { name: 'localhost', kind: 'localhost', line: localhostLine(interfaces) },
  ]
  for (const iface of interfaces) {
    if (iface.loopback) continue
    rows.push({ name: iface.name, kind: 'iface', line: ifaceLine(iface) })
  }
  const listed = new Set(interfaces.map((one) => one.name))
  for (const name of savedNames) {
    if (name === 'localhost' || listed.has(name)) continue
    rows.push({ name, kind: 'missing', line: t('bind-iface-missing') })
  }
  return rows
}

/** The rows of a failed read: localhost with the fixed line, then the saved
 * names kept ticked with no line (2.3, BC.11). */
export function failedRows(savedNames: string[]): BindRow[] {
  const rows: BindRow[] = [
    { name: 'localhost', kind: 'localhost', line: LOCALHOST_ADDRESSES },
  ]
  for (const name of savedNames) {
    if (name === 'localhost') continue
    rows.push({ name, kind: 'iface', line: '' })
  }
  return rows
}

/** The rows while the read is open or has failed: a failed read's rows
 * (2.3, BC.11) over the saved names plus the ticked names, no duplicates, in
 * the order the canonical bind uses (localhost first, then the rest), each
 * with no address line. The rows stay mounted over a re-read: a ticked,
 * unsaved name keeps its row, its tick and the focus, and a refusal's marked
 * box keeps the focus (66a review D1, BC.11). */
export function pendingRows(
  savedNames: string[],
  checked: string[],
): BindRow[] {
  const names = [...savedNames]
  for (const name of checked) if (!names.includes(name)) names.push(name)
  return failedRows(names)
}

/** The canonical bind a save sends (decision 4): `all`, or localhost first,
 * then the ticked interfaces in the list's order, then the ticked names the
 * list lacks, joined `, `. An unread list keeps the saved names as they are
 * (BC.11). */
export function canonicalBind(
  mode: BindMode,
  checked: string[],
  interfaces: BindInterface[] | null,
): string {
  if (mode === 'all') return 'all'
  const ordered: string[] = []
  if (checked.includes('localhost')) ordered.push('localhost')
  const names = checked.filter((one) => one !== 'localhost')
  if (interfaces !== null) {
    for (const iface of interfaces) {
      if (!iface.loopback && names.includes(iface.name))
        ordered.push(iface.name)
    }
  }
  for (const name of names) {
    const listed =
      interfaces !== null &&
      interfaces.some((one) => one.name === name && !one.loopback)
    if (!listed) ordered.push(name)
  }
  return ordered.join(', ')
}

/** The words the saved sentence names for the choice (BC.9): `bind-words-all`
 * for All, else the names as the bind carries them. */
export function choiceWords(
  mode: BindMode,
  checked: string[],
  interfaces: BindInterface[] | null,
): string {
  if (mode === 'all') return t('bind-words-all')
  return canonicalBind(mode, checked, interfaces)
}

/** The public addresses of the choice (decision 5, BC.8): for All, every
 * public address of every non-loopback interface; else the public addresses of
 * the ticked ones. */
export function publicAddresses(
  mode: BindMode,
  checked: string[],
  interfaces: BindInterface[],
): string[] {
  const picked =
    mode === 'all'
      ? interfaces.filter((one) => !one.loopback)
      : interfaces.filter((one) => !one.loopback && checked.includes(one.name))
  return picked.flatMap((one) =>
    one.addresses.filter((a) => a.scope === 'public').map((a) => a.ip),
  )
}

/** The reach line (2.1, BC.4): what the selection does now. localhost alone
 * says the machine only; All or any interface says the network; no mode or
 * nothing ticked says nothing. */
export function reachText(mode: BindMode, checked: string[]): string {
  if (mode === 'all') return t('bind-reach-network')
  if (mode !== 'only') return ''
  if (checked.some((one) => one !== 'localhost')) return t('bind-reach-network')
  return checked.includes('localhost') ? t('instance-address-local') : ''
}

/** The control a bind refusal marks (BC.10): under All interfaces the All
 * radio, whose boxes stay visible but disabled (66a review); else the first
 * ticked box the save added, a name the saved bind lacks: the one a re-read
 * of rows built from the saved names alone would eat, and the one the refusal
 * is about (66a review D1); else the first ticked box in the order the rows
 * show them (localhost first), when every tick is saved; else the All radio. */
export function firstTicked(
  mode: BindMode,
  rows: BindRow[],
  checked: string[],
  savedNames: string[],
): string {
  if (mode === 'all') return 'all'
  let first: string | null = null
  for (const row of rows) {
    if (!checked.includes(row.name)) continue
    if (first === null) first = row.name
    if (!savedNames.includes(row.name)) return row.name
  }
  return first ?? 'all'
}

/** A row's address line with a break point after each `.`, `:` and `]` (the
 * colon and bracket as the moved command's argument carries them, brief 64,
 * LO2b): an IPv6 address breaks at its group boundaries and a dotted IPv4 at
 * its dots, so a long one wraps inside the 320 px line (66a review) instead of
 * scrolling the page sideways. The text a screen reader says and what a copy
 * carries are unchanged: a wbr adds no characters. */
export function BindLine({ text }: { text: string }) {
  // The split keeps the break characters, so each renders and carries its wbr.
  const parts = text.split(/([:.\]])/)
  return (
    <>
      {parts.map((part, i) =>
        part === '.' || part === ':' || part === ']' ? (
          <Fragment key={i}>
            {part}
            <wbr />
          </Fragment>
        ) : (
          <Fragment key={i}>{part}</Fragment>
        ),
      )}
    </>
  )
}

/** The Bind choice field (2.1, BC.1): the legend, the section's line above the
 * radios when it holds one (2.4), the two radios, the All hint, the checkbox
 * list, the read's line or its Read again button, and the reach line, all in
 * the one column wrapper of the field's control column. The section owns the
 * mode, the ticks and the error; the control shows them and reports a pick or
 * a tick, writing nothing. */
export function BindChoice({
  id,
  rows,
  read,
  rereading,
  mode,
  checked,
  error,
  invalid,
  topNotice,
  topNoticeId,
  notice,
  onMode,
  onToggle,
  onReadAgain,
}: {
  /** The section's id: the control's ids derive from it. */
  id: string
  /** The rows of the list, in the order they show. */
  rows: BindRow[]
  /** The read's state: open, answered, or failed. */
  read: 'pending' | 'ok' | 'failed'
  /** A "Read the interfaces again" re-read runs (66a review BC.11): the page's
   * read state says pending for the arrival read too, so the section tells the
   * re-read from it, and the Read again button stays mounted and focused while
   * its read runs. */
  rereading: boolean
  mode: BindMode
  /** The ticked names. */
  checked: string[]
  /** The choice's error under the field, null when there is none. */
  error: string | null
  /** The control the error marks: `all`, `localhost`, or an interface name. */
  invalid: string | null
  /** The section's line above the radios, inside the field: the row's legacy
   * notice (2.4, 66b BW.7), shown while the file holds an earlier literal;
   * absent or null, nothing shows. */
  topNotice?: ReactNode
  /** The id the topNotice carries while it is shown (66e, 66b-r3.2): the
   * fieldset names it in its aria-describedby; undefined, no Notice shows and
   * the fieldset names none. */
  topNoticeId?: string
  /** The section's own line inside the field after the control column, the
   * row's refusal notice (55 NS4c.2, 36 NS3.9: it follows the reach line);
   * absent or null, nothing shows. */
  notice?: ReactNode
  onMode: (mode: BindMode) => void
  onToggle: (name: string, on: boolean) => void
  /** "Read the interfaces again" (2.3), shown when the read failed. */
  onReadAgain: () => void
}) {
  const reach = reachText(mode, checked)
  const allHint = `${id}-all-hint`
  const reachId = `${id}-reach`
  const errorId = `${id}-error`
  const marked = (name: string): boolean => invalid === name && error !== null
  // The ids take the row's index, not its name: a Windows friendly name holds
  // a space ("Ethernet 2") and an id or an aria-describedby word may not
  // (brief 66 review D2). The name stays the lookup key.
  const boxDesc = (row: BindRow, index: number): string | undefined => {
    const ids: string[] = []
    if (row.line !== '') ids.push(`${id}-line-${index}`)
    if (marked(row.name)) ids.push(errorId)
    return ids.length === 0 ? undefined : ids.join(' ')
  }
  return (
    <fieldset
      className="field"
      aria-labelledby={`${id}-legend`}
      aria-describedby={topNoticeId}
    >
      <legend>
        <span className="field-label" id={`${id}-legend`}>
          {t('bind-legend')}
        </span>
      </legend>
      <div className="field-control devices-control">
        {topNotice}
        <label className="check">
          <input
            type="radio"
            name={`${id}-mode`}
            id={`${id}-mode-all`}
            checked={mode === 'all'}
            aria-describedby={[
              allHint,
              ...(reach === '' ? [] : [reachId]),
              ...(marked('all') ? [errorId] : []),
            ].join(' ')}
            aria-invalid={marked('all') ? 'true' : undefined}
            onChange={() => onMode('all')}
          />
          {t('bind-all')}
        </label>
        <p className="muted" id={allHint}>
          {t('bind-all-hint')}
        </p>
        <label className="check">
          <input
            type="radio"
            name={`${id}-mode`}
            id={`${id}-mode-only`}
            checked={mode === 'only'}
            aria-describedby={reach === '' ? undefined : reachId}
            onChange={() => onMode('only')}
          />
          {t('bind-some')}
        </label>
        {/* The rows list reuses the GPUs field's classes (27 R5): the indented
            rows, the name a monospace span that breaks anywhere (the label
            gives it overflow-wrap and min-width), the line a paragraph of its
            own. The wrapper reuses the field's one column wrapper class, so
            the control column stacks and the Read again button keeps its
            words' width. */}
        <ul className="check-list devices-rows" role="list">
          {rows.map((row, index) => (
            <li key={row.name}>
              <label className="check">
                <input
                  type="checkbox"
                  id={`${id}-box-${index}`}
                  checked={checked.includes(row.name)}
                  disabled={mode === 'all'}
                  aria-describedby={boxDesc(row, index)}
                  aria-invalid={marked(row.name) ? 'true' : undefined}
                  onChange={(e) => onToggle(row.name, e.target.checked)}
                />
                <span
                  className={row.kind === 'localhost' ? undefined : 'gpu-id'}
                >
                  {row.kind === 'localhost' ? t('bind-localhost') : row.name}
                </span>
              </label>
              {row.line !== '' && (
                <p className="muted" id={`${id}-line-${index}`}>
                  <BindLine text={row.line} />
                </p>
              )}
            </li>
          ))}
        </ul>
        {read === 'pending' && <p className="muted">{t('bind-reading')}</p>}
        {read === 'ok' && rows.length === 1 && (
          <p className="muted">{t('bind-none-found')}</p>
        )}
        {/* The failed read's line and its Read again button, and the button
            alone while a re-read runs (66a review BC.11): the button stays in
            its slot over the click, aria-disabled, so the focus rests on it
            until the answer lands, and the answer's render takes it out with
            the rows. */}
        {(read === 'failed' || rereading) && (
          <>
            {read === 'failed' && (
              <p className="muted">{t('bind-read-failed')}</p>
            )}
            <button
              type="button"
              className="secondary"
              aria-disabled={read === 'failed' ? undefined : 'true'}
              onClick={onReadAgain}
            >
              {t('bind-read-again')}
            </button>
          </>
        )}
        {error !== null && <FieldError id={errorId} text={error} alert />}
        {/* The reach line shows only while the selection has one (2.1): no
            mode chosen, or Only these with nothing ticked, renders nothing. */}
        {reach !== '' && (
          <p className="intro" id={reachId}>
            {reach}
          </p>
        )}
      </div>
      {notice}
    </fieldset>
  )
}
