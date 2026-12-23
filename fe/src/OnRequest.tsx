// The instance page's On request section (fe/briefs/127-engine-switching.md,
// GW10.5 to GW10.15 and GW10.25): Start on request, written at once, and
// Takes turns with, a set with its own Save. It reads the app's instance rows
// as the page's polls bring them; a `null` member is one that could not be
// read, never "off". The text is in strings/en_US.json.
import { Fragment, useEffect, useRef, useState, type ReactNode } from 'react'
import { apiError, call, isRecord, sessionRevoked } from './api.ts'
import { Check, CheckboxField, GroupField } from './Field.tsx'
import { instanceName, type Instance } from './Instances.tsx'
import { instanceHref } from './route.ts'
import { failureText } from './run.ts'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { t } from './strings.ts'

type Written =
  { ok: true; body: unknown } | { ok: false; key: string; args: string[] }

/** An alert of the section; a session's refusal goes with the next sign-in the
 * page keeps, `at` being the sign-in count it was raised at. */
type Alert = { text: string; signIn: boolean; at: number }

async function put(path: string, body: unknown): Promise<Written> {
  const failed = (key: string, args: string[] = []): Written => ({
    ok: false,
    key,
    args,
  })
  try {
    const reply = await call(path, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    })
    if (reply.ok) return { ok: true, body: reply.body }
    if (reply.status === 401) return failed('signed-out')
    if (sessionRevoked(reply)) return failed('revoked')
    const error = apiError(reply.body)
    return failed(error?.key ?? 'failed', error?.args)
  } catch {
    return failed('failed')
  }
}

const route = (id: string, leaf: 'start-on-request' | 'turns') =>
  `/api/instances/${encodeURIComponent(id)}/${leaf}`

const names = (rows: Instance[]) => rows.map(instanceName).join(', ')

const sameSet = (a: string[], b: string[]) =>
  a.length === b.length && a.every((one) => b.includes(one))

/** What this section's writes were answered since the rows were read: the set
 * of turns and the marks, shown at once and until the next read of the list. */
type Answered = {
  over: Instance[]
  turns?: string[]
  marks: Record<string, boolean>
}

/** The rows with those answers: this instance and the set it saved share a
 * word of their own, the members it dropped leave it, and with an empty set
 * only this instance does. */
function answeredRows(id: string, rows: Instance[], answered: Answered) {
  const { turns, marks } = answered
  const old = rows.find((row) => row.id === id)?.group ?? null
  const groupOf = (row: Instance) => {
    if (turns === undefined) return row.group
    if (row.id === id || turns.includes(row.id))
      return turns.length === 0 ? null : ' saved'
    return turns.length > 0 && row.group === old ? null : row.group
  }
  return rows.map((row) => ({
    ...row,
    group: groupOf(row),
    startOnRequest: marks[row.id] ?? row.startOnRequest,
  }))
}

export function OnRequest({
  id,
  fieldId,
  rows: read,
  renewals,
  onSignIn,
  onReread,
  onDirty,
}: {
  id: string
  fieldId: string
  /** The node's instances, in the list's order, as the last good read has them. */
  rows: Instance[]
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  onSignIn: (controlId: string) => void
  /** The list read again; undefined when the read does not name the instance. */
  onReread: () => Promise<unknown>
  onDirty: (dirty: boolean) => void
}) {
  const [busy, setBusy] = useState(false)
  const writing = useRef(false)
  // What the Start on request box was asked, while its write runs.
  const [asked, setAsked] = useState<boolean | null>(null)
  const [answered, setAnswered] = useState<Answered | null>(null)
  // The ticks and the offer as the user left them; null follows the rows.
  const [edited, setEdited] = useState<string[] | null>(null)
  const [offered, setOffered] = useState(false)
  const [startStatus, setStartStatus] = useState('')
  const [status, setStatus] = useState('')
  const [startAlert, setStartAlert] = useState<Alert | null>(null)
  const [alert, setAlert] = useState<Alert | null>(null)

  // Read by a write's answer: the rows and the sign-in count as they are then.
  const latest = useRef({ read, renewals })
  useEffect(() => {
    latest.current = { read, renewals }
  })
  const rows =
    answered !== null && answered.over === read
      ? answeredRows(id, read, answered)
      : read

  const self = rows.find((row) => row.id === id)
  const others = rows.filter((row) => row.id !== id)
  const inSelfGroup = (row: Instance) =>
    self !== undefined && self.group !== null && row.group === self.group
  /** The other rows of an instance's own group. */
  const alternatives = (of: Instance) =>
    of.group === null
      ? []
      : rows.filter((row) => row.id !== of.id && row.group === of.group)
  const saved = others.filter(inSelfGroup).map((row) => row.id)
  // With the mark off no new tick is made (GW10.32), and the unsaved ones go.
  const off = self?.startOnRequest === false
  if (off && edited?.some((one) => !saved.includes(one)))
    setEdited(edited.filter((one) => saved.includes(one)))
  const locked = (row: Instance) => off && !saved.includes(row.id)
  const needStart = others.some(locked)
  const needStartId = 'on-request-turns-need-start'
  const ticked = others.filter((row) => (edited ?? saved).includes(row.id))
  const tickedIds = ticked.map((row) => row.id)
  if (edited !== null && sameSet(tickedIds, saved)) setEdited(null)
  // This one and the ticked ones, in the list's order.
  const set = rows.filter((row) => row.id === id || tickedIds.includes(row.id))
  const unmarked = set.filter(
    (row) => row.id !== id && row.startOnRequest === false,
  )
  const offerShown = self?.startOnRequest === true && unmarked.length > 0
  // Not during a save: a poll sent before it can answer the old rows.
  if (offered && !offerShown && !busy) setOffered(false)
  const offer = offered && offerShown
  const dirty = !sameSet(tickedIds, saved) || offer
  useWarnOnLeave(dirty)
  useDirtyReport(dirty, onDirty)

  if (self === undefined) return null

  const alertOf = (text: string, key: string): Alert => ({
    text,
    signIn: key === 'signed-out' || key === 'revoked',
    at: latest.current.renewals,
  })
  const begin = () => {
    writing.current = true
    setBusy(true)
  }
  const end = () => {
    writing.current = false
    setBusy(false)
  }

  /** Keeps a write's answer over the rows as they are when it arrives. */
  const answer = (turns?: string[], mark?: [string, boolean]) => {
    const over = latest.current.read
    setAnswered((a) => {
      const kept = a?.over === over ? a : { over, marks: {} }
      return {
        over,
        turns: turns ?? kept.turns,
        marks:
          mark === undefined
            ? kept.marks
            : { ...kept.marks, [mark[0]]: mark[1] },
      }
    })
  }

  async function changeStart(enabled: boolean) {
    if (writing.current) return
    begin()
    setStartStatus('')
    setStartAlert(null)
    setAsked(enabled)
    const result = await put(route(id, 'start-on-request'), { enabled })
    const value =
      result.ok &&
      isRecord(result.body) &&
      typeof result.body.enabled === 'boolean'
        ? result.body.enabled
        : null
    if (value !== null) {
      answer(undefined, [id, value])
      setAsked(null)
      setStartStatus(
        value ? t('on-request-start-on') : t('on-request-start-off'),
      )
      await onReread()
    } else {
      const key = result.ok ? 'failed' : result.key
      setStartAlert(alertOf(failureText(instanceName(self!), key), key))
      await onReread()
      setAsked(null)
    }
    end()
  }

  async function saveTurns() {
    if (writing.current || !dirty) return
    begin()
    setStatus('')
    setAlert(null)
    // The start box's own words are about the marks as they were.
    setStartStatus('')
    setStartAlert(null)
    const marks = offer ? unmarked : []
    if (!sameSet(tickedIds, saved)) {
      const result = await put(route(id, 'turns'), { with: tickedIds })
      if (!result.ok) {
        const { key, args } = result
        setAlert(
          alertOf(
            key === 'exclusive-group-boot'
              ? t('on-request-turns-boot', ...args)
              : key === 'client-no-instance'
                ? t('on-request-turns-gone')
                : failureText(instanceName(self!), key),
            key,
          ),
        )
        await onReread()
        end()
        return
      }
      answer(tickedIds)
      setEdited(null)
    }
    for (const [at, row] of marks.entries()) {
      const result = await put(route(row.id, 'start-on-request'), {
        enabled: true,
      })
      if (result.ok) {
        answer(undefined, [row.id, true])
        continue
      }
      const { key } = result
      setAlert(
        alertOf(
          key === 'signed-out' || key === 'revoked'
            ? failureText(instanceName(self!), key)
            : t('on-request-turns-also-failed', names(marks.slice(at))),
          key,
        ),
      )
      await onReread()
      end()
      return
    }
    setStatus(
      ticked.length === 0
        ? t('on-request-turns-none')
        : marks.length > 0 && set.every((row) => row.startOnRequest !== null)
          ? t('on-request-turns-saved-marked', names(ticked))
          : t('on-request-turns-saved', names(ticked)),
    )
    await onReread()
    end()
  }

  const alertLines = (stored: Alert | null, controlId: string) =>
    stored === null || (stored.signIn && stored.at !== renewals) ? null : (
      <>
        <p role="alert" className="boot-alert">
          {stored.text}
        </p>
        {stored.signIn && (
          <div className="field-control">
            <button
              type="button"
              className="secondary"
              onClick={() => onSignIn(controlId)}
            >
              {t('session-sign-in')}
            </button>
          </div>
        )}
      </>
    )

  return (
    <section id="on-request">
      <h2>{t('on-request-title')}</h2>
      {self.startOnRequest === null ? (
        <p>{t('on-request-load-failed')}</p>
      ) : (
        <>
          <CheckboxField
            id={`${fieldId}-start`}
            label={t('on-request-start-label')}
            hint={t('on-request-start-hint')}
            toggle={t('on-request-start-toggle')}
            checked={asked ?? self.startOnRequest}
            inactive={busy}
            onChange={(enabled) => void changeStart(enabled)}
          >
            <p role="status" className="boot-status">
              {startStatus}
            </p>
            {alertLines(startAlert, `${fieldId}-start-control`)}
          </CheckboxField>
          <GroupField
            id={`${fieldId}-turns`}
            label={t('on-request-turns-label')}
            hint={t('on-request-turns-hint')}
          >
            {needStart && (
              <p id={needStartId} className="field-hint">
                {t('on-request-turns-need-start')}
              </p>
            )}
            {others.length === 0 ? (
              <p>{t('on-request-turns-alone')}</p>
            ) : (
              <ul role="list" className="check-list">
                {others.map((row) => {
                  const outside = alternatives(row).filter(
                    (one) => one.id !== id && !inSelfGroup(one),
                  )
                  const already = `on-request-already-${row.id}`
                  const describedBy = [
                    ...(outside.length > 0 ? [already] : []),
                    ...(locked(row) ? [needStartId] : []),
                  ].join(' ')
                  return (
                    <li key={row.id}>
                      <Check
                        id={`${fieldId}-box-${row.id}`}
                        text={instanceName(row)}
                        checked={tickedIds.includes(row.id)}
                        inactive={busy || locked(row)}
                        aria={
                          describedBy !== ''
                            ? { 'aria-describedby': describedBy }
                            : undefined
                        }
                        onChange={(on) => {
                          if (writing.current || locked(row)) return
                          setEdited(
                            on
                              ? [...tickedIds, row.id]
                              : tickedIds.filter((one) => one !== row.id),
                          )
                        }}
                      />
                      {outside.length > 0 && (
                        <p id={already} className="muted gpu-summary">
                          {t('on-request-turns-already', names(outside))}
                        </p>
                      )}
                    </li>
                  )
                })}
              </ul>
            )}
          </GroupField>
          <div className="field">
            <div className="field-label">
              <span id="on-request-effects-label">
                {t('on-request-effects-label')}
              </span>
            </div>
            <ul
              id="on-request-effects"
              role="list"
              aria-labelledby="on-request-effects-label"
            >
              {effects().map((item, at) => (
                <li key={at}>{item}</li>
              ))}
            </ul>
            {offerShown && (
              <ul className="check-list">
                <li>
                  <Check
                    id={`${fieldId}-offer`}
                    text={t('on-request-turns-also', names(unmarked))}
                    checked={offer}
                    inactive={busy}
                    onChange={(on) => {
                      if (!writing.current) setOffered(on)
                    }}
                  />
                </li>
              </ul>
            )}
            {others.length > 0 && (
              <>
                <div className="field-control">
                  <button
                    id={`${fieldId}-save`}
                    type="button"
                    className="secondary"
                    aria-disabled={busy || !dirty ? 'true' : undefined}
                    aria-describedby="on-request-effects"
                    onClick={() => void saveTurns()}
                  >
                    {t('on-request-turns-save')}
                  </button>
                </div>
                <p role="status" className="boot-status">
                  {status}
                </p>
                {alertLines(alert, `${fieldId}-save`)}
              </>
            )}
          </div>
        </>
      )}
    </section>
  )

  /** What requests do (GW10.10), from the ticks as they are, a ticked offer
   * counting as given. */
  function effects(): ReactNode[] {
    const marked = (row: Instance) =>
      row.startOnRequest === true || (offer && row.startOnRequest === false)
    const mine = marked(self!)
    const tm = ticked.filter(marked)
    const tu = ticked.filter(
      (row) => !marked(row) && row.startOnRequest === false,
    )
    const items: ReactNode[] = []
    if (!mine) {
      items.push(t('on-request-effect-never'))
      if (tm.length > 0) items.push(t('on-request-effect-blocks', names(tm)))
    } else if (tm.length > 0) {
      items.push(
        t('on-request-effect-stops-others', names(tm)),
        t('on-request-effect-stops-this', names(tm)),
      )
    } else if (ticked.every((row) => row.startOnRequest !== null)) {
      // With a mark that was not read, nothing is said of all of them.
      items.push(t('on-request-effect-starts'))
    }
    if (tu.length > 0) {
      const [before, after] = t('on-request-effect-unmarked', '{0}').split(
        '{0}',
      )
      items.push(
        <>
          {before}
          {tu.map((row, i) => (
            <Fragment key={row.id}>
              {i > 0 && ', '}
              <a href={instanceHref(row.id)}>{instanceName(row)}</a>
            </Fragment>
          ))}
          {after}
        </>,
      )
      if (mine) items.push(t('on-request-effect-blocked'))
    }
    if (mine && tm.length > 0) items.push(t('on-request-effect-wait'))
    if (ticked.length === 0 && saved.length >= 2)
      items.push(
        t(
          'on-request-effect-rest',
          names(others.filter((row) => saved.includes(row.id))),
        ),
      )
    for (const row of ticked) {
      const left = alternatives(row).filter(
        (one) =>
          one.id !== id && !tickedIds.includes(one.id) && !inSelfGroup(one),
      )
      if (left.length > 0)
        items.push(t('on-request-effect-moves', instanceName(row), names(left)))
    }
    return items
  }
}
