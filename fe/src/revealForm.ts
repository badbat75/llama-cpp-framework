// Brief 117 (FV117.1): a form that opens in place is scrolled into view once, at
// its opening. `nearest` moves the page only when the form is out of view; no
// `behavior`, so the jump is instant. The `?.` on the method is for jsdom.
export function revealForm(form: Element | null): void {
  form?.scrollIntoView?.({ block: 'nearest' })
}
