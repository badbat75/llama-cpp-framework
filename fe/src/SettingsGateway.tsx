// The Gateway page of the Settings group (#/settings/gateway, fe/briefs/36-settings.md,
// slice NS3b; fe/briefs/58-gateway-switch.md, slice NS7c;
// fe/briefs/59-gateway-live-state.md, slice GL2;
// fe/briefs/60-gateway-client-url.md, slice CU;
// fe/briefs/63-stale-state.md, slice SL1; fe/briefs/68-gateway-settings.md,
// slice GQ5a; fe/briefs/75-affinity-ttl.md, slice GW5d): the gateway's on/off
// Switch, its state beside it, the outcome said in place, Source read only,
// the Client base URL of the address with its Copy button (brief 60), and the
// Address and limits section (GatewayBindSection) that reads and saves the
// Bind, the Port and the five limits in one Save. The
// Switch writes at once (PUT /api/gateway/enabled, {"enabled": bool}); the 200's
// state replaces the page's, and a transitional one is read back every second
// until it settles or a minute passes. While the page is shown,
// GET /api/gateway/enabled is read every 5 s (brief 59): the Switch, its word
// and the state follow every answer silently, a settled change the page did not
// make is said once, and the notes follow the unit shown. The source and the
// address stay the arrival read's: one GET /api/settings at every arrival. The
// stale-state line (brief 63) sits under the Switch: a read that fails 15 s or
// more after the last good answer says since when the state could not be read.
import { useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import {
  BindLine,
  bindFieldsOf,
  interfacesIn,
  type BindInterface,
} from './BindChoice.tsx'
import {
  figuresOf,
  GatewayBindSection,
  type Figures,
  type Landed,
} from './GatewayBindSection.tsx'
import GatewayKeys from './GatewayKeys.tsx'
import GatewayRoutes from './GatewayRoutes.tsx'
import { Icon } from './Icon.tsx'
import type { InstancesStore } from './Instances.tsx'
import { loopback, settingIn, SettingsPage, type Setting } from './Settings.tsx'
import { StateShape, stateLabel } from './StateBadge.tsx'
import { StaleLine, useStaleState } from './StaleState.tsx'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'
import { Value } from './Value.tsx'
import { LogLink } from './WindowLink.tsx'

type Gateway = {
  listen: Setting
  /** The row's Bind fields (brief 66 BL5s): the canonical bind, the port and
   * the addresses the service answers on; a field of another shape reads null. */
  bind: string | null
  port: number | null
  urls: string[] | null
  /** The listen row's revision and the earlier literal while the file holds no
   * `Bind` (brief 66, 2.4), the section's base and its Notice. */
  revision: string
  legacy: string | null
  /** The `gateway` row's five limits and its revision, the section's Save
   * sending the revision as `expected` (brief 68 GQ.2, GQ.5); with no row, the
   * file the manager could not read (brief 124 GS124.7), empty on a node with
   * no gateway, whose view shows neither. */
  limits: { figures: Figures; revision: string } | { file: string }
  installed: boolean
  enabled: boolean
  state: string
  /** The keyless answer (68 NK2, ARCHITECTURE.md "Telling the user"): `no`,
   *  `loopback` or `network`, or null when the row carries no such string (an
   *  answer without it keeps the last known value). */
  open: string | null
  source: string
}

/** The unit half of the page: what the Switch shows and the state beside it.
 *  The keyless answer rides its own state, not this one (68 NK4, GQ5a5
 *  review S3). */
type Unit = { enabled: boolean; state: string }

/** The node's interfaces as the Address and limits section shows them (brief
 * 66, 2.3): the read's state and its list. */
type IfaceRead = { read: 'pending' | 'ok' | 'failed'; list: BindInterface[] }

/** `settings` and the gateway's unit read into the page's shape, null when one
 * of the parts it shows is missing or of another type. */
function gatewayIn(body: unknown): Gateway | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const listen = settingIn(body.settings['gateway.listen'])
  const unit = body.gateway
  if (listen === null || !isRecord(unit)) return null
  if (
    typeof unit.installed !== 'boolean' ||
    typeof unit.enabled !== 'boolean' ||
    typeof unit.state !== 'string' ||
    typeof body.gatewaySource !== 'string'
  )
    return null
  const fields = bindFieldsOf(body.settings['gateway.listen'])
  // The `gateway` row of the five limits (brief 68 GQ.1, GQ.2, 75 AT.2): one
  // whose figures are not figures fails the read, as a missing
  // `gateway.listen` row does. The manager sends none when the gateway is not
  // installed or its file cannot be read (brief 124 GS124.7); any other
  // missing row fails the read too.
  const gatewayRow = body.settings['gateway']
  const figures = figuresOf(gatewayRow)
  let limits: Gateway['limits']
  if (
    figures !== null &&
    isRecord(gatewayRow) &&
    typeof gatewayRow.revision === 'string'
  )
    limits = { figures, revision: gatewayRow.revision }
  else if (
    gatewayRow === undefined &&
    (!unit.installed || listen.reason?.key === 'node-file-unreadable')
  )
    limits = { file: listen.reason?.args[0] ?? '' }
  else return null
  return {
    listen,
    bind: fields.bind,
    port: fields.port,
    urls: fields.urls,
    revision: fields.revision,
    legacy: fields.legacy,
    limits,
    installed: unit.installed,
    enabled: unit.enabled,
    state: unit.state,
    open: typeof unit.open === 'string' ? unit.open : null,
    source: body.gatewaySource,
  }
}

/** The unit of the write's 200 answer or of a GET /api/settings body: null
 * when the body carries no gateway of that shape. */
function unitIn(body: unknown): Unit | null {
  if (!isRecord(body)) return null
  const unit = body.gateway === undefined ? body : body.gateway
  if (
    !isRecord(unit) ||
    typeof unit.enabled !== 'boolean' ||
    typeof unit.state !== 'string'
  )
    return null
  return { enabled: unit.enabled, state: unit.state }
}

/** The answer's `open` (68 NK4): the string the answer's gateway carries,
 * undefined when it carries none, the page then keeping its last known value
 * (GQ5a5 review D2). */
function openIn(body: unknown): string | undefined {
  if (!isRecord(body)) return undefined
  const unit = body.gateway === undefined ? body : body.gateway
  return isRecord(unit) && typeof unit.open === 'string' ? unit.open : undefined
}

/** The unit half of the poll's 200 answer (brief 59 GL.1), the PUT's shape
 * with `installed` beside it: null for any other body, which the poll reads as
 * a failed read (GL.7). */
function pollIn(body: unknown): {
  installed: boolean
  enabled: boolean
  state: string
  open?: string
} | null {
  if (!isRecord(body)) return null
  if (
    typeof body.installed !== 'boolean' ||
    typeof body.enabled !== 'boolean' ||
    typeof body.state !== 'string'
  )
    return null
  return {
    installed: body.installed,
    enabled: body.enabled,
    state: body.state,
    ...(typeof body.open === 'string' ? { open: body.open } : {}),
  }
}

/** The read-back (brief 58 GS.5): a read every second, the first 50 ms early
 *  so the answer and the page it redraws (a settled state, a sign-out) are on
 *  screen before the wait's second ends; and the minute the read-back ends
 *  at, counted from the 200. */
const FOLLOW_MS = 950
const FOLLOW_LIMIT_MS = 60_000

/** The poll (brief 59 GL.1): the read every 5 s, counted from the previous
 * answer or failure, never with a read in flight, paused while an action of
 * the page runs or the tab is hidden. */
const POLL_MS = 5000

/** The states that end the action (brief 58 GS.5): any other word is followed
 * until it settles or the minute passes. */
function settled(state: string): boolean {
  return state === 'active' || state === 'inactive' || state === 'failed'
}

/** The outcome of a settled unit (GS.5): the status to read, or the alert when
 * the start failed (the status then empty). */
function outcome(unit: Unit): { status: string; alert: string | null } {
  if (!unit.enabled)
    return { status: t('settings-gateway-turned-off'), alert: null }
  if (unit.state === 'active')
    return { status: t('settings-gateway-turned-on'), alert: null }
  return { status: '', alert: t('settings-gateway-failed') }
}

/** The note of the unit shown now (brief 59 GL.6): the unit that failed, a
 * start outside the page, a stop outside it; null when the unit says nothing
 * of the kind. It shows only while no action runs and no alert shows. */
function outsideNote(unit: Unit): string | null {
  if (unit.enabled && unit.state === 'failed')
    return t('settings-gateway-failed-note')
  if (!unit.enabled && (unit.state === 'active' || unit.state === 'activating'))
    return t('settings-gateway-started-by-hand')
  if (unit.enabled && unit.state === 'inactive')
    return t('settings-gateway-stopped-by-hand')
  return null
}

/** The client base URL of the gateway's address (brief 60 CU.2):
 * `http://<host>:<port>/v1`, the routes a client appends its paths to sitting
 * under `/v1`. The wildcard `0.0.0.0` and `[::]` show as `page`, the page's own
 * host; any other address is written as it is, a specific loopback included.
 * Null when there is no URL (CU.3): `effective` null, not an `a.b.c.d:port` or
 * `[v6]:port` address exactly as the manager writes it (a host name, a missing
 * port, a zone id, an octet above 255, a host the parser rewrites such as
 * `010.1.2.3`), or the gateway not installed. */
function clientUrl(effective: string | null, page: string): string | null {
  if (effective === null) return null
  // The address shape the manager writes, and nothing else (CU.3): a host name,
  // a missing or empty port, userinfo, a path and a zone id all fail here.
  const shape = /^(\d{1,3}(\.\d{1,3}){3}|\[[0-9a-fA-F:.]+\]):\d{1,5}$/.exec(
    effective,
  )
  if (shape === null) return null
  // The parse stays for the 255 limit: an octet above 255 (256.0.0.1) throws.
  let host: string
  try {
    host = new URL(`http://${effective}`).hostname
  } catch {
    return null
  }
  // A host the parser rewrites is not the address as written (010.1.2.3 reads
  // as octal), so it gets no row.
  if (host !== shape[1]) return null
  // The port as written: the URL parser drops a scheme's default one.
  const bracketed = effective.startsWith('[')
  const at = bracketed ? effective.indexOf(']:') : effective.indexOf(':')
  if (at < 0) return null
  const port = effective.slice(bracketed ? at + 2 : at + 1)
  const shown = host === '0.0.0.0' || host === '[::]' ? page : host
  return `http://${shown}:${port}/v1`
}

/** Whether a hostname is a loopback address: `localhost`, `127.0.0.0/8` or
 * `::1` (BC.12 reads the page's own host and a url's host with it). A browser
 * gives an IPv6 host with its brackets (`[::1]`), so one pair is stripped
 * before comparing (66a review D2). */
function isLoopbackHost(host: string): boolean {
  const bare =
    host.startsWith('[') && host.endsWith(']') ? host.slice(1, -1) : host
  if (bare === 'localhost' || bare === '::1') return true
  return /^127(\.\d{1,3}){3}$/.test(bare)
}

/** The Client base URL of a `urls` list (BC.12, designer review): the page on
 * loopback takes `urls[0]`; on another machine the first url whose host is not
 * loopback, and `urls[0]` when the list holds none. The chosen url answers with
 * `v1` appended and exactly one slash before it: the bff's urls end with a
 * trailing slash (crates/core/src/bind.rs `urls`), one without it gains the
 * slash. An empty list is null. */
function clientUrlOf(urls: string[], page: string): string | null {
  if (urls.length === 0) return null
  const withV1 = (url: string): string =>
    url.endsWith('/') ? `${url}v1` : `${url}/v1`
  if (isLoopbackHost(page)) return withV1(urls[0])
  for (const one of urls) {
    let host: string
    try {
      host = new URL(one).hostname
    } catch {
      continue
    }
    if (!isLoopbackHost(host)) return withV1(one)
  }
  return withV1(urls[0])
}

/** The page's body: the Switch and its state, the outcome lines, the facts and
 * the exposure lines. The unit moves with the page's own writes and their
 * read-backs; the address and the source stay the arrival read's. */
function GatewayBody({
  store,
  gateway,
  onSignedOut,
  onRenewed,
  onDirty,
}: {
  store: InstancesStore
  gateway: Gateway
  onSignedOut: (reason: SignedOut) => void
  /** The Address and limits section's sign-in dialog: the app's answer, false
   * for another user (55 NS4c.8). */
  onRenewed: (session: Session) => boolean
  /** The Address and limits section's unsaved changes, said to the app
   * (68 GQ.5, 55 NS4c.3). */
  onDirty: (dirty: boolean) => void
}) {
  const [unit, setUnit] = useState<Unit>({
    enabled: gateway.enabled,
    state: gateway.state,
  })
  // The keyless answer (brief 68 NK4): the last `open` the page saw, null
  // until an answer carries one; the region under the Switch follows it, and
  // an answer without `open` keeps the last known value.
  const [open, setOpen] = useState<string | null>(gateway.open)
  // The saved address as the last read after a write left it (GQ5a5 review
  // D1): the Address and limits section says the row its read-back and its
  // 409 rebase read landed on, and the last key's delete Notice follows it;
  // the arrival read starts it.
  const [landedAddress, setLandedAddress] = useState<{
    bind: string | null
    effective: string | null
  }>({ bind: gateway.bind, effective: gateway.listen.effective })
  // The write or its follow-up runs: the Switch is aria-disabled meanwhile.
  const [busy, setBusy] = useState(false)
  // Whether an action of the page holds the poll (the Switch write, the
  // keys card, the section's save): the Models offered section sends no read
  // meanwhile and reads at once when it ends (111b GS111.13).
  const [hold, setHold] = useState(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<string | null>(null)
  // The gateway was read away (brief 58 GS.8, 59 GL.9): the not-installed
  // paragraph takes the page.
  const [gone, setGone] = useState(false)
  const goneRef = useRef<HTMLParagraphElement>(null)
  // The paragraph takes the focus when the view change leaves it nowhere:
  // after the page's own 422 (`always`), and after a poll read when the focus
  // sat on a control the not-installed view removes (59 GL.9): the captured
  // element is no longer in the document, so the paragraph takes the focus; a
  // control the view keeps (the heading) holds it.
  const goneFocus = useRef<'always' | Element | null>(null)
  const live = useRef(true)
  const follow = useRef<ReturnType<typeof setInterval> | null>(null)
  const followLimit = useRef<ReturnType<typeof setTimeout> | null>(null)
  const reading = useRef(false)
  // The poll (brief 59): its timer, the read in flight, the stop after a
  // sign-out or a removed gateway, the click's number that drops a read in
  // flight, and whether an action of the page runs.
  const pollTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const pollInFlight = useRef(false)
  const pollStopped = useRef(false)
  const pollEpoch = useRef(0)
  const actioning = useRef(false)
  // The keys card's own hold (61 GK.11): the create runs or the one-time panel
  // shows, and the poll waits for it on its own, so a Switch write ending
  // while the panel shows does not resume the poll.
  const cardHold = useRef(false)
  // The section's save hold (68 GQ.7, GQ5a review S3): the Address and limits
  // section's write runs, and the poll waits for it on its own ref, as the
  // keys card holds it (61 GK.11), so a Switch action ending while the section
  // saves does not resume the poll.
  const sectionHold = useRef(false)
  // The keys card's Create a key press (68 NK.5): the card fills the ref with
  // what the press does, and the keyless warning's button calls it.
  const cardCreate = useRef<(() => void) | null>(null)
  // The tick of the poll timer: the read it runs is defined below the timer.
  const pollTick = useRef<() => void>(() => undefined)
  // The last settled pair the page showed (59 GL.5): a settled poll answer
  // with a different pair is said once.
  const settledPair = useRef<Unit | null>(
    settled(gateway.state)
      ? { enabled: gateway.enabled, state: gateway.state }
      : null,
  )
  // The stale-state line (brief 63 SL1): the last good answer's moment and
  // the line's showing. The poll's answers and failures, the read-backs and
  // the Switch's 200 feed it; the sign-out and the not-installed view take
  // the line with the page.
  const { stale, good: goodAnswer, failed: failedRead } = useStaleState()
  // The Client base URL row (brief 60): the URL, the arrival read's like the
  // address's (the poll never changes it), the status line, the span the
  // selection fallback reads, and the press count that drops a late answer.
  // BC.12 (brief 66, designer review): the row's `urls` answer the URL when
  // the row carries a Bind choice that is not `all` (the bff lists every
  // address the service answers on); the page on loopback takes `urls[0]`, and
  // another machine the first non-loopback url. `all` keeps the page-host rule
  // from the effective address, and a row without a Bind choice (an unconverted
  // value) does too. An empty list shows no URL.
  const url =
    gateway.bind !== null && gateway.bind !== 'all' && gateway.urls !== null
      ? clientUrlOf(gateway.urls, window.location.hostname)
      : clientUrl(gateway.listen.effective, window.location.hostname)
  const [copyStatus, setCopyStatus] = useState('')
  const urlSpan = useRef<HTMLSpanElement>(null)
  const copyEpoch = useRef(0)
  // The node's interfaces (brief 66, 2.3; 68 GQ.1): one read at the page's
  // arrival, and again on the section's Read the interfaces again and on a bind
  // refusal; an answer of a read another one replaced is dropped, the epoch as
  // the settings read has. A 401 or 403 ends the session as the settings read
  // does.
  const [iface, setIface] = useState<IfaceRead>({ read: 'pending', list: [] })
  const ifaceEpoch = useRef(0)
  // One read, answered by its epoch. It sets no state of its own before the
  // answer: the arrival read starts pending, a Read again click says so before
  // it calls (2.3), so the effect that reads at arrival writes no state
  // (react-hooks/set-state-in-effect).
  const loadInterfaces = useCallback(
    (epoch: number) => {
      void (async () => {
        let reply
        try {
          reply = await call('/api/node/interfaces')
        } catch {
          if (epoch === ifaceEpoch.current)
            setIface({ read: 'failed', list: [] })
          return
        }
        if (epoch !== ifaceEpoch.current) return
        if (sessionEnded(reply) || sessionRevoked(reply)) {
          onSignedOut(sessionRevoked(reply) ? 'revoked' : 'ended')
          return
        }
        const list = interfacesIn(reply.body)
        setIface(
          list === null ? { read: 'failed', list: [] } : { read: 'ok', list },
        )
      })()
    },
    [onSignedOut],
  )
  // Read the interfaces again (2.3): the line says reading until the answer.
  const readInterfaces = useCallback(() => {
    setIface({ read: 'pending', list: [] })
    const epoch = ++ifaceEpoch.current
    loadInterfaces(epoch)
  }, [loadInterfaces])
  useEffect(() => {
    const epoch = ++ifaceEpoch.current
    loadInterfaces(epoch)
  }, [loadInterfaces])

  const stopPoll = useCallback(() => {
    if (pollTimer.current !== null) {
      clearTimeout(pollTimer.current)
      pollTimer.current = null
    }
  }, [])

  const schedulePoll = useCallback(() => {
    stopPoll()
    pollTimer.current = setTimeout(() => {
      pollTimer.current = null
      pollTick.current()
    }, POLL_MS)
  }, [stopPoll])

  /** The poll resumes when it can: the page lives, neither the Switch's action
   * nor the keys card's hold nor the section's save runs, no read is in
   * flight, the tab is visible and no read is already scheduled (59 GL.3,
   * 61 GK.11, 68 GQ.7). */
  const resume = useCallback(() => {
    if (
      !live.current ||
      pollStopped.current ||
      actioning.current ||
      cardHold.current ||
      sectionHold.current ||
      pollTimer.current !== null ||
      document.visibilityState === 'hidden'
    )
      return
    schedulePoll()
  }, [schedulePoll])

  /** The gateway is gone (58 GS.8, 59 GL.9): the not-installed view takes the
   * page and the keys card leaves with it (61 GK.1), the poll stops with the
   * view, and the focus the view leaves nowhere (the captured control removed
   * with the page) goes to the paragraph (59 GL.9). */
  const markGone = useCallback(() => {
    goneFocus.current = document.activeElement
    pollStopped.current = true
    stopPoll()
    setGone(true)
  }, [stopPoll])

  /** One poll read (brief 59 GL.1): the unit it answers sets the Switch, its
   * word and the state (GL.4); a settled pair new to the page is said once and
   * clears a stale alert (GL.5). A failure is silent on the page and the next
   * read goes 5 s later (GL.7); it ages the stale-state line, and a good
   * answer is the last good answer the line names (63 SL.6). A 401 or 403 ends
   * the session (GL.8); `installed: false`, or a 422 `gateway-not-installed`
   * answered to the poll (58 GS.8, 61 GK.1), renders the not-installed view and
   * stops the poll (GL.9). A read a click overtook changes nothing (GL.3); the
   * action's end resumes the poll. The read asked at once (`atOnce`, 68 NK.4)
   * runs even with a read in flight, beside it (GQ5a5 review S1). */
  const pollOnce = useCallback(
    async (atOnce = false): Promise<void> => {
      if (
        pollStopped.current ||
        actioning.current ||
        cardHold.current ||
        sectionHold.current ||
        (!atOnce && pollInFlight.current) ||
        document.visibilityState === 'hidden'
      )
        return
      const epoch = pollEpoch.current
      pollInFlight.current = true
      let reply: Reply
      try {
        reply = await call('/api/gateway/enabled')
      } catch {
        pollInFlight.current = false
        // A failed read ages the line (63 SL.6), unless the click or the keys
        // card overtook the read (GL.3, GK.11: its answer changes nothing) or
        // the page is leaving.
        if (live.current && !pollStopped.current && epoch === pollEpoch.current)
          failedRead()
        resume()
        return
      }
      pollInFlight.current = false
      if (!live.current || pollStopped.current) return
      if (epoch !== pollEpoch.current) {
        resume()
        return
      }
      if (sessionEnded(reply)) {
        pollStopped.current = true
        stopPoll()
        onSignedOut('ended')
        return
      }
      if (sessionRevoked(reply)) {
        pollStopped.current = true
        stopPoll()
        onSignedOut('revoked')
        return
      }
      const answer = reply.ok ? pollIn(reply.body) : null
      if (answer === null) {
        // A 422 gateway-not-installed, the answer the Switch's own write gets
        // for it (58 GS.8): the gateway was removed while the page was shown,
        // and the not-installed view takes the page as `installed: false` does
        // (59 GL.9).
        if (
          reply.status === 422 &&
          apiError(reply.body)?.key === 'gateway-not-installed'
        ) {
          markGone()
          return
        }
        // A failed read ages the line (63 SL.6); the next read goes 5 s later
        // as GL.7 has it.
        failedRead()
        resume()
        return
      }
      if (!answer.installed) {
        markGone()
        return
      }
      // The good answer (63 SL.6): the last good answer the line names is this
      // moment, and the line clears with it.
      goodAnswer()
      // The answer's `open` (68 NK4) when it carries one; without it the page
      // keeps the last known value.
      if (answer.open !== undefined) setOpen(answer.open)
      const next: Unit = { enabled: answer.enabled, state: answer.state }
      setUnit(next)
      if (settled(next.state)) {
        const before = settledPair.current
        settledPair.current = next
        if (
          before === null ||
          before.enabled !== next.enabled ||
          before.state !== next.state
        ) {
          setStatus(
            t(
              'settings-gateway-changed',
              next.enabled ? t('instances-boot-on') : t('instances-boot-off'),
              stateLabel(next.state),
            ),
          )
          setAlert(null)
        }
      }
      resume()
    },
    [failedRead, goodAnswer, markGone, onSignedOut, resume, stopPoll],
  )

  useEffect(() => {
    pollTick.current = () => {
      void pollOnce()
    }
  }, [pollOnce])

  /** A delete's 204 or the panel's Done (68 NK.4): one poll read at once, so
   *  the keyless warning follows the keys without waiting for the 5 s
   *  cadence. The read is unconditional: the answer carries `open` when
   *  there is one to carry, and without it the page keeps its last known
   *  value. A poll read in flight at the 204 is stale: the epoch drops its
   *  answer, and the read at once runs beside it, not after it (GQ5a5
   *  review S1). */
  const keysSettled = () => {
    stopPoll()
    pollEpoch.current += 1
    void pollOnce(true)
  }

  useEffect(() => {
    live.current = true
    if (gateway.installed) schedulePoll()
    return () => {
      live.current = false
      if (follow.current !== null) clearInterval(follow.current)
      if (followLimit.current !== null) clearTimeout(followLimit.current)
      stopPoll()
    }
  }, [gateway.installed, schedulePoll, stopPoll])

  // The hidden tab (59 GL.2): no poll read while the tab is hidden, one read
  // at once when it returns, the cadence counting from that answer.
  useEffect(() => {
    if (!gateway.installed || gone) return
    const onVisible = () => {
      if (
        document.visibilityState !== 'visible' ||
        pollStopped.current ||
        actioning.current ||
        pollInFlight.current
      )
        return
      stopPoll()
      void pollOnce()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [gateway.installed, gone, pollOnce, stopPoll])

  useEffect(() => {
    if (!gone) return
    const held = goneFocus.current
    // The paragraph takes the focus when the page's own 422 asked for it, or
    // when the poll's view change removed the control the focus sat on (59
    // GL.9): a control the view keeps holds the focus.
    if (held === 'always' || (held !== null && !held.isConnected))
      goneRef.current?.focus()
  }, [gone])

  const stopFollow = () => {
    if (follow.current !== null) {
      clearInterval(follow.current)
      follow.current = null
    }
    if (followLimit.current !== null) {
      clearTimeout(followLimit.current)
      followLimit.current = null
    }
  }

  const syncHold = () =>
    setHold(actioning.current || cardHold.current || sectionHold.current)

  /** The action of the page ends (59 GL.3): the poll resumes 5 s later, unless
   * a poll read is already scheduled (the arrival timer may still run). */
  const endAction = () => {
    actioning.current = false
    syncHold()
    resume()
  }

  /** The keys card's create or Done (61 GK.11, GK.13): the card holds the poll
   * on its own ref, so the poll waits for it from the press of Create and
   * resumes 5 s after it ends (59 GL.3), a poll read in flight at its start
   * dropped as the Switch's click drops one; a Switch write ending while the
   * card holds does not resume the poll (61 GK.11). */
  const cardAction = (running: boolean) => {
    if (running) {
      cardHold.current = true
      syncHold()
      stopPoll()
      pollEpoch.current += 1
    } else {
      cardHold.current = false
      syncHold()
      resume()
    }
  }

  /** The section's save runs or ends (68 GQ.7, GQ5a review S3): the poll waits
   * for the write on its own ref, as the keys card holds it (61 GK.11), and
   * resumes 5 s after it ends (59 GL.3); a poll read in flight at its start is
   * dropped as the Switch's click drops one. */
  const sectionAction = (running: boolean) => {
    if (running) {
      sectionHold.current = true
      syncHold()
      stopPoll()
      pollEpoch.current += 1
    } else {
      sectionHold.current = false
      syncHold()
      resume()
    }
  }

  /** The section's read after a write landed a row (GQ5a5 review D1, D2b):
   * the saved address follows the last key's delete Notice, and the answer's
   * `open` follows the keyless region; an answer without `open` keeps the
   * last known value. */
  const sectionSaved = (landed: Landed) => {
    setLandedAddress({ bind: landed.bind, effective: landed.effective })
    if (landed.open !== undefined) setOpen(landed.open)
  }

  /** Ends the action with its outcome (GS.5). */
  const finish = ({
    status,
    alert,
  }: {
    status: string
    alert: string | null
  }) => {
    setStatus(status)
    setAlert(alert)
    setBusy(false)
    endAction()
  }

  /** A refusal (GS.8): the Switch back to the value the page last read, the
   * status empty, the refusal's text in the alert, the focus on the Switch. */
  const refuse = (text: string, back: boolean) => {
    setUnit((u) => ({ ...u, enabled: back }))
    setStatus('')
    setAlert(text)
    setBusy(false)
    document.getElementById('settings-gateway-switch')?.focus()
  }

  /** One follow-up read (GS.5): null for a read that answered nothing usable,
   * which is silent and lets the next tick read again; a dead session ends the
   * page as every read does. A read that answers a unit is a good answer and
   * one that does not is a failed read for the stale-state line (63 SL.6). An
   * answer carrying `open` sets it, the keyless answer following every such
   * read as it follows the poll (68 NK4, GQ5a5 review D2a). */
  const readUnit = async (): Promise<Unit | null> => {
    let reply: Reply
    try {
      reply = await call('/api/settings')
    } catch {
      if (live.current) failedRead()
      return null
    }
    if (sessionEnded(reply)) {
      stopFollow()
      onSignedOut('ended')
      return null
    }
    if (sessionRevoked(reply)) {
      stopFollow()
      onSignedOut('revoked')
      return null
    }
    if (!reply.ok) {
      if (live.current) failedRead()
      return null
    }
    const fresh = unitIn(reply.body)
    if (fresh === null) {
      if (live.current) failedRead()
    } else {
      goodAnswer()
      // The answer's `open` (68 NK4) when it carries one; without it the
      // page keeps the last known value.
      const landedOpen = openIn(reply.body)
      if (landedOpen !== undefined && live.current) setOpen(landedOpen)
    }
    return fresh
  }

  /** The read-back after a 200 (GS.5): a settled state ends the action, a
   *  transitional one is read every second until it settles or the minute,
   *  armed at the 200, passes. While one read is in flight a tick reads
   *  nothing, and a read answered after the follow stopped lands nowhere. */
  const followUp = (first: Unit) => {
    setUnit(first)
    if (settled(first.state)) {
      settledPair.current = first
      finish(outcome(first))
      return
    }
    // The read-back runs: the poll waits for the action to end (59 GL.3).
    stopPoll()
    follow.current = setInterval(() => {
      if (reading.current) return
      reading.current = true
      void (async () => {
        const fresh = await readUnit()
        reading.current = false
        if (follow.current === null || !live.current || fresh === null) return
        setUnit(fresh)
        if (settled(fresh.state)) {
          settledPair.current = fresh
          stopFollow()
          finish(outcome(fresh))
        }
      })()
    }, FOLLOW_MS)
    followLimit.current = setTimeout(() => {
      stopFollow()
      setStatus(t('settings-gateway-timeout'))
      setBusy(false)
      // The timeout ends the action: the poll resumes 5 s later (59 GL.10).
      endAction()
    }, FOLLOW_LIMIT_MS)
  }

  /** The 422 gateway-not-installed (GS.8): no alert; the page reads again and
   * renders the not-installed paragraph, which takes the focus. */
  const goneNow = async () => {
    let reply: Reply | null
    try {
      reply = await call('/api/settings')
    } catch {
      reply = null
    }
    if (!live.current) return
    if (reply !== null && sessionEnded(reply)) {
      onSignedOut('ended')
      return
    }
    if (reply !== null && sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    setStatus('')
    goneFocus.current = 'always'
    setGone(true)
    setBusy(false)
    // The gateway is gone: the poll stops with the view (59 GL.9).
    pollStopped.current = true
    stopPoll()
    actioning.current = false
    cardHold.current = false
    sectionHold.current = false
  }

  /** The write's refusal text (GS.8): the service's refusal, the client's
   * unavailability, a 422's other key with api-other, and request-failed for
   * any other answer. */
  const refusalText = (reply: Reply, key: string): string => {
    switch (key) {
      case 'client-service-failed':
        return t('settings-gateway-service-failed')
      case 'client-unavailable':
        return t('api-client-unavailable')
      default:
        return reply.status === 422 && key !== ''
          ? t('api-other', key)
          : t('request-failed')
    }
  }

  /** One click of the Switch (GS.3, GS.4): the asked state shows at once, the
   * write runs, and its answer reads back. The poll waits for the action and
   * a poll read in flight at the click is dropped (59 GL.3). */
  const toggle = async (next: boolean) => {
    if (busy) return
    const before = unit.enabled
    actioning.current = true
    syncHold()
    stopPoll()
    pollEpoch.current += 1
    setAlert(null)
    setStatus(
      next
        ? t('settings-gateway-turning-on')
        : t('settings-gateway-turning-off'),
    )
    setUnit((u) => ({ ...u, enabled: next }))
    setBusy(true)
    let reply: Reply
    try {
      reply = await call('/api/gateway/enabled', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: next }),
      })
    } catch {
      // A network failure or the write's time limit (GS.8).
      refuse(t('request-failed'), before)
      endAction()
      return
    }
    if (!live.current) return
    if (sessionEnded(reply)) {
      onSignedOut('ended')
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    if (!reply.ok) {
      const key = apiError(reply.body)?.key ?? ''
      if (reply.status === 422 && key === 'gateway-not-installed') {
        void goneNow()
        return
      }
      if (key === 'client-timeout') {
        // The write may have landed: one read sets the Switch and the state
        // from what the manager holds (GS.8). The action ends with it.
        refuse(t('write-timeout'), before)
        setBusy(true)
        const fresh = await readUnit()
        if (!live.current) return
        if (fresh !== null) {
          setUnit(fresh)
          if (settled(fresh.state)) settledPair.current = fresh
        }
        setBusy(false)
        document.getElementById('settings-gateway-switch')?.focus()
        endAction()
        return
      }
      refuse(refusalText(reply, key), before)
      endAction()
      return
    }
    const answer = unitIn(reply.body)
    if (answer === null) {
      refuse(t('request-failed'), before)
      endAction()
      return
    }
    // The write's 200 is a good answer (63 SL.6): the line clears with it.
    goodAnswer()
    // The answer's `open` (68 NK4) when it carries one; without it the page
    // keeps the last known value.
    const landedOpen = openIn(reply.body)
    if (landedOpen !== undefined) setOpen(landedOpen)
    followUp(answer)
  }

  /** One press of the Copy button (brief 60 CU.5 to CU.7): the status empties
   * in its own render first, then the clipboard writes the URL and its answer
   * says the outcome; with no clipboard, or on a refusal, the URL's text is
   * selected and the status says so, the focus staying on the button (no
   * execCommand: deprecated). An answer that arrives after a later press, or
   * after the page left, sets nothing. */
  const copyUrl = () => {
    if (url === null) return
    const epoch = (copyEpoch.current += 1)
    // The status empties in its own render, so a press with no clipboard, which
    // answers at once, is still written again (60 CU.7, as PageCopy's 17 U17f.6).
    flushSync(() => setCopyStatus(''))
    const done = (ok: boolean) => {
      if (epoch !== copyEpoch.current || !live.current) return
      if (!ok) {
        const el = urlSpan.current
        if (el !== null) {
          const range = document.createRange()
          range.selectNodeContents(el)
          const selection = window.getSelection()
          selection?.removeAllRanges()
          selection?.addRange(range)
        }
        setCopyStatus(t('settings-gateway-client-url-selected'))
        return
      }
      setCopyStatus(t('page-copied'))
    }
    if (navigator.clipboard === undefined) {
      done(false)
      return
    }
    navigator.clipboard.writeText(url).then(
      () => done(true),
      () => done(false),
    )
  }

  if (!gateway.installed || gone) {
    return (
      <>
        <p className="intro">{t('settings-gateway-page-intro')}</p>
        <p ref={goneRef} tabIndex={-1}>
          {t('settings-gateway-not-installed')}
        </p>
      </>
    )
  }

  // The note follows the unit shown now (59 GL.6): not while an action runs
  // (GS.3), not beside an alert (GS.6: the alert wins).
  const note = busy || alert !== null ? null : outsideNote(unit)
  // The last key's delete consequence (68 NK.7): the gateway's saved address
  // reaches beyond the machine when the row's bind is not `localhost`, or,
  // for a row with no bind (an unconverted value), when its effective address
  // is not a loopback one. The address is the latest landed one: the section
  // says the row its read after a write landed on (GQ5a5 review D1), the
  // arrival read only starting it. Not tied to the Switch: a gateway
  // switched off answers the network as soon as it is switched on.
  const lastKeyNetwork =
    landedAddress.bind !== null
      ? landedAddress.bind !== 'localhost'
      : !loopback(landedAddress.effective)
  // The keyless warning's note id joins the Switch's description last while
  // the network note shows (68 NK.3), a screen reader hearing it on the
  // Switch before turning it on.
  const switchDescribedBy =
    open === 'network' && !unit.enabled
      ? 'settings-gateway-state settings-gateway-hint settings-gateway-open-note'
      : 'settings-gateway-state settings-gateway-hint'
  return (
    <>
      <p className="intro">{t('settings-gateway-page-intro')}</p>
      <div className="gateway-switch">
        <span className="check">
          <input
            type="checkbox"
            role="switch"
            id="settings-gateway-switch"
            aria-labelledby="page-heading"
            aria-describedby={switchDescribedBy}
            checked={unit.enabled}
            aria-disabled={busy || undefined}
            onChange={(e) => {
              void toggle(e.target.checked)
            }}
          />
          <span id="settings-gateway-word" aria-hidden="true">
            {unit.enabled ? t('instances-boot-on') : t('instances-boot-off')}
          </span>
        </span>
        {/* 80.2a: while the stale-state line shows, the state the page can no
            longer read draws in the sheet's inactive colour: the word takes
            `.muted`, and the dot's rules sit with the shape rules. */}
        <span
          id="settings-gateway-state"
          className={stale !== null ? 'muted' : undefined}
        >
          <StateShape state={unit.state} />
          {stateLabel(unit.state)}
        </span>
        <LogLink log="gateway" words={t('instance-show-log')} />
      </div>
      {/* The stale-state region (brief 63 SL1): always in the page, empty
          while the state is fresh (4.1.3). */}
      <StaleLine since={stale} />
      <p id="settings-gateway-hint" className="intro">
        {t('settings-gateway-hint')}
      </p>
      {/* 80.1: when both lines show, the note is the line the eye reads and
          this sentence takes `.visually-hidden`: it leaves the visual flow and
          stays in the accessibility tree, so role="status" still announces the
          change once (4.1.3). With one line only, each renders as today. */}
      <p
        role="status"
        id="settings-gateway-status"
        className={
          status !== '' && note !== null ? 'visually-hidden' : undefined
        }
      >
        {status}
      </p>
      {note !== null && <p id="settings-gateway-note">{note}</p>}
      {alert !== null && (
        <p role="alert" id="settings-gateway-alert" className="save-alert">
          {alert}
        </p>
      )}
      {/* The keyless warning (brief 68 NK4): one region, always in the DOM
          while the gateway is installed and empty when there is nothing to
          say (4.1.3: a region present before its text changes is announced;
          a region added with its text is not). It holds the warning and the
          Create a key button while the node has no key and the gateway
          listens on the network and shows on, the calm loopback note, or the
          plain line before the click; nothing else. */}
      <div id="settings-gateway-open" role="status">
        {open === 'network' && unit.enabled && (
          <>
            <p className="notice">
              <Icon name="triangle-alert" />
              <span>{t('settings-gateway-open-network')}</span>
            </p>
            <button
              type="button"
              id="settings-gateway-open-create"
              className="secondary"
              onClick={() => cardCreate.current?.()}
            >
              {t('settings-gateway-open-create')}
            </button>
          </>
        )}
        {open === 'loopback' && (
          <p id="settings-gateway-open-note" className="intro">
            {t('settings-gateway-open-loopback')}
          </p>
        )}
        {open === 'network' && !unit.enabled && (
          <p id="settings-gateway-open-note" className="intro">
            {t('settings-gateway-open-network-off')}
          </p>
        )}
      </div>
      <dl className="assets">
        <dt>{t('settings-source')}</dt>
        {gateway.source === 'manager' ? (
          <dd>{t('settings-gateway-source-manager')}</dd>
        ) : (
          <Value value={gateway.source} />
        )}
        {url !== null && (
          <>
            <dt>{t('settings-gateway-client-url')}</dt>
            <dd>
              <div className="field-control">
                <span
                  className="mono"
                  id="settings-gateway-client-url"
                  ref={urlSpan}
                >
                  <BindLine text={url} />
                </span>
                <button
                  type="button"
                  id="settings-gateway-client-url-copy"
                  className="ot-add"
                  onClick={copyUrl}
                >
                  <Icon name="copy" />
                  <span className="visually-hidden">
                    {t('settings-gateway-client-url-copy')}
                  </span>
                </button>
              </div>
              {/* Always in the page, empty until a copy says something
                  (4.1.3), and never hidden: a region added with its text is
                  not announced. */}
              <p role="status" id="settings-gateway-client-url-status">
                {copyStatus}
              </p>
            </dd>
          </>
        )}
      </dl>
      <GatewayRoutes
        store={store}
        state={unit.state}
        hold={hold}
        onSignedOut={onSignedOut}
        onNotInstalled={() => void goneNow()}
      />
      {/* The Address and limits section (brief 68 GQ.1): the Bind choice and
          the Port of brief 66a and the five limits, one Save. The Value list
          keeps Source and Client base URL; the section's reach line says the
          exposure the old Address row and its link named, live (68 GQ.1). */}
      {'file' in gateway.limits ? (
        <>
          <h2>{t('settings-gateway-settings-title')}</h2>
          <p className="notice" id="settings-gateway-file-unreadable">
            <Icon name="triangle-alert" />
            <span>
              {t('settings-gateway-file-unreadable', gateway.limits.file)}
            </span>
          </p>
        </>
      ) : (
        <GatewayBindSection
          saved={{
            bind: gateway.bind,
            port: gateway.port,
            revision: gateway.revision,
            reason: gateway.listen.reason,
            legacy: gateway.legacy,
          }}
          figures={gateway.limits.figures}
          gatewayRevision={gateway.limits.revision}
          state={unit.state}
          interfaces={iface}
          rereadInterfaces={readInterfaces}
          onSignedOut={onSignedOut}
          onRenewed={onRenewed}
          onNotInstalled={() => void goneNow()}
          onDirty={onDirty}
          onAction={sectionAction}
          onSaved={sectionSaved}
        />
      )}
      <GatewayKeys
        onSignedOut={onSignedOut}
        onAction={cardAction}
        createPressRef={cardCreate}
        lastKeyNetwork={lastKeyNetwork}
        onKeysSettled={keysSettled}
      />
    </>
  )
}

export default function SettingsGateway({
  store,
  onSignedOut,
  onRenewed,
  onDirty,
}: {
  /** The app's instance list, for Models offered (brief 127). */
  store: InstancesStore
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user. */
  onSignedOut: (reason: SignedOut) => void
  /** The Address and limits section's sign-in dialog: the app's answer, false
   * for another user (55 NS4c.8). */
  onRenewed: (session: Session) => boolean
  /** The Address and limits section's unsaved changes, said to the app
   * (68 GQ.5, 55 NS4c.3). */
  onDirty: (dirty: boolean) => void
}) {
  return (
    <SettingsPage
      title={t('settings-gateway-title')}
      check={gatewayIn}
      onSignedOut={onSignedOut}
      failed={
        <p>
          <LogLink log="gateway" words={t('instance-show-log')} />
        </p>
      }
    >
      {(gateway) => (
        <GatewayBody
          store={store}
          gateway={gateway}
          onSignedOut={onSignedOut}
          onRenewed={onRenewed}
          onDirty={onDirty}
        />
      )}
    </SettingsPage>
  )
}
