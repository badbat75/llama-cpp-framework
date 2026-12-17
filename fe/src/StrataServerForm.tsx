// The Strata server profile's form (fe/briefs/98b-strata-server-profile.md,
// sections 2 and 3): one card, Server, with the six rows of a Strata server
// document in the brief's order, each a field with an About toggle. The page
// draws it for a document whose engine is strata (ServerProfilePage.tsx); a
// llama.cpp profile keeps ServerForm.tsx. Save sends only the rows it changed,
// null for a row put back to its default (98b.2); nothing is written before
// Save (98b.7).
import { useId, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { call } from './api.ts'
import { boxedFrom, type Boxed } from './boxed.ts'
import { DefaultBoxField, FieldsOff, GroupField } from './Field.tsx'
import { DiscardDialog } from './Dialog.tsx'
import { useFieldErrors, type RefusalTable } from './refusal.ts'
import { NotConvergedBar } from './NotConverged.tsx'
import { sameFileValues } from './NameEdit.tsx'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import { sendFailure, saveAnswer, type SaveAnswer } from './save.ts'
import {
  SaveBar,
  useAsk,
  useDirtyReport,
  useSaveAlert,
  useSaveBarPadding,
  useWarnOnLeave,
  type SaveStatus,
} from './SaveBar.tsx'
import {
  FrozenDelete,
  serverKey,
  type PageDelete,
  type ServerDoc,
} from './ServerForm.tsx'
import type { Session } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'
import type { NotConvergedRow } from './unfit.ts'

/** Values by INI key name, typed JSON. */
type Keys = Record<string, unknown>

/** The six rows of the form, the keys of the Strata server document (98b.1). */
type Draft = {
  /** '' is the row's default state: the only build, or none chosen. */
  Backend: string
  Parallel: Boxed
  ShutdownTimeout: Boxed
  AllowedHosts: string
  /** '' is the default, which keeps the room. */
  AnswerRoom: string
  /** '' is the default, which does not close it. */
  ReasoningCloseRetry: string
}

type Key = keyof Draft

const KEYS: Key[] = [
  'Backend',
  'Parallel',
  'ShutdownTimeout',
  'AllowedHosts',
  'AnswerRoom',
  'ReasoningCloseRetry',
]

function textOf(v: Keys, key: string): string | undefined {
  const value = v[key]
  return typeof value === 'string' ? value : undefined
}

/** The form's rows from the file's values (98b.2): an absent key is the
 * control's default state. */
function fromValues(v: Keys, d: Keys): Draft {
  const shutdown = textOf(v, 'ShutdownTimeout')
  return {
    Backend: textOf(v, 'Backend') ?? '',
    Parallel: boxedFrom(textOf(v, 'Parallel')),
    ShutdownTimeout: {
      ticked: shutdown === undefined,
      // An absent key shows the default in its input once unticked (98b.2).
      text: shutdown ?? textOf(d, 'ShutdownTimeout') ?? '',
    },
    AllowedHosts: textOf(v, 'AllowedHosts') ?? '',
    AnswerRoom: textOf(v, 'AnswerRoom') ?? '',
    ReasoningCloseRetry: textOf(v, 'ReasoningCloseRetry') ?? '',
  }
}

/** What each row sends: null for a row at its default, else its text. */
function sendOf(d: Draft): Record<Key, string | null> {
  return {
    Backend: d.Backend === '' ? null : d.Backend,
    Parallel: d.Parallel.ticked ? null : d.Parallel.text,
    ShutdownTimeout: d.ShutdownTimeout.ticked ? null : d.ShutdownTimeout.text,
    AllowedHosts: d.AllowedHosts === '' ? null : d.AllowedHosts,
    AnswerRoom: d.AnswerRoom === '' ? null : d.AnswerRoom,
    ReasoningCloseRetry:
      d.ReasoningCloseRetry === '' ? null : d.ReasoningCloseRetry,
  }
}

/** The client's checks (98b.3): two builds installed and none chosen. */
function checks(d: Draft, backends: string[]): [Key, string][] {
  return d.Backend === '' && backends.length > 1
    ? [['Backend', t('field-error-choose')]]
    : []
}

/** The refusals this form knows (98b.3, 98b.4): the text of each key, and the
 * row each names when the reply names none. */
const REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'not-whole-number-in-range':
        return t('api-not-whole-number-in-range', ...args)
      case 'not-one-of':
        return t('api-not-one-of', ...args)
      case 'strata-backend-unset':
        return t('api-strata-backend-unset', ...args)
      case 'strata-backend-not-installed':
        return t('api-strata-backend-not-installed', ...args)
      case 'server-unknown-key':
        return t('api-server-unknown-key', ...args)
      default:
        return undefined
    }
  },
  field: (key, args) => {
    switch (key) {
      case 'not-whole-number-in-range':
      case 'not-one-of':
        return args[0]
      case 'strata-backend-unset':
      case 'strata-backend-not-installed':
        return 'Backend'
      default:
        return undefined
    }
  },
}

/** Writes the changed rows of a Strata profile to its `url` (the server's or the
 * model profile's), and reads the answer by the page's own keys and table. The
 * model profile's form shares it. */
export async function sendSave(
  url: string,
  revision: unknown,
  values: Record<string, string | null>,
  own: (key: string) => SaveAnswer | undefined,
  refusals: RefusalTable,
): Promise<SaveAnswer> {
  let reply
  try {
    reply = await call(url, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision, values }),
    })
  } catch (e) {
    // A timeout may have written the file (4.8, 47d).
    return { kind: 'failed', text: sendFailure(e) }
  }
  return saveAnswer(reply, own, refusals)
}

function backendName(build: string): string {
  return build === 'hip'
    ? t('strata-backend-hip')
    : build === 'cuda'
      ? t('strata-backend-cuda')
      : build
}

/** The ids a row's controls name last in their description: its hint, its
 * error and its changed text, as they are drawn. */
export function described(
  id: string,
  error: string | undefined,
  changed: boolean,
): string {
  return [
    `${id}-hint`,
    error === undefined ? null : `${id}-error`,
    changed ? `${id}-changed` : null,
  ]
    .filter((one) => one !== null)
    .join(' ')
}

/** A row of one select, named by its label. */
export function SelectRow({
  id,
  label,
  hint,
  error,
  changed,
  value,
  options,
  onChange,
  disabled,
}: {
  id: string
  label: string
  hint: string
  error: string | undefined
  changed: boolean
  value: string
  options: { value: string; text: string }[]
  onChange: (value: string) => void
  disabled: boolean
}) {
  return (
    <GroupField
      id={id}
      label={label}
      hint={hint}
      error={error}
      changed={changed}
    >
      <select
        id={`${id}-control`}
        aria-labelledby={`${id}-label`}
        disabled={disabled}
        value={value}
        aria-invalid={error === undefined ? undefined : 'true'}
        aria-describedby={described(id, error, changed)}
        onChange={(e) => onChange(e.target.value)}
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.text}
          </option>
        ))}
      </select>
    </GroupField>
  )
}

export default function StrataServerForm({
  id,
  doc,
  renewals,
  renames,
  pageDelete,
  onDirty,
  onReload,
  onRenewed,
  nameOf,
  onInstances,
}: {
  id: string
  doc: ServerDoc
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  /** The rename reads the page has taken (28 V2d.6). */
  renames: number
  /** The page's Delete, in the bar's group (22 D4.10). */
  pageDelete?: PageDelete
  /** Told whether the form holds unsaved changes; false when it goes. */
  onDirty: (dirty: boolean) => void
  /** Reads the file again, the edits discarded. */
  onReload: () => void
  /** A sign-in in the dialog: true when the edits belong to it and stay. */
  onRenewed: (session: Session) => boolean
  /** The name of an instance by its id, for the restart offer (16 17d.1a). */
  nameOf: (id: string) => string
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
}) {
  const fid = useId()
  const backends = Array.isArray(doc.backends)
    ? doc.backends.filter((one): one is string => typeof one === 'string')
    : []
  const [loaded, setLoaded] = useState({
    revision: doc.revision,
    values: doc.values,
  })
  const [draft, setDraft] = useState(() => fromValues(doc.values, doc.defaults))
  // A rename's fresh read (28 V2d.6): its revision is adopted only when its
  // values are the ones the form loaded.
  const [renamed, setRenamed] = useState(renames)
  if (renamed !== renames) {
    setRenamed(renames)
    if (sameFileValues(doc.values, loaded.values))
      setLoaded({ revision: doc.revision, values: loaded.values })
  }
  const { errors, set: setErrors, clear: clearError } = useFieldErrors<Key>()
  const [phase, setPhase] = useState<SaveStatus>('idle')
  // The rows the last save left unapplied (30 N2.1).
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  const offer = useRestartOffer()
  // A second Save while one runs sends nothing.
  const saving = useRef(false)
  const bar = useSaveBarPadding()
  const signInId = `${fid}-sign-in`
  const saveId = `${fid}-save`
  const askSignIn = useSignInDialog(signInId)
  // The restart offer's button that asked for the sign-in gets the focus back.
  const offerControl = useRef<string | null>(null)

  const sent = sendOf(draft)
  const was = sendOf(fromValues(loaded.values, doc.defaults))
  const changedKeys = KEYS.filter((key) => sent[key] !== was[key])
  const dirty = changedKeys.length > 0
  const isChanged = (key: Key) => changedKeys.includes(key)

  useDirtyReport(dirty, onDirty)
  useWarnOnLeave(dirty)
  const alerts = useSaveAlert(
    renewals,
    dirty,
    phase === 'saving',
    Object.keys(errors).length > 0,
  )
  const element = (suffix: string) =>
    document.getElementById(`${fid}-${suffix}`)
  const askReload = useAsk(dirty, onReload, () => element('reload')?.focus())

  /** Focus on a row: its control, else its default box. */
  function focusField(key: Key) {
    const control = element(`${key}-control`) as
      HTMLInputElement | HTMLSelectElement | null
    if (control !== null && !control.disabled) control.focus()
    else element(`${key}-box`)?.focus()
  }

  function edit<K extends Key>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }))
    clearError(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** A default box's tick and text (98b.2): the text stays while ticked. */
  const tick = (key: 'Parallel' | 'ShutdownTimeout') => (ticked: boolean) =>
    edit(key, { ...draft[key], ticked })
  const text = (key: 'Parallel' | 'ShutdownTimeout') => (value: string) =>
    edit(key, { ...draft[key], text: value })

  function discard() {
    if (!dirty || saving.current) return
    setDraft(fromValues(loaded.values, doc.defaults))
    setErrors({})
    setPhase('idle')
    offer.discarded()
  }

  async function save() {
    if (!dirty || saving.current) return
    const failures = checks(draft, backends)
    if (failures.length > 0) {
      // Rendered first, so the focused control is announced with its error.
      flushSync(() => {
        setErrors(Object.fromEntries(failures))
        alerts.setAlert({ text: t('save-invalid') })
      })
      focusField(failures[0]![0])
      return
    }
    saving.current = true
    setErrors({})
    alerts.setAlert(null)
    setPhase('saving')
    offer.answer([])
    const sentDraft = draft
    const body = Object.fromEntries(changedKeys.map((key) => [key, sent[key]]))
    const answer = await sendSave(
      `/api/profiles/server/${encodeURIComponent(id)}`,
      loaded.revision,
      body,
      serverKey,
      REFUSALS,
    )
    saving.current = false
    if (answer.kind === 'saved') {
      const next: Keys = { ...loaded.values }
      for (const key of changedKeys) {
        const value = sent[key]
        if (value === null) delete next[key]
        else next[key] = value
      }
      setLoaded({ revision: answer.revision, values: next })
      // What the user typed while it ran is kept (33b).
      setDraft((d) => (d === sentDraft ? fromValues(next, doc.defaults) : d))
      offer.answer(answer.restart)
      setUnfit(answer.unfit)
      setPhase(
        answer.restart.length > 0
          ? 'saved-restart-ids'
          : answer.running
            ? 'saved-restart'
            : answer.unfit.length > 0
              ? 'saved-unfit'
              : 'saved',
      )
      return
    }
    setPhase('idle')
    switch (answer.kind) {
      case 'signed-out':
        alerts.sessionEnded(false)
        return
      case 'revoked':
        alerts.sessionEnded(true)
        return
      case 'changed-elsewhere':
        alerts.setAlert({
          text: t('api-server-changed-elsewhere'),
          action: 'reload',
        })
        return
      case 'refused': {
        const field = KEYS.find((key) => key === answer.field)
        flushSync(() => {
          alerts.setAlert({ text: t('save-refused', answer.text) })
          if (field !== undefined) setErrors({ [field]: answer.text })
        })
        if (field !== undefined) focusField(field)
        return
      }
      case 'failed':
        alerts.setAlert({ text: answer.text })
    }
  }

  /** A sign-in in the bar's dialog: the page stays only for the same user. */
  function signedIn(session: Session) {
    if (!onRenewed(session)) return
    alerts.setAlert(null)
    const control = offerControl.current
    offerControl.current = null
    askSignIn.close(control ?? saveId)
  }

  // While the offer stands and nothing is edited, its sentence names the
  // instances still to restart (56 RO.2, RO.3).
  const status: SaveStatus =
    phase === 'saving'
      ? phase
      : dirty
        ? 'unsaved'
        : offer.ids.length > 0
          ? offer.pending.length > 0
            ? 'saved-restart-ids'
            : 'idle'
          : phase
  const defaultShutdown = textOf(doc.defaults, 'ShutdownTimeout') ?? ''
  // An engine no longer installed (98.10): every field reads, none changes, and
  // the Save bar is not drawn; Delete stays.
  const frozen = doc.engineAvailable === false
  const v = draft

  return (
    <FieldsOff.Provider value={frozen}>
      <section className="card">
        <GroupField
          id={`${fid}-Backend`}
          label={t('strata-server-backend')}
          hint={t('strata-server-backend-hint')}
          error={errors.Backend}
          changed={isChanged('Backend')}
        >
          <select
            id={`${fid}-Backend-control`}
            disabled={frozen}
            aria-labelledby={`${fid}-Backend-label`}
            value={v.Backend}
            aria-invalid={errors.Backend === undefined ? undefined : 'true'}
            aria-describedby={described(
              `${fid}-Backend`,
              errors.Backend,
              isChanged('Backend'),
            )}
            onChange={(e) => edit('Backend', e.target.value)}
          >
            <option value="">
              {backends.length === 1 ? t('option-default') : t('option-choose')}
            </option>
            {backends.map((build) => (
              <option key={build} value={build}>
                {backendName(build)}
              </option>
            ))}
          </select>
        </GroupField>
        <DefaultBoxField
          id={`${fid}-Parallel`}
          label={t('strata-server-parallel')}
          hint={t('strata-server-parallel-hint')}
          error={errors.Parallel}
          changed={isChanged('Parallel')}
          box={t('option-default')}
          ticked={v.Parallel.ticked}
          text={v.Parallel.ticked ? '' : v.Parallel.text}
          numeric
          onTick={tick('Parallel')}
          onText={text('Parallel')}
        />
        <DefaultBoxField
          id={`${fid}-ShutdownTimeout`}
          label={t('strata-server-shutdown')}
          hint={t('strata-server-shutdown-hint')}
          error={errors.ShutdownTimeout}
          changed={isChanged('ShutdownTimeout')}
          box={t('option-default')}
          ticked={v.ShutdownTimeout.ticked}
          text={
            v.ShutdownTimeout.ticked ? defaultShutdown : v.ShutdownTimeout.text
          }
          numeric
          unit="s"
          onTick={tick('ShutdownTimeout')}
          onText={text('ShutdownTimeout')}
        />
        <GroupField
          id={`${fid}-AllowedHosts`}
          label={t('strata-server-hosts')}
          hint={t('strata-server-hosts-hint')}
          error={errors.AllowedHosts}
          changed={isChanged('AllowedHosts')}
        >
          <input
            type="text"
            id={`${fid}-AllowedHosts-control`}
            disabled={frozen}
            className="mono"
            aria-labelledby={`${fid}-AllowedHosts-label`}
            placeholder={t('strata-server-hosts-placeholder')}
            value={v.AllowedHosts}
            aria-describedby={described(
              `${fid}-AllowedHosts`,
              errors.AllowedHosts,
              isChanged('AllowedHosts'),
            )}
            onChange={(e) => edit('AllowedHosts', e.target.value)}
          />
        </GroupField>
        <SelectRow
          id={`${fid}-AnswerRoom`}
          label={t('strata-server-answer-room')}
          hint={t('strata-server-answer-room-hint')}
          error={errors.AnswerRoom}
          changed={isChanged('AnswerRoom')}
          value={v.AnswerRoom}
          options={[
            { value: '', text: t('option-default') },
            { value: 'on', text: t('option-on') },
            { value: 'off', text: t('option-off') },
          ]}
          onChange={(value) => edit('AnswerRoom', value)}
          disabled={frozen}
        />
        <SelectRow
          id={`${fid}-ReasoningCloseRetry`}
          label={t('strata-server-close-retry')}
          hint={t('strata-server-close-retry-hint')}
          error={errors.ReasoningCloseRetry}
          changed={isChanged('ReasoningCloseRetry')}
          value={v.ReasoningCloseRetry}
          options={[
            { value: '', text: t('option-default') },
            { value: 'on', text: t('option-on') },
            { value: 'off', text: t('option-off') },
          ]}
          onChange={(value) => edit('ReasoningCloseRetry', value)}
          disabled={frozen}
        />
      </section>
      {frozen ? (
        <FrozenDelete pageDelete={pageDelete} />
      ) : (
        <SaveBar
          bar={bar}
          status={status}
          alert={alerts.alert}
          dirty={dirty}
          saving={phase === 'saving'}
          reloadId={`${fid}-reload`}
          onReload={
            alerts.alert?.action === 'reload' ? askReload.press : undefined
          }
          signInId={signInId}
          onSignIn={
            alerts.alert?.action === 'sign-in' ? askSignIn.open : undefined
          }
          saveId={saveId}
          onDiscard={discard}
          onSave={save}
          deleteId={pageDelete?.id}
          deleteLabel={pageDelete?.label}
          onDelete={pageDelete?.onOpen}
          deleteDisabled={pageDelete?.disabled}
          deleteExpanded={pageDelete?.expanded}
          deleteHint={pageDelete?.reason}
          deleteReasonId={pageDelete?.reasonId}
          restartNames={offer.pending.map((one) => nameOf(one)).join(', ')}
        >
          {phase.startsWith('saved') && (
            <NotConvergedBar rows={unfit} nameOf={nameOf} />
          )}
          {!dirty && offer.ids.length > 0 && (
            <RestartOffer
              ids={offer.ids}
              sent={offer.sent}
              nameOf={nameOf}
              renewals={renewals}
              onChanged={onInstances}
              onSent={offer.sentOne}
              onSignIn={(control) => {
                offerControl.current = control
                askSignIn.open()
              }}
            />
          )}
          {pageDelete?.children}
        </SaveBar>
      )}
      {askReload.asking && (
        <DiscardDialog onKeep={askReload.keep} onDiscard={askReload.confirm} />
      )}
      {askSignIn.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => askSignIn.close()} />
      )}
    </FieldsOff.Provider>
  )
}
