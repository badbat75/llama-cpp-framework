// An editable tag field of a page (fe/briefs/15-tag-chips.md, slice C1, as its
// section 10 rules; fe/briefs/31-model-tags.md, slice A): the chips of a list,
// a box that adds one, and a write of the whole list at once. The instance page
// (its own tags, PUT /api/instances/<id>/tags) and the model profile page (its
// tags, PUT /api/profiles/model/<id>/tags) mount it with their own words, their
// write and their refusals.
import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { flushSync } from 'react-dom'
import { Chip, ChipList } from './Chip.tsx'
import { FieldError, Hint, HintToggle } from './Field.tsx'
import { Icon } from './Icon.tsx'
import {
  readInstanceTagSuggestions,
  readModelProfilesQuietly,
  readServerProfiles,
  type Answer,
  type TagsRefusal,
} from './Instances.tsx'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { t } from './strings.ts'

/** What a tags write answered: 'saved' on 2xx, 'signed-out' on 401, 'revoked'
 * on a 403 `session-not-administrator`, a refusal as its key and args, else
 * the answer's key or 'failed'. */
export type TagsWrite =
  'saved' | 'signed-out' | 'revoked' | TagsRefusal | string

/** The most labels the new-tag pill's list shows at once (15 decision 10). */
const MAX_SUGGESTIONS = 8

/** The suggestions' order: by label, by code point (15 decision 10). */
const compareSuggestions = (a: string, b: string) =>
  a < b ? -1 : a > b ? 1 : 0

/** The text of the tags field's alert when the answer is not a refusal body:
 * an ended session asks for a sign-in (12 T1.10, T1.11). */
export function alertText(key: string): string {
  switch (key) {
    case 'signed-out':
      return t('session-ended-retry')
    case 'revoked':
      return t('session-revoked')
    default:
      return t('request-failed')
  }
}

/**
 * A page's tags as chips (fe/briefs/15-tag-chips.md, slice C1, as its
 * section 10 rules): each chip's `x` and each label the pill adds write the
 * whole list at once with `PUT /api/instances/<id>/tags`, beside the fixed
 * chips of the tags its server profile brings. The chips are React's optimistic
 * list (R6): a write takes them at once, and the list it sends is latched with
 * it, so a poll that lands on the way changes nothing and a refusal puts the
 * chips back (15 C1.11). The page keys the field by its sign-ins, so a sign-in
 * as another account starts it from the read (12 T1.11). Its controls are
 * `<fieldId>-add`, `<fieldId>-box`, `<fieldId>-remove-<tag>` and
 * `<fieldId>-sign-in`.
 */
export function TagsField({
  fieldId,
  label,
  hint,
  own,
  brought,
  suggest,
  write,
  shownText,
  refusalText,
  renewals,
  onSignIn,
  onSaved,
  onTimeout,
  onDirty,
}: {
  fieldId: string
  /** The field's name, shown by its label and named by its group. */
  label: string
  /** The field's About text. */
  hint: string
  /** The list the page read: the chips the field starts with. */
  own: string[]
  /** The tags the server profile brings (the instance page): a row of their
   * own, and a tag the field may not add twice. Absent: no such row. */
  brought?: string[]
  /** The suggestions' source: the instance list, read on each opening of the
   * pill, with the server and model profiles. Absent: the pill offers no
   * suggestions. */
  suggest?: { read: () => Promise<Answer> }
  /** Writes the whole list: 'saved', a refusal as its key and args, else a
   * string key. */
  write: (tags: string[]) => Promise<TagsWrite>
  /** The box's error for a tag the field already shows. */
  shownText: (tag: string) => string
  /** The text of a refusal the write answered, per page. */
  refusalText: (refusal: TagsRefusal) => string
  /** Raised by every sign-in that kept the page: a session alert goes. */
  renewals: number
  onSignIn: () => void
  /** Raised after a 204 only: the page's own reads, if it has any. */
  onSaved?: () => void
  /** Raised after a 504: the list the page reads again, undefined when that
   * read failed. The chips show what it answers (31 A.8). */
  onTimeout: () => Promise<string[] | undefined>
  /** Whether the box holds a list other than the one read or last saved. */
  onDirty: (dirty: boolean) => void
}) {
  // The chips (15 section 10 R6): the field's own list, latched at the read
  // that opened the page and moved only by a write. The page reads the list
  // again after every 204 and on its own poll, and no read touches this, so no
  // poll moves a chip (15 C1.11). A write puts the list it sends over the chips
  // at once, and the answer keeps it (a 204, no visible step) or puts back the
  // list before the write (a refusal, 15 C1.9). Both moves are flushed: C1.8
  // and C1.9 ask for the chip and the focus to move in the same flush as the
  // click, and as the answer, and React's `useOptimistic` list is given up a
  // task after the answer, at the transition's end, so the chips are this
  // state and nothing more.
  const [latched, setLatched] = useState<string[]>(own)
  // Counts the writes started: a read that began before the last one is stale.
  const lastWrite = useRef(0)
  // The pill: open, and what is typed in it. A label is trimmed only when it
  // is sent, so what the user typed stays in the box (15 C1.4).
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState('')
  // One write at a time, drawn as busy (15 C1.5): the flag is the field's, set
  // and cleared in the same flush as the chips and the line that go with it, so
  // the chips read busy exactly while the write is on its way.
  const [saving, setSaving] = useState(false)
  const [status, setStatus] = useState('')
  // The hint of the field, shown by its About toggle.
  const [about, setAbout] = useState(false)
  // The 422 of the rule and the duplicate check, under the box; one keystroke
  // clears them.
  const [error, setError] = useState<string | undefined>(undefined)
  const [stored, setAlert] = useState<{
    text: string
    signIn: boolean
    at: number
  } | null>(null)
  const alert = stored?.signIn && stored.at !== renewals ? null : stored
  // The tags the profile brings: the ones this read carries that the field
  // does not show as chips (12 T1.5).
  const profile = (brought ?? []).filter((tag) => !latched.includes(tag))
  // The suggestions (15 C2, decision 10): the tags the node's server profiles
  // carry, read once at each opening of the pill, added to what the page's
  // latest list read carries. A list that failed or has not answered brings
  // nothing, and says nothing: the suggestion is a help, never an error.
  const [profiles, setProfiles] = useState<{
    server: unknown
    model: unknown
    instances: Answer
  }>({ server: null, model: null, instances: [] })
  // The list, and the option the arrows are on: `open` is the pill's, so this
  // says whether the list shows. `active` is the index in `options` (`null`:
  // on none, as after typing) kept with the list it was walked onto, so a list
  // that moved (a poll took a label out) leaves no option active: the index
  // would name a label nobody walked onto (15 C2.3 review).
  const [listOpen, setListOpen] = useState(false)
  const [active, setActive] = useState<{ at: number; of: string } | null>(null)

  // The tags the page shows, as chips of its own or as the profile's:
  // the suggestions leave them out (decision 10).
  const shown = [...new Set([...(brought ?? []), ...latched])]
  // Every label to offer, sorted by code point (decision 10).
  const pool = [profiles.server, profiles.model].flatMap((list) =>
    Array.isArray(list) ? list : [],
  )
  const options = (
    suggest === undefined
      ? []
      : readInstanceTagSuggestions(profiles.instances, pool, shown)
  ).sort(compareSuggestions)
  // The list as one string: the fact an option was walked onto THIS list.
  const optionsOf = options.join('\n')
  // The index of the active option, `null` when none is, and when the list
  // moved under it (15 C2.3 review: the option the arrows are on belongs to the
  // list that shows it, so a poll that changed the labels ends it).
  const activeAt = active === null || active.of !== optionsOf ? null : active.at
  const typed = draft.trim().toLowerCase()
  // The options that show, as indices in `options` (15 C2.2): the labels
  // containing the text, compared lower-cased, so an empty box takes every
  // one, and at most `MAX_SUGGESTIONS` of them (decision 10: the cap is of the
  // labels the text takes, so a label the visitor's text matches never hides
  // behind a label the text threw away). These are the only ones the arrows
  // walk, so a key never lands on a label the text hides (15 C2.3).
  const shownAt = options
    .map((tag, at) => ({ tag, at }))
    .filter(({ tag }) => tag.toLowerCase().includes(typed))
    .slice(0, MAX_SUGGESTIONS)
    .map(({ at }) => at)
  // The combobox is expanded when its listbox shows, which needs a label to
  // show (15 C2.2).
  const expanded = listOpen && shownAt.length > 0

  // A label typed in the box is the only thing leaving would lose (15 C1.12):
  // it is the field's unsaved change, said at once to the browser and to the
  // page, as the Server form says its own. A write answers at once, so it is
  // never a change waiting to be saved.
  const dirty = draft.trim() !== ''
  useWarnOnLeave(dirty)
  useDirtyReport(dirty, onDirty)

  // Read by a send's answer: the sign-in count when the answer arrives (43b).
  const renewalsNow = useRef(renewals)
  useEffect(() => {
    renewalsNow.current = renewals
  }, [renewals])

  /** Puts the focus on the field's control `suffix` names (`-add`, `-box`,
   * `-remove-<tag>`): the caller has flushed the state that puts it there. */
  function focusControl(suffix: string) {
    document.getElementById(`${fieldId}${suffix}`)?.focus()
  }

  /** Opens the pill with an empty box, and the focus in it (15 C1.3), the
   *  suggestions read for this opening (15 C2.1: once per opening, nothing
   *  else reads them) and its list collapsed. */
  function openPill() {
    if (saving) return
    // The lists are read at once and do not wait for each other (31 B.5).
    if (suggest !== undefined) {
      void readServerProfiles().then((server) =>
        setProfiles((was) => ({ ...was, server })),
      )
      void readModelProfilesQuietly().then((model) =>
        setProfiles((was) => ({ ...was, model })),
      )
      void suggest
        .read()
        .then((instances) => setProfiles((was) => ({ ...was, instances })))
    }
    flushSync(() => {
      setError(undefined)
      setDraft('')
      setOpen(true)
      setListOpen(false)
      setActive(null)
    })
    focusControl('-box')
  }

  /** Closes it: the box is empty, the `+` is back, and has the focus (15
   *  C1.3), so nothing is left that leaving would lose (15 C1.12). */
  function closePill() {
    flushSync(() => {
      setOpen(false)
      setDraft('')
      setError(undefined)
      setListOpen(false)
      setActive(null)
    })
    focusControl('-add')
  }

  /** Moves the active option with ArrowDown (`down`) or ArrowUp, from the last
   *  back to the first and from the first to the last, the list opening when it
   *  is closed (15 C2.3). Focus stays in the box: it names the active option. */
  function walkOptions(down: boolean) {
    const n = shownAt.length
    if (n === 0) return
    // Where the active option sits in the shown ones, -1 when on none: the
    // first with ArrowDown and the last with ArrowUp, the next with the key
    // again, wrapping at the ends (15 C2.3).
    const at = activeAt === null ? -1 : shownAt.indexOf(activeAt)
    setActive({
      at:
        at === -1
          ? shownAt[down ? 0 : n - 1]!
          : shownAt[(at + (down ? 1 : n - 1)) % n]!,
      of: optionsOf,
    })
    setListOpen(true)
  }

  /** The box's keys, as the APG combobox with a list popup gives them
   *  (15 decision 10): the arrows walk the list, Enter adds the active
   *  suggestion or the text, Escape closes the list and then the pill, Tab
   *  leaves with the text and adds nothing. */
  function onOptionKey(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      // The key moves the active option, and with it the page's caret: kept.
      e.preventDefault()
      walkOptions(e.key === 'ArrowDown')
    } else if (e.key === 'Enter') {
      void addTag(false)
    } else if (e.key === 'Escape') {
      // A list that shows goes first, the box and its text kept (15 C2.5), and
      // the active option goes with the list it was on: the box naming an
      // option inside a hidden list is a lie to a screen reader, and the next
      // Enter would add the label behind that id (15 C2.5 review). A box whose
      // text matches no label has no list to hide, so Escape ends the pill as
      // it always did (15 C1.3).
      if (expanded) {
        setListOpen(false)
        setActive(null)
      } else {
        closePill()
      }
    } else if (e.key === 'Tab') {
      // Leaving the box: the list goes, nothing is added, and an empty box
      // closes as its own blur does (15 C1.3, C2.5).
      flushSync(() => {
        setListOpen(false)
        setActive(null)
      })
      if (e.currentTarget.value.trim() === '') closePill()
    }
  }

  /** Puts `tags` over the chips at once and sends `write` with it (15 section
   *  10 R6): the chip moves, the box and the `+` and `x` read busy, before the
   *  handler returns. When the write answers, `settled` says what the field is
   *  left with, in one flush: `keep` is the list the chips stay on, the tags
   *  sent for a 204 (the chips do not move again), the list from before the
   *  write for a refusal (the chip that left comes back, the one that was
   *  added goes), and `then` is the line or the alert that goes with it. The
   *  answer reaches the caller once that has landed, so it can put the focus
   *  where the answer asks. */
  function send<T>(
    tags: string[],
    request: () => Promise<T>,
    settled: (result: T) => { keep: string[]; then: () => void },
  ): Promise<T> {
    lastWrite.current += 1
    flushSync(() => {
      setSaving(true)
      setLatched(tags)
    })
    return request().then((result) => {
      const { keep, then } = settled(result)
      flushSync(() => {
        setSaving(false)
        setLatched(keep)
        then()
      })
      return result
    })
  }

  /** A 504: the manager got the write and did not answer in time, so the chips
   *  shown are not the manager's and the list is read again (16 17f.10). */
  const notConfirmed = (result: TagsRefusal | string) =>
    typeof result === 'object' && result.key === 'client-timeout'

  /** After a 504 the page reads the list again, and the chips show what it
   * answers; a read that fails leaves them as they were (31 A.8). */
  async function readBack(): Promise<string[] | undefined> {
    const started = lastWrite.current
    const read = await onTimeout()
    // A read older than the last write says what the manager held before it,
    // so it never takes the chips back (31 A.8).
    if (read !== undefined && started === lastWrite.current)
      flushSync(() => setLatched(read))
    return read
  }

  /** The alert a refused write is: the text of its key, and the Sign in
   *  button when the session ended (15 C1.9, C1.10). */
  function refusalAlert(result: TagsRefusal | string) {
    return {
      text:
        typeof result === 'object' ? refusalText(result) : alertText(result),
      signIn: result === 'signed-out' || result === 'revoked',
      at: renewalsNow.current,
    }
  }

  /** Adds a tag: the active suggestion when the arrows are on one, else the
   *  text in the box, one write at once (15 C1.4, C2.4, decision 10). A box
   *  with nothing to add sends nothing: the pill is over when the click on Add
   *  ends it, and stays when the key only submits the box. */
  async function addTag(byButton: boolean) {
    if (saving) return
    const chosen = activeAt === null ? undefined : options[activeAt]
    if (chosen !== undefined) {
      // The active suggestion, whatever the box holds, added exactly as typing
      // it and pressing Enter: the box shows what goes in, the list is done.
      setActive(null)
      setListOpen(false)
      setDraft(chosen)
      void sendTag(chosen)
      return
    }
    const tag = draft.trim()
    if (tag === '') {
      if (byButton) closePill()
      return
    }
    await sendTag(tag)
  }

  /** Appends `tag` to the chips and sends the list (15 C1.4). */
  async function sendTag(tag: string) {
    const key = tag.toLowerCase()
    // With no tags of the profile's (the model page), the duplicate check is of
    // the chips the field shows, so a tag added since the read is refused and
    // one removed since the read can be added again (31 A.6).
    const known = brought ?? latched
    if (known.some((kept) => kept.toLowerCase() === key)) {
      // The only check the field makes (decision 7, 15 C1.4): the tag is one
      // the read shows, as a chip of its own or as the profile's, in any
      // spelling. The limits of a tag stay the manager's: a label this field
      // added in a write is not a reason to refuse, and a label whose letters
      // the manager will not take (an upper-case one) goes to it as it is
      // typed, where its rule answers in the box.
      setError(
        shownText(known.find((kept) => kept.toLowerCase() === key) ?? tag),
      )
      focusControl('-box')
      return
    }
    // A label is one tag whatever its spelling, so the one typed takes the
    // place of the chip that carries it in another spelling.
    const next = [...latched.filter((kept) => kept.toLowerCase() !== key), tag]
    setError(undefined)
    setAlert(null)
    setStatus(t('instance-tags-saving'))
    const result = await send(
      next,
      () => write(next),
      (answer) =>
        answer === 'saved'
          ? {
              // The chip is there before the page reads the list again (15
              // C1.6): the write put it there, the pill is over, and the `+`
              // takes the focus.
              keep: next,
              then: () => {
                setOpen(false)
                setDraft('')
                setListOpen(false)
                setActive(null)
                setStatus(t('instance-tag-added', tag))
              },
            }
          : typeof answer === 'object' && answer.key === 'server-bad-tags'
            ? {
                // The rule's refusal is the box's error, and the focus goes to
                // the box it describes, which keeps what was typed (15 C1.7).
                keep: latched,
                then: () => {
                  setStatus('')
                  setError(refusalText(answer))
                },
              }
            : {
                // The chip goes back, the pill stays open with its text: the
                // field keeps what the user had (15 C1.9).
                keep: latched,
                then: () => {
                  setStatus('')
                  setAlert(refusalAlert(answer))
                },
              },
    )
    if (result === 'saved') {
      focusControl('-add')
      onSaved?.()
      return
    }
    if (typeof result === 'object' && result.key === 'server-bad-tags') {
      focusControl('-box')
    }
    if (notConfirmed(result)) await readBack()
  }

  /** Sends the list without `tag` (15 C1.8). */
  async function removeTag(tag: string) {
    if (saving) return
    // The focus moves the moment the chip leaves, not when the write answers
    // (R6, decision 5): to the chip that takes its place, to the one before it
    // at the end of the row, and to the `+` when the row is empty (15 C1.8).
    const rest = latched.filter((kept) => kept !== tag)
    const next = rest[Math.min(latched.indexOf(tag), rest.length - 1)]
    focusControl(next === undefined ? '-add' : `-remove-${next}`)
    setError(undefined)
    setAlert(null)
    setStatus(t('instance-tags-saving'))
    const result = await send(
      rest,
      () => write(rest),
      (answer) =>
        answer === 'saved'
          ? {
              keep: rest,
              then: () => {
                setStatus(t('instance-tag-removed', tag))
              },
            }
          : {
              // The chip is back in its place (R6, 15 C1.9): the latched list
              // never left, and the alert says why.
              keep: latched,
              then: () => {
                setStatus('')
                setAlert(refusalAlert(answer))
              },
            },
    )
    if (result === 'saved') {
      onSaved?.()
      return
    }
    if (notConfirmed(result)) {
      // The focus goes to the chip's x when the read still shows the tag, else
      // to the + (31 A.8); a failed read leaves the chips as they were.
      const left = (await readBack()) ?? latched
      focusControl(left.includes(tag) ? `-remove-${tag}` : '-add')
      return
    }
    // The restored chip's `x` takes the focus back (15 C1.9).
    focusControl(`-remove-${tag}`)
  }

  return (
    <div className="field">
      {/* The label row is outside the group (brief 15 section 3): the group
          holds the chips and the pill only, so the About toggle comes before
          it and the group's tab stops are the chips' x and the +. */}
      <div className="field-label">
        <span id={`${fieldId}-label`}>{label}</span>
        <HintToggle
          label={label}
          open={about}
          hintId={`${fieldId}-hint`}
          onToggle={() => setAbout((o) => !o)}
        />
      </div>
      <fieldset className="field-control" aria-labelledby={`${fieldId}-label`}>
        <div className="chips-row">
          {latched.length > 0 && (
            <ChipList>
              {latched.map((tag) => (
                <Chip key={tag} tag={tag}>
                  <button
                    type="button"
                    id={`${fieldId}-remove-${tag}`}
                    aria-disabled={saving || undefined}
                    onClick={() => void removeTag(tag)}
                  >
                    <Icon name="x" />
                    <span className="visually-hidden">
                      {t('instance-tag-remove', tag)}
                    </span>
                  </button>
                </Chip>
              ))}
            </ChipList>
          )}
          {open && (
            <div className="tag-new">
              <label className="visually-hidden" htmlFor={`${fieldId}-box`}>
                {t('instance-tag-new')}
              </label>
              <input
                id={`${fieldId}-box`}
                type="text"
                role="combobox"
                aria-autocomplete="list"
                aria-controls={`${fieldId}-options`}
                aria-expanded={expanded}
                {...(activeAt === null
                  ? {}
                  : {
                      'aria-activedescendant': `${fieldId}-option-${activeAt}`,
                    })}
                spellCheck={false}
                autoCapitalize="off"
                autoCorrect="off"
                autoComplete="off"
                readOnly={saving}
                value={draft}
                {...(error === undefined
                  ? {}
                  : {
                      'aria-invalid': true,
                      'aria-describedby': `${fieldId}-error`,
                    })}
                onChange={(e) => {
                  setDraft(e.target.value)
                  setError(undefined)
                  // Typing filters the list and leaves no option active, the
                  // APG way (15 C2.2, C2.3).
                  setListOpen(true)
                  setActive(null)
                }}
                onBlur={(e) => {
                  // A box holding a label stays (15 C1.3, decision 6).
                  if (e.target.value.trim() === '') closePill()
                }}
                onKeyDown={onOptionKey}
              />
              <button
                type="button"
                aria-disabled={saving || draft.trim() === '' || undefined}
                onClick={() => void addTag(true)}
              >
                <Icon name="check" />
                <span className="visually-hidden">
                  {t('instance-tag-confirm')}
                </span>
              </button>
              <button type="button" onClick={closePill}>
                <Icon name="x" />
                <span className="visually-hidden">
                  {t('instance-tag-cancel')}
                </span>
              </button>
            </div>
          )}
          {!open && (
            <button
              type="button"
              id={`${fieldId}-add`}
              className="tag-add"
              aria-disabled={saving || undefined}
              onClick={openPill}
            >
              <Icon name="plus" />
              <span className="visually-hidden">{t('instance-tag-add')}</span>
            </button>
          )}
        </div>
        {/* The used tags the box points at (15 C2, decision 10, section 3): a
            listbox in the page's flow, under the chip row, named by its own
            label, `hidden` while the box is collapsed. Of its options the box's
            text takes the ones containing it, and the one the arrows are on
            always shows: a key that moves it lands where the visitor sees it. */}
        <ul
          className="tag-options"
          id={`${fieldId}-options`}
          role="listbox"
          aria-label={t('instance-tag-suggestions')}
          hidden={!expanded}
        >
          {options.map((tag, at) => (
            <li
              key={tag}
              id={`${fieldId}-option-${at}`}
              role="option"
              aria-selected={at === activeAt}
              hidden={!shownAt.includes(at)}
              aria-disabled={saving || undefined}
              onMouseDown={(e) => {
                // Chosen as the click ends, so the box's blur does not close
                // the pill first (15 C2.4).
                e.preventDefault()
              }}
              onClick={() => {
                if (saving) return
                setDraft(tag)
                setActive(null)
                setListOpen(false)
                void sendTag(tag)
              }}
            >
              {tag}
            </li>
          ))}
        </ul>
        {profile.length > 0 && (
          <>
            <p className="tags-profile" id={`${fieldId}-profile`}>
              {t('instance-tags-from-profile')}
            </p>
            <ChipList
              className="chips-profile"
              labelledBy={`${fieldId}-profile`}
            >
              {profile.map((tag) => (
                <Chip key={tag} tag={tag} focusable />
              ))}
            </ChipList>
          </>
        )}
        {error !== undefined && (
          <FieldError id={`${fieldId}-error`} text={error} />
        )}
      </fieldset>
      <Hint id={`${fieldId}-hint`} text={hint} open={about} />
      <p role="status" className="tags-status">
        {status}
      </p>
      {alert !== null && (
        <p role="alert" className="tags-alert">
          {alert.text}
        </p>
      )}
      {alert?.signIn && (
        <button
          id={`${fieldId}-sign-in`}
          type="button"
          className="secondary tags-sign-in"
          onClick={onSignIn}
        >
          {t('session-sign-in')}
        </button>
      )}
    </div>
  )
}
