// The name of a profile or an instance, set in place (28 V2d, 17f2): the
// pencil after the h1 opens a form with the name's box, Save and Cancel, its
// status line and its alert place. The page hands the pencil to its title row
// (PageHeading's `actions`) and the form's block under it, so the two share one
// state here: the heading stays a plain heading, and typing in the form arms no
// unsaved-changes question of its own.
//
// The outcome of a write is committed to the form's status while the form is
// open, and the form closes one commit later, where the line right after the
// title row carries it: the page shows the outcome once, whether the form is
// open or closed (17f2.6).
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { FieldError, Hint } from './Field.tsx'
import { Icon } from './Icon.tsx'
import type { NameRefusal, Pool } from './names.ts'
import { t } from './strings.ts'

/** What a write answered: 'saved', the session's answers, a refusal with its
 *  key and args, or 'failed'. */
export type NameWrite =
  'saved' | 'signed-out' | 'revoked' | NameRefusal | string

/** What a refused write shows: `field` is the text under the box, with the box
 *  marked and the focus in it; `alert` is the line in the form, with the Sign in
 *  button when the session ended, and `again` says the page is read again
 *  because the outcome is not confirmed. */
export type NameFailure =
  | { at: 'field'; text: string }
  | { at: 'alert'; text: string; signIn: boolean; again: boolean }

/** The words of one pencil: its hidden name, the box's label, the buttons and
 *  the line while the write runs. The caller reads them with `t`. */
export type NameWords = {
  edit: string
  label: string
  hint: string
  save: string
  cancel: string
  saving: string
}

const TRIM = /^[ \t]+|[ \t]+$/g

/** The keys a rename writes into a file's values: the name is the rename's, so
 *  a revision compare leaves them out (28 V2d.6). */
const NAME_KEY = /^(display-name|name|serverprofile|instanceprofile)$/i

/** Whether two sets of a file's values say the same, the key order and the name
 *  keys aside (28 V2d.6): the values a read gives and the values a form keeps
 *  compare equal when they hold the same settings. */
export function sameFileValues(a: object, b: object): boolean {
  const pick = (v: object) =>
    Object.entries(v)
      .filter(([key]) => !NAME_KEY.test(key))
      .sort(([x], [y]) => (x < y ? -1 : x > y ? 1 : 0))
  return JSON.stringify(pick(a)) === JSON.stringify(pick(b))
}

/** The name's words at the pencil (28 V2d.2, 17f2): `current` is the name the
 *  box opens with, undefined while no pencil is shown (a name not read, a page
 *  not found, the page's first read still on its way). */
export function useNameEdit({
  fieldId,
  current,
  words,
  empty,
  warn,
  outcomeOf,
  write,
  failure,
  renewals,
  onSignIn,
  onSaved,
}: {
  fieldId: string
  /** The name the page shows; the box opens with it, and a save of the same
   *  name sends nothing. */
  current: string | undefined
  words: NameWords
  /** The text under the box for an empty name, which is then not sent. Undefined
   *  when an empty name is a valid one (the instance's clear, 17f2.6). */
  empty?: string
  /** A line under the box for what is typed (28 V2d.7), told by the box's
   *  description and not a live region. Undefined: no line. */
  warn?: (typed: string) => string | undefined
  /** The line a write leaves: `sent` is false for a save that sent nothing. */
  outcomeOf: (trimmed: string, sent: boolean) => string
  /** Sends the trimmed name. */
  write: (trimmed: string) => Promise<NameWrite>
  /** The refusal's place and words. */
  failure: (result: NameWrite) => NameFailure
  /** Raised by every sign-in that kept the page: a session alert goes. */
  renewals: number
  /** The Sign in of the 401 and the 403: the page opens its dialog. */
  onSignIn: () => void
  /** Raised when the name shown must follow the manager's: the page reads again.
   *  `sent` is the name an accepted write took (28 V2d N1); a retry after a
   *  timeout gives none. */
  onSaved: (sent?: string) => void
}): { pencil: ReactNode; block: ReactNode } {
  const [open, setOpen] = useState(false)
  const [text, setText] = useState('')
  const [saving, setSaving] = useState(false)
  // The outcome of the last write, in the form's status while it is open and in
  // the line after the title row once it is closed (17f2.6).
  const [outcome, setOutcome] = useState('')
  // The 422 and the 409, under the box (17f2.7); one keystroke clears it.
  const [error, setError] = useState<string | undefined>(undefined)
  const [stored, setAlert] = useState<{
    text: string
    signIn: boolean
    at: number
  } | null>(null)
  const alert = stored?.signIn && stored.at !== renewals ? null : stored
  // The write in flight, guarded by a ref: Enter in the box and the form's
  // submit are the same save, and a press while it runs sends nothing (17f2.6).
  const sent = useRef(false)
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

  /** Opens the form with the current name, its text selected and the focus in
   *  the box, so typing replaces it (17f2.3). */
  function openForm() {
    flushSync(() => {
      setOutcome('')
      setError(undefined)
      setAlert(null)
      setText(current ?? '')
      setOpen(true)
    })
    const box = document.getElementById(`${fieldId}-box`)
    if (box instanceof HTMLInputElement) {
      box.focus()
      box.setSelectionRange(0, box.value.length)
    }
  }

  /** Closes the form at once: the typing goes, and the outcome stays in the
   *  line after the title row (17f2.6). A write on its way is not cancelled:
   *  the three ways of closing are refused while it runs, so the answer lands
   *  in the form the reader is looking at, with the typing they made. */
  function closeForm() {
    if (saving || sent.current) return
    leaveForm()
  }

  /** The closing of every path, the write's own included: the form goes, the
   *  typing goes, and the pencil takes the focus so it never drops. */
  function leaveForm() {
    setOpen(false)
    setText('')
    setError(undefined)
    setAlert(null)
    setSaving(false)
    sent.current = false
    document.getElementById(fieldId)?.focus()
  }

  /** Leaves a write's outcome and closes the form. The open form's status is
   *  committed first (flushSync), so the line the reader hears is the outcome
   *  and not the text of the closing form; the line after the title row carries
   *  it from there (17f2.6). */
  function showOutcome(line: string) {
    flushSync(() => setOutcome(line))
    leaveForm()
  }

  /** Saves what is in the box: the text trimmed (spaces and tabs only, the
   *  manager's rule, `checks.rs`). A text that trims to the name the page shows
   *  sends nothing. */
  async function save() {
    if (saving || sent.current) return
    const trimmed = text.replace(TRIM, '')
    if (trimmed === '' && empty !== undefined) {
      setError(empty)
      document.getElementById(`${fieldId}-box`)?.focus()
      return
    }
    if (current !== undefined && trimmed === current.replace(TRIM, '')) {
      showOutcome(outcomeOf(trimmed, false))
      return
    }
    sent.current = true
    setSaving(true)
    setError(undefined)
    setAlert(null)
    setOutcome(words.saving)
    const result = await write(trimmed)
    if (!mounted.current) return
    setSaving(false)
    sent.current = false
    if (result === 'saved') {
      showOutcome(outcomeOf(trimmed, true))
      onSaved(trimmed)
      return
    }
    setOutcome('')
    const refused = failure(result)
    if (refused.at === 'field') {
      setError(refused.text)
      document.getElementById(`${fieldId}-box`)?.focus()
      return
    }
    setAlert({
      text: refused.text,
      signIn: refused.signIn,
      at: renewalsNow.current,
    })
    // A 504 is not confirmed: the name shown is the manager's, so the page is
    // read again (17f2.7, 17f.10).
    if (refused.again) onSaved()
  }

  // A name that is gone closes the form, so it does not reopen when the name
  // comes back (28 V2d P3). Set while rendering, no effect.
  const [named, setNamed] = useState(current !== undefined)
  if (named !== (current !== undefined)) {
    setNamed(current !== undefined)
    if (current === undefined) {
      setOpen(false)
      setText('')
      setError(undefined)
      setAlert(null)
    }
  }
  if (current === undefined) return { pencil: null, block: null }

  const warning = warn?.(text)
  const describedBy = [
    `${fieldId}-hint`,
    ...(warning === undefined ? [] : [`${fieldId}-warning`]),
    ...(error === undefined ? [] : [`${fieldId}-error`]),
  ].join(' ')

  return {
    pencil: (
      <button
        id={fieldId}
        type="button"
        className="ot-add instance-name-edit"
        aria-expanded={open}
        aria-controls={`${fieldId}-form`}
        onClick={() => (open ? closeForm() : openForm())}
      >
        <Icon name="pencil" />
        <span className="visually-hidden">{words.edit}</span>
      </button>
    ),
    block: (
      <>
        {/* The line the write leaves, kept once the form is closed (17f2.6). */}
        {!open && outcome !== '' && <p role="status">{outcome}</p>}
        {open && (
          <form
            id={`${fieldId}-form`}
            className="instance-name-form"
            aria-label={words.label}
            onSubmit={(e) => {
              e.preventDefault()
              void save()
            }}
          >
            <label htmlFor={`${fieldId}-box`}>{words.label}</label>
            <input
              id={`${fieldId}-box`}
              type="text"
              autoComplete="off"
              spellCheck={false}
              value={text}
              aria-describedby={describedBy}
              {...(error === undefined ? {} : { 'aria-invalid': true })}
              onChange={(e) => {
                setText(e.target.value)
                setError(undefined)
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  // The key is stopped (17f review D2): the save closes the form
                  // and focuses the pencil, and the same Enter would press it.
                  e.preventDefault()
                  void save()
                } else if (e.key === 'Escape') closeForm()
              }}
            />
            <Hint id={`${fieldId}-hint`} text={words.hint} open />
            {warning !== undefined && (
              <p id={`${fieldId}-warning`} className="field-hint">
                {warning}
              </p>
            )}
            {error !== undefined && (
              <FieldError id={`${fieldId}-error`} text={error} />
            )}
            <div>
              <button
                id={`${fieldId}-save`}
                type="button"
                className="primary"
                aria-disabled={saving || undefined}
                onClick={() => void save()}
              >
                {words.save}
              </button>
              <button
                id={`${fieldId}-cancel`}
                type="button"
                className="secondary"
                aria-disabled={saving || undefined}
                onClick={closeForm}
              >
                {words.cancel}
              </button>
            </div>
            <p role="status">{outcome}</p>
          </form>
        )}
        {alert !== null && <p role="alert">{alert.text}</p>}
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
      </>
    ),
  }
}

/** The failure of a profile's rename (28 V2d.5): the field's keys mark the box,
 *  a 404 says the profile is gone (the page reads again and shows it), a 503 and
 *  the 504 go to the alert, and the session's answers ask for a sign-in. */
export function profileNameFailure(pool: Pool, result: NameWrite): NameFailure {
  if (typeof result !== 'object') {
    if (result === 'signed-out')
      return {
        at: 'alert',
        text: t('session-ended-retry'),
        signIn: true,
        again: false,
      }
    if (result === 'revoked')
      return {
        at: 'alert',
        text: t('session-revoked'),
        signIn: false,
        again: false,
      }
    return {
      at: 'alert',
      text: t('request-failed'),
      signIn: false,
      again: false,
    }
  }
  const { key, args, status } = result
  const alert = (text: string, again = false): NameFailure => ({
    at: 'alert',
    text,
    signIn: false,
    again,
  })
  switch (key) {
    case 'profile-bad-name':
      return { at: 'field', text: t('api-profile-bad-name') }
    case 'comment-markers':
      return { at: 'field', text: t('api-comment-markers', ...args) }
    case 'profile-name-taken':
      return { at: 'field', text: t('api-profile-name-taken', ...args) }
    case 'invalid-model-profile-id':
      return { at: 'field', text: t('api-invalid-model-profile-id', ...args) }
    case 'model-profile-name-taken':
      return { at: 'field', text: t('api-model-profile-name-taken', ...args) }
    case 'client-unavailable':
      return alert(t('api-client-unavailable'))
    case 'client-timeout':
      return alert(t('write-timeout'), true)
    case 'client-not-authorized':
      return alert(t('api-client-not-authorized'))
    case 'no-server-profile-named':
    case 'no-instance-profile-named':
    case 'no-model-profile-named':
      return alert(goneText(pool), true)
    default:
      return alert(status === 422 ? t('api-other', key) : t('request-failed'))
  }
}

/** The page's gone text of a pool (28 V2b.2). */
function goneText(pool: Pool): string {
  switch (pool) {
    case 'server':
      return t('server-profile-gone')
    case 'instance':
      return t('instance-profile-gone')
    case 'model':
      return t('model-profile-gone')
  }
}
