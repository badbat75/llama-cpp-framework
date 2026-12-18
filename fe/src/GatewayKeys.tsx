// The API keys card of the Gateway page (fe/briefs/61-gateway-keys.md, slices
// GK2a and GK2b, criteria GK.1 to GK.13): the keys the gateway accepts, the
// delete of one with its confirm in place (GK2a), and the create (GK2b): the +
// opener's form in place, the plain-HTTP note off a secure context, the one
// POST with the trimmed name and its answers, and the one-time panel with its
// Copy and Done. The card reads GET /api/gateway/keys once at its mount and
// after the page's own writes; the page's 5 s poll of the gateway's unit leaves
// the card alone (59 GL.3 is about the Switch), but waits for the create and
// for the panel (decision 7, GK.11 and GK.13). A 401 and the manager's 403 end
// the session as the page's other reads do.
import { Fragment, useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import { Icon } from './Icon.tsx'
import { CreateField } from './ModelSource.tsx'
import { ReadAgain } from './ReadAgain.tsx'
import { ConfirmRow, RowDelete } from './RowDelete.tsx'
import { useWarnOnLeave } from './SaveBar.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'
import { revealForm } from './revealForm.ts'

/** One key as the list answers it (ARCHITECTURE.md 13f "Gateway keys from
 *  Settings > Gateway"): its id, its name, the moment it was created in Unix
 *  seconds, and the account that created it. The key's text and its hash are
 *  never in the answer (decision 4). */
type GatewayKey = {
  id: string
  name: string
  created: number
  createdBy: string
}

/** The keys of a GET /api/gateway/keys 200 body, in the record's order: null
 *  when the body is not `{keys: [...]}` with each item's four fields of the
 *  right type and a `created` the Date can hold, which the card reads as a
 *  failed read (GK.2). */
function keysIn(body: unknown): GatewayKey[] | null {
  if (!isRecord(body) || !Array.isArray(body.keys)) return null
  const keys: GatewayKey[] = []
  for (const one of body.keys) {
    if (!isRecord(one)) return null
    const { id, name, createdBy, created } = one
    if (
      typeof id !== 'string' ||
      typeof name !== 'string' ||
      typeof createdBy !== 'string' ||
      typeof created !== 'number' ||
      !Number.isFinite(created) ||
      // Outside the Date's range the row's toISOString throws in render, so
      // the moment is no moment the page can show (review GK2a).
      Number.isNaN(new Date(created * 1000).getTime())
    )
      return null
    keys.push({ id, name, created, createdBy })
  }
  return keys
}

/** The failed read's text (GK.2): a 502 api-key-record-invalid names the
 *  record's damaged field, the client's unavailability says so, and any other
 *  failure (the network, a non-200, a body that is not the list) reads the
 *  generic line. */
function failedText(reply: Reply): string {
  const key = apiError(reply.body)?.key ?? ''
  if (reply.status === 502 && key === 'api-key-record-invalid')
    return t('api-api-key-record-invalid', apiError(reply.body)?.args[0] ?? '')
  if (key === 'client-unavailable') return t('api-client-unavailable')
  return t('gateway-keys-failed')
}

type Read =
  | { kind: 'ok'; keys: GatewayKey[] }
  | { kind: 'failed'; text: string }
  | { kind: 'ended'; reason: SignedOut }

/** GET /api/gateway/keys once (GK.2): the list, the failed read's text, or
 *  the sign-out a 401 or the manager's 403 asks for. */
async function readKeys(): Promise<Read> {
  let reply: Reply
  try {
    reply = await call('/api/gateway/keys')
  } catch {
    return { kind: 'failed', text: t('gateway-keys-failed') }
  }
  if (sessionEnded(reply)) return { kind: 'ended', reason: 'ended' }
  if (sessionRevoked(reply)) return { kind: 'ended', reason: 'revoked' }
  const keys = reply.ok ? keysIn(reply.body) : null
  if (keys !== null) return { kind: 'ok', keys }
  return { kind: 'failed', text: failedText(reply) }
}

/** The refusal of a delete (GK.5): the record's damaged field, the client's
 *  unavailability, a 422 of another key with api-other, and request-failed
 *  for any other answer (the network, 502 client-other). */
function refusalText(reply: Reply, key: string, args: string[]): string {
  if (reply.status === 502 && key === 'api-key-record-invalid')
    return t('api-api-key-record-invalid', args[0] ?? '')
  if (key === 'client-unavailable') return t('api-client-unavailable')
  if (reply.status === 422 && key !== '') return t('api-other', key)
  return t('request-failed')
}

/** A moment as the page writes it (decision 4): the local time to the minute,
 *  the exact UTC moment in the `<time>` element's attribute (as the node
 *  page's and the Hugging Face card's moments are). */
function moment(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

/** The name cell's created line (61 GK.3, as the GK2a review amends it): the
 *  string "Created {0} by {1}" split on its placeholders, as the node page's
 *  WithTime splits its one, so the row's `time` sits inside the sentence and
 *  the account that created the key follows it. */
function CreatedLine({ iso, at, by }: { iso: string; at: string; by: string }) {
  const [before, rest] = t('gateway-keys-created-line').split('{0}')
  const [after] = rest.split('{1}')
  return (
    <span className="muted gateway-keys-created">
      {before}
      <time dateTime={iso}>{at}</time>
      {after}
      {by}
    </span>
  )
}

export default function GatewayKeys({
  onSignedOut,
  onAction,
  createPressRef,
  lastKeyNetwork,
  onKeysSettled,
}: {
  /** Raised when a read or a delete answers 401 or the manager's 403, as the
   *  page's Switch does. */
  onSignedOut: (reason: SignedOut) => void
  /** The create runs (true at the press of Create) or ends (false at an answer
   *  other than the key's, and at Done): an action of the page, so its poll
   *  waits for it and resumes 5 s after it ends (61 GK.11, GK.13, 59 GL.3). */
  onAction: (running: boolean) => void
  /** The keyless warning's Create a key press (68 NK.5): the card fills it
   *  with what the press does, and the page's button calls it. */
  createPressRef: { current: (() => void) | null }
  /** The last key's delete consequence (68 NK.7): the gateway's saved address
   *  reaches beyond the machine, so the last question's Notice says the
   *  network consequence, else the loopback one. */
  lastKeyNetwork: boolean
  /** A delete's 204 or the panel's Done (68 NK.4): the page runs one poll
   *  read at once, so the keyless warning follows the keys without waiting
   *  for the 5 s cadence. */
  onKeysSettled: () => void
}) {
  // The list as the card shows it: null while no read has landed, the failed
  // read's text beside it (GK.2).
  const [keys, setKeys] = useState<GatewayKey[] | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  // The card's own lines (GK.1): the status, always in the DOM and empty
  // until a delete says something, and the alert, rendered only with text.
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<string | null>(null)
  // The delete (GK.4): the row asked, the delete in flight, and the group's
  // own status and alert.
  const [confirming, setConfirming] = useState<string | null>(null)
  const [deleting, setDeleting] = useState(false)
  const [groupStatus, setGroupStatus] = useState('')
  const [groupAlert, setGroupAlert] = useState<string | null>(null)
  // The create (GK.7 to GK.10): the form open, the create in flight, the name
  // as typed, its error, and the form's status and alert.
  const [open, setOpen] = useState(false)
  const [name, setName] = useState('')
  const [nameError, setNameError] = useState<string | null>(null)
  const [sent, setSent] = useState(false)
  const [formStatus, setFormStatus] = useState('')
  const [formAlert, setFormAlert] = useState<string | null>(null)
  const sending = useRef(false)
  const createRef = useRef<HTMLButtonElement>(null)
  // The one-time panel (GK.11): the sent name and the key's text, both gone
  // from the state at Done (GK.13), and the Copy's own lines.
  const [made, setMade] = useState<{ name: string; key: string } | null>(null)
  const [copyStatus, setCopyStatus] = useState('')
  const keySpan = useRef<HTMLSpanElement>(null)
  const copyEpoch = useRef(0)
  const live = useRef(true)
  const running = useRef(false)
  const asked = useRef<string | null>(null)

  // The panel on screen: closing or reloading the tab asks (GK.11).
  useWarnOnLeave(made !== null)

  /** One read of the list (GK.2). The visible read (the mount, Read again)
   *  shows the loading line and its own failure; a silent one (the delete's
   *  re-list) keeps what is shown while it runs and keeps it on a failure
   *  (GK.5). It resolves to the list it shows, or null when the read failed
   *  or the session is gone. */
  const readList = useCallback(
    (silent: boolean): Promise<GatewayKey[] | null> =>
      // Every state set lives in the .then() callback, none synchronously: the
      // mount effect calls this, and react-hooks/set-state-in-effect flags a
      // state set the effect reaches (the codebase's pattern, HfAccount's
      // read). The visible read's loading line and cleared failure are set by
      // the caller (the Read again button), an event handler.
      readKeys().then((out) => {
        if (!live.current) return null
        if (out.kind === 'ended') {
          onSignedOut(out.reason)
          return null
        }
        if (out.kind === 'ok') {
          setKeys(out.keys)
          setFailed(null)
          setLoading(false)
          return out.keys
        }
        if (!silent) setFailed(out.text)
        setLoading(false)
        return null
      }),
    [onSignedOut],
  )

  // The read at the mount (GK.2): one GET /api/gateway/keys, and no more on
  // arrival.
  useEffect(() => {
    live.current = true
    void readList(false)
    return () => {
      live.current = false
    }
  }, [readList])

  // The keyless warning's press scrolls the form into view on its way to the
  // Name input (68 NK.5); the + does not (GK.7).
  const scrollOnOpen = useRef(false)
  // The focus moves to Name when the form opens (GK.7), the warning's press
  // scrolling it into view on the way (68 NK.5).
  useEffect(() => {
    if (!open) return
    const el = document.getElementById('gateway-key-name')
    if (scrollOnOpen.current) {
      scrollOnOpen.current = false
      el?.scrollIntoView()
    }
    el?.focus()
    revealForm(
      document.getElementById('gateway-keys-new-heading')?.closest('form') ??
        null,
    )
  }, [open])

  // The warning's Create a key press (68 NK.5), filled every render so it
  // reads the form and the panel as they show: the panel showing, the press
  // moves the focus to its Copy; the form open, it only moves the focus to
  // Name and never closes the form; else it opens the form.
  useEffect(() => {
    createPressRef.current = () => {
      if (made !== null) {
        document.getElementById('gateway-key-copy')?.focus()
        return
      }
      if (open) {
        document.getElementById('gateway-key-name')?.focus()
        return
      }
      scrollOnOpen.current = true
      setOpen(true)
    }
  })

  /** The focus once a row is gone (GK.5): the next row's delete, else the
   *  previous row's, else the opener. `order` is the order the list showed
   *  while the row was there. */
  const focusNeighbour = (order: string[], id: string) => {
    const i = order.indexOf(id)
    const next = i < 0 ? null : (order[i + 1] ?? order[i - 1] ?? null)
    const el =
      next === null
        ? document.getElementById('gateway-keys-new')
        : document.getElementById(`gateway-key-delete-${next}`)
    el?.focus()
  }

  /** The row's delete pressed (GK.4): its confirm opens under the row, one at
   *  a time; an older refusal that left words on the card goes with it (22 D4
   *  review D4). */
  const openConfirm = (id: string) => {
    asked.current = id
    setConfirming(id)
    setGroupAlert(null)
    setGroupStatus('')
    setAlert(null)
  }

  /** Cancel, Escape, or the row's delete pressed again (GK.4): the confirm
   *  closes and the focus returns to the delete. While the delete runs
   *  nothing closes. */
  const closeConfirm = () => {
    if (running.current) return
    const id = asked.current
    if (id === null) return
    flushSync(() => {
      asked.current = null
      setConfirming(null)
      setGroupAlert(null)
      setGroupStatus('')
    })
    document.getElementById(`gateway-key-delete-${id}`)?.focus()
  }

  /** Delete (GK.4, GK.5): one DELETE for the key, its answer read into the
   *  card's lines, the row, the focus and a silent re-list. The page's
   *  Switch, its state and the poll are left alone (GK.5): the delete is not
   *  an action of the Switch. */
  const confirmDelete = async () => {
    const id = asked.current
    if (id === null || running.current) return
    const name = keys?.find((k) => k.id === id)?.name ?? ''
    const order = keys?.map((k) => k.id) ?? []
    running.current = true
    setDeleting(true)
    setGroupAlert(null)
    setGroupStatus(t('confirm-deleting'))
    let reply: Reply | undefined
    try {
      reply = await call(`/api/gateway/keys/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      })
    } catch {
      reply = undefined
    }
    if (!live.current) return
    running.current = false
    setDeleting(false)
    setGroupStatus('')
    if (reply === undefined) {
      // A network failure (GK.5).
      setGroupAlert(t('request-failed'))
      return
    }
    if (reply.ok) {
      // 204: the confirm closes, the row leaves at once, the card's status
      // reads, the list is read again silently, and the focus moves as for a
      // gone row.
      flushSync(() => {
        asked.current = null
        setConfirming(null)
        setAlert(null)
        setKeys((ks) => (ks === null ? null : ks.filter((k) => k.id !== id)))
        setStatus(t('gateway-key-deleted', name))
      })
      focusNeighbour(order, id)
      void readList(true)
      // The keyless warning follows the delete at once (68 NK.4).
      onKeysSettled()
      return
    }
    if (sessionEnded(reply)) {
      onSignedOut('ended')
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    const error = apiError(reply.body)
    const key = error?.key ?? ''
    if (reply.status === 404 && key === 'api-key-unknown') {
      // The key was deleted elsewhere: as a 204 for the row, the focus and
      // the re-read, but the words in the card's alert and the status empty.
      flushSync(() => {
        asked.current = null
        setConfirming(null)
        setKeys((ks) => (ks === null ? null : ks.filter((k) => k.id !== id)))
        setAlert(t('api-api-key-unknown'))
        setStatus('')
      })
      focusNeighbour(order, id)
      void readList(true)
      return
    }
    if (reply.status === 504 && key === 'client-timeout') {
      // The delete may have landed: the words show in the group first, then
      // the list read again says whether they move (GK.5, the RowDelete rule
      // for a 504, 22 D4.7).
      flushSync(() => setGroupAlert(t('delete-unknown')))
      const fresh = await readList(true)
      if (!live.current) return
      if (fresh !== null && fresh.some((k) => k.id === id)) {
        // The row is still there: the group keeps the words and the focus
        // stays on the verb.
        document.getElementById('confirm-delete')?.focus()
        return
      }
      flushSync(() => {
        asked.current = null
        setConfirming(null)
        setGroupAlert(null)
        setAlert(t('delete-unknown'))
      })
      focusNeighbour(order, id)
      return
    }
    // Any other refusal stays in the group's alert: the verb active again,
    // the focus on it, no re-read (GK.5).
    setGroupAlert(refusalText(reply, key, error?.args ?? []))
  }

  /** Cancel, Escape or the + pressed again (GK.7): the form goes with its
   *  fields, errors and lines, empty for the next open, and the focus returns
   *  to the +. While a create runs nothing closes (GK.7). */
  function closeForm() {
    if (sending.current) return
    flushSync(() => {
      setOpen(false)
      setName('')
      setNameError(null)
      setFormAlert(null)
      setFormStatus('')
    })
    document.getElementById('gateway-keys-new')?.focus()
  }

  /** Create, or Enter in Name (GK.9): the client check first, an empty name
   *  after the trim answering under Name with nothing sent; else the one POST. */
  function create() {
    if (sending.current) return
    const trimmed = name.trim()
    if (trimmed === '') {
      // The words are in the DOM, and the field marked, before the focus lands.
      flushSync(() => setNameError(t('field-error-required')))
      document.getElementById('gateway-key-name')?.focus()
      return
    }
    setNameError(null)
    void send(trimmed)
  }

  /** The one POST (GK.9) and its answers (GK.10): the panel on a 201 with the
   *  key's text, the name's words under Name on the 422 that names it, the
   *  answer's words in the form's alert on every other refusal, and the key
   *  that may exist whose text nobody has on a timeout, an unavailable
   *  manager, a network failure or a 201 with no key. Every answer but the
   *  session's reads the list again at once (decision 6). */
  async function send(trimmed: string) {
    sending.current = true
    setSent(true)
    setFormAlert(null)
    setFormStatus(t('create-creating'))
    // The poll waits for the create from the press itself (GK.11).
    onAction(true)
    let reply: Reply | undefined
    try {
      reply = await call('/api/gateway/keys', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: trimmed }),
      })
    } catch {
      reply = undefined
    }
    if (!live.current) return
    sending.current = false
    if (reply !== undefined) {
      if (sessionEnded(reply)) {
        onSignedOut('ended')
        return
      }
      if (sessionRevoked(reply)) {
        onSignedOut('revoked')
        return
      }
    }
    if (
      reply !== undefined &&
      reply.status === 201 &&
      isRecord(reply.body) &&
      typeof reply.body.id === 'string' &&
      typeof reply.body.key === 'string'
    ) {
      // The panel replaces the form, in its place (GK.11): the focus on Copy,
      // so a reader hears the key's button and the shown-once line. The poll
      // keeps waiting until Done.
      const keyText = (reply.body as { key: string }).key
      flushSync(() => {
        setOpen(false)
        setSent(false)
        setFormStatus('')
        setFormAlert(null)
        setCopyStatus('')
        setMade({ name: trimmed, key: keyText })
      })
      document.getElementById('gateway-key-copy')?.focus()
      return
    }
    // Every other answer: the verbs active again, the status empty, the list
    // read again at once, and the action ends (the poll resumes 5 s later).
    setSent(false)
    setFormStatus('')
    void readList(true)
    const error = reply === undefined ? null : apiError(reply.body)
    const key = error?.key ?? ''
    if (
      reply === undefined ||
      reply.status === 201 ||
      (reply.status === 504 && key === 'client-timeout') ||
      (reply.status === 503 && key === 'client-unavailable')
    ) {
      // A key may exist whose text nobody has (GK.10).
      flushSync(() => setFormAlert(t('gateway-key-create-unknown')))
      createRef.current?.focus()
    } else if (reply.status === 422 && key === 'api-key-name-invalid') {
      // The name's words under Name, the typed name kept, the focus on Name
      // (GK.10; the text is in the DOM before the focus lands).
      flushSync(() => setNameError(t('api-api-key-name-invalid')))
      document.getElementById('gateway-key-name')?.focus()
    } else {
      let text: string
      if (reply.status === 409 && key === 'api-keys-full')
        text = t('api-api-keys-full', error?.args[0] ?? '')
      else if (reply.status === 503 && key === 'api-key-no-random')
        text = t('api-api-key-no-random')
      else if (reply.status === 502 && key === 'api-key-record-invalid')
        text = t('api-api-key-record-invalid', error?.args[0] ?? '')
      else if (reply.status === 422 && key !== '') text = t('api-other', key)
      else text = t('request-failed')
      flushSync(() => setFormAlert(text))
      createRef.current?.focus()
    }
    onAction(false)
  }

  /** Copy (GK.12): as the Client base URL's Copy (60 CU.5 to CU.7), on the
   *  key: the status empties in its own render first, then the clipboard
   *  writes the key and its answer says the outcome; with no clipboard, or on
   *  a refusal, the key is selected and the status says so, the focus staying
   *  on the button (no execCommand). An answer that arrives after a later
   *  press, after Done, or after the page left, sets nothing. */
  const copyKey = () => {
    if (made === null) return
    const epoch = (copyEpoch.current += 1)
    const key = made.key
    // The status empties in its own render, so a press with no clipboard,
    // which answers at once, is still written again (60 CU.7).
    flushSync(() => setCopyStatus(''))
    const said = (ok: boolean) => {
      if (epoch !== copyEpoch.current || !live.current) return
      if (!ok) {
        const el = keySpan.current
        if (el !== null) {
          const range = document.createRange()
          range.selectNodeContents(el)
          const selection = window.getSelection()
          selection?.removeAllRanges()
          selection?.addRange(range)
        }
        setCopyStatus(t('gateway-key-copy-selected'))
        return
      }
      setCopyStatus(t('page-copied'))
    }
    if (navigator.clipboard === undefined) {
      said(false)
      return
    }
    navigator.clipboard.writeText(key).then(
      () => said(true),
      () => said(false),
    )
  }

  /** Done (GK.13): the panel leaves with the key, the selection goes with it,
   *  the opener takes the focus active, the list reads once (the new row
   *  appears) and the poll resumes 5 s later. */
  function pressDone() {
    copyEpoch.current += 1
    window.getSelection()?.removeAllRanges()
    flushSync(() => {
      setMade(null)
      setCopyStatus('')
    })
    document.getElementById('gateway-keys-new')?.focus()
    onAction(false)
    void readList(true)
    // The keyless warning follows the new key at once (68 NK.4).
    onKeysSettled()
  }

  // Off a secure context the form carries the plain-HTTP note (GK.8); jsdom
  // and a browser that does not define it read as secure (undefined counts
  // as true).
  const insecure = window.isSecureContext === false

  return (
    <section id="gateway-keys" aria-labelledby="gateway-keys-title">
      <h2 id="gateway-keys-title">{t('gateway-keys-title')}</h2>
      <p className="intro">{t('gateway-keys-intro')}</p>
      {/* Always in the page, empty until a delete says something (4.1.3),
          and never hidden: a region added with its text is not announced. */}
      <p role="status" id="gateway-keys-status">
        {status}
      </p>
      {alert !== null && (
        <p role="alert" id="gateway-keys-alert" className="save-alert">
          {alert}
        </p>
      )}
      {failed !== null ? (
        <>
          <p>{failed}</p>
          <ReadAgain
            onRead={() => {
              // The visible read: the failure goes and the loading line shows
              // while it runs (an event handler, so the state sets here are
              // not the set-state-in-effect error the mount read avoids).
              setFailed(null)
              setLoading(true)
              return readList(false).then(() => undefined)
            }}
          />
        </>
      ) : loading || keys === null ? (
        // A plain paragraph, not a live region, as the Hugging Face card's
        // loading line (GK.2).
        <p className="muted">{t('gateway-keys-loading')}</p>
      ) : keys.length === 0 ? (
        <p>{t('gateway-keys-empty')}</p>
      ) : (
        <div className="table-scroll">
          <table className="gateway-keys" aria-labelledby="gateway-keys-title">
            <thead>
              <tr>
                <th scope="col">{t('gateway-keys-column-name')}</th>
                <th scope="col">{t('gateway-keys-column-created')}</th>
                <th scope="col">{t('gateway-keys-column-created-by')}</th>
                {/* The column of the row's actions (22 D4.23), as 61 GK.3
                    amended by the GK2a review: its word is for a reader, so
                    the column is announced; the eye sees no heading over an
                    icon. The head is a plain th holding the hidden span,
                    never a th of its own: an absolutely positioned cell
                    drops out of the header row, whose rule then stops short
                    of the last column. */}
                <th scope="col">
                  <span className="visually-hidden">
                    {t('profiles-column-actions')}
                  </span>
                </th>
              </tr>
            </thead>
            <tbody>
              {keys.map((k) => (
                <Fragment key={k.id}>
                  <tr>
                    <td>
                      {/* The name as text (a key has no page) and the id on
                          its own muted mono line (decision 5): it tells two
                          same-named keys apart and the key text starts with
                          it. Below 45em the cell also carries the created
                          line (61 GK.3, as the GK2a review amends it). */}
                      {k.name}
                      <span className="muted mono">
                        {t('gateway-keys-id', k.id)}
                      </span>
                      <CreatedLine
                        iso={new Date(k.created * 1000).toISOString()}
                        at={moment(k.created)}
                        by={k.createdBy}
                      />
                    </td>
                    <td>
                      <time dateTime={new Date(k.created * 1000).toISOString()}>
                        {moment(k.created)}
                      </time>
                    </td>
                    <td>{k.createdBy}</td>
                    <td>
                      <RowDelete
                        domId={`gateway-key-delete-${k.id}`}
                        name={t('gateway-key-delete-row', k.name)}
                        reason={null}
                        disabled={false}
                        busy={deleting}
                        open={confirming === k.id}
                        onPress={() =>
                          confirming === k.id
                            ? closeConfirm()
                            : openConfirm(k.id)
                        }
                      />
                    </td>
                  </tr>
                  {confirming === k.id && (
                    <ConfirmRow
                      columns={4}
                      question={
                        keys.length === 1
                          ? t('gateway-key-delete-last-question', k.name, k.id)
                          : t('gateway-key-delete-question', k.name, k.id)
                      }
                      notice={
                        keys.length === 1
                          ? lastKeyNetwork
                            ? t('gateway-key-delete-last-network')
                            : t('gateway-key-delete-last-loopback')
                          : undefined
                      }
                      status={groupStatus}
                      alert={
                        groupAlert === null
                          ? null
                          : { text: groupAlert, signIn: false }
                      }
                      running={deleting}
                      onConfirm={() => void confirmDelete()}
                      onCancel={closeConfirm}
                      onSignIn={() => undefined}
                    />
                  )}
                </Fragment>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {/* The + of the create (GK.6, GK.7): it toggles the form right after
          it, and is inert while the one-time panel shows (GK.11). */}
      {keys !== null && (
        <button
          type="button"
          id="gateway-keys-new"
          className={made !== null ? 'ot-add inactive' : 'ot-add'}
          aria-expanded={open}
          aria-disabled={made !== null || undefined}
          onClick={() => {
            if (made !== null) return
            if (open) closeForm()
            else setOpen(true)
          }}
        >
          <Icon name="plus" />
          <span className="visually-hidden">{t('gateway-keys-new')}</span>
        </button>
      )}
      {/* The one-time panel (GK.11, as GK.16 and GK.17 amend it): in the
          form's place, a group named by its heading, not a dialog: the key
          boxed as a read-only value, then Copy (the step that keeps the key,
          the main one) and Done in the form's own row, and the copy status
          always in the DOM after the row. */}
      {made !== null && (
        <div
          id="gateway-key-made"
          className="gateway-key-made"
          role="group"
          aria-labelledby="gateway-key-made-heading"
        >
          <h3 id="gateway-key-made-heading">
            {t('gateway-key-made-title', made.name)}
          </h3>
          <p id="gateway-key-made-notice" className="notice">
            <Icon name="triangle-alert" />
            <span>{t('gateway-key-made-once')}</span>
          </p>
          <span
            id="gateway-key-text"
            className="mono gateway-key-text"
            ref={keySpan}
          >
            {made.key}
          </span>
          <div className="save-actions">
            <button
              type="button"
              id="gateway-key-copy"
              className="primary"
              aria-describedby="gateway-key-made-notice"
              onClick={copyKey}
            >
              <Icon name="copy" />
              {t('gateway-key-copy')}
            </button>
            <button
              type="button"
              id="gateway-key-done"
              className="secondary"
              onClick={pressDone}
            >
              {t('gateway-key-done')}
            </button>
          </div>
          {/* Always in the DOM, empty until a copy says something (4.1.3),
              and never hidden: a region added with its text is not announced. */}
          <p role="status" id="gateway-key-copy-status">
            {copyStatus}
          </p>
        </div>
      )}
      {/* The create form (GK.7, GK.8): right after the +, named by its
          heading; Name with its hint, the plain-HTTP note off a secure
          context between Name and the buttons, Create and Cancel, then the
          status line and the alert place. */}
      {open && made === null && (
        <form
          className="form-in-place"
          aria-labelledby="gateway-keys-new-heading"
          onSubmit={(e) => {
            e.preventDefault()
            create()
          }}
          onKeyDown={(e) => {
            // Escape closes the form, as Cancel does; not while a create runs
            // (GK.7).
            if (e.key === 'Escape' && !sending.current) closeForm()
          }}
        >
          <h3 id="gateway-keys-new-heading">{t('gateway-keys-new')}</h3>
          <CreateField
            id="gateway-key-name"
            label={t('gateway-key-name')}
            hint={t('gateway-key-name-hint')}
            error={nameError ?? undefined}
          >
            <input
              id="gateway-key-name"
              type="text"
              spellCheck={false}
              autoCorrect="off"
              autoComplete="off"
              value={name}
              onChange={(e) => {
                setName(e.target.value)
                // An edit of Name clears its error (GK.9).
                setNameError(null)
              }}
              aria-describedby={
                nameError === null
                  ? 'gateway-key-name-hint'
                  : 'gateway-key-name-hint gateway-key-name-error'
              }
              aria-invalid={nameError !== null || undefined}
            />
          </CreateField>
          {insecure && (
            <p id="gateway-key-plain-http" className="notice">
              <Icon name="triangle-alert" />
              <span>{t('gateway-key-plain-http')}</span>
            </p>
          )}
          <div className="save-actions">
            <button
              ref={createRef}
              type="submit"
              className="primary"
              aria-disabled={sent || undefined}
              aria-describedby={insecure ? 'gateway-key-plain-http' : undefined}
            >
              {t('create-button')}
            </button>
            <button
              type="button"
              className="secondary"
              aria-disabled={sent || undefined}
              onClick={closeForm}
            >
              {t('create-cancel')}
            </button>
          </div>
          <p role="status" className="save-status" aria-live="polite">
            {formStatus}
          </p>
          {formAlert !== null && (
            <p role="alert" className="save-alert">
              {formAlert}
            </p>
          )}
        </form>
      )}
    </section>
  )
}
