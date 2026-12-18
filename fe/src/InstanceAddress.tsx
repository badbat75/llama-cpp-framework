// The instance page's Address section (fe/briefs/26-instance-profiles.md,
// 26.14; the Bind choice and the Port of fe/briefs/66-bind-choice.md, slice
// 66c): where the instance listens, the Bind choice and a Port field with a
// Dynamic box, written by one Save through `PUT /api/instances/<id>/address`
// with the body `{bind, port, dynamicPort}` (never `hostname`). The page
// checks the choice and the port before it sends: a mode chosen, Only these
// with at least one tick, and, Dynamic unticked, a whole number from 1 to
// 65535. A choice with a public address asks first whatever the state, and a
// changed address or port of a running instance asks that it will restart; at
// the verb the section writes, and at a 2xx whose `running` names the
// instance it asks the page to run its head Restart (BI.6), and when the
// page cannot take it no restart is sent and the line says restart it to
// apply (66c review D2). A stopped instance just saves and the page reads its
// list again for the drawn port (BI.4). A refusal that names a control marks it and its text goes under it;
// every other one goes in the section's alert, with a Sign in when the session
// ended. The text is in strings/en_US.json.
import { useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { apiError, call, isRecord, sessionRevoked, type Reply } from './api.ts'
import {
  BindChoice,
  canonicalBind,
  interfacesIn,
  listedRows,
  pendingRows,
  publicAddresses,
  type BindInterface,
  type BindMode,
  type BindRow,
} from './BindChoice.tsx'
import { DefaultBoxField } from './Field.tsx'
import {
  bindWords,
  initialMode,
  names,
  refusalMark,
} from './GatewayBindSection.tsx'
import { Icon } from './Icon.tsx'
import type { Instance } from './Instances.tsx'
import { NotConvergedRows } from './NotConverged.tsx'
import type { RunCounts } from './run.ts'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { t } from './strings.ts'
import { rowsOf, type NotConvergedRow } from './unfit.ts'

/** The control an error marks: the Bind choice, the Port input, or the Dynamic
 * box (the box takes the marks of a port the manager could not draw, the
 * DESIGN.md ruling of 2026-12-11). */
type ErrorArea = 'bind' | 'port' | 'dynamic'

type Error = { text: string; area: ErrorArea; invalid: string }

/** The open ask group (BI.5, BI.8): `restart` the save will restart the
 * instance, `pubs` the public addresses of the choice the Notice names. */
type Ask = { restart: boolean; pubs: string[] }

/** The port the page sends: a whole number from 1 to 65535 in digits. */
function portIsValid(text: string): boolean {
  return /^\d+$/.test(text) && Number(text) >= 1 && Number(text) <= 65535
}

/** A port as the comparison reads it: a whole number as its value, so `08080`
 * and `8080` are the same port (30 N1.6). */
function portKey(text: string): string {
  const v = text.trim()
  return /^\d+$/.test(v) ? String(Number(v)) : v
}

export function InstanceAddress({
  id,
  fieldId,
  hostname,
  port,
  bind,
  dynamicPort,
  state,
  runs,
  onSignIn,
  onSaved,
  onDirty,
  nameOf,
  onRestart,
}: {
  id: string
  /** The ids of the section's controls, as the page gives them. */
  fieldId: string
  /** The record's earlier host, null when it sets none: the legacy Notice's
   * word (66c BI.10). */
  hostname: string | null
  /** The record's port, 0 when it has none. */
  port: number
  /** The record's canonical bind, `""` when the manager did not convert an
   * earlier address (66c BI.10). */
  bind: string
  /** Whether the manager draws the port (66c BI.1). */
  dynamicPort: boolean
  /** The instance's state: a running one asks before a changed address (BI.5). */
  state: string
  /** The page's head run actions (56 RO.14): the counters the restart line
   * ends on. */
  runs: RunCounts
  /** The alert's Sign in, opening the page's dialog for `controlId`. */
  onSignIn: (controlId: string) => void
  /** A save wrote or the list is read again: the page reads its instances
   * list again and answers the fresh row, for the status the re-read port
   * needs (BI.4); undefined when the read does not name the instance. */
  onSaved: () => Promise<Instance | undefined>
  /** The address's unsaved changes, said to the page (30 N1.6). */
  onDirty: (dirty: boolean) => void
  /** The name of an instance id, for the rows a save leaves (30 N2.10). */
  nameOf: (id: string) => string
  /** The page's head Restart (BI.6): run exactly as a click on it, and the
   * word on whether the restart was sent (66c review D2): false when a head
   * action is in flight or the state refuses it, and then none is sent. */
  onRestart: () => boolean
}) {
  const recordBind = bind
  const recordPort = port > 0 ? String(port) : ''
  const recordDynamic = dynamicPort
  // The form: the mode and the ticks of the choice, Dynamic, the port text.
  const [mode, setMode] = useState<BindMode>(() =>
    initialMode(recordBind === '' ? null : recordBind),
  )
  const [checked, setChecked] = useState<string[]>(() => names(recordBind))
  const [dynamic, setDynamic] = useState(recordDynamic)
  const [portText, setPortText] = useState(recordPort)
  // The values the instance has: the record's until a save writes, then the
  // values written (30 N1.7), without waiting for the list's read. The record
  // of a later read replaces them.
  const [known, setKnown] = useState({
    bind: recordBind,
    port: recordPort,
    dynamic: recordDynamic,
  })
  const [saved, setSaved] = useState({
    bind: recordBind,
    port: recordPort,
    dynamic: recordDynamic,
  })
  // The page's checks, and the refusal that names a control: the text under
  // it; the ask group (BI.5, BI.8), the write in flight, the status, the
  // section's alert, the rows a save leaves (30 N2.7) and the counters the
  // restart line was set with (56 RO.14).
  const [error, setError] = useState<Error | null>(null)
  const [ask, setAsk] = useState<Ask | null>(null)
  const [busy, setBusy] = useState(false)
  // The write's guard (66c review D1): a ref, set at `submit`'s entry before
  // its first await, so a second click on the ask group's verb or on Save
  // while the PUT runs lands nowhere even before the aria-disabled render;
  // cleared when the PUT settles.
  const writing = useRef(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  // Null for the lines no run ends; the restart line (BI.7) is set with the
  // counters as they are when the answer arrives, and a head run answered 2xx
  // after it ends the line.
  const [restartAt, setRestartAt] = useState<RunCounts | null>(null)
  // The interface read (decision 8): the section's own.
  const [ifaces, setIfaces] = useState<{
    read: 'pending' | 'ok' | 'failed'
    list: BindInterface[]
  }>({ read: 'pending', list: [] })
  const [rereading, setRereading] = useState(false)
  const refocus = useRef(false)
  const readInterfaces = useCallback(() => {
    return call('/api/node/interfaces')
      .then((reply) => {
        if (reply.ok) {
          const parsed = interfacesIn(reply.body)
          setIfaces(
            parsed === null
              ? { read: 'failed', list: [] }
              : { read: 'ok', list: parsed },
          )
          return
        }
        // A 401 is the section's Sign in, as a save's 401 (2.3, 55 NS4c.8).
        if (reply.status === 401)
          setAlert({ text: t('session-ended-retry'), signIn: true })
        setIfaces({ read: 'failed', list: [] })
      })
      .catch(() => {
        setIfaces({ read: 'failed', list: [] })
      })
  }, [])
  useEffect(() => {
    void readInterfaces()
  }, [readInterfaces])

  const listed = ifaces.read === 'ok' ? ifaces.list : null
  const canonical = canonicalBind(mode, checked, listed)
  const bindChanged = canonical !== saved.bind
  const portChanged = !dynamic && portKey(portText) !== portKey(saved.port)
  const dynamicChanged = dynamic !== saved.dynamic
  // A clean form follows a later record (30 N3.7); a dirty one keeps what was
  // typed and is compared with the record.
  if (
    known.bind !== recordBind ||
    known.port !== recordPort ||
    known.dynamic !== recordDynamic
  ) {
    const clean = !bindChanged && !portChanged && !dynamicChanged
    setKnown({ bind: recordBind, port: recordPort, dynamic: recordDynamic })
    setSaved({ bind: recordBind, port: recordPort, dynamic: recordDynamic })
    if (clean) {
      setMode(initialMode(recordBind === '' ? null : recordBind))
      setChecked(names(recordBind))
      setDynamic(recordDynamic)
      setPortText(recordPort)
    }
  }
  // Dirty while the choice, the port or Dynamic differs from the saved one
  // (30 N1.6, BI.2: Dynamic alone changed is a change).
  const dirty = bindChanged || portChanged || dynamicChanged
  useWarnOnLeave(dirty)
  useDirtyReport(dirty, onDirty)
  // The rows of the list for the state the read is in (2.3): a pending or
  // failed read keeps the saved and the ticked names with no line, so the rows
  // stay mounted over it and a refusal's marked box keeps the focus.
  const savedNames = names(saved.bind)
  const rows: BindRow[] =
    ifaces.read === 'ok'
      ? listedRows(ifaces.list, savedNames)
      : pendingRows(savedNames, checked)
  // After a "Read again" the answer lands the focus on the first enabled
  // checkbox, the All radio when none is (2.3, BI.12).
  useEffect(() => {
    if (ifaces.read !== 'ok' || !refocus.current) return
    refocus.current = false
    const target = mode === 'all' ? `${fieldId}-mode-all` : `${fieldId}-box-0`
    document.getElementById(target)?.focus()
  }, [ifaces, mode, fieldId])
  // Read by the save's answer: the run counters when the answer arrives
  // (56 RO.14); the click's closure would hold the ones of its render.
  const runsNow = useRef(runs)
  useEffect(() => {
    runsNow.current = runs
  })
  const running =
    state === 'active' || state === 'activating' || state === 'reloading'

  // The earlier address the manager did not convert (BI.10): the Notice above
  // the radios inside the field, until a save replaces the address.
  const legacyNotice =
    recordBind === '' ? (
      <p className="notice" id={`${fieldId}-legacy`}>
        <Icon name="triangle-alert" />
        <span>
          {hostname === null
            ? t('instance-bind-from-profile')
            : t('instance-bind-legacy', hostname)}
        </span>
      </p>
    ) : null

  // 56 RO.14: a head run clicked after the restart line and answered 2xx ends
  // it, both counters past the values the line was set with; a failed run
  // moves only `started`, and a run already in flight when the write answered
  // is counted in `restartAt`, so its answer ends nothing.
  const ended =
    restartAt !== null &&
    runs.started > restartAt.started &&
    runs.sent > restartAt.sent

  /** The element a marked control is: `all` the All radio, `port` the port
   * input, `dynamic` the Dynamic box, any other name the row's checkbox,
   * looked up by name in the rows (the ids take the row's index, brief 66
   * review D2). */
  const markEl = (name: string): HTMLElement | null => {
    if (name === 'all') return document.getElementById(`${fieldId}-mode-all`)
    if (name === 'port')
      return document.getElementById(`${fieldId}-port-control`)
    if (name === 'dynamic')
      return document.getElementById(`${fieldId}-port-box`)
    const index = rows.findIndex((one) => one.name === name)
    return index === -1
      ? null
      : document.getElementById(`${fieldId}-box-${index}`)
  }

  /** A failure with no field: the focus rests on the section's Save button. */
  const focusSave = () => {
    document.getElementById(`${fieldId}-save`)?.focus()
  }

  /** An edit of the choice, the port or Dynamic: the field error goes and an
   * open confirm group closes silently while no write runs (2.2). */
  const edit = () => {
    setError(null)
    if (ask !== null && !busy) setAsk(null)
  }

  const onMode = (next: BindMode) => {
    edit()
    setMode(next)
  }

  const onToggle = (name: string, on: boolean) => {
    edit()
    setChecked(on ? [...checked, name] : checked.filter((one) => one !== name))
  }

  const onPort = (text: string) => {
    edit()
    setPortText(text)
  }

  // Ticking Dynamic shows the port the instance has and disables the input;
  // unticking it enables the input over the text it held (BI.2).
  const onDynamic = (ticked: boolean) => {
    edit()
    setDynamic(ticked)
    if (ticked) setPortText(recordPort)
  }

  const readAgain = () => {
    // The button is aria-disabled while its read runs; a second click lands
    // nowhere (as the Save's busy guard, 2.3's focus waits for one answer).
    if (rereading) return
    refocus.current = true
    setRereading(true)
    void readInterfaces().finally(() => setRereading(false))
  }

  /** A refusal of the write (BI.9): the key's text under the control it names,
   * the control marked and focused; the bind refusals mark the choice and the
   * two that name a bad list read it again; the rest go in the section's
   * alert. */
  const fail = (reply: Reply) => {
    if (reply.status === 401) {
      setAlert({ text: t('session-ended-retry'), signIn: true })
      focusSave()
      return
    }
    if (sessionRevoked(reply)) {
      setAlert({ text: t('session-revoked'), signIn: false })
      focusSave()
      return
    }
    const refusal = apiError(reply.body)
    const key = refusal?.key ?? ''
    const args = refusal?.args ?? []
    // The words are in the DOM and the control marked before the focus lands
    // (55 NS4c.7).
    const fieldError = (text: string, area: ErrorArea, invalid: string) => {
      flushSync(() => setError({ text, area, invalid }))
      markEl(invalid)?.focus()
    }
    switch (key) {
      case 'bind-interface-unknown':
        fieldError(
          t('api-bind-interface-unknown', ...args),
          'bind',
          refusalMark(args, mode, rows, checked, savedNames),
        )
        void readInterfaces()
        return
      case 'bind-no-address':
        fieldError(
          t('api-bind-no-address'),
          'bind',
          refusalMark(args, mode, rows, checked, savedNames),
        )
        void readInterfaces()
        return
      case 'bind-loopback-interface':
        fieldError(
          t('api-bind-loopback-interface'),
          'bind',
          refusalMark(args, mode, rows, checked, savedNames),
        )
        return
      case 'bind-invalid':
        fieldError(
          t('api-bind-invalid'),
          'bind',
          refusalMark(args, mode, rows, checked, savedNames),
        )
        return
      case 'invalid-hostname':
        fieldError(
          t('api-invalid-hostname', ...args),
          'bind',
          refusalMark(args, mode, rows, checked, savedNames),
        )
        return
      case 'invalid-port':
        fieldError(t('field-error-port'), 'port', 'port')
        return
      // A Strata instance listens on one address (brief 98.9): its refusals
      // name the Bind field.
      case 'strata-one-address':
        fieldError(
          t('api-strata-one-address'),
          'bind',
          refusalMark(args, mode, rows, checked, savedNames),
        )
        return
      case 'strata-bind-interface-absent':
        fieldError(
          t('api-strata-bind-interface-absent', ...args),
          'bind',
          refusalMark(args, mode, rows, checked, savedNames),
        )
        return
      case 'address-in-use':
        fieldError(t('api-address-in-use', ...args), 'port', 'port')
        return
      case 'gateway-port-in-use':
        fieldError(t('api-gateway-port-in-use'), 'port', 'port')
        return
      case 'bff-port-in-use':
        fieldError(t('api-bff-port-in-use'), 'port', 'port')
        return
      case 'no-free-port':
        fieldError(
          t('instance-bind-no-free-port', ...args),
          'dynamic',
          'dynamic',
        )
        return
      case 'engine-ports-invalid':
        fieldError(t('api-engine-ports-invalid', ...args), 'dynamic', 'dynamic')
        return
      case 'stale-revision':
        // The record changed elsewhere: the alert says it, the page reads the
        // list again, and the user's edits stay (BI.9).
        flushSync(() => setAlert({ text: t('save-rebased'), signIn: false }))
        focusSave()
        void onSaved()
        return
      case 'client-no-instance':
        setAlert({ text: t('instance-gone'), signIn: false })
        focusSave()
        return
      case 'client-not-authorized':
        setAlert({ text: t('api-client-not-authorized'), signIn: false })
        focusSave()
        return
      case 'client-unavailable':
        setAlert({ text: t('api-client-unavailable'), signIn: false })
        focusSave()
        return
      case 'client-service-failed':
        setAlert({ text: t('api-client-service-failed'), signIn: false })
        focusSave()
        return
      case 'client-timeout':
        // The write may have landed: the list is read again (55 NS4c.8).
        setAlert({ text: t('write-timeout'), signIn: false })
        focusSave()
        void onSaved()
        return
      default:
        setAlert({
          text:
            reply.status === 422 ? t('api-other', key) : t('request-failed'),
          signIn: false,
        })
        focusSave()
    }
  }

  /** The one PUT, then the answer (BI.3 to BI.7): the group closed before the
   * outcome renders and the focus back on Save; a 2xx whose `running` names
   * the instance after a restart ask runs the page's head Restart. */
  const submit = async () => {
    // 66c review D1: the guard is set here, synchronously, so the verb of an
    // open ask group (or Save) sends one PUT however often it is pressed.
    if (writing.current) return
    writing.current = true
    const viaRestart = ask !== null && ask.restart
    const sentBind = canonical
    const wasDynamic = dynamic
    const believedPort = wasDynamic ? recordPort : portText.trim()
    const words = bindWords(sentBind)
    setBusy(true)
    let reply: Reply | undefined
    try {
      reply = await call(`/api/instances/${encodeURIComponent(id)}/address`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          bind: sentBind,
          port: wasDynamic ? null : Number(portText.trim()),
          dynamicPort: wasDynamic,
        }),
      })
    } catch {
      reply = undefined
    } finally {
      writing.current = false
    }
    flushSync(() => setAsk(null))
    if (reply === undefined) {
      setStatus('')
      setAlert({ text: t('request-failed'), signIn: false })
      focusSave()
      setBusy(false)
      return
    }
    if (!reply.ok) {
      setStatus('')
      fail(reply)
      setBusy(false)
      return
    }
    const runningNow =
      isRecord(reply.body) && Array.isArray(reply.body.running)
        ? reply.body.running.filter(
            (one): one is string => typeof one === 'string',
          )
        : []
    // The answer's port when it is a positive whole number (BL6p): a Dynamic
    // save answers the port the manager drew from the pool, which the record
    // still names the old one of. The believed port stands otherwise.
    const answeredPort = isRecord(reply.body) ? reply.body.port : undefined
    const savedPort =
      typeof answeredPort === 'number' &&
      Number.isInteger(answeredPort) &&
      answeredPort > 0
        ? String(answeredPort)
        : believedPort
    const unfitRows = rowsOf(reply.body)
    setSaved({ bind: sentBind, port: savedPort, dynamic: wasDynamic })
    // Its own row is not shown: the status and the header's notice say it
    // (30 N3.5). A row for this instance: its settings did not apply, which
    // the words "listens on" would hide (30 N2.8).
    const unfitHere = unfitRows.some((row) => row.instance === id)
    setUnfit(unfitRows.filter((row) => row.instance !== id))
    if (unfitHere) {
      setRestartAt(null)
      setStatus(t('save-saved-unfit'))
      void onSaved()
    } else if (runningNow.includes(id)) {
      if (viaRestart) {
        // The page's own Restart, exactly as a click on it (BI.6): the restart
        // is sent, no Saved line is shown and the page's head carries the run's
        // own status (BL6r). A head action in flight or a state that refuses it
        // (66c review D2): no restart is sent, and the line says restart it to
        // apply, as a save made while stopped (BI.7, 56 RO.14).
        if (onRestart()) {
          setStatus('')
          setRestartAt(null)
        } else {
          setStatus(t('instance-bind-saved-restart', savedPort, words))
          setRestartAt({
            started: runsNow.current.started,
            sent: runsNow.current.sent,
          })
        }
        void onSaved()
      } else {
        // It was stopped at the click and started meanwhile: no restart is
        // sent; a later head run ends the line (BI.7, 56 RO.14).
        setStatus(t('instance-bind-saved-restart', savedPort, words))
        setRestartAt({
          started: runsNow.current.started,
          sent: runsNow.current.sent,
        })
        void onSaved()
      }
    } else if (viaRestart) {
      // The manager kept the port (ticking Dynamic) or the render moved
      // nothing here: nothing restarts and the status says so (BI.6).
      setStatus(t('instance-bind-saved-same', savedPort, words))
      setRestartAt(null)
      void onSaved()
    } else {
      setRestartAt(null)
      const fresh = await onSaved()
      setStatus(
        fresh === undefined
          ? t('instance-bind-saved-noport', words)
          : t('instance-bind-saved', String(fresh.port), bindWords(fresh.bind)),
      )
    }
    focusSave()
    setBusy(false)
  }

  /** Save (BI.4, BI.5, BI.8): the page's checks in order, first failure
   * winning, then the ask group or the write. */
  const save = () => {
    if (busy) return
    setAlert(null)
    setStatus('')
    setUnfit([])
    if (mode === 'none') {
      flushSync(() =>
        setError({
          text: t('bind-error-choose'),
          area: 'bind',
          invalid: 'all',
        }),
      )
      markEl('all')?.focus()
      return
    }
    if (mode === 'only' && checked.length === 0) {
      flushSync(() =>
        setError({
          text: t('bind-error-none'),
          area: 'bind',
          invalid: 'localhost',
        }),
      )
      markEl('localhost')?.focus()
      return
    }
    if (!dynamic) {
      const trimmed = portText.trim()
      if (trimmed === '') {
        flushSync(() =>
          setError({
            text: t('field-error-required'),
            area: 'port',
            invalid: 'port',
          }),
        )
        markEl('port')?.focus()
        return
      }
      if (!portIsValid(trimmed)) {
        flushSync(() =>
          setError({
            text: t('field-error-port'),
            area: 'port',
            invalid: 'port',
          }),
        )
        markEl('port')?.focus()
        return
      }
    }
    setError(null)
    // No public check is possible while the list is unread (2.3).
    const pubs =
      ifaces.read === 'ok' ? publicAddresses(mode, checked, ifaces.list) : []
    // A running instance asks when the choice or the typed port changed, or
    // Dynamic is newly ticked (decision 5); unticking Dynamic alone does not.
    const restartAsk =
      running && (bindChanged || portChanged || (dynamic && !saved.dynamic))
    if (pubs.length > 0 || restartAsk) {
      setAsk({ restart: restartAsk, pubs })
      return
    }
    void submit()
  }

  /** Cancel or Escape on the open group: it closes and the focus returns to
   * Save, the edits kept (BI.5). A write in flight keeps it. */
  const closeAsk = () => {
    if (busy) return
    flushSync(() => setAsk(null))
    document.getElementById(`${fieldId}-save`)?.focus()
  }

  return (
    <section className="instance-server-switch">
      <h2>{t('instance-address-title')}</h2>
      {/* The choice shows while the read runs too (66c review D3): the pending
          rows (the localhost line over the saved and the ticked names) and the
          reading line hold the space, so the read's answer swaps the rows in
          and Save does not jump. */}
      <BindChoice
        id={fieldId}
        rows={rows}
        read={ifaces.read}
        rereading={rereading}
        mode={mode}
        checked={checked}
        error={error?.area === 'bind' ? error.text : null}
        invalid={error?.area === 'bind' ? error.invalid : null}
        topNotice={legacyNotice}
        topNoticeId={legacyNotice === null ? undefined : `${fieldId}-legacy`}
        onMode={onMode}
        onToggle={onToggle}
        onReadAgain={readAgain}
      />
      <DefaultBoxField
        id={`${fieldId}-port`}
        label={t('instance-address-port')}
        box={t('instance-port-dynamic')}
        ticked={dynamic}
        text={portText}
        numeric
        error={error !== null && error.area !== 'bind' ? error.text : undefined}
        errorAlert
        onTick={onDynamic}
        onText={onPort}
      />
      {/* Save sits under its controls (120 FU120.7): a field row of its own
          whose label cell is empty, so the grid puts it in the control column
          at every label column width. */}
      <div className="field">
        <span className="field-label" aria-hidden="true" />
        <div className="field-control">
          <button
            id={`${fieldId}-save`}
            type="button"
            className="secondary"
            aria-disabled={busy ? 'true' : undefined}
            onClick={() => void save()}
          >
            {t('instance-address-save')}
          </button>
        </div>
      </div>
      {ask !== null && (
        <AddressConfirm
          fieldId={fieldId}
          question={
            ask.restart
              ? t('instance-bind-restart-question')
              : t('bind-public-question')
          }
          verb={
            ask.restart
              ? t('instance-bind-restart-confirm')
              : t('bind-confirm-save')
          }
          pubs={ask.pubs}
          busy={busy}
          onConfirm={() => void submit()}
          onCancel={closeAsk}
        />
      )}
      <p role="status" className="instance-server-switch-status">
        {ended ? '' : status}
      </p>
      <NotConvergedRows rows={unfit} nameOf={nameOf} />
      {alert !== null && (
        <p role="alert" className="instance-server-switch-alert">
          {alert.text}
        </p>
      )}
      {alert?.signIn && (
        <button
          id={`${fieldId}-sign-in`}
          type="button"
          className="secondary"
          onClick={() => onSignIn(`${fieldId}-save`)}
        >
          {t('session-sign-in')}
        </button>
      )}
    </section>
  )
}

/** The ask group (BI.5, BI.8): the question that names the instance or asks
 * for the public address, the Notice naming the public addresses, then the
 * verb and Cancel in the row of the app's `.confirm-group`, Cancel focused on
 * mount (the verb one Tab away before it in the DOM), Escape closing it. */
function AddressConfirm({
  fieldId,
  question,
  verb,
  pubs,
  busy,
  onConfirm,
  onCancel,
}: {
  fieldId: string
  question: string
  verb: string
  pubs: string[]
  busy: boolean
  onConfirm: () => void
  onCancel: () => void
}) {
  useEffect(() => {
    document.getElementById(`${fieldId}-confirm-cancel`)?.focus()
  }, [fieldId])
  return (
    <div
      role="group"
      className="confirm-group"
      aria-labelledby={`${fieldId}-confirm-question`}
      aria-describedby={
        pubs.length > 0 ? `${fieldId}-confirm-public` : undefined
      }
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !busy) onCancel()
      }}
    >
      <p id={`${fieldId}-confirm-question`}>{question}</p>
      {pubs.length > 0 && (
        <p id={`${fieldId}-confirm-public`} className="notice">
          <Icon name="triangle-alert" />
          <span>{t('bind-public-instance', pubs.join(', '))}</span>
        </p>
      )}
      <div className="save-actions">
        <button
          type="button"
          className="primary"
          aria-disabled={busy || undefined}
          onClick={onConfirm}
        >
          {verb}
        </button>
        <button
          id={`${fieldId}-confirm-cancel`}
          type="button"
          className="secondary"
          aria-disabled={busy || undefined}
          onClick={onCancel}
        >
          {t('confirm-cancel')}
        </button>
      </div>
    </div>
  )
}
