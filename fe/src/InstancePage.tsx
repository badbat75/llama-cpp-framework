// An instance's page (#/instances/<id>, signed in): the header with the id,
// the engine, the state and the run controls, kept live from the app's one
// read of /api/instances, and Start at boot, then the tags field, the server
// profile the instance runs and the model profiles it serves. The Server form
// is on the profile's own page
// (fe/briefs/16-server-profiles-and-instances.md, 16 17a.10; the header:
// fe/briefs/01-server.md, sections 2.4 and 4).
import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { flushSync } from 'react-dom'
import { HintTip, useHint } from './Hint.tsx'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type ApiError,
  type Reply,
} from './api.ts'
import Dialog from './Dialog.tsx'
import { CheckboxField, GroupField } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { addressOfRow } from './instanceAddress.ts'
import { InstanceAddress } from './InstanceAddress.tsx'
import { instanceProfileHref } from './route.ts'
import { unfitText } from './unfit.ts'
import { InstanceProfileSection } from './InstanceProfileSection.tsx'
import {
  errorText,
  findInstance,
  instanceName,
  RunButtons,
  switchingText,
  writeLabel,
  writeTags,
  type Answer,
  type Instance,
  type InstancesStore,
  type TagsRefusal,
} from './Instances.tsx'
import { useNameEdit } from './NameEdit.tsx'
import { OnRequest } from './OnRequest.tsx'
import PageHeading from './PageHeading.tsx'
import {
  actionDeadline,
  failureText,
  inactiveIn,
  runningText,
  sendAction,
  settledText,
  ACTION_MS,
  type Action,
} from './run.ts'
import {
  FailureText,
  sameFailure,
  type Failure,
  type RunGate,
} from './InstanceFailure.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import { InstanceSpeeds } from './Speeds.tsx'
import { alertText, TagsField } from './TagsField.tsx'
import type { Runs } from './ServerForm.tsx'
import type { Session, SignedOut } from './session.ts'
import SignIn from './SignIn.tsx'
import { LogLink } from './WindowLink.tsx'
import { engineName, STRATA } from './engines.ts'
import { StateShape, stateLabel } from './StateBadge.tsx'
import { StaleLine, useStaleState } from './StaleState.tsx'
import { t } from './strings.ts'

/** The idle poll's wait after an answer; the action poll's wait and the
 * limits of the actions live in `run.ts`, shared with the tile's follow of
 * its own run (67 SF.8). */
const IDLE_MS = 5000

/** The status an action's deadline shows (41c, 4d S2.6). */
function timeoutText(action: Action): string {
  return action === 'start' ? t('run-timeout') : t('run-timeout-stop')
}

/** The text of a refusal the tags route answered (12 T1.9, T1.10): the 422 of
 * the rule is the field's error, a key the contract has a text for its own
 * text, a 422 with a key nobody knows `api-other` with that key, and anything
 * else a request that did not go through. */
function refusalText(refusal: TagsRefusal): string {
  const { key, args, status } = refusal
  switch (key) {
    case 'server-bad-tags':
      return t('api-server-bad-tags', ...args)
    case 'client-not-authorized':
      return t('api-client-not-authorized')
    case 'client-no-instance':
      return t('instance-gone')
    case 'client-unavailable':
      return t('api-client-unavailable')
    // A 504 reached the manager: the list may have changed (16 17f.10).
    case 'client-timeout':
      return t('write-timeout')
    default:
      return status === 422 ? t('api-other', key) : t('request-failed')
  }
}

/** The next read: after `delay`, for the running action (none: the idle poll). */
type Next = {
  delay: number
  run: { action: Action; deadline: number; n: number } | null
}

export default function InstancePage({
  id,
  store,
  onSignedOut,
  onRenewed,
  onDirty,
  gatewayInstalled,
}: {
  id: string
  store: InstancesStore
  onSignedOut: (reason: SignedOut) => void
  onRenewed: (session: Session) => boolean
  onDirty: (dirty: boolean) => void
  /** Whether the gateway is installed, null while that read is pending. */
  gatewayInstalled: boolean | null
}) {
  const uid = useId()
  // The answer of the read asked at opening; undefined while it is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // The latest state of this instance, once the header is shown.
  const [instance, setInstance] = useState<Instance | undefined>(undefined)
  // Every instance of the list, for the On request section (brief 127).
  const [rows, setRows] = useState<Instance[]>([])
  const [next, setNext] = useState<Next | null>(null)
  const [busy, setBusy] = useState<Action | null>(null)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{
    text: string
    /** The reason the settling read gave, for the alert's hidden copy
     * (67 SF.5), undefined when the run failed with no reason. */
    reason?: Failure
    signIn: boolean
  } | null>(null)
  // 67 SF.7: the reason the row held at a click, so the reads that still
  // answer with it are the old state, not the new run's. Null while no run is
  // followed.
  const [gate, setGate] = useState<RunGate>(null)
  // The record's removal (16 17c.6a, 17c.7a): the confirm open, and the page
  // past the 204, where everything after the heading is the one paragraph.
  const [removing, setRemoving] = useState(false)
  const [removed, setRemoved] = useState(false)
  // The name the Remove was confirmed under: the list read drops the instance.
  const [removedName, setRemovedName] = useState('')
  // The Sign in whose dialog is open (43a, 45e).
  const [asking, setAsking] = useState<
    | 'run'
    | 'boot'
    | 'tags'
    | 'label'
    | 'profile'
    | 'address'
    | 'request'
    | 'remove'
    | null
  >(null)
  // The control of the Instance profile section and of the Address section a
  // write was made with, so the page puts the focus back on it when its dialog
  // answers (26.13, 26.14).
  const profileControl = useRef('')
  const addressControl = useRef('')
  const requestControl = useRef('')
  const [runs, setRuns] = useState<Runs>({ started: 0, settled: 0 })
  // The run actions answered 2xx (56 RO.14): the two sections' restart lines
  // end on one clicked after the line appeared, so this moves at the answer
  // while `runs.started` counts the clicks.
  const [sentRuns, setSentRuns] = useState(0)
  // Sign-ins in the page's dialogs (43b): after each one as another session, the
  // tags field is remounted (keyed by `rereads`), so it shows what the page reads
  // for the new session; the Model profiles section reads again on that count.
  const [signIns, setSignIns] = useState({ rereads: 0, kept: 0 })
  const clicked = useRef<Action>('start')
  // The page's unsaved changes: its tags', its address's and its turns'
  // (12 T1.13, 30 N1.8, GW10.12), kept per part by `trackPart` below, so
  // leaving asks for any of them.
  const dirty = useRef(false)
  const parts = useRef({ tags: false, address: false, request: false })

  // The stale-state line (brief 63 SL2): the last good answer's moment and
  // the line's showing. The page's reads of the list feed it: an answer that
  // names the instance is the good answer, any other a failed read; a run
  // verb's 2xx is not a read and does not settle the line (SL.9), and the
  // first read's sign-out takes the line with the page (09 S1b.1).
  const { stale, good: goodAnswer, failed: failedRead } = useStaleState()

  useEffect(() => {
    let live = true
    store.read().then((a) => {
      if (!live) return
      if (!Array.isArray(a) && a.error === 'session-required') {
        // The page's first read is the one that says the session is gone
        // (09 S1b.1, the review of S1b 8 C1): the app signs out and the
        // sign-in page says why, in place of this page. The later reads are
        // the polls of the other effect, and a 401 there changes nothing
        // (S1b.2).
        onSignedOut('ended')
        return
      }
      setAnswer(a)
      const found = findInstance(a, id)
      if (found === undefined) {
        // A read that does not name the instance is a failed read for the
        // line, as the polls' are below (63 SL.8).
        failedRead()
        return
      }
      // The good answer (63 SL.8): the last good answer the line names is
      // this moment, and the line clears with it.
      goodAnswer()
      setInstance(found)
      setNext({ delay: IDLE_MS, run: null })
    })
    return () => {
      live = false
    }
  }, [store, id, onSignedOut, goodAnswer, failedRead])

  useEffect(
    () =>
      store.watch((a) => {
        if (Array.isArray(a)) setRows(a)
      }),
    [store],
  )

  // The polls (41b, 41c): one timer, then one read; a new `next` (or null at
  // a click) cancels the timers and ignores a read still in flight. An action
  // ends at its deadline whatever is pending.
  useEffect(() => {
    if (next === null) return
    let live = true
    const { run } = next
    const ending =
      run === null
        ? undefined
        : setTimeout(
            () => {
              live = false
              setBusy(null)
              // The deadline ends the follow: the reason the row holds is the
              // list's answer again, shown as any read shows it (67 SF.7).
              setGate(null)
              setStatus(timeoutText(run.action))
              setNext({ delay: IDLE_MS, run: null })
            },
            Math.max(0, run.deadline - Date.now()),
          )
    const timer = setTimeout(() => {
      if (run !== null && Date.now() >= run.deadline) return
      // An action is settled only by a read sent after its 2xx (41c).
      const reading = run === null ? store.read() : store.fresh(() => live)
      reading.then((a) => {
        if (!live) return
        const found = findInstance(a, id)
        // The stale-state line (63 SL.8): a read that names the instance is
        // the good answer, any other answer a failed read; the run verb's own
        // 2xx is not a read and does not settle the line (SL.9).
        if (found !== undefined) {
          setInstance(found)
          goodAnswer()
        } else {
          failedRead()
        }
        if (run === null) {
          setNext({ delay: IDLE_MS, run: null })
          return
        }
        // 67 SF.7: the reason the row held before the click is the old state's
        // until a read says another state or another reason. A read still
        // answering failed with it settles nothing, and the line stays hidden;
        // any other read ends the gate, and the settle below reads the reason
        // the row holds now.
        if (found !== undefined && gate !== null) {
          if (
            found.state === 'failed' &&
            sameFailure(found.failure, gate.failure)
          ) {
            const left = run.deadline - Date.now()
            setNext({ delay: Math.max(0, Math.min(ACTION_MS, left)), run })
            return
          }
          setGate(null)
        }
        const outcome =
          found === undefined ? null : settledText(run.action, found.state)
        if (outcome !== null) {
          setBusy(null)
          // The run has its outcome: the gate is done with, whatever the
          // outcome was, so a later read of the list shows the reason the row
          // holds as any read shows it (67 SF.7).
          setGate(null)
          if (found !== undefined && found.state === 'failed') {
            // 67 SF.5: a failed run answers in the alert, its reason riding in
            // it for a screen reader, and the status line empties; the line
            // under the state shows the reason the settling read gave. The
            // outcome words say what the action was (67 SC.5): a Stop ends in
            // an error of its own, a Start or Restart never started.
            setStatus('')
            setAlert(
              found.failure === null
                ? { text: t('run-ended-failed'), signIn: false }
                : {
                    text:
                      run.action === 'stop'
                        ? t('run-stop-failed')
                        : t('run-failed'),
                    reason: found.failure,
                    signIn: false,
                  },
            )
          } else {
            setStatus(outcome)
          }
          setRuns((r) => ({ ...r, settled: run.n }))
          setNext({ delay: IDLE_MS, run: null })
          return
        }
        const left = run.deadline - Date.now()
        setNext({ delay: Math.max(0, Math.min(ACTION_MS, left)), run })
      })
    }, next.delay)
    return () => {
      live = false
      clearTimeout(timer)
      clearTimeout(ending)
    }
  }, [next, store, id, goodAnswer, failedRead, gate])

  /** The page is dirty while its tags (12 T1.13), its address (30 N1.8) or its
   * turns (GW10.12) are, and the app hears about it only when that changes. Each field arms the
   * browser's own ask for itself. */
  const trackPart = useCallback(
    (part: 'tags' | 'address' | 'request', d: boolean) => {
      if (parts.current[part] === d) return
      parts.current[part] = d
      const any = Object.values(parts.current).some(Boolean)
      if (dirty.current === any) return
      dirty.current = any
      onDirty(any)
    },
    [onDirty],
  )
  const trackTags = useCallback(
    (d: boolean) => trackPart('tags', d),
    [trackPart],
  )
  const trackAddress = useCallback(
    (d: boolean) => trackPart('address', d),
    [trackPart],
  )
  const trackRequest = useCallback(
    (d: boolean) => trackPart('request', d),
    [trackPart],
  )

  /** A save wrote the tags: the page reads the list again, so the profile
   * line, the nav and the Overview follow the file (12 T1.8). */
  const reread = useCallback(
    () =>
      store.fresh().then((a) => {
        const found = findInstance(a, id)
        if (found !== undefined) setInstance(found)
        return found?.instanceTags
      }),
    [store, id],
  )

  /** A save wrote the address, or the list is read again after one (66c
   * BI.4): the page reads its instances list again and hands the section the
   * fresh row, for the status the re-read port needs; undefined when the read
   * does not name the instance. */
  const rereadAddress = useCallback(async (): Promise<Instance | undefined> => {
    const a = await store.fresh()
    const found = findInstance(a, id)
    if (found !== undefined) setInstance(found)
    return found
  }, [store, id])

  const inactive = (action: Action) =>
    busy !== null ||
    instance === undefined ||
    inactiveIn(instance.state, action)

  /** A head action (Start, Stop, Restart): whether the page sent it. False
   * when the page refuses it (a head action in flight, no row, or the state's
   * own refusal, 41b); the Address section's restart reads the word, so a
   * refused restart never passes for one on its way (66c review D2). */
  function run(action: Action): boolean {
    if (inactive(action)) return false
    // A refusal names the instance as the page names it (24 A1.4 D1).
    const shownName = pageName(instance)
    clicked.current = action
    const n = runs.started + 1
    setNext(null)
    setBusy(action)
    // 67 SF.7: the reason the row holds at the click is the old state's until
    // the run's outcome, hidden from the first paint of the click on.
    setGate(
      instance !== undefined && instance.failure !== null
        ? { failure: instance.failure }
        : null,
    )
    setAlert(null)
    setStatus(runningText(action))
    setRuns((r) => ({ ...r, started: n }))
    void sendAction(id, action).then((result) => {
      if (result === 'ok') {
        // 56 RO.14: the sent action ends the sections' restart lines.
        setSentRuns((c) => c + 1)
        setNext({
          delay: ACTION_MS,
          run: { action, deadline: actionDeadline(action), n },
        })
        return
      }
      setBusy(null)
      // The write never went: the row's reason is the old state's no longer a
      // question, and the line shows what the list says (67 SF.7).
      setGate(null)
      setStatus('')
      setAlert({
        text: failureText(shownName, result),
        signIn: result === 'signed-out' || result === 'revoked',
      })
      // A 504 is not confirmed: the state shown must follow the manager, so the
      // list is read now, not at the next idle poll (16 17f.10).
      setNext({ delay: result === 'client-timeout' ? 0 : IDLE_MS, run: null })
    })
    return true
  }

  // The Address section's restart (66c review D2): a save's answer comes
  // through the callback of the render its confirm was clicked in, whose
  // `run` holds the state at that click; the ref answers with the page's
  // latest `run`, so a head action in flight is heard.
  const runNow = useRef(run)
  useEffect(() => {
    runNow.current = run
  })

  /** A sign-in in any of the page's dialogs (43b): true when the page stays. */
  const renewed = (session: Session) => {
    const kept = onRenewed(session)
    setAlert((a) => (a?.signIn ? null : a))
    setSignIns((s) =>
      kept ? { ...s, kept: s.kept + 1 } : { ...s, rereads: s.rereads + 1 },
    )
    return kept
  }

  function closeAsking() {
    const from = asking
    flushSync(() => setAsking(null))
    const signIn =
      from === 'boot'
        ? `${uid}-boot-sign-in`
        : from === 'tags'
          ? `${uid}-tags-sign-in`
          : from === 'label'
            ? `${uid}-name-sign-in`
            : from === 'profile'
              ? profileControl.current
              : from === 'address'
                ? addressControl.current
                : from === 'request'
                  ? requestControl.current
                  : from === 'remove'
                    ? `${uid}-remove-sign-in`
                    : `${uid}-sign-in`
    document.getElementById(signIn)?.focus()
  }

  function signedIn(session: Session) {
    const from = asking
    const kept = renewed(session)
    flushSync(() => setAsking(null))
    if (!kept) return
    // Back on the control the sign-in answers for: the run button that was
    // clicked, Start at boot's checkbox, in the tags field the New tag box
    // while its pill is open, else the Add tag button (15 C1.10), and in the
    // display name form Save with what was typed kept (16 17f2.6). The box is
    // in the document only while the pill is open. The removal's sign-in goes
    // back to the verb of its confirm (16 17c.8).
    const pillOpen = document.getElementById(`${uid}-tags-box`) !== null
    const control =
      from === 'boot'
        ? `${uid}-boot-control`
        : from === 'tags'
          ? `${uid}-tags-${pillOpen ? 'box' : 'add'}`
          : from === 'label'
            ? `${uid}-name-save`
            : from === 'profile'
              ? profileControl.current
              : from === 'address'
                ? addressControl.current
                : from === 'request'
                  ? requestControl.current
                  : from === 'remove'
                    ? 'confirm-remove'
                    : `${uid}-${clicked.current}`
    document.getElementById(control)?.focus()
  }

  // The name the instance shows with no display name: the engine and the port,
  // or the id when there is no port (17f.1). The hint and the cleared line name it.
  const auto =
    instance === undefined || instance.port === 0
      ? t('instance-unnamed')
      : t('instance-name-auto', instance.engine, String(instance.port))
  const edit = useNameEdit({
    fieldId: `${uid}-name`,
    current: instance === undefined ? undefined : (instance.label ?? ''),
    words: {
      edit: t('instance-name-edit'),
      label: t('instance-name-label'),
      hint: t('instance-name-hint', auto),
      save: t('instance-name-save'),
      cancel: t('instance-label-cancel'),
      saving: t('instance-name-saving'),
    },
    empty: undefined,
    outcomeOf: (trimmed) =>
      trimmed !== ''
        ? t('instance-name-saved', trimmed)
        : t('instance-name-cleared', auto),
    write: (trimmed) => writeLabel(id, trimmed),
    failure: labelFailure,
    renewals: signIns.rereads + signIns.kept,
    onSignIn: () => setAsking('label'),
    onSaved: reread,
  })

  // The removal (16 17c.6a): the record's own `removable` offers it, and only
  // an instance that stands still can be removed. The state is the polled one,
  // so a Stop switches the verb on with no reload.
  const canRemove = instance !== undefined && instance.removable
  const removableNow =
    instance !== undefined &&
    (instance.state === 'inactive' || instance.state === 'failed')
  // The reason the verb cannot act, as a tip on it (92.1 to 92.9, Hint.tsx).
  const removeBox = useRef<HTMLSpanElement>(null)
  const removeAnchor = useRef<HTMLButtonElement>(null)
  const removeTip = useRef<HTMLSpanElement>(null)
  // Escape closes a hover or focus tip only where the tip covers content, the
  // fallback below the row (92.4a, the user's rule: a tip that covers content
  // is dismissed by Escape and by a click outside); at the end it covers
  // nothing, and Escape keeps it (92.4, the ruling of 2026-12-16).
  const [tipBeside, setTipBeside] = useState(true)
  const removeHint = useHint(
    canRemove && !removableNow,
    removeBox,
    tipBeside ? 'tap' : 'any',
  )

  // 67 SF.7: the reason line is hidden while the gate holds the reason the row
  // shows, so the old reason never reads as the new run's; it shows again with
  // the read that settled the run (the gate is then cleared).
  const gated =
    gate !== null &&
    instance !== undefined &&
    sameFailure(instance.failure, gate.failure)

  if (removed) {
    // Past the 204: everything after the heading is gone, the pencil and the
    // run row included, and the page says so and leads home (16 17c.7a). The
    // list no longer holds the id, and the page does not say it is missing.
    return (
      <>
        <PageHeading text={removedName} />
        <Removed name={removedName} />
      </>
    )
  }

  /** The name of an instance id the reasons and rows name: the list's, else
   * name-unread (30 N2.10). */
  const nameIn = (other: string): string => {
    const found = answer === undefined ? undefined : findInstance(answer, other)
    return found === undefined ? t('name-unread') : instanceName(found)
  }

  const switchLine =
    instance === undefined ? null : switchingText(id, instance.switching, rows)

  return (
    <>
      {/* The way back to the Overview, before the title row (23 A7.1): the
          profile pages have theirs, and the menu is not the only way home. */}
      <p className="model-profile-back">
        <a href="#/">
          <Icon name="chevron-left" />
          {t('instance-back')}
        </a>
      </p>
      {/* The name and the pencil that sets it in the same row (16 17f.4, 17f2.1):
          the title follows the name, the route stays the id. */}
      <PageHeading text={pageName(instance)} actions={edit.pencil} />
      {edit.block}
      <Body answer={answer} id={id}>
        {instance !== undefined && (
          <>
            <div className="instance-header">
              <p className="engine">
                {t('instance-engine', engineName(instance.engine))}
              </p>
              <AddressLine instance={instance} />
              {instance.engine === STRATA && (
                // Clients use the gateway, not this port (98.9, ARCHITECTURE.md (5)).
                <p className="muted">
                  {t('instance-strata-port-note')}{' '}
                  <a href="#/settings/gateway">
                    {t('instance-strata-gateway-link')}
                  </a>
                </p>
              )}
              {/* 80.2a: while the stale-state line shows, the state the page
                  can no longer read draws in the sheet's inactive colour: the
                  word takes `.muted`, and the dot's rules sit with the shape
                  rules. */}
              {/* The instance's log, one click from the page (71 LG.12), on
                  the state line it explains (120 FU120.6): a sibling of the
                  state paragraph in one wrapping row, so the state's words stay
                  one paragraph, and above the run group, so never between
                  Remove and its reason (71 D6). */}
              <div className="instance-state-row">
                <p
                  className={
                    stale !== null ? 'instance-state muted' : 'instance-state'
                  }
                >
                  <StateShape state={instance.state} />
                  {t('instance-state', stateLabel(instance.state))}
                </p>
                <LogLink
                  log={`instance/${encodeURIComponent(id)}`}
                  words={t('instance-show-log')}
                />
              </div>
              {/* The reason a failed instance gives (brief 67 SF.2): right
                  after the state it qualifies, before the stale-state region,
                  in the body colour and with no icon of its own (the badge's
                  cross already marks the state). Not a live region: a failure
                  nobody asked for is shown, not announced; the outcome of the
                  user's own click is announced by the run alert below. */}
              {instance.failure !== null && !gated && (
                <p className="instance-failure">
                  <FailureText failure={instance.failure} />
                </p>
              )}
              {/* A switch a request asked for (GW10.17): shown, not announced,
                  as nobody on the page asked for it. */}
              {switchLine !== null && <p className="switching">{switchLine}</p>}
              {/* The stale-state region (brief 63 SL2): always in the page,
                  empty while the state is fresh (4.1.3), right after the
                  state it qualifies (decision 4). */}
              <StaleLine since={stale} />
              {instance.unfit && (
                <p className="notice">
                  <Icon name="triangle-alert" />
                  <span>
                    {unfitText(instance.reason, nameIn)}
                    {instance.instanceProfile !== null &&
                      instance.instanceProfile !== '' && (
                        <>
                          {' '}
                          <a
                            href={instanceProfileHref(instance.instanceProfile)}
                          >
                            {t('unfit-profile-link')}
                          </a>
                        </>
                      )}
                  </span>
                </p>
              )}
              <RunButtons
                state={instance.state}
                busy={busy}
                ids={(action) => `${uid}-${action}`}
                onRun={(action) => void run(action)}
              >
                {/* The destructive verb of the page, last in the row and drawn
                    in --danger (16 17c.6a, 22 D4.30). Its box owns the pointer
                    and focus handlers and the tip is its next sibling (92.1),
                    as a list row's trash can is. */}
                {canRemove && (
                  <span
                    ref={removeBox}
                    className="hint-box"
                    onMouseOver={removeHint.show}
                    onMouseOut={(e) => removeHint.leave(e, removeTip)}
                    onMouseLeave={removeHint.hide}
                    onFocus={removeHint.show}
                    onBlur={removeHint.hide}
                  >
                    <button
                      id={`${uid}-remove`}
                      ref={removeAnchor}
                      type="button"
                      className="secondary run-remove"
                      aria-expanded={removing}
                      aria-disabled={removableNow ? undefined : 'true'}
                      aria-describedby={
                        removableNow ? undefined : `${uid}-remove-reason`
                      }
                      onClick={() => {
                        // A switched-off verb opens nothing (17c.6a, 17c review
                        // D1); a tap on it shows its reason (92.9).
                        if (!removableNow) {
                          removeHint.tap()
                          return
                        }
                        setRemoving(true)
                      }}
                    >
                      {t('instance-remove')}
                    </button>
                    {removeHint.shown && (
                      <HintTip
                        tipRef={removeTip}
                        anchorRef={removeAnchor}
                        reason={t('instance-remove-stop-first')}
                        side="end"
                        onPlace={setTipBeside}
                      />
                    )}
                  </span>
                )}
              </RunButtons>
              {/* Why the verb cannot act: its description, out of sight (92.2);
                  the words show as the verb's tip (16 17c.6a, 1.3.1). */}
              {canRemove && !removableNow && (
                <p id={`${uid}-remove-reason`} className="visually-hidden">
                  {t('instance-remove-stop-first')}
                </p>
              )}
              <p role="status" className="run-status">
                {status}
              </p>
              {alert !== null && (
                <p role="alert" className="run-alert">
                  {alert.text}
                  {/* The reason of a failed run, for a screen reader (67 SF.5):
                      the eye reads it once, under the state; the alert carries
                      it so the outcome and the reason are heard together. The
                      space before it is the alert's, not the hidden copy's. */}
                  {alert.reason !== undefined && (
                    <>
                      {' '}
                      <span className="visually-hidden">
                        <FailureText failure={alert.reason} />
                      </span>
                    </>
                  )}
                </p>
              )}
              {alert?.signIn && (
                <button
                  id={`${uid}-sign-in`}
                  type="button"
                  className="secondary"
                  onClick={() => setAsking('run')}
                >
                  {t('session-sign-in')}
                </button>
              )}
              {/* The confirm the Remove opens, on its own line under the row
                  and above Start at boot (16 17c.7a). */}
              {removing && (
                <ConfirmRemove
                  id={id}
                  name={pageName(instance)}
                  signInId={`${uid}-remove-sign-in`}
                  onDone={() => {
                    setRemoving(false)
                    setRemovedName(pageName(instance))
                    setRemoved(true)
                    // The nav drops the link, the host label stays (20 N.6).
                    void store.fresh()
                  }}
                  onCancel={() => {
                    flushSync(() => setRemoving(false))
                    document.getElementById(`${uid}-remove`)?.focus()
                  }}
                  onSignIn={() => setAsking('remove')}
                  onReread={reread}
                />
              )}
              <Boot
                id={id}
                engine={instance.engine}
                fieldId={`${uid}-boot`}
                renewals={signIns.rereads + signIns.kept}
                onSignIn={() => setAsking('boot')}
              />
            </div>
            <InstanceSpeeds key={id} id={id} instances={rows} />
            <TagsField
              key={`tags-${signIns.rereads}`}
              fieldId={`${uid}-tags`}
              label={t('instance-tags-own')}
              hint={t('instance-tags-hint')}
              own={instance.instanceTags}
              brought={instance.tags}
              suggest={{ read: async () => answer ?? [] }}
              write={(tags) => writeTags(id, tags)}
              shownText={(tag) => t('instance-tag-shown', tag)}
              refusalText={refusalText}
              renewals={signIns.rereads + signIns.kept}
              onSignIn={() => setAsking('tags')}
              onSaved={reread}
              onTimeout={reread}
              onDirty={trackTags}
            />
            {/* The instance profile it runs and the switch to another one
                (26.13), and the address it listens on (26.14): each its own
                write, read back through the page's list. */}
            <InstanceProfileSection
              id={id}
              fieldId={`${uid}-profile`}
              engine={instance.engine}
              current={instance.instanceProfile}
              renewals={signIns.rereads + signIns.kept}
              runs={{ started: runs.started, sent: sentRuns }}
              onSignIn={(control) => {
                profileControl.current = control
                setAsking('profile')
              }}
              onSwitched={reread}
              nameOf={nameIn}
            />
            {/* Start on request and the turns (brief 127, GW10.5): with no
                gateway there are no requests, and no section. */}
            {gatewayInstalled === true && (
              <OnRequest
                id={id}
                fieldId={`${uid}-request`}
                rows={rows}
                renewals={signIns.rereads + signIns.kept}
                onSignIn={(control) => {
                  requestControl.current = control
                  setAsking('request')
                }}
                onReread={rereadAddress}
                onDirty={trackRequest}
              />
            )}
            <InstanceAddress
              id={id}
              fieldId={`${uid}-address`}
              hostname={instance.hostname}
              port={instance.port}
              bind={instance.bind}
              dynamicPort={instance.dynamicPort}
              state={instance.state}
              runs={{ started: runs.started, sent: sentRuns }}
              onSignIn={(control) => {
                addressControl.current = control
                setAsking('address')
              }}
              onSaved={rereadAddress}
              onDirty={trackAddress}
              nameOf={nameIn}
              onRestart={() => runNow.current('restart')}
            />
          </>
        )}
      </Body>
      {asking !== null && (
        <Dialog title={t('signin-title')} onClose={closeAsking}>
          <SignIn
            required={false}
            inDialog
            onSignedIn={signedIn}
            onCancel={closeAsking}
          />
        </Dialog>
      )}
    </>
  )
}

/** The Address line of the header (23 A4.1, A4.2; 66c BI.11): a link in a new
 * tab and the Copy address button, with the status line that says how the copy
 * went; or, for a bind only the server machine reaches or one with no address
 * right now, the sentence that says so. */
function AddressLine({ instance }: { instance: Instance }) {
  const [copy, setCopy] = useState('')
  const address = addressOfRow(instance)
  if (address === null) return null
  if (!('url' in address))
    return (
      <p className="muted">
        {'none' in address
          ? t('instance-address-none')
          : t('instance-address-local')}
      </p>
    )
  const { url } = address
  const copyUrl = () => {
    const done = (ok: boolean) =>
      setCopy(
        ok ? t('instance-address-copied') : t('instance-address-copy-failed'),
      )
    if (navigator.clipboard === undefined) return done(false)
    navigator.clipboard.writeText(url).then(
      () => done(true),
      () => done(false),
    )
  }
  return (
    <>
      <div className="field-control">
        <a href={url} target="_blank" rel="noopener noreferrer">
          {url}
        </a>
        <button type="button" className="ot-add" onClick={copyUrl}>
          <Icon name="copy" />
          <span className="visually-hidden">{t('instance-address-copy')}</span>
        </button>
      </div>
      {/* Always in the page, empty until a copy says something (4.1.3), and
          never hidden: a region added with its text is not announced. */}
      <p role="status" className="boot-status">
        {copy}
      </p>
    </>
  )
}

/** The name the page shows (28 V2c.1): the instance's name, `instance-unnamed`
 * for one with none, and `instance-heading` while the list is read, when it
 * failed and when it has no such instance. The id is the route, never text. */
function pageName(instance: Instance | undefined): string {
  return instance === undefined ? t('instance-heading') : instanceName(instance)
}

/** Loading, the read's message, instance-gone, or the header and section. */
function Body({
  answer,
  id,
  children,
}: {
  answer: Answer | undefined
  id: string
  children: ReactNode
}) {
  if (answer === undefined) {
    // The header's skeleton (17a.4, and 16 17a.10): three lines where the
    // instance's name and its facts will be. The Server form left the page, so
    // no card is coming.
    return <Loading text={t('loading')} shape={<Lines n={3} />} />
  }
  if (!Array.isArray(answer)) {
    return <p>{errorText(answer.error)}</p>
  }
  if (findInstance(answer, id) === undefined) {
    return (
      <>
        <p>{t('instance-gone')}</p>
        <p>
          <a href="#/">{t('not-found-home')}</a>
        </p>
      </>
    )
  }
  return children
}

/** Reads whether the instance starts at boot: the value, or the error key: a
 * read shows its own paragraph (`bootReadText`), a 401 like any other failure
 * (09 S1b.6, the review of S1b 8 C2). */
async function readBoot(id: string): Promise<boolean | string> {
  try {
    const reply = await call(`/api/instances/${encodeURIComponent(id)}/boot`)
    if (reply.ok) return enabledIn(reply.body) ?? 'failed'
    return apiError(reply.body)?.key ?? 'failed'
  } catch {
    return 'failed'
  }
}

/** Writes it: the value the reply gives, else 'signed-out', the error key, or
 * the reply's error where its args fill the text. */
async function writeBoot(
  id: string,
  enabled: boolean,
): Promise<boolean | string | ApiError> {
  try {
    const reply = await call(`/api/instances/${encodeURIComponent(id)}/boot`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ enabled }),
    })
    if (reply.ok) return enabledIn(reply.body) ?? 'failed'
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    const error = apiError(reply.body)
    if (error?.key === 'exclusive-group-boot') return error
    return error?.key ?? 'failed'
  } catch {
    return 'failed'
  }
}

/** The `enabled` of a `{"enabled": <boolean>}` body, null for any other. */
function enabledIn(body: unknown): boolean | null {
  return isRecord(body) && typeof body.enabled === 'boolean'
    ? body.enabled
    : null
}

/** The paragraph of a failed boot read, by its key (45a). */
function bootReadText(key: string, strata: boolean): string {
  switch (key) {
    case 'client-unavailable':
      return t('api-client-unavailable')
    case 'client-not-authorized':
      return t('api-client-not-authorized')
    default:
      return strata ? t('boot-load-failed-strata') : t('boot-load-failed')
  }
}

/**
 * Start at boot (45): read once at mounting, written at once by a change;
 * not part of the Server form. Its checkbox is `<fieldId>-control` and its
 * Sign in `<fieldId>-sign-in`.
 */
function Boot({
  id,
  engine,
  fieldId,
  renewals,
  onSignIn,
}: {
  id: string
  /** The engine id: a Strata instance's texts name Strata, not llama-server. */
  engine: string
  fieldId: string
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  onSignIn: () => void
}) {
  // The value read, or the read's error key; undefined while it is awaited.
  const [value, setValue] = useState<boolean | string | undefined>(undefined)
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState('')
  const [stored, setAlert] = useState<{
    text: string
    signIn: boolean
    at: number
  } | null>(null)
  const alert = stored?.signIn && stored.at !== renewals ? null : stored

  useEffect(() => {
    let live = true
    readBoot(id).then((v) => {
      if (!live) return
      // A 401 here is a failed read like any other, shown by `bootReadText`
      // (09 S1b.6, the review of S1b 8 C2): this is not the page's first read,
      // and signing out would throw away the Server form's unsaved edits with
      // no question.
      setValue(v)
    })
    return () => {
      live = false
    }
  }, [id])

  // Read by a write's answer: whether the page is still shown, and the
  // sign-in count when the answer arrives (43b).
  const mounted = useRef(true)
  const renewalsNow = useRef(renewals)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  useEffect(() => {
    renewalsNow.current = renewals
  }, [renewals])

  if (value === undefined) return null
  const strata = engine === STRATA
  if (typeof value === 'string') {
    return (
      <GroupField
        id={fieldId}
        label={t('boot-label')}
        hint={strata ? t('boot-hint-strata') : t('boot-hint')}
      >
        <p>{bootReadText(value, strata)}</p>
      </GroupField>
    )
  }

  async function change(enabled: boolean) {
    if (busy || typeof value !== 'boolean') return
    const previous = value
    setValue(enabled)
    setBusy(true)
    setStatus('')
    setAlert(null)
    const result = await writeBoot(id, enabled)
    if (!mounted.current) return
    if (typeof result === 'boolean') {
      setValue(result)
      setStatus(
        strata
          ? result
            ? t('boot-on-strata')
            : t('boot-off-strata')
          : result
            ? t('boot-on')
            : t('boot-off'),
      )
      setBusy(false)
      return
    }
    setAlert({
      text:
        typeof result === 'string'
          ? failureText(id, result)
          : failureText(id, result.key, result.args),
      signIn: result === 'signed-out' || result === 'revoked',
      at: renewalsNow.current,
    })
    const again = await readBoot(id)
    if (!mounted.current) return
    setValue(typeof again === 'boolean' ? again : previous)
    setBusy(false)
  }

  return (
    <CheckboxField
      id={fieldId}
      label={t('boot-label')}
      hint={strata ? t('boot-hint-strata') : t('boot-hint')}
      toggle={strata ? t('boot-toggle-strata') : t('boot-toggle')}
      checked={value}
      inactive={busy}
      onChange={(enabled) => void change(enabled)}
    >
      <p role="status" className="boot-status">
        {status}
      </p>
      {alert !== null && (
        <p role="alert" className="boot-alert">
          {alert.text}
        </p>
      )}
      {alert?.signIn && (
        <button
          id={`${fieldId}-sign-in`}
          type="button"
          className="secondary"
          onClick={onSignIn}
        >
          {t('session-sign-in')}
        </button>
      )}
    </CheckboxField>
  )
}

/** The answer of the removal (16 17c.8): `done` is the 204, the page ends;
 *  `group` keeps the words in the open confirm, the verb active again, and
 *  `reread` says the list is read again, for a write whose outcome is unknown
 *  (17f.10, the 17c review's D2). */
type RemoveAnswer =
  | { kind: 'done' }
  | { kind: 'group'; text: string; signIn: boolean; reread?: boolean }

/** The DELETE of the record, its answers read into the group (16 17c.8): the
 *  two refusals of the record itself, a record that is no longer there, and
 *  the manager that did not answer. */
async function deleteInstance(id: string): Promise<RemoveAnswer> {
  let answer: Reply | undefined
  try {
    answer = await call(`/api/instances/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    })
  } catch {
    answer = undefined
  }
  if (answer === undefined)
    return { kind: 'group', text: t('request-failed'), signIn: false }
  if (answer.ok) return { kind: 'done' }
  if (sessionEnded(answer))
    return { kind: 'group', text: t('session-ended-retry'), signIn: true }
  if (sessionRevoked(answer))
    return { kind: 'group', text: t('session-revoked'), signIn: true }
  const error = apiError(answer.body)
  const key = error?.key ?? ''
  const args = error?.args ?? []
  switch (key) {
    case 'instance-running':
      return {
        kind: 'group',
        text: t('api-instance-running', ...args),
        signIn: false,
      }
    case 'instance-rekeying':
      return {
        kind: 'group',
        text: t('api-instance-rekeying', ...args),
        signIn: false,
      }
    case 'client-no-instance':
      return { kind: 'group', text: t('instance-gone'), signIn: false }
    case 'client-unavailable':
      return {
        kind: 'group',
        text: t('api-client-unavailable'),
        signIn: false,
      }
    case 'client-service-failed':
      // The service manager answered an error (17c.8, as `run.ts` reads it).
      return {
        kind: 'group',
        text: t('api-client-service-failed'),
        signIn: false,
      }
    case 'client-timeout':
      // Not confirmed: the words say so and the list is read again to show
      // whether the record is still there (17f.10, 17c review D2).
      return {
        kind: 'group',
        text: t('delete-unknown'),
        signIn: false,
        reread: true,
      }
    default:
      return {
        kind: 'group',
        text:
          answer.status === 422 && key !== ''
            ? t('api-other', key)
            : t('request-failed'),
        signIn: false,
      }
  }
}

/** The confirm the page's Remove opens (16 17c.7a, as 22 D.2 to D.7 has it on
 *  a model profile): the question that names the instance, the verb and Cancel,
 *  the status line and the alert place. It is mounted while the removal is
 *  asked, so its words and its alert are its own: closing it clears them all. */
function ConfirmRemove({
  id,
  name,
  signInId,
  onDone,
  onCancel,
  onSignIn,
  onReread,
}: {
  /** The instance's id: the route of the delete. */
  id: string
  /** The instance's name, named in the question (28 V2c.2). */
  name: string
  /** The id of the Sign in the alert offers, for the focus a sign-in in the
   *  page's dialog returns (16 17c.8). */
  signInId: string
  onDone: () => void
  onCancel: () => void
  onSignIn: () => void
  /** The list read again, for a write whose outcome the manager did not
   *  confirm (17f.10, 17c review D2). */
  onReread: () => void
}) {
  const uid = useId()
  const questionId = `${uid}-question`
  const [running, setRunning] = useState(false)
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )

  // The focus moves to Cancel, the verb is one Tab away (22 D.2).
  useEffect(() => {
    document.getElementById('confirm-cancel')?.focus()
  }, [])

  async function remove() {
    if (running) return
    setRunning(true)
    setAlert(null)
    const answer = await deleteInstance(id)
    setRunning(false)
    if (answer.kind === 'done') {
      onDone()
      return
    }
    // The group stays open with its words and the verb active again (17c.8):
    // the focus goes back to the verb, where the reader reads the answer.
    flushSync(() => setAlert({ text: answer.text, signIn: answer.signIn }))
    document.getElementById('confirm-remove')?.focus()
    // A write the manager did not answer: the list read again shows whether
    // the instance is there (17f.10, 17c review D2).
    if (answer.reread === true) onReread()
  }

  return (
    <div
      role="group"
      className="confirm-group"
      aria-labelledby={questionId}
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !running) onCancel()
      }}
    >
      <p id={questionId}>{t('instance-remove-question', name)}</p>
      <div className="save-actions">
        <button
          type="button"
          id="confirm-remove"
          className="primary danger"
          aria-disabled={running || undefined}
          onClick={() => void remove()}
        >
          {t('confirm-remove')}
        </button>
        <button
          type="button"
          id="confirm-cancel"
          className="secondary"
          aria-disabled={running || undefined}
          onClick={onCancel}
        >
          {t('confirm-cancel')}
        </button>
      </div>
      <p role="status" className="save-status" aria-live="polite">
        {running ? t('confirm-removing') : ''}
      </p>
      {alert !== null && <p role="alert">{alert.text}</p>}
      {alert?.signIn && (
        <button
          type="button"
          id={signInId}
          className="secondary"
          onClick={onSignIn}
        >
          {t('session-sign-in')}
        </button>
      )}
    </div>
  )
}

/** The page past the 204 (16 17c.7a): the one paragraph, which takes the focus
 *  as an arrival does, and the way home. */
function Removed({ name }: { name: string }) {
  useEffect(() => {
    document.getElementById('instance-removed')?.focus()
  }, [])
  return (
    <>
      <p id="instance-removed" tabIndex={-1}>
        {t('instance-removed', name)}
      </p>
      <p>
        <a href="#/">{t('not-found-home')}</a>
      </p>
    </>
  )
}

/**
 * What a refused label write is (16 17f.7): `field` is the text under the box,
 * with the box marked and the focus back in it; `alert` is the line in the form,
 * with the Sign in button when the session ended, and `again` says the list is
 * read because the outcome is not confirmed. The keys are the ones the contract
 * of the slice answers for the route.
 */
function labelFailure(
  result: TagsRefusal | string,
):
  | { at: 'field'; text: string }
  | { at: 'alert'; text: string; signIn: boolean; again: boolean } {
  if (typeof result !== 'object')
    return {
      at: 'alert',
      text: alertText(result),
      signIn: result === 'signed-out' || result === 'revoked',
      again: false,
    }
  const { key, args, status } = result
  switch (key) {
    case 'instance-bad-label':
      return { at: 'field', text: t('api-instance-bad-label', ...args) }
    case 'comment-markers':
      return { at: 'field', text: t('api-comment-markers', ...args) }
    case 'instance-label-taken':
      return { at: 'field', text: t('api-instance-label-taken', ...args) }
    case 'client-no-instance':
      return {
        at: 'alert',
        text: t('instance-gone'),
        signIn: false,
        again: false,
      }
    case 'client-unavailable':
      return {
        at: 'alert',
        text: t('api-client-unavailable'),
        signIn: false,
        again: false,
      }
    case 'client-timeout':
      return {
        at: 'alert',
        text: t('write-timeout'),
        signIn: false,
        again: true,
      }
    default:
      return {
        at: 'alert',
        text: status === 422 ? t('api-other', key) : t('request-failed'),
        signIn: false,
        again: false,
      }
  }
}
