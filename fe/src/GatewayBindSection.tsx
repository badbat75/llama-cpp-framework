// The Gateway section of the Network page (fe/briefs/66-bind-choice.md, slice
// 66a): the Bind choice and the Port field of the gateway's address, saved on
// its own through PUT /api/settings/gateway.listen with the object the bff takes
// for a Bind choice ({value: {bind, port}, expected: revision}). A save whose
// choice includes a public address asks first (decision 5): the confirm group
// names the public addresses and its verb sends. After a 204 the section reads
// the settings again and says the gateway is restarting or not running (BC.9).
// A 422 refusal lands under the field its key names, dispatching on the key and
// not on the reply's `field`, which is the setting's name; a 409 rebases the
// section on the fresh line with the clash line and its Use this value (BC.10).
// The web UI's section and the range keep SaveSection; this is the gateway's own
// (DESIGN.md 5.2 "Section save").
import { useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { apiError, call, isRecord, sessionRevoked, type Reply } from './api.ts'
import {
  BindChoice,
  bindFieldsOf,
  canonicalBind,
  choiceWords,
  firstTicked,
  listedRows,
  pendingRows,
  publicAddresses,
  type BindInterface,
  type BindMode,
  type BindRow,
} from './BindChoice.tsx'
import { GroupField } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { Notice } from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'

/** The saved row the section compares with and sends as `expected`: the read's
 * until a save writes, a 409 rebases or a write that may have landed reads
 * again, then the fresh value. `reason` is the row's refusal, the field's notice
 * (55 NS4c.2, 36 NS3.9: it follows the reach line), null when the read carries
 * none. `legacy` is the earlier literal while the file holds no `Bind` (brief
 * 66, 2.4), null once the row is a choice; the section's Notice names it with
 * the file (66b). */
export type Saved = {
  bind: string | null
  port: number | null
  revision: string
  reason: { key: string; args: string[] } | null
  legacy: string | null
}

/** The row's reason as the field's notice shows it: the parsed refusal, null
 * when the row carries none or one of another shape. */
export function reasonOf(v: unknown): { key: string; args: string[] } | null {
  const row =
    typeof v === 'object' && v !== null && !Array.isArray(v)
      ? (v as Record<string, unknown>)
      : {}
  return row.reason === null || row.reason === undefined
    ? null
    : apiError(row.reason)
}

/** The gateway row and unit's state of a read after the save (BC.9). */
type ReadBack = Saved & { state: string }

/** The section's alert after a failure with no field or a 409: `signIn` adds
 * the Sign in button, `error` the error colour (the rebased words are no
 * error), as SaveSection's (55 NS4c.8). */
type SectionAlert = { text: string; signIn: boolean; error: boolean }

const SETTING = 'gateway.listen'

/** The names a bind carries, in its order. */
export function names(bind: string | null): string[] {
  if (bind === null || bind === 'all') return []
  return bind
    .split(',')
    .map((one) => one.trim())
    .filter((one) => one !== '')
}

/** The mode of a row's bind: `all` checks All, a list checks Only these with
 * its names, null (a value the manager has not converted, 2.4) checks neither. */
export function initialMode(bind: string | null): BindMode {
  if (bind === 'all') return 'all'
  return bind === null ? 'none' : 'only'
}

/** The gateway row and the unit's state of a read: null when the body is not
 * one. The write's own body is not read (55 NS4c.6). */
function readBack(body: unknown): ReadBack | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const fields = bindFieldsOf(body.settings[SETTING])
  const unit = body.gateway
  return {
    bind: fields.bind,
    port: fields.port,
    revision: fields.revision,
    reason: reasonOf(body.settings[SETTING]),
    legacy: fields.legacy,
    state: isRecord(unit) && typeof unit.state === 'string' ? unit.state : '',
  }
}

/** The words a bind names for the clash line: `all` says all interfaces, else
 * the names as the bind carries them. */
export function bindWords(bind: string | null): string {
  if (bind === 'all') return t('bind-words-all')
  return bind ?? ''
}

/** The 422 refusal's text and the field it lands in (BC.10, and the rest of
 * the shared table of 55 NS4c.7 under the Port, whatever field the reply
 * names). The port refusals mark the port input;
 * `node-listen-unavailable` names the port the page sent, not the argument
 * (BC.10). The bind refusals' control is set by the caller (BC.10). A key the
 * page has no text for shows api-other with it. Shared with the Web UI's
 * section (66b BW.6): the two sections refuse with the one table. */
export function refusal422(
  key: string,
  args: string[],
  port: number,
): { text: string; area: 'bind' | 'port'; invalid: string } {
  switch (key) {
    case 'bind-interface-unknown':
      return {
        text: t('api-bind-interface-unknown', ...args),
        area: 'bind',
        invalid: '',
      }
    case 'bind-no-address':
      return { text: t('api-bind-no-address'), area: 'bind', invalid: '' }
    case 'bind-loopback-interface':
      return {
        text: t('api-bind-loopback-interface'),
        area: 'bind',
        invalid: '',
      }
    case 'bind-invalid':
      return { text: t('api-bind-invalid'), area: 'bind', invalid: '' }
    case 'node-listen-invalid':
      return {
        text: t('settings-port-out-of-range'),
        area: 'port',
        invalid: 'port',
      }
    case 'node-port-in-engine-range':
      return {
        text: t('api-node-port-in-engine-range', ...args),
        area: 'port',
        invalid: 'port',
      }
    case 'node-listen-unavailable':
      return {
        text: t('settings-bind-unavailable', String(port)),
        area: 'port',
        invalid: 'port',
      }
    case 'bff-port-in-use':
      return { text: t('api-bff-port-in-use'), area: 'port', invalid: 'port' }
    case 'address-in-use':
      return {
        text: t('settings-port-held-instance', ...args),
        area: 'port',
        invalid: 'port',
      }
    case 'gateway-port-in-use':
      return {
        text: t('api-gateway-port-in-use'),
        area: 'port',
        invalid: 'port',
      }
    // The rest of the shared table of 55 NS4c.7: the gateway's own refusals
    // and the range's, all under the Port (57 decision 5), whatever field the
    // reply names.
    case 'gateway-not-installed':
      return {
        text: t('api-gateway-not-installed'),
        area: 'port',
        invalid: 'port',
      }
    case 'engine-ports-invalid':
      return {
        text: t('api-engine-ports-invalid', ...args),
        area: 'port',
        invalid: 'port',
      }
    case 'engine-ports-hold-component': {
      const [range = '', service = '', held = ''] = args
      const holder =
        service === 'private-ai-bff'
          ? t('settings-holder-bff')
          : service === 'private-ai-gateway'
            ? t('settings-holder-gateway')
            : service
      return {
        text: t('api-engine-ports-hold-component', range, holder, held),
        area: 'port',
        invalid: 'port',
      }
    }
    default:
      return { text: t('api-other', key), area: 'port', invalid: 'port' }
  }
}

/** The control a bind refusal marks (BC.10, amended by 66b): under All
 * interfaces the All radio, whose boxes stay visible but disabled and so can
 * take no mark (66a review, BC.10); else the ticked box `args[0]` names when
 * the save ticked it (the refusal is about that box, 66b BW.6), else the first
 * ticked box the save added or the first ticked one (66a review D1). */
export function refusalMark(
  args: string[],
  mode: BindMode,
  rows: BindRow[],
  checked: string[],
  savedNames: string[],
): string {
  if (mode !== 'all' && args[0] !== undefined && checked.includes(args[0]))
    return args[0]
  return firstTicked(mode, rows, checked, savedNames)
}

export function GatewayBindSection({
  id,
  title,
  intro,
  file,
  saved: initial,
  interfaces,
  rereadInterfaces,
  onSignedOut,
  onRenewed,
  onDirtyChange,
}: {
  /** The section's id: the controls' ids derive from it. */
  id: string
  title: string
  intro: string
  /** The file the row is written to, as the legacy Notice names it (66b
   * BW.7): `gateway.ini` here; the path stays a literal, not a string. */
  file: string
  /** The read's row: the saved bind, port and revision. */
  saved: Saved
  /** The page's interface read: its state and its list (2.3). */
  interfaces: { read: 'pending' | 'ok' | 'failed'; list: BindInterface[] }
  /** The page reads the interfaces again (2.3, BC.10). */
  rereadInterfaces: () => void
  onSignedOut: (reason: SignedOut) => void
  onRenewed: (session: Session) => boolean
  onDirtyChange: (dirty: boolean) => void
}) {
  const [saved, setSaved] = useState<Saved>(initial)
  const [mode, setMode] = useState<BindMode>(() => initialMode(initial.bind))
  const [checked, setChecked] = useState<string[]>(() => names(initial.bind))
  const [portText, setPortText] = useState(() =>
    initial.port === null ? '' : String(initial.port),
  )
  // The error under the field and the control it marks (2.2, BC.7, BC.10).
  const [error, setError] = useState<{
    text: string
    area: 'bind' | 'port'
    invalid: string
  } | null>(null)
  // The public confirm group is open (BC.8): its verb sends, Cancel or Escape
  // closes it and returns the focus to Save.
  const [askOpen, setAskOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<SectionAlert | null>(null)
  // The fresh line of a 409 (BC.10), shown while the section is dirty.
  const [clash, setClash] = useState<{
    bind: string | null
    port: number | null
  } | null>(null)
  const ask = useSignInDialog(`${id}-sign-in`)
  // A "Read the interfaces again" click waits for the answer to land the focus
  // on the first enabled checkbox (BC.11).
  const refocus = useRef(false)
  // A re-read of the interfaces runs (66a review BC.11): the page's read state
  // says pending for the arrival read too, so the section tells the re-read
  // from it and the Read again button stays mounted and focused while its read
  // runs. The flag drops when the re-read answers, whatever it answers; the
  // render-phase adjustment reads the read's state, the page writing no flag
  // of its own.
  const [rereading, setRereading] = useState(false)
  const [prevRead, setPrevRead] = useState(interfaces.read)
  if (prevRead !== interfaces.read) {
    setPrevRead(interfaces.read)
    if (rereading && prevRead === 'pending') setRereading(false)
  }

  const list = interfaces.read === 'ok' ? interfaces.list : null
  const canonical = canonicalBind(mode, checked, list)
  const dirty =
    canonical !== (saved.bind ?? '') || portText !== String(saved.port ?? '')
  useEffect(() => {
    onDirtyChange(dirty)
  }, [dirty, onDirtyChange])

  // The rows of the list for the state the read is in (2.3): a pending or
  // failed read keeps the saved and the ticked names with no line, so the rows
  // stay mounted over it and a refusal's marked box keeps the focus (66a review
  // BC.10, BC.11).
  const savedNames = names(saved.bind)
  const rows =
    interfaces.read === 'ok'
      ? listedRows(interfaces.list, savedNames)
      : pendingRows(savedNames, checked)

  // After a "Read again" the answer lands the focus on the first enabled
  // checkbox, the All radio when none is (BC.11, 2.3).
  useEffect(() => {
    if (interfaces.read !== 'ok' || !refocus.current) return
    refocus.current = false
    // The first row is the localhost row at index 0 in every read state (2.3);
    // the ids take the index, not the name (brief 66 review D2).
    const target = mode === 'all' ? `${id}-mode-all` : `${id}-box-0`
    document.getElementById(target)?.focus()
  }, [interfaces.read, interfaces.list, id, mode, rows, checked])

  /** An edit of the choice or the port: the field error goes, an edit that
   * makes the section clean silently drops an alert that has no button (55
   * NS4c.8) and the clash line (NS4c.9), and an open confirm group closes
   * silently while no write runs (2.2, BC.8). `next` is the state the edit
   * brings, for the clean check; the focus stays where it is. */
  const edit = (next: {
    mode?: BindMode
    checked?: string[]
    port?: string
  }) => {
    setError(null)
    const nextMode = next.mode ?? mode
    const nextChecked = next.checked ?? checked
    const nextPort = next.port ?? portText
    const clean =
      canonicalBind(nextMode, nextChecked, list) === (saved.bind ?? '') &&
      nextPort === String(saved.port ?? '')
    if (clean) {
      setAlert((a) => (a !== null && !a.signIn ? null : a))
      setClash(null)
    }
    if (askOpen && !busy) setAskOpen(false)
  }

  const onMode = (next: BindMode) => {
    edit({ mode: next })
    setMode(next)
  }

  const onToggle = (name: string, on: boolean) => {
    const next = on ? [...checked, name] : checked.filter((one) => one !== name)
    edit({ checked: next })
    setChecked(next)
  }

  const onPort = (text: string) => {
    edit({ port: text })
    setPortText(text)
  }

  /** The element a marked control is: `all` the All radio, `port` the port
   * input, any other name the row's checkbox, looked up by name in the rows
   * (the ids take the row's index, brief 66 review D2). */
  const markEl = (invalid: string): HTMLElement | null => {
    if (invalid === 'all') return document.getElementById(`${id}-mode-all`)
    if (invalid === 'port') return document.getElementById(`${id}-port-control`)
    const index = rows.findIndex((one) => one.name === invalid)
    return index === -1 ? null : document.getElementById(`${id}-box-${index}`)
  }

  /** A failure with no field: the focus rests on the section's Save button and
   * the button is scrolled into view (66b review2, 66e, 66b-r3.3). */
  const focusSave = () => {
    const save = document.getElementById(`${id}-save`)
    save?.focus()
    save?.scrollIntoView?.({ block: 'nearest' })
  }

  /** A best-effort read after a write that may have landed: the fresh row's
   * bind, port and revision become the base (55 NS4c.8's read again). */
  const rereadSaved = async () => {
    try {
      const read = await call('/api/settings')
      if (read.ok) {
        const fresh = readBack(read.body)
        if (fresh !== null)
          setSaved({
            bind: fresh.bind,
            port: fresh.port,
            revision: fresh.revision,
            reason: fresh.reason,
            legacy: fresh.legacy,
          })
      }
    } catch {
      // The base stays as it is.
    }
  }

  /** One failure of the write (BC.10): the 422 refusal under the field its key
   * names, the 409 rebase on the fresh line, or the section's alert. */
  const fail = async (reply: Reply, port: number) => {
    if (reply.status === 401) {
      setAlert({ text: t('session-ended-retry'), signIn: true, error: true })
      setBusy(false)
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    if (reply.status === 409) {
      setStatus(t('save-rebasing'))
      let fresh: ReadBack | null = null
      try {
        const read = await call('/api/settings')
        if (read.ok) fresh = readBack(read.body)
      } catch {
        fresh = null
      }
      if (fresh === null) {
        setAlert({
          text: t('settings-rebase-failed'),
          signIn: false,
          error: true,
        })
        setBusy(false)
        return
      }
      setSaved({
        bind: fresh.bind,
        port: fresh.port,
        revision: fresh.revision,
        reason: fresh.reason,
        legacy: fresh.legacy,
      })
      const landed = fresh
      if (
        canonical === (landed.bind ?? '') &&
        String(port) === String(landed.port ?? '')
      ) {
        // The section already holds the fresh value: nothing left to save
        // (55 NS4c.9's clean line).
        setClash(null)
        setStatus(t('settings-rebased-clean'))
      } else {
        setClash({ bind: landed.bind, port: landed.port })
        flushSync(() => {
          setAlert({
            text: t('settings-rebased'),
            signIn: false,
            error: false,
          })
          setStatus('')
        })
        // The words are in the DOM before the focus lands on the choice's
        // first control.
        document.getElementById(`${id}-mode-all`)?.focus()
      }
      setBusy(false)
      return
    }
    const refusal = apiError(reply.body)
    const key = refusal?.key ?? ''
    const args = refusal?.args ?? []
    if (reply.status === 422) {
      const next = refusal422(key, args, port)
      if (next.area === 'bind')
        // The bind refusals mark the ticked box the refusal names when the
        // save ticked it (66b review BC.10), else the ticked box the save
        // added or the first ticked box, the All radio under All interfaces
        // (BC.10, 66a review, 66a review D1).
        next.invalid = refusalMark(args, mode, rows, checked, savedNames)
      // The words are in the DOM and the control marked before the focus
      // lands (55 NS4c.7).
      flushSync(() => setError(next))
      markEl(next.invalid)?.focus()
      if (next.area === 'bind') {
        // Then the list is read again (BC.10): the focus lands first, and the
        // rows stay mounted over the re-read, so the marked box keeps it
        // (66a review BC.10).
        rereadInterfaces()
      }
      setBusy(false)
      return
    }
    let text: string
    let reread = false
    switch (key) {
      case 'client-unavailable':
        text = t('api-client-unavailable')
        break
      case 'client-timeout':
        // The write may have landed: the section reads again (55 NS4c.8).
        text = t('write-timeout')
        reread = true
        break
      case 'client-service-failed':
        // The file was written; the gateway's restart failed (55 NS4c.8).
        text = t('settings-gateway-restart-failed')
        setSaved((prev) => ({ ...prev, bind: canonical, port }))
        reread = true
        break
      default:
        text = t('request-failed')
    }
    setAlert({ text, signIn: false, error: true })
    // The failure has no field: the focus rests on the section's Save button,
    // scrolled into view (66b review2, 66e, 66b-r3.3).
    focusSave()
    if (reread) await rereadSaved()
    setBusy(false)
  }

  /** A sign-in in the alert's dialog: the page stays only for the same user;
   * the alert goes and the focus returns to the Save (55 NS4c.8). */
  const signedIn = (session: Session) => {
    if (!onRenewed(session)) return
    setAlert(null)
    ask.close(`${id}-save`)
  }

  /** The one PUT (BC.6), then the answer: the group closed before the outcome
   * renders, a 204 reads the settings again and says the restart or the stop
   * (BC.9). */
  const submit = async () => {
    const port = Number(portText.trim())
    setBusy(true)
    setStatus(t('save-saving'))
    let reply
    try {
      reply = await call(`/api/settings/${SETTING}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          value: { bind: canonical, port },
          expected: saved.revision,
        }),
      })
    } catch {
      // A network failure or the time limit (55 NS4c.8). The failure has no
      // field: the focus rests on the section's Save button, scrolled into
      // view (66b review2, 66e, 66b-r3.3).
      flushSync(() => setAskOpen(false))
      setBusy(false)
      setStatus('')
      setAlert({ text: t('request-failed'), signIn: false, error: true })
      focusSave()
      return
    }
    flushSync(() => setAskOpen(false))
    if (!reply.ok) {
      setStatus('')
      await fail(reply, port)
      return
    }
    setClash(null)
    let fresh: ReadBack | null = null
    try {
      const read = await call('/api/settings')
      if (read.ok) fresh = readBack(read.body)
    } catch {
      fresh = null
    }
    const landed = fresh
    if (landed === null) {
      // The write landed but the read did not answer: the sent value becomes
      // the base and the row is read again, so the next save carries a fresh
      // revision instead of the stale one (brief 66 review).
      setSaved((prev) => ({ ...prev, bind: canonical, port }))
      setStatus(t('save-saved'))
      await rereadSaved()
    } else {
      // The sent value becomes the base: the section turns clean (BC.9). The
      // fresh row carries no legacy literal once the save converted it.
      setSaved({
        bind: canonical,
        port,
        revision: landed.revision,
        reason: landed.reason,
        legacy: landed.legacy,
      })
      const words = choiceWords(mode, checked, list)
      setStatus(
        landed.state === 'active' ||
          landed.state === 'activating' ||
          landed.state === 'reloading'
          ? t('settings-gateway-bind-saved-restarting', String(port), words)
          : t('settings-gateway-bind-saved-stopped', String(port), words),
      )
    }
    setBusy(false)
  }

  /** Save on a dirty section (BC.6 to BC.8): the page's checks in order, first
   * failure winning, then the public confirm or the write. */
  const save = () => {
    if (busy || !dirty) return
    if (mode === 'none') {
      const next = {
        text: t('bind-error-choose'),
        area: 'bind' as const,
        invalid: 'all',
      }
      flushSync(() => setError(next))
      markEl('all')?.focus()
      return
    }
    if (mode === 'only' && checked.length === 0) {
      const next = {
        text: t('bind-error-none'),
        area: 'bind' as const,
        invalid: 'localhost',
      }
      flushSync(() => setError(next))
      markEl('localhost')?.focus()
      return
    }
    const trimmed = portText.trim()
    if (trimmed === '') {
      const next = {
        text: t('field-error-required'),
        area: 'port' as const,
        invalid: 'port',
      }
      flushSync(() => setError(next))
      markEl('port')?.focus()
      return
    }
    const port = Number(trimmed)
    if (
      !/^\d+$/.test(trimmed) ||
      !Number.isInteger(port) ||
      port < 1 ||
      port > 65535
    ) {
      const next = {
        text: t('field-error-port'),
        area: 'port' as const,
        invalid: 'port',
      }
      flushSync(() => setError(next))
      markEl('port')?.focus()
      return
    }
    setError(null)
    setAlert(null)
    // No public check is possible while the list is unread (2.3).
    const pubs =
      interfaces.read === 'ok'
        ? publicAddresses(mode, checked, interfaces.list)
        : []
    if (pubs.length > 0) {
      setAskOpen(true)
      return
    }
    void submit()
  }

  /** Cancel or Escape on the open group: it closes and the focus returns to
   * Save (BC.8). A write in flight keeps it (WA.5). */
  const closeAsk = () => {
    if (busy) return
    flushSync(() => setAskOpen(false))
    document.getElementById(`${id}-save`)?.focus()
  }

  /** "Use this value" on the clash line (BC.10, 55 NS4c.9): the choice and the
   * port take the fresh row, the line and the alert go, the focus on the Port
   * input. */
  const takeClash = () => {
    const next = clash
    if (next === null) return
    flushSync(() => {
      setMode(initialMode(next.bind))
      setChecked(names(next.bind))
      setPortText(next.port === null ? '' : String(next.port))
      setClash(null)
      setAlert((a) => (a !== null && !a.signIn ? null : a))
    })
    document.getElementById(`${id}-port-control`)?.focus()
  }

  const readAgain = () => {
    // The button is aria-disabled while its read runs; a second click lands
    // nowhere (as the Save's busy guard, BC.11's focus waits for one answer).
    if (rereading) return
    refocus.current = true
    setRereading(true)
    rereadInterfaces()
  }

  // The public addresses the open group names, at every render: the group
  // closes on an edit, so only the selection moves under it.
  const pubs =
    askOpen && interfaces.read === 'ok'
      ? publicAddresses(mode, checked, interfaces.list)
      : []

  return (
    <>
      <h2>{title}</h2>
      <p className="intro">{intro}</p>
      <BindChoice
        id={id}
        rows={rows}
        read={interfaces.read}
        rereading={rereading}
        mode={mode}
        checked={checked}
        error={error?.area === 'bind' ? error.text : null}
        invalid={error?.area === 'bind' ? error.invalid : null}
        topNotice={
          saved.legacy !== null && (
            // The earlier literal the file still holds (66b BW.7): the
            // Notice names it with the file until a save converts the row,
            // above the radios inside the field (brief 66, 2.4). Its id is
            // the fieldset's description while it shows (66e, 66b-r3.2).
            <p className="notice" id={`${id}-legacy`}>
              <Icon name="triangle-alert" />
              <span>{t('settings-bind-legacy', file, saved.legacy)}</span>
            </p>
          )
        }
        topNoticeId={saved.legacy !== null ? `${id}-legacy` : undefined}
        notice={<Notice reason={saved.reason} />}
        onMode={onMode}
        onToggle={onToggle}
        onReadAgain={readAgain}
      />
      <GroupField
        id={`${id}-port`}
        label={t('settings-port')}
        error={error?.area === 'port' ? error.text : undefined}
        errorAlert
        after={
          <>
            {clash !== null && dirty && (
              <>
                <p className="field-elsewhere" id={`${id}-elsewhere`}>
                  {clash.bind === null || clash.port === null
                    ? t('field-changed-elsewhere-unset')
                    : t(
                        'field-changed-elsewhere',
                        t(
                          'bind-clash-value',
                          String(clash.port),
                          bindWords(clash.bind),
                        ),
                      )}
                </p>
                <button
                  type="button"
                  className="secondary field-elsewhere-use"
                  onClick={takeClash}
                >
                  {t('field-use-elsewhere')}
                </button>
              </>
            )}
            <button
              id={`${id}-save`}
              type="button"
              className="secondary section-save"
              aria-disabled={busy || !dirty ? 'true' : undefined}
              onClick={save}
            >
              {t('settings-gateway-save')}
            </button>
            {askOpen && pubs.length > 0 && (
              <PublicConfirm
                id={id}
                pubs={pubs}
                busy={busy}
                verb={t('settings-gateway-confirm-save')}
                onSave={() => void submit()}
                onCancel={closeAsk}
              />
            )}
            <p role="status">{status}</p>
            {alert !== null && (
              <p
                role="alert"
                className={alert.error ? 'save-alert' : undefined}
              >
                {alert.text}
              </p>
            )}
            {alert?.signIn === true && (
              <button
                id={`${id}-sign-in`}
                type="button"
                className="secondary"
                onClick={ask.open}
              >
                {t('session-sign-in')}
              </button>
            )}
          </>
        }
      >
        <input
          id={`${id}-port-control`}
          type="text"
          className="number"
          inputMode="numeric"
          value={portText}
          aria-labelledby={`${id}-port-label`}
          aria-invalid={error?.area === 'port' ? 'true' : undefined}
          aria-describedby={
            [
              ...(error?.area === 'port' ? [`${id}-port-error`] : []),
              ...(clash !== null && dirty ? [`${id}-elsewhere`] : []),
            ].join(' ') || undefined
          }
          onChange={(e) => onPort(e.target.value)}
        />
      </GroupField>
      {ask.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => ask.close()} />
      )}
    </>
  )
}

/** The public confirm group (BC.8, decision 5): the question, the Notice naming
 * the public addresses, then Save and Cancel in the row of the app's
 * `.confirm-group` component, Cancel focused on mount (the verb one Tab away),
 * Escape closing it. `verb` is the sending verb's text; it defaults to the bind
 * confirm's `bind-confirm-save` (brief 66 BC.8, and BI.8: the instance page's
 * stopped confirm carries it), and the Gateway section names its own,
 * `settings-gateway-confirm-save` (66a review: the verb says what the save
 * does to the addresses the choice holds). */
function PublicConfirm({
  id,
  pubs,
  busy,
  verb = t('bind-confirm-save'),
  onSave,
  onCancel,
}: {
  id: string
  pubs: string[]
  busy: boolean
  /** The verb's text, the section's t() of its key. */
  verb?: string
  onSave: () => void
  onCancel: () => void
}) {
  useEffect(() => {
    document.getElementById(`${id}-confirm-cancel`)?.focus()
  }, [id])
  return (
    <div
      id={`${id}-confirm`}
      className="confirm-group"
      role="group"
      aria-labelledby={`${id}-confirm-question`}
      aria-describedby={`${id}-confirm-public`}
      onKeyDown={(e) => {
        if (e.key === 'Escape') onCancel()
      }}
    >
      <p id={`${id}-confirm-question`}>{t('bind-public-question')}</p>
      <p id={`${id}-confirm-public`} className="notice">
        <Icon name="triangle-alert" />
        <span>{t('bind-public-gateway', pubs.join(', '))}</span>
      </p>
      <div className="save-actions">
        <button
          type="button"
          className="primary"
          aria-disabled={busy || undefined}
          onClick={onSave}
        >
          {verb}
        </button>
        <button
          id={`${id}-confirm-cancel`}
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
