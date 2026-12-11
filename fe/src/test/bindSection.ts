// Queries scoped to one section of Settings > Network (brief 66 66b). With the
// Web UI and the Gateway both holding a Bind choice the page has two "Listens on"
// groups, two eno1 boxes and two "Read the interfaces again" buttons, so a bare
// `screen.getByRole(...)` is ambiguous. A section is what lies between its h2 and
// the next h2 in document order; the queries take the one match inside it and
// throw, as Testing Library does, when there are none or several.
import {
  screen,
  waitFor,
  type ByRoleMatcher,
  type ByRoleOptions,
  type Matcher,
} from '@testing-library/react'

/** The h2 of a section by its text, and the h2 that follows it (or null). */
function bounds(title: string): { h2: Element; next: Element | null } {
  const all = Array.from(document.querySelectorAll('h2'))
  const at = all.findIndex((h) => h.textContent?.trim() === title)
  if (at === -1) throw new Error(`no section headed ${title}`)
  return { h2: all[at]!, next: all[at + 1] ?? null }
}

function within(title: string, els: HTMLElement[]): HTMLElement[] {
  const { h2, next } = bounds(title)
  return els.filter(
    (el) =>
      (h2.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING) !==
        0 &&
      (next === null ||
        (next.compareDocumentPosition(el) &
          Node.DOCUMENT_POSITION_PRECEDING) !==
          0),
  )
}

function one(what: string, found: HTMLElement[]): HTMLElement {
  if (found.length === 1) return found[0]!
  throw new Error(`${found.length} elements for ${what} in the section`)
}

/** `screen`'s queries limited to the section headed `title`. */
export function section(title: string) {
  const byRole = (role: ByRoleMatcher, options?: ByRoleOptions) =>
    within(title, screen.queryAllByRole(role, options))
  const byText = (text: Matcher) => within(title, screen.queryAllByText(text))
  const scoped = {
    getByRole: (role: ByRoleMatcher, options?: ByRoleOptions) =>
      one(
        `role ${String(role)} ${JSON.stringify(options?.name ?? '')}`,
        byRole(role, options),
      ),
    queryByRole: (role: ByRoleMatcher, options?: ByRoleOptions) =>
      byRole(role, options)[0] ?? null,
    queryAllByRole: byRole,
    getByText: (text: Matcher) => one(`text ${String(text)}`, byText(text)),
    queryByText: (text: Matcher) => byText(text)[0] ?? null,
    findByRole: (role: ByRoleMatcher, options?: ByRoleOptions) =>
      waitFor(() => scoped.getByRole(role, options)),
    findByText: (text: Matcher) => waitFor(() => scoped.getByText(text)),
  }
  return scoped
}
