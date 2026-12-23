// The Copy this page button of About and the node page (fe/briefs/17-ux-pass.md,
// U17f, criteria 17 U17f.1 to 17 U17f.7): one secondary button that writes the
// page's facts as plain text, one line per fact, and a status line that says
// how it went. Both pages share it, so the copy cannot differ between them.
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { Icon } from './Icon.tsx'
import { t } from './strings.ts'

/** The whitespace of a text, collapsed to single spaces and trimmed. */
function collapse(text: string | null): string {
  return (text ?? '').replace(/\s+/g, ' ').trim()
}

/** An element's text without its visually hidden words. */
function seen(element: Element): string {
  const copy = element.cloneNode(true) as Element
  for (const hidden of copy.querySelectorAll('.visually-hidden'))
    hidden.remove()
  return collapse(copy.textContent)
}

/** The rows of one list: a term and its value as `<dt>: <dd>`, a value with
 * no term on a line of its own. */
function listLines(list: Element, out: string[]) {
  let term: string | null = null
  for (const child of Array.from(list.children)) {
    if (child.tagName === 'DT') {
      term = collapse(child.textContent)
    } else if (child.tagName === 'DD') {
      const value = collapse(child.textContent)
      out.push(term === null ? value : `${term}: ${value}`)
      term = null
    }
  }
}

/** The lines the page shows, in page order. Buttons, meters, status lines and
 * anything hidden from assistive technology are left out. */
function pageLines(root: Element, out: string[]) {
  for (const child of Array.from(root.children)) {
    if (
      child.matches(
        'button, [role="status"], [role="meter"], [aria-hidden="true"], [data-copy="skip"]',
      )
    )
      continue
    if (child.tagName === 'DL') {
      listLines(child, out)
    } else if (/^(H1|H2|H3|P)$/.test(child.tagName)) {
      const line = seen(child)
      if (line !== '') out.push(line)
    } else {
      pageLines(child, out)
    }
  }
}

/** The page's facts as the copy writes them: its lines joined by a newline. */
function pageText(root: Element): string {
  const out: string[] = []
  pageLines(root, out)
  return out.join('\n')
}

/** The copy button, after the page's own `children` (Read again on the node page)
 * in one `div.page-actions`, and its status line right after that div (17
 * U17f.8). */
export default function PageCopy({ children }: { children?: ReactNode }) {
  const button = useRef<HTMLButtonElement>(null)
  const [said, setSaid] = useState('')
  // The page is there: an answer that lands after it left sets nothing. A
  // layout effect, so the ref is true before the browser can deliver a click
  // in the same commit that adds the button.
  const mounted = useRef(false)
  useLayoutEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  // The number of the latest copy: an answer to an older press sets nothing.
  const copies = useRef(0)

  const copy = () => {
    const root = button.current?.closest('main')
    if (!root) return
    const text = pageText(root)
    const n = copies.current + 1
    copies.current = n
    // The status empties in its own render, so a copy with no clipboard, which
    // answers at once, is still written again (17 U17f.6).
    flushSync(() => setSaid(''))
    // The answer of this press, given only while it is still the latest one.
    // Without a clipboard (plain HTTP, or a refusal) the facts are selected, so
    // the user copies them by hand, and the status says how to go on.
    const answer = (ok: boolean) => {
      if (!mounted.current || copies.current !== n) return
      if (!ok) window.getSelection()?.selectAllChildren(root)
      setSaid(ok ? t('page-copied') : t('page-copy-selected'))
    }
    if (navigator.clipboard === undefined) return answer(false)
    navigator.clipboard.writeText(text).then(
      () => answer(true),
      () => answer(false),
    )
  }

  return (
    <>
      <div className="page-actions">
        {children}
        <button ref={button} type="button" className="secondary" onClick={copy}>
          <Icon name="copy" />
          {t('page-copy')}
        </button>
      </div>
      {/* Always in the page while the button is, empty until a copy says
          something (4.1.3). */}
      <p role="status">{said}</p>
    </>
  )
}
