// The bottom save bar of a form page: the status line, the alert and its
// answer button, Discard and Save, and the scroll padding that follows the
// bar's rendered height. ServerForm (the Server page) and the model profile
// page share it, so a save answers the same way on both.
// The text is in en_US.json.
import {
  useEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from 'react'
import { flushSync } from 'react-dom'
import { HintBox, HintTip, useHint } from './Hint.tsx'
import { t } from './strings.ts'

/** What the status line says. `saving` while a save runs; `unsaved` while
 * there is something to save; `saved`, `saved-restart`, `saved-restart-ids` and
 * `saved-unfit` (a save left rows that did not apply, 30 N2.2) are what a save
 * left behind, kept until the next save; `idle` shows nothing.
 * `saved-restart-ids` names the instances a restart is needed for, in
 * `restartNames`. */
export type SaveStatus =
  | 'idle'
  | 'saving'
  | 'saved'
  | 'saved-restart'
  | 'saved-restart-ids'
  | 'saved-unfit'
  | 'unsaved'
  /** A save met a change elsewhere and the page reads it again (brief 41). */
  | 'rebasing'
  /** The read again left nothing to save (brief 41, F1.9). */
  | 'rebased-clean'

/** The bar's alert, with the button that answers it when there is one. */
export type SaveAlert = {
  text: string
  /** `note`: the alert that says what a rebase did, in the normal text colour
   * with no class (brief 41, DESIGN.md 5.2), not the danger style of a refusal. */
  tone?: 'note'
  action?: 'reload' | 'sign-in'
  /** A `sign-in` alert: the page's sign-ins kept when it was set. */
  at?: number
}

/** The status line's text: empty for `idle`. `restartNames` are the instances
 * `saved-restart-ids` names, joined for the text. */
function statusLine(status: SaveStatus, restartNames: string): string {
  return {
    idle: '',
    saving: t('save-saving'),
    unsaved: t('save-unsaved'),
    saved: t('save-saved'),
    'saved-restart': t('save-saved-restart'),
    'saved-restart-ids': t('save-saved-restart-ids', restartNames),
    'saved-unfit': t('save-saved'),
    rebasing: t('save-rebasing'),
    'rebased-clean': t('save-rebased-clean'),
  }[status]
}

/** Announces unsaved edits in the Overview's banner (it is the one that
 * leaves). It says it on the way out too, so the banner of a page that is
 * gone is never left claiming edits. */
export function useDirtyReport(
  dirty: boolean,
  onDirty: (dirty: boolean) => void,
) {
  useEffect(() => {
    onDirty(dirty)
    return () => onDirty(false)
  }, [dirty, onDirty])
}

/** Closing or reloading the tab asks only while there is something to lose. */
export function useWarnOnLeave(dirty: boolean) {
  useEffect(() => {
    if (!dirty) return
    const ask = (e: BeforeUnloadEvent) => {
      e.preventDefault()
      // For browsers that predate preventDefault() here (brief, 38).
      e.returnValue = true
    }
    window.addEventListener('beforeunload', ask)
    return () => window.removeEventListener('beforeunload', ask)
  }, [dirty])
}

/** The ask a bar's answer button makes before it acts (01's 38, 2h's 145):
 * with something to lose (`ask`), pressing it opens the discard dialog,
 * keeping the answer closes it and puts the focus back on the button,
 * discarding runs the action; with nothing to lose the action runs at once. */
export function useAsk(
  ask: boolean,
  onGo: () => void,
  onFocusBack: () => void,
): {
  asking: boolean
  press: () => void
  keep: () => void
  confirm: () => void
} {
  const [asking, setAsking] = useState(false)
  return {
    asking,
    press: () => {
      if (ask) setAsking(true)
      else onGo()
    },
    keep: () => {
      flushSync(() => setAsking(false))
      onFocusBack()
    },
    confirm: () => {
      setAsking(false)
      onGo()
    },
  }
}

/** The bar's alert of a save, read the same way by the Server page's form and
 * the model profile page (01's 36, 2h's 151 to 153): a `sign-in` alert set when the
 * page's sign-ins were at `at` goes when a later sign-in kept the page, which
 * is what raises `renewals`.
 *
 * The one rule of both pages (2h.4b's 198b, 198c, 198g, 198d): an alert with no
 * answer button speaks of the edits a save did not keep, so a form with no
 * edits left (`dirty` false) has nothing for it to say. Every route to a clean
 * form counts, the edit typed back and Discard alike, so a page's Discard
 * clears only the field marks and leaves the bar's alert to this rule. The
 * answer of a save in flight (`saving`) that lands on a clean form sets none,
 * and the alert does not come back when the form turns dirty again: the next
 * Save shows its own (01's 30a). The alerts with a button stay, a clean form
 * still holds the stale revision the 409 names, and Sign in is still the way
 * back to a session. A Save click the client checks refuse is not the answer
 * of a save, so it shows its own alert even on a form with nothing to save
 * (2h's 157, 166: a loaded value).
 *
 * The marked-fields rule of 80.3: the `save-invalid` line speaks of the marks a
 * refusal left, so it shows only while a field carries one (`marked`), and the
 * last mark's clearing, by an edit, by Discard or by a save that goes through,
 * takes the line with it. The alerts with an answer button stay; the 198b rule
 * above is about the edits, this one about the marks. */
export function useSaveAlert(
  renewals: number,
  dirty: boolean,
  saving: boolean,
  /** Whether a field carries a mark: the `save-invalid` line's condition. */
  marked: boolean,
): {
  alert: SaveAlert | null
  setAlert: (alert: SaveAlert | null) => void
  /** A save the session ended: 401 (151), or 403 session-not-administrator (153). */
  sessionEnded: (revoked: boolean) => void
} {
  const [stored, setStored] = useState<SaveAlert | null>(null)
  const alert =
    stored?.action === 'sign-in' && stored.at !== renewals ? null : stored
  // The sign-in count the answer of a save arrives at (01's 43b).
  const at = useRef(renewals)
  useEffect(() => {
    at.current = renewals
  }, [renewals])
  // The dirtiness and the running save as the page last rendered them: the
  // answer of a save reads them after an edit made while it ran (01's 33b).
  const form = useRef({ dirty, saving })
  useEffect(() => {
    form.current = { dirty, saving }
  }, [dirty, saving])
  const [wasDirty, setWasDirty] = useState(dirty)
  if (wasDirty !== dirty) {
    // An edit is the answer to an alert that speaks of the edits a save did not
    // keep, so the form with no edits left has nothing for it to say: the alert
    // goes in the same pass the form turns clean, and stays gone when it turns
    // dirty again. React re-renders before the screen is written.
    setWasDirty(dirty)
    if (!dirty)
      setStored((a) => (a === null || a.action !== undefined ? a : null))
  }
  const [wasMarked, setWasMarked] = useState(marked)
  if (wasMarked !== marked) {
    // 80.3: the last mark's clearing takes the save-invalid line with it, in
    // the same pass; a refusal's own marks arrive with its alert in one pass,
    // so the line is never taken from a refusal that just set it. React
    // re-renders before the screen is written.
    setWasMarked(marked)
    if (!marked)
      setStored((a) =>
        a !== null && a.action === undefined && a.text === t('save-invalid')
          ? null
          : a,
      )
  }
  const setAlert = (a: SaveAlert | null) =>
    setStored(
      a?.action === undefined && form.current.saving && !form.current.dirty
        ? null
        : a,
    )
  return {
    alert,
    setAlert,
    sessionEnded: (revoked: boolean) =>
      setAlert({
        text: revoked ? t('session-revoked') : t('session-ended'),
        action: 'sign-in',
        at: at.current,
      }),
  }
}

/** The bar's element: the scroll padding follows the height the bar renders
 * at (DESIGN.md 4). The ref stays unused on a page with no bar; whether the
 * bar renders is the page's choice, not the bar's. */
export function useSaveBarPadding(): RefObject<HTMLDivElement | null> {
  const bar = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const el = bar.current
    if (el === null || typeof ResizeObserver === 'undefined') return
    const root = document.documentElement.style
    const observer = new ResizeObserver(() =>
      root.setProperty('--save-bar-height', `${el.offsetHeight}px`),
    )
    observer.observe(el)
    return () => {
      observer.disconnect()
      root.removeProperty('--save-bar-height')
    }
  }, [])
  return bar
}

/** The bar, in the bottom strip of the form. `reloadId`, `signInId`,
 * `onReload` and `onSignIn` are the page's own answer to a `reload` or
 * `sign-in` alert, by id so the banner of the page behind never answers
 * first; `saveId` names the Save button. Discard and Save are never
 * `disabled` while on screen, so focus never drops out from under the
 * keyboard: a press with nothing to do does nothing (the caller guards it).
 * `saveDisabled` is a write of the page's own that a save has to wait for: it
 * holds Save switched off beside the bar's own rules, and the caller's save
 * refuses too.
 *
 * A profile page adds its Delete (22 D4.10, ordered by 22 D4.30 with the user's
 * L2.A2 of 2026-11-26): `deleteId`, `deleteLabel` and `onDelete` put the verb
 * last in the bar's group, after Discard and Save, the sheet pushing it to the
 * bar's end in `--danger`. `deleteDisabled` keeps it there switched off, and
 * `deleteHint` is the reason it cannot act (22 D4.14, as 22 L2.B2 reads it):
 * the verb describes itself with an element of the reason, id
 * `<deleteId>-reason`, that the sheet hides, and the words float as the list
 * rows' tip on hover and on focus, so the bar shows no line of them. The group
 * of verbs is the box that owns the tip's handlers (22 D4.13), as a list row's
 * box is. A verb switched off with no `deleteHint` is held for a reason that is
 * no reason to delete nothing: the bar names nothing and shows no tip. The page
 * owns what the verb says and does, the bar only places it. `children` is what
 * the page puts under the bar's buttons (22 D4.11): the delete's confirm, and
 * the paragraph a refused delete leaves. */
export function SaveBar({
  bar,
  status,
  alert,
  dirty,
  saving,
  reloadId,
  onReload,
  signInId,
  onSignIn,
  saveId,
  saveDisabled,
  onDiscard,
  onSave,
  deleteId,
  deleteLabel,
  onDelete,
  deleteDisabled,
  deleteExpanded,
  deleteHint,
  deleteReasonId,
  restartNames,
  statusText,
  discardDisabled,
  children,
}: {
  bar: RefObject<HTMLDivElement | null>
  status: SaveStatus
  alert: SaveAlert | null
  dirty: boolean
  saving: boolean
  reloadId?: string
  onReload?: () => void
  signInId?: string
  onSignIn?: () => void
  saveId: string
  /** A write of the page's own that a save has to wait for (24 A2 review D1). */
  saveDisabled?: boolean
  onDiscard: () => void
  onSave: () => void
  deleteId?: string
  deleteLabel?: string
  onDelete?: () => void
  deleteDisabled?: boolean
  deleteExpanded?: boolean
  /** The reason it cannot act, the line the bar shows under its buttons. */
  deleteHint?: string
  /** The id of the page's own line that says the reason (28 V2b.2): the Delete
   *  is described by it, and the bar keeps no copy of the words. */
  deleteReasonId?: string
  /** The instances `saved-restart-ids` names, as the page joins them. */
  restartNames?: string
  /** The page's own words for the status line, in place of the status's. */
  statusText?: string
  /** Discard is held while the page asks a question under the bar (110). */
  discardDisabled?: boolean
  children?: ReactNode
}) {
  const disabled = !dirty || saving || undefined
  // Save waits for a write of the page's own too (24 A2 review D1); Discard is
  // local, so it is not held.
  const saveHeld = !dirty || saving || saveDisabled || undefined
  // The reason the bar's Delete cannot act, told as the list rows' tip (22
  // L2.B2). A verb that can act has none, and one held for a reason that is no
  // reason to delete nothing has none: no description, no tip (22 D4.14).
  const deleteReason =
    onDelete !== undefined && deleteDisabled === true ? deleteHint : undefined
  // 23 A8.1: Ctrl+S (Cmd+S) presses Save changes while the form is dirty and
  // nothing is saving, and is always the page's: the browser's save dialog never
  // opens where the bar is. Shift and Alt chords are other keys. The handler
  // reads the bar's latest state through a ref the effect keeps current.
  const latest = useRef({ dirty, saving, saveDisabled, onSave })
  useEffect(() => {
    latest.current = { dirty, saving, saveDisabled, onSave }
  })
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.shiftKey || e.altKey || !(e.ctrlKey || e.metaKey)) return
      // The S key by its place, so a layout whose S is another letter works,
      // or by its letter; an event with no key is none of them.
      if (e.code !== 'KeyS' && e.key?.toLowerCase() !== 's') return
      // A key of an input method's composition is the method's.
      if (e.isComposing) return
      e.preventDefault()
      // A held key presses nothing more than the first press did.
      if (e.repeat) return
      const now = latest.current
      if (now.dirty && !now.saving && now.saveDisabled !== true) now.onSave()
    }
    document.addEventListener('keydown', press)
    return () => document.removeEventListener('keydown', press)
  }, [])
  const box = useRef<HTMLDivElement>(null)
  const anchor = useRef<HTMLButtonElement>(null)
  const tip = useRef<HTMLSpanElement>(null)
  const hint = useHint(deleteReason !== undefined, box)
  // The box is the bar's whole row of verbs, so a show asks whether the pointer
  // or the focus is on the Delete: the reason is the Delete's, not the row's.
  const onVerb = (target: EventTarget | null) =>
    target instanceof Node && anchor.current?.contains(target) === true
  return (
    <div className="save-bar" ref={bar}>
      <div className="save-messages">
        <p
          role="status"
          className={
            status === 'saved' ||
            status === 'saved-restart' ||
            status === 'saved-restart-ids' ||
            status === 'saved-unfit'
              ? `save-status ${status}`
              : 'save-status'
          }
        >
          {statusText ?? statusLine(status, restartNames ?? '')}
        </p>
        {alert !== null && (
          <p
            role="alert"
            className={alert.tone === 'note' ? undefined : 'save-alert'}
          >
            {alert.text}
          </p>
        )}
        {alert?.action === 'reload' && onReload && (
          <button
            id={reloadId}
            type="button"
            className="secondary"
            onClick={onReload}
          >
            {t('save-reload')}
          </button>
        )}
        {alert?.action === 'sign-in' && onSignIn && (
          <button
            id={signInId}
            type="button"
            className="secondary"
            onClick={onSignIn}
          >
            {t('session-sign-in')}
          </button>
        )}
      </div>
      {/* The row of verbs is also the box that owns the Delete's tip (22 L2.B2
          c asks the bar's Delete to keep the list rows' shape, 22 D4.13): the
          verb is the row's last child and the tip its next sibling, so the
          pointer crosses no gap on the way to it and Escape closes it with the
          focus on the verb (22 D4.3). The row holds Discard and Save too, so a
          show asks whether the pointer or the focus is on the Delete. */}
      <HintBox
        as="div"
        className="save-actions hint-box"
        boxRef={box}
        tipRef={tip}
        hint={hint}
        gate={onVerb}
      >
        <button
          type="button"
          className="secondary"
          aria-disabled={disabled ?? (discardDisabled || undefined)}
          onClick={onDiscard}
        >
          {t('save-discard')}
        </button>
        <button
          id={saveId}
          type="button"
          className="primary"
          aria-disabled={saveHeld}
          aria-keyshortcuts="Control+S Meta+S"
          aria-describedby={`${saveId}-shortcut`}
          onClick={onSave}
        >
          {saving ? t('save-saving') : t('save-button')}
        </button>
        {/* The shortcut, said as the Save button's description (23 A8.1). */}
        <span id={`${saveId}-shortcut`} hidden>
          {t('save-shortcut')}
        </span>
        {onDelete === undefined ? null : (
          <button
            id={deleteId}
            ref={anchor}
            type="button"
            className="secondary save-bar-delete"
            // A tap on the Delete that cannot act shows its reason and acts
            // never (92.9): a touch has no hover to open the tip.
            onClick={deleteReason === undefined ? onDelete : () => hint.tap()}
            aria-disabled={deleteDisabled ? 'true' : undefined}
            aria-expanded={deleteExpanded ? 'true' : 'false'}
            aria-describedby={
              deleteReason === undefined
                ? undefined
                : (deleteReasonId ?? `${deleteId}-reason`)
            }
          >
            {/* The verb's words (the second review of 2026-11-27, D4): the full
                label, as its own text, at every width. The short verb of the
                narrow bar was withdrawn: the bar's row wraps below 480 px, so a
                shorter word buys no row, and the eye reads a word a reader does
                not say. */}
            {deleteLabel}
          </button>
        )}
        {deleteReason === undefined || !hint.shown ? null : (
          <HintTip tipRef={tip} anchorRef={anchor} reason={deleteReason} />
        )}
      </HintBox>
      {/* The reason the Delete cannot act (22 D4.14, as 22 L2.B2 reads it): the
          element the verb describes itself with, kept out of the eye by the
          sheet, and shown as the tip above. The bar shows no line of it, so the
          confirm and a refusal keep their place under its buttons (22 D4.11). */}
      {deleteReason === undefined || deleteReasonId !== undefined ? null : (
        <p id={`${deleteId}-reason`} className="visually-hidden">
          {deleteReason}
        </p>
      )}
      {children}
    </div>
  )
}
