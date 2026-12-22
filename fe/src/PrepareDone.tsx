// The done row of a Strata prepare (fe/briefs/99-strata-prepare.md, 99.18): the
// link to the new Strata model profile and, when the prepare added it to a
// Strata instance profile (`shadow`), the line that names that configuration.
// The status sentence is the panel's own. Below them (99.19, S8d8b, brief 99b)
// the offer to delete the llama.cpp copy the prepare was made from: its reads,
// the offer or the line that keeps the copy, the confirm in place and the
// delete's answers. The words are keys of the strings file.
import { Fragment, useEffect, useId, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { call, isRecord } from './api.ts'
import { baseName, removedFiles, type LinkedFile } from './DeleteFiles.tsx'
import type { Job } from './DownloadPanel.tsx'
import { fileSize } from './ModelSource.tsx'
import { useNames } from './names.ts'
import { deleteRow, ProfileList } from './RowDelete.tsx'
import {
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
} from './route.ts'
import { t } from './strings.ts'

/** Stands for the part of a sentence drawn as a link or a name, split out. */
const LINK = '\u0001'

export default function PrepareDone({
  row,
  rereadRows,
  signedIn,
  onSignIn,
  onAsking,
}: {
  row: Job
  /** Reads the list's rows and names again (48.17), after a delete. */
  rereadRows: () => void
  /** Grows at each sign-in of the panel's dialog (106.14). */
  signedIn: number
  /** Opens the panel's sign-in dialog (a 401 of a read or a delete). */
  onSignIn: () => void
  /** The copy's confirm opened or closed: the panel hides its Dismiss while
   *  it is open (120 FU120.5). */
  onAsking: (open: boolean) => void
}) {
  const at = row.shadow === null ? -1 : row.shadow.indexOf('/')
  const shadow =
    row.shadow === null || at < 0
      ? null
      : { profile: row.shadow.slice(0, at), model: row.shadow.slice(at + 1) }
  const names = useNames()
  const [lead, tail] =
    shadow === null
      ? ['', '']
      : t(
          'prepare-done-shadow',
          names.nameOf('instance', shadow.profile) ?? shadow.profile,
          LINK,
        ).split(LINK)
  return (
    <>
      <p>
        <a href={modelProfileHref(row.profile ?? '')}>
          {t('prepare-open-profile', row.name)}
        </a>
      </p>
      {shadow !== null && (
        <p>
          {lead}
          <a href={instanceProfileModelHref(shadow.profile, shadow.model)}>
            {row.shadowName !== undefined &&
            row.shadowName !== null &&
            row.shadowName !== ''
              ? row.shadowName
              : (names.nameOf('model', shadow.model) ?? shadow.model)}
          </a>
          {tail}
        </p>
      )}
      {/* MP121.16: a prepare that added the form to its own profile leaves no
          copy to delete (brief 121, D6). */}
      {row.source !== null && row.source !== row.profile && (
        <CopyOffer
          key={row.job}
          source={row.source}
          rereadRows={rereadRows}
          signedIn={signedIn}
          onSignIn={onSignIn}
          onAsking={onAsking}
        />
      )}
    </>
  )
}

/** The llama.cpp copy as its two reads show it (99b.2): the instance profiles
 *  that list its profile, and its model file's row; `also` the base names of
 *  the other files the delete keeps on disk (99b.12). */
type Copy = { instances: string[]; file: LinkedFile; also: string[] }

/** What the reads answered: the copy, or none (a failed read draws nothing,
 *  99b.2), or gone (the delete found it already removed, 99b.8). */
type Read =
  | { kind: 'copy'; copy: Copy }
  | { kind: 'none' }
  | { kind: 'gone' }
  | { kind: 'ended' }

/** True when offerOf draws the delete offer, so its confirm can open: the
 *  model file used by no other profile, deletable, and the copy in no
 *  instance profile. */
function confirmable(copy: Copy): boolean {
  return (
    copy.file.usedBy.length === 0 &&
    copy.file.deletable &&
    copy.instances.length === 0
  )
}

/** What a delete that removed the copy left on screen (99b.7). */
type Freed = { name: string; bytes: number; kept: string[] }

/** The two reads of the copy (99b.2): its profile, for usedBy, and its files,
 *  for the model file. A failure of either, or no model file, reads as none. */
async function readCopy(source: string): Promise<Read> {
  const id = encodeURIComponent(source)
  try {
    const [profile, files] = await Promise.all([
      call(`/api/profiles/model/${id}/document`),
      call(`/api/profiles/model/${id}/files`),
    ])
    if (profile.status === 401 || files.status === 401) return { kind: 'ended' }
    if (!profile.ok || !files.ok) return { kind: 'none' }
    const rows =
      isRecord(files.body) && Array.isArray(files.body.files)
        ? (files.body.files as LinkedFile[])
        : []
    const file = rows.find((row) => row.role === 'model')
    if (file === undefined) return { kind: 'none' }
    const instances =
      isRecord(profile.body) && Array.isArray(profile.body.usedBy)
        ? profile.body.usedBy.filter(
            (one): one is string => typeof one === 'string',
          )
        : []
    const also = rows
      .filter((row) => row.role !== 'model')
      .map((row) => baseName(row.path))
    return { kind: 'copy', copy: { instances, file, also } }
  } catch {
    return { kind: 'none' }
  }
}

/** The offer of the llama.cpp copy (99b.1 to 99b.8, 99b.11): the reads, what
 *  they show, the confirm in place and the delete's answers. Keyed by the job,
 *  so a poll that rebuilds the row keeps the confirm open. */
function CopyOffer({
  source,
  rereadRows,
  signedIn,
  onSignIn,
  onAsking,
}: {
  source: string
  rereadRows: () => void
  signedIn: number
  onSignIn: () => void
  onAsking: (open: boolean) => void
}) {
  const names = useNames()
  const reasonId = useId()
  const questionId = useId()
  const undoneId = useId()
  const [again, setAgain] = useState(0)
  // The last answer of the reads stays on screen while a re-read runs, so the
  // button that had the focus keeps it (99b.8).
  const [read, setRead] = useState<Read | null>(null)
  const [asking, setAsking] = useState(false)
  const [busy, setBusy] = useState(false)
  const [alert, setAlert] = useState<string | null>(null)
  const [alertSignIn, setAlertSignIn] = useState(false)
  const [alertProfiles, setAlertProfiles] = useState<string[]>([])
  const [freed, setFreed] = useState<Freed | null>(null)
  const offer = useRef<HTMLButtonElement>(null)
  const confirm = useRef<HTMLButtonElement>(null)
  const status = useRef<HTMLParagraphElement>(null)
  const alertRef = useRef<HTMLElement>(null)
  const goneRef = useRef<HTMLParagraphElement>(null)
  // Where the focus goes once a re-read has landed and the button may be gone
  // (D1): the alert or the gone line. Null when nothing waits for a read.
  const pending = useRef<'alert' | 'gone' | 'offer' | null>(null)
  // A sign-in of the panel's dialog (106.14): the alert and its button go at
  // once, the reads repeat below, and the offer takes the focus.
  const [signedSeen, setSignedSeen] = useState(signedIn)
  if (signedIn !== signedSeen) {
    setSignedSeen(signedIn)
    setAlert(null)
    setAlertSignIn(false)
    setAlertProfiles([])
  }
  const signedRead = useRef(signedIn)

  // The reads run on mount and again only after a refusal says the copy has
  // changed (99b.2): a poll of the panel does not repeat them.
  useEffect(() => {
    let live = true
    if (signedRead.current !== signedIn) {
      signedRead.current = signedIn
      pending.current = 'offer'
    }
    void readCopy(source).then((next) => {
      if (!live) return
      if (next.kind === 'ended') {
        setAlert(t('session-ended-retry'))
        setAlertProfiles([])
        setAlertSignIn(true)
      }
      setRead(next)
    })
    return () => {
      live = false
    }
  }, [source, again, signedIn])

  // The focus never falls to the body (D1): a re-read that removed the focused
  // button moves the focus to the line that replaced it.
  useEffect(() => {
    const want = pending.current
    if (want === null) return
    pending.current = null
    if (want === 'offer') {
      offer.current?.focus()
      return
    }
    if (offer.current?.isConnected === true) return
    ;(want === 'gone' ? goneRef : alertRef).current?.focus()
  }, [read])

  const name = names.nameOf('model', source) ?? source

  // The panel hides its Dismiss while the confirm is shown (120 FU120.5): told
  // when it opens, and when it closes or this offer unmounts, so the hiding
  // never outlives the confirm.
  const confirmOpen = asking && read?.kind === 'copy' && confirmable(read.copy)
  useEffect(() => {
    if (!confirmOpen) return
    onAsking(true)
    return () => onAsking(false)
  }, [confirmOpen, onAsking])

  if (freed !== null) {
    const [lead, tail] = t('prepare-copy-strata-kept', LINK).split(LINK)
    return (
      <>
        <p role="status" tabIndex={-1} ref={status}>
          {t('prepare-copy-deleted', freed.name, fileSize(freed.bytes))}
        </p>
        {freed.kept.length > 0 && (
          <p>
            {lead}
            {freed.kept.map((file, i) => (
              <Fragment key={file}>
                {i > 0 && ', '}
                <span className="mono">{file}</span>
              </Fragment>
            ))}
            {tail}
          </p>
        )}
      </>
    )
  }

  /** Closes the confirm and puts the focus on the offer's button (99b.6). */
  function close() {
    flushSync(() => setAsking(false))
    offer.current?.focus()
  }

  /** A refusal: its words, the confirm closed, the focus on the button, and the
   *  reads again when the refusal says the copy has changed (99b.8). */
  function refused(
    text: string,
    reread: boolean,
    signIn = false,
    profiles: string[] = [],
  ) {
    flushSync(() => {
      setAsking(false)
      setAlert(text)
      setAlertSignIn(signIn)
      setAlertProfiles(profiles)
    })
    // The alert that lists profiles takes the focus, so its whole content is
    // read (112 SA112.15).
    if (profiles.length > 0) alertRef.current?.focus()
    else offer.current?.focus()
    if (reread) {
      pending.current = 'alert'
      setAgain((n) => n + 1)
    }
  }

  async function remove() {
    if (busy) return
    setBusy(true)
    setAlert(null)
    const answer = await deleteRow(
      `/api/profiles/model/${encodeURIComponent(source)}`,
      'model',
    )
    setBusy(false)
    if (answer.kind === 'done') {
      const removed = removedFiles(answer.body)
      if (removed !== null && removed.failed.length > 0) {
        refused(t('delete-files-failed', removed.failed.join(', ')), true)
        return
      }
      flushSync(() => {
        setAsking(false)
        setFreed({
          name,
          bytes: removed?.bytes ?? 0,
          kept: removed?.strataKept ?? [],
        })
      })
      status.current?.focus()
      rereadRows()
      return
    }
    if (answer.kind === 'group') {
      refused(
        answer.text,
        answer.reread === true || answer.shared === true,
        answer.signIn,
        answer.profiles,
      )
      return
    }
    // The 404 (the copy is already gone) draws its muted line, no alert (99b.8).
    // A timeout (the 504 of deleteRow) may have deleted it: its words, read again.
    if (!answer.provisional && answer.focus === 'gone') {
      pending.current = 'gone'
      flushSync(() => {
        setAsking(false)
        setRead({ kind: 'gone' })
      })
      return
    }
    refused(answer.text, true)
  }

  /** What the reads allow: the kept line (99b.5), or the offer (99b.3) whose
   *  button is disabled, with the reason, when another profile lists the copy
   *  (99b.4), and whose confirm opens in its place (99b.6). */
  function offerOf(copy: Copy) {
    if (copy.file.usedBy.length > 1)
      return (
        <>
          <p>{t('prepare-copy-kept-many')}</p>
          <ProfileList profiles={copy.file.usedBy} />
        </>
      )
    if (copy.file.usedBy.length > 0 || !copy.file.deletable)
      return (
        <p>
          {t(
            'prepare-copy-kept',
            copy.file.usedBy.length > 0
              ? t('delete-file-in-use', copy.file.usedBy.join(', '))
              : t('delete-file-outside'),
          )}
        </p>
      )
    const blocked = copy.instances.length > 0
    const [lead, tail] = t('prepare-copy-blocked', LINK, name).split(LINK)
    return (
      <>
        {blocked ? (
          <p id={reasonId}>
            {lead}
            {copy.instances.map((id, i) => (
              <Fragment key={id}>
                {i > 0 && ', '}
                <a href={instanceProfileHref(id)}>
                  {names.nameOf('instance', id) ?? id}
                </a>
              </Fragment>
            ))}
            {tail}
          </p>
        ) : (
          !asking && (
            <p>{t('prepare-copy-offer', name, fileSize(copy.file.size))}</p>
          )
        )}
        {asking && !blocked ? (
          <div
            role="group"
            className="confirm-group"
            aria-labelledby={`${questionId} ${undoneId}`}
            onKeyDown={(e) => {
              if (e.key === 'Escape' && !busy) close()
            }}
          >
            <p id={questionId}>
              {t('prepare-copy-question', name, fileSize(copy.file.size))}
            </p>
            <p id={undoneId}>
              <strong>{t('prepare-copy-undone')}</strong>
            </p>
            {copy.also.length > 0 && (
              <p className="muted">
                {t('prepare-copy-also-kept', copy.also.join(', '))}
              </p>
            )}
            <div className="save-actions">
              <button
                type="button"
                ref={confirm}
                className="primary danger"
                aria-disabled={busy || undefined}
                onClick={() => void remove()}
              >
                {busy ? t('confirm-deleting') : t('confirm-delete')}
              </button>
              <button
                type="button"
                className="secondary"
                aria-disabled={busy || undefined}
                onClick={() => {
                  if (!busy) close()
                }}
              >
                {t('confirm-cancel')}
              </button>
            </div>
          </div>
        ) : (
          <button
            type="button"
            ref={offer}
            className="secondary"
            aria-disabled={blocked || undefined}
            aria-describedby={blocked ? reasonId : undefined}
            onClick={() => {
              if (blocked) return
              flushSync(() => setAsking(true))
              confirm.current?.focus()
            }}
          >
            {t('prepare-copy-delete')}
          </button>
        )}
      </>
    )
  }

  return (
    <>
      {read === null && (
        <p className="muted">{t('prepare-copy-reading', name)}</p>
      )}
      {read?.kind === 'gone' && (
        <p className="muted" tabIndex={-1} ref={goneRef}>
          {t('prepare-copy-gone', name)}
        </p>
      )}
      {read?.kind === 'copy' && offerOf(read.copy)}
      {alert !== null &&
        (alertProfiles.length === 0 ? (
          <p
            role="alert"
            tabIndex={-1}
            ref={(el) => {
              alertRef.current = el
            }}
          >
            {alert}
          </p>
        ) : (
          <div
            role="alert"
            tabIndex={-1}
            ref={(el) => {
              alertRef.current = el
            }}
          >
            <p>{alert}</p>
            <ProfileList profiles={alertProfiles} />
          </div>
        ))}
      {alert !== null && alertSignIn && (
        <button type="button" className="secondary" onClick={onSignIn}>
          {t('session-sign-in')}
        </button>
      )}
    </>
  )
}
