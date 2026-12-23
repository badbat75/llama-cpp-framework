// fe/src/HfConnect33.test.tsx
// Brief 33, slice E2 (fe/briefs/33-hf-account.md, section 6, criteria 33 E2.1
// to 33 E2.11): connect with the device flow of the Hugging Face account
// section. The POST that starts a flow, the Waiting panel, its focus, the copy
// of the code, the time left, the polls, the Cancel, and another session's
// flow. The clock is faked for the time left and the polls; the timing of a
// poll is read off the fake clock, never a real sleep. E2.11 (320 px, 200 %
// text, the wrapping) is not a jsdom test: see the report.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  DEVICES,
  deferred,
  en,
  fakeBff,
  getText,
  HF_ACCOUNT,
  HF_FLOW,
  navigate,
  NODE,
  queryText,
  reply,
  settled,
  startAt,
  type BffOptions,
} from './test/bff.ts'

// The page is reached by a navigation, as a visitor reaches it.
beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

// ── Answers ────────────────────────────────────────────────────────────────

/** A GET /api/hf/account answer (api-contract.md M5c, M5d): the account with `flow`. */
function acct(flow: unknown, over: Record<string, unknown> = {}): Response {
  return reply(200, {
    ...HF_ACCOUNT,
    configured: true,
    account: null,
    state: 'none',
    flow,
    ...over,
  })
}

/** A flow of this session that has ended: its state is the server's (denied,
 * expired or failed) and its key the words to say (A5, A7). */
function ended(
  state: 'denied' | 'expired' | 'failed',
  key: string | null,
): Record<string, unknown> {
  return {
    state,
    userCode: null,
    verificationUri: null,
    expiresIn: null,
    key,
  }
}

/** A flow of another session: no code, no address (A5). */
const OTHER: Record<string, unknown> = {
  state: 'other',
  userCode: null,
  verificationUri: null,
  expiresIn: null,
  key: null,
}

/** The pending flow, its time left set by the test. */
function pending(over: Record<string, unknown> = {}): Record<string, unknown> {
  return { ...HF_FLOW, ...over }
}

/** Answers in turn; the last one repeats. */
function seq(
  ...answers: Array<() => Response | Promise<Response>>
): () => Response | Promise<Response> {
  let n = 0
  return () => answers[Math.min(n++, answers.length - 1)]!()
}

/** The code a flow shows (HF_FLOW's), as the copy and the panel hold it. */
const CODE = HF_FLOW.userCode as string

// ── Helpers ────────────────────────────────────────────────────────────────

/** Fake timers for the time left and the polls; the I/O stays real (as Boot.test). */
function fakeClock() {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
}

/** Lets every answer and render due now land, without moving the clock. */
async function flush(rounds = 6) {
  for (let i = 0; i < rounds; i++)
    await act(async () => {
      await new Promise((r) => setImmediate(r))
    })
}

/** Moves the fake clock by `ms`, then lets what it started land. */
async function tick(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
  await flush()
}

/** The app at `#/node` with the account answered by `hfAccount`. Real timers. */
async function open(over: BffOptions = {}) {
  const bff = fakeBff({ node: NODE, devices: DEVICES, ...over })
  const view = render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  await waitFor(() =>
    expect(within(s).queryByText(en('hf-account-loading'))).toBeNull(),
  )
  const rerender = () => view.rerender(<App />)
  return { bff, main, rerender }
}

/** The same, under the fake clock: the section is awaited by flushing, not by polling the DOM. */
async function openFake(over: BffOptions = {}) {
  const bff = fakeBff({ node: NODE, devices: DEVICES, ...over })
  render(<App />)
  navigate('#/node')
  await flush(10)
  for (let i = 0; i < 50; i++) {
    const loading = within(sec()).queryByText(en('hf-account-loading'))
    if (loading === null) break
    await flush()
  }
  return bff
}

/** The account section, as it stands now. */
function sec(): HTMLElement {
  return within(screen.getByRole('main')).getByRole('region', {
    name: en('hf-title'),
  })
}

/** The section's own h2. */
function headingOf(s: HTMLElement): HTMLElement {
  return within(s).getByRole('heading', { level: 2, name: en('hf-title') })
}

/** The Connect button (none, configured). */
function connectOf(s: HTMLElement): HTMLElement {
  return within(s).getByRole('button', { name: en('hf-connect') })
}

/** The Connect again button (refresh-failed, expired). */
function connectAgainOf(s: HTMLElement): HTMLElement {
  return within(s).getByRole('button', { name: en('hf-connect-again') })
}

/** The Waiting panel, once it shows. */
function panelOf(s: HTMLElement): HTMLElement {
  return within(s).getByRole('group', { name: en('hf-wait-title') })
}

/** The Copy code button of the panel. */
function copyOf(s: HTMLElement): HTMLElement {
  return within(panelOf(s)).getByRole('button', { name: en('hf-code-copy') })
}

/** The Cancel button of the panel. */
function cancelOf(s: HTMLElement): HTMLElement {
  return within(panelOf(s)).getByRole('button', { name: en('hf-cancel') })
}

/** The section's status line (the one live region, E1.2). (amended by 63 SL.11:
 * the Waiting panel's stale-state region is a role=status too, so the line is
 * found by its class.) */
function statusOf(s: HTMLElement): HTMLElement {
  return s.querySelector<HTMLElement>('p.boot-status') as HTMLElement
}

// ── 33 E2.1: the connect, its press, its refusal ──────────────────────────

test('33 E2.1: a Connect the bff refuses 409 hf-flow-running whose re-read shows another session’s flow: the words stay in the status and the focus goes to the h2 (Connect unmounts)', async () => {
  const { bff, main } = await open({
    hfAccount: seq(
      () => acct(null),
      () => acct(OTHER),
    ),
    hfConnect: () => reply(409, { key: 'hf-flow-running', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  connectOf(s).focus()
  fireEvent.click(connectOf(s))
  await within(s).findByText(en('hf-flow-other'))
  expect(
    statusOf(s).textContent,
    'the refusal words stay in the status after the re-read',
  ).toBe(en('api-hf-flow-running'))
  expect(
    bff.to('GET', '/api/hf/account').length,
    'a read after the refusal (the mount and the re-read)',
  ).toBe(2)
  expect(document.activeElement, 'the focus goes to the h2').toBe(headingOf(s))
  expect(within(s).queryByRole('alert'), 'no alert (E2.12)').toBeNull()
})

test('33 E2.1: a Connect the bff refuses 409 hf-flow-running shows its words in an alert, re-reads, and keeps the focus on Connect when the re-read shows no flow', async () => {
  const { bff, main } = await open({
    hfAccount: seq(
      () => acct(null),
      () => acct(null),
    ),
    hfConnect: () => reply(409, { key: 'hf-flow-running', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  connectOf(s).focus()
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(
    within(s).getByRole('alert').textContent,
    'the refusal words of the key',
  ).toBe(en('api-hf-flow-running'))
  expect(
    bff.to('GET', '/api/hf/account').length,
    'a read after the refusal (the mount and the re-read)',
  ).toBe(2)
  expect(document.activeElement, 'the focus stays on Connect').toBe(
    connectOf(s),
  )
})

test('33 E2.1: a refusal hf-bad-answer shows the hf-auth-bad-answer words in an alert, and the focus stays on Connect', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(502, { key: 'hf-bad-answer', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  connectOf(s).focus()
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(
    en('hf-auth-bad-answer'),
  )
  expect(document.activeElement, 'the focus stays on Connect').toBe(
    connectOf(s),
  )
})

test('33 E2.1: a refusal hf-client-id-missing shows the not-configured words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(422, { key: 'hf-client-id-missing', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(en('hf-not-configured'))
})

test('33 E2.1: a refusal hf-unreachable shows the reused api-hf-unreachable words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(502, { key: 'hf-unreachable', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(
    en('api-hf-unreachable'),
  )
})

test('33 E2.1: a refusal hf-flow-ended (409) shows the ended words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(409, { key: 'hf-flow-ended', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(en('api-hf-flow-ended'))
})

test('33 E2.1: a refusal hf-client-id-invalid (422) shows the invalid app id words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(422, { key: 'hf-client-id-invalid', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(
    en('api-hf-client-id-invalid'),
  )
})

test('33 E2.1: a refusal hf-client-rejected (502) shows the rejected app id words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(502, { key: 'hf-client-rejected', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(
    en('api-hf-client-rejected'),
  )
})

test('33 E2.1: a refusal with a key the page does not know shows the request-failed words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(500, { key: 'hf-no-such-key', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(en('request-failed'))
})

test('33 E2.1: a Connect whose request fails at the network shows the request-failed words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => Promise.reject(new TypeError('network down')),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(en('request-failed'))
})

test('33 E2.1: the alert goes at the next press, while that press runs', async () => {
  const second = deferred()
  let presses = 0
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => {
      presses += 1
      return presses === 1
        ? reply(502, { key: 'hf-bad-answer', args: [] })
        : second.promise
    },
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  fireEvent.click(connectOf(s))
  expect(
    within(s).queryByRole('alert'),
    'no alert while the second press runs',
  ).toBeNull()
  second.resolve(reply(202, HF_FLOW))
  await within(s).findByRole('group', { name: en('hf-wait-title') })
})

test('33 E2.1: the alert goes when the state changes: a refusal of 409 whose re-read shows another session has the flow', async () => {
  const { main } = await open({
    hfAccount: seq(
      () => acct(null),
      () => acct(OTHER),
    ),
    hfConnect: () => reply(409, { key: 'hf-flow-running', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(
    await within(s).findByRole('button', { name: en('hf-connect') }),
  )
  await within(s).findByText(en('hf-flow-other'))
  expect(
    within(s).queryByRole('alert'),
    'the alert is gone with the state change',
  ).toBeNull()
})

test('33 E2.1: a second press while the Connect runs sends nothing: one POST, the button aria-disabled, the status says it is asking', async () => {
  const d = deferred()
  const { bff, main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => d.promise,
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const button = connectOf(s)
  fireEvent.click(button)
  fireEvent.click(button)
  expect(
    bff.to('POST', '/api/hf/account').length,
    'one POST for two presses',
  ).toBe(1)
  expect(button.getAttribute('aria-disabled'), 'the button while it runs').toBe(
    'true',
  )
  expect(statusOf(s).textContent, 'the status while it asks').toBe(
    en('hf-connecting'),
  )
  d.resolve(reply(202, HF_FLOW))
  await within(s).findByRole('group', { name: en('hf-wait-title') })
})

test('33 E2.1: the Connect POST sends an empty body', async () => {
  const { bff, main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('group', { name: en('hf-wait-title') })
  const [post] = bff.to('POST', '/api/hf/account')
  expect(post?.body, 'no request body').toBeUndefined()
})

test('33 E2.1: Connect is a primary button; in a refresh-failed state Connect again is primary and comes before Disconnect', async () => {
  const { main } = await open({
    hfAccount: () =>
      acct(null, {
        state: 'refresh-failed',
        account: 'alice',
        connected: true,
      }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const again = connectAgainOf(s)
  const disconnect = within(s).getByRole('button', {
    name: en('hf-disconnect'),
  })
  expect(again.classList.contains('primary'), 'Connect again is primary').toBe(
    true,
  )
  expect(
    again.compareDocumentPosition(disconnect) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'Connect again comes before Disconnect',
  ).toBeTruthy()
})

test('33 E2.1: a Connect again press sends the POST; the account record stays until the flow succeeds', async () => {
  const { bff, main } = await open({
    hfAccount: () =>
      acct(null, { state: 'expired', account: 'alice', connected: false }),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectAgainOf(s))
  await within(s).findByRole('group', { name: en('hf-wait-title') })
  expect(bff.to('POST', '/api/hf/account').length).toBe(1)
  expect(
    getText(s, en('hf-expired')),
    'the account record (its expired sentence) stays while the flow runs',
  ).toBeTruthy()
})

// ── 33 E2.2: the Waiting panel ────────────────────────────────────────────

test('33 E2.2: a 202 shows the Waiting panel: a group named by its h3, with the three steps in an ordered list', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  const title = within(panel).getByRole('heading', { level: 3 })
  expect(title.textContent).toBe(en('hf-wait-title'))
  const steps = within(panel).getByRole('list')
  expect(steps.tagName, 'an ordered list').toBe('OL')
  expect(within(steps).getAllByRole('listitem')).toHaveLength(3)
})

test('33 E2.2: step one is the address as a link to the verification page, in a new tab with noopener noreferrer', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  const link = within(panel).getByRole('link')
  expect(link.textContent, 'the link text is the address').toBe(
    HF_FLOW.verificationUri,
  )
  expect(link.getAttribute('href')).toBe(HF_FLOW.verificationUri)
  expect(link.getAttribute('target')).toBe('_blank')
  const rel = link.getAttribute('rel') ?? ''
  expect(rel.split(' ')).toEqual(
    expect.arrayContaining(['noopener', 'noreferrer']),
  )
  const step = within(panel).getAllByRole('listitem')[0]!
  expect(step.textContent?.startsWith(en('hf-wait-open'))).toBe(true)
})

test('33 E2.2: step two is the code as text in a mono strong, with an icon button named Copy code', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  const code = within(panel).getByText(CODE)
  expect(code.tagName, 'the code is strong text').toBe('STRONG')
  expect(code.classList.contains('mono')).toBe(true)
  const step = within(panel).getAllByRole('listitem')[1]!
  expect(step.textContent?.startsWith(en('hf-wait-code'))).toBe(true)
  expect(within(step).getByRole('button', { name: en('hf-code-copy') })).toBe(
    copyOf(s),
  )
})

test('33 E2.2: step three is the approval sentence; then the note (muted) and Cancel (secondary)', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  const steps = within(panel).getAllByRole('listitem')
  expect(steps[2]?.textContent).toBe(en('hf-wait-approve'))
  const note = getText(panel, en('hf-wait-note'))
  expect(note.classList.contains('muted'), 'the note is muted').toBe(true)
  expect(cancelOf(s).classList.contains('secondary')).toBe(true)
})

test('33 E2.2: while the flow is pending no Connect, Disconnect or Read again button is shown', async () => {
  const { main } = await open({
    hfAccount: () => acct(pending()),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  await within(s).findByRole('group', { name: en('hf-wait-title') })
  expect(
    within(s).queryByRole('button', { name: en('hf-connect') }),
    'no Connect',
  ).toBeNull()
  expect(
    within(s).queryByRole('button', { name: en('hf-disconnect') }),
    'no Disconnect',
  ).toBeNull()
  expect(
    within(s).queryByRole('button', { name: en('read-again') }),
    'no Read again',
  ).toBeNull()
})

test('33 E2.2: a refresh-failed sentence stays above the panel while the flow is pending', async () => {
  const { main } = await open({
    hfAccount: () =>
      acct(pending(), { state: 'refresh-failed', account: 'alice' }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  await within(s).findByRole('group', { name: en('hf-wait-title') })
  const sentence = getText(s, en('hf-refresh-failed-undated'))
  expect(
    sentence.compareDocumentPosition(panelOf(s)) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'the sentence comes before the panel',
  ).toBeTruthy()
})

test('33 E2.3: a 202 whose address is not on huggingface.co shows the auth words in an alert and no panel', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () =>
      reply(202, pending({ verificationUri: 'http://example.com/device' })),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(
    en('hf-auth-bad-answer'),
  )
  expect(
    within(s).queryByRole('group', { name: en('hf-wait-title') }),
  ).toBeNull()
})

test('33 E2.3: a 202 with an empty code shows the auth words in an alert and no panel', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, pending({ userCode: '' })),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(
    en('hf-auth-bad-answer'),
  )
})

test('33 E2.3: a read that shows a pending flow with an address not on huggingface.co is a failed read: the failed words and Read again', async () => {
  const { main } = await open({
    hfAccount: () =>
      acct(pending({ verificationUri: 'http://example.com/device' })),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  await within(s).findByRole('button', { name: en('read-again') })
  expect(getText(s, en('hf-account-failed'))).toBeTruthy()
})

// ── 33 E2.4: the focus, the arrival ───────────────────────────────────────

test('33 E2.4: after the press the focus goes to the panel h3 and the status says it waits for the approval', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('group', { name: en('hf-wait-title') })
  const h3 = within(panelOf(s)).getByRole('heading', { level: 3 })
  expect(h3.getAttribute('tabindex')).toBe('-1')
  await waitFor(() =>
    expect(document.activeElement, 'the focus on the h3').toBe(h3),
  )
  await waitFor(() => expect(statusOf(s).textContent).toBe(en('hf-waiting')))
})

test('33 E2.4: the panel tab order is the link, then Copy code, then Cancel', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  const order = Array.from(
    panel.querySelectorAll<HTMLElement>('a[href], button'),
  )
  expect(order).toEqual([
    within(panel).getByRole('link'),
    copyOf(s),
    cancelOf(s),
  ])
})

test('33 E2.4: arriving with a pending flow shows the panel, says nothing and moves no focus into it', async () => {
  const { main } = await open({ hfAccount: () => acct(pending()) })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  expect(statusOf(s).textContent, 'the status says nothing').toBe('')
  expect(
    panel.contains(document.activeElement),
    'the focus is not in the panel',
  ).toBe(false)
  expect(document.activeElement).not.toBe(
    within(panel).getByRole('heading', { level: 3 }),
  )
})

// ── 33 E2.5: the copy of the code ─────────────────────────────────────────

/** The clipboard as a page sees it in a secure context, with its writeText. */
function stubClipboard(writeText: (text: string) => Promise<void>) {
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
}

test('33 E2.5: Copy code writes the code to the clipboard, says it is copied, and the focus stays on the button', async () => {
  const writeText = vi.fn(() => Promise.resolve())
  stubClipboard(writeText)
  const { main } = await open({ hfAccount: () => acct(pending()) })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const copy = copyOf(s)
  copy.focus()
  fireEvent.click(copy)
  await flush()
  expect(writeText).toHaveBeenCalledWith(CODE)
  expect(statusOf(s).textContent).toBe(en('hf-code-copied'))
  expect(document.activeElement).toBe(copy)
})

test('33 E2.5: a refused copy says so, selects the code and keeps the focus on the button', async () => {
  stubClipboard(() => Promise.reject(new Error('denied')))
  const { main } = await open({ hfAccount: () => acct(pending()) })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const copy = copyOf(s)
  copy.focus()
  fireEvent.click(copy)
  await flush()
  expect(statusOf(s).textContent).toBe(en('hf-code-copy-failed'))
  expect(
    window.getSelection()?.toString() ?? '',
    'the code is selected',
  ).toContain(CODE)
  expect(document.activeElement).toBe(copy)
})

test('33 E2.5: with no clipboard (plain HTTP) Copy code says the copy failed and selects the code', async () => {
  Reflect.deleteProperty(navigator, 'clipboard')
  const { main } = await open({ hfAccount: () => acct(pending()) })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(copyOf(s))
  expect(statusOf(s).textContent).toBe(en('hf-code-copy-failed'))
  expect(window.getSelection()?.toString() ?? '').toContain(CODE)
})

// ── 33 E2.6: the time left (fake clock) ───────────────────────────────────

test('33 E2.6: 900 seconds left says the code expires in 15 minutes, in a plain paragraph', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending({ expiresIn: 900 })) })
  const s = sec()
  const line = getText(panelOf(s), en('hf-code-minutes', '15'))
  expect(line.getAttribute('role'), 'no live region on the time').toBeNull()
  expect(line.getAttribute('aria-live')).toBeNull()
})

test('33 E2.6: 61 seconds left says 2 minutes: the minutes are rounded up above 60 seconds', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending({ expiresIn: 61 })) })
  getText(panelOf(sec()), en('hf-code-minutes', '2'))
})

test('33 E2.6: 60 seconds left says the code expires in less than a minute', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending({ expiresIn: 60 })) })
  getText(panelOf(sec()), en('hf-code-minute'))
})

test('33 E2.6: the time left counts down on the local clock; it says the minute words once, at the change, and then no more', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending({ expiresIn: 61 })) })
  const status = statusOf(sec())
  const changes = { n: 0 }
  const observer = new MutationObserver(() => {
    changes.n += 1
  })
  observer.observe(status, {
    childList: true,
    characterData: true,
    subtree: true,
  })
  await tick(1000)
  getText(panelOf(sec()), en('hf-code-minute'))
  expect(statusOf(sec()).textContent, 'the status says it once').toBe(
    en('hf-code-minute'),
  )
  const once = changes.n
  await tick(3000)
  observer.disconnect()
  expect(changes.n, 'no further announcement before the next answer').toBe(once)
})

test('33 E2.6: at zero the time is over, and the code and Cancel stay there, enabled, until the read says so', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending({ expiresIn: 2 })) })
  await tick(2000)
  getText(panelOf(sec()), en('hf-code-over'))
  expect(getText(panelOf(sec()), CODE)).toBeTruthy()
  expect(cancelOf(sec()).getAttribute('aria-disabled')).toBeNull()
})

test('33 E2.6: the time left is a plain paragraph: no role timer and no live region', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending({ expiresIn: 900 })) })
  expect(within(panelOf(sec())).queryByRole('timer')).toBeNull()
  const line = queryText(panelOf(sec()), en('hf-code-minutes', '15'))
  expect(line?.getAttribute('aria-live')).toBeNull()
})

// ── 33 E2.7: the polls (fake clock) ───────────────────────────────────────

test('33 E2.7: a pending flow is read again 5 seconds after the last read ended, not before', async () => {
  fakeClock()
  const bff = await openFake({ hfAccount: () => acct(pending()) })
  expect(bff.to('GET', '/api/hf/account').length).toBe(1)
  await tick(4999)
  expect(bff.to('GET', '/api/hf/account').length, 'not before 5 s').toBe(1)
  await tick(1)
  expect(bff.to('GET', '/api/hf/account').length, 'at 5 s').toBe(2)
})

test('33 E2.7: a section with no flow is not polled at all', async () => {
  fakeClock()
  const bff = await openFake({ hfAccount: () => acct(null) })
  await tick(20000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(1)
})

test('33 E2.7: an other-session flow is polled too', async () => {
  fakeClock()
  const bff = await openFake({ hfAccount: () => acct(OTHER) })
  await tick(5000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(2)
})

test('33 E2.7: never two reads in flight: a poll held for 30 seconds is the only one sent', async () => {
  fakeClock()
  const held = deferred()
  const bff = await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => held.promise,
    ),
  })
  await tick(5000)
  await tick(30000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(2)
  held.resolve(acct(pending()))
  await flush()
})

test('33 E2.7: a failed poll keeps what is shown and the polls go on', async () => {
  fakeClock()
  const bff = await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => reply(503, { key: 'client-unavailable', args: [] }),
      () => acct(pending()),
    ),
  })
  await tick(5000)
  expect(getText(panelOf(sec()), CODE)).toBeTruthy()
  await tick(5000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(3)
})

test('33 E2.7: coming back to the page (visibilitychange to visible) reads at once', async () => {
  fakeClock()
  const bff = await openFake({ hfAccount: () => acct(pending()) })
  Object.defineProperty(document, 'visibilityState', {
    value: 'visible',
    configurable: true,
  })
  document.dispatchEvent(new Event('visibilitychange'))
  await flush()
  expect(bff.to('GET', '/api/hf/account').length).toBe(2)
})

test('33 E2.7: going to the background (visibilitychange to hidden) sends no read', async () => {
  fakeClock()
  const bff = await openFake({ hfAccount: () => acct(pending()) })
  Object.defineProperty(document, 'visibilityState', {
    value: 'hidden',
    configurable: true,
  })
  document.dispatchEvent(new Event('visibilitychange'))
  await flush()
  expect(bff.to('GET', '/api/hf/account').length).toBe(1)
})

test('33 E2.7: the polls stop at unmount', async () => {
  fakeClock()
  const bff = await openFake({ hfAccount: () => acct(pending()) })
  cleanup()
  await tick(20000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(1)
})

test('33 E2.7: the polls stop at sign-out: a poll answered 401 leaves the sign-in page and no read follows', async () => {
  fakeClock()
  const bff = await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => reply(401, { key: 'session-required', args: [] }),
    ),
  })
  await tick(5000)
  const main = screen.getByRole('main')
  expect(
    within(main).queryByRole('region', { name: en('hf-title') }),
    'the section is gone with the session',
  ).toBeNull()
  await tick(20000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(2)
})

test('33 E2.7: a poll that shows no flow ends the polls', async () => {
  fakeClock()
  const bff = await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(null),
    ),
  })
  await tick(5000)
  await tick(20000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(2)
})

test('33 E2.7: an answer to a read sent before a Cancel is dropped: the panel does not come back', async () => {
  fakeClock()
  const stale = deferred()
  const bff = await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => stale.promise,
      () => acct(null),
    ),
  })
  await tick(5000)
  fireEvent.click(cancelOf(sec()))
  await flush()
  stale.resolve(acct(pending()))
  await flush()
  expect(bff.to('DELETE', '/api/hf/account/flow').length).toBe(1)
  expect(
    within(sec()).queryByRole('group', { name: en('hf-wait-title') }),
    'the stale pending answer is dropped',
  ).toBeNull()
})

test('33 E2.7: a poll never moves the focus: the focus stays on Copy code while the answer changes', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(pending({ expiresIn: 800 })),
    ),
  })
  const copy = copyOf(sec())
  copy.focus()
  await tick(5000)
  expect(document.activeElement, 'the focus stays on Copy code').toBe(copy)
})

test('33 E2.7: when the panel goes with the focus inside it, the focus goes to the section h2', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(null),
    ),
  })
  const cancel = cancelOf(sec())
  cancel.focus()
  await tick(5000)
  expect(document.activeElement).toBe(headingOf(sec()))
})

test('33 E2.7: when the panel goes with the focus outside it, the focus stays where it was', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(null),
    ),
  })
  const outside = screen.getByRole('main').querySelector('h1') as HTMLElement
  outside.focus()
  await tick(5000)
  expect(document.activeElement, 'the focus did not move').toBe(outside)
})

test('33 E2.7: an answer equal to the last one re-renders no focused control: the same nodes, the focus unchanged', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending()) })
  const copy = copyOf(sec())
  copy.focus()
  await tick(5000)
  expect(copyOf(sec()), 'the same node').toBe(copy)
  expect(document.activeElement).toBe(copy)
})

test('33 E2.7: the time left counts from the expiresIn of the last answer', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending({ expiresIn: 900 })),
      () => acct(pending({ expiresIn: 300 })),
    ),
  })
  await tick(5000)
  getText(panelOf(sec()), en('hf-code-minutes', '5'))
})

// ── 33 E2.8: how a poll that ends the flow says so ────────────────────────

test('33 E2.8: a poll that finds the account connected with no flow says it is connected, and the section shows Connected', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(null, { state: 'ok', account: 'alice', connected: true }),
    ),
  })
  await tick(5000)
  expect(statusOf(sec()).textContent).toBe(en('hf-now-connected'))
  getText(sec(), en('hf-connected', 'alice'))
})

test('33 E2.8: a poll that finds an own flow ended with hf-flow-denied says the denied words in the status', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(ended('denied', 'hf-flow-denied')),
    ),
  })
  await tick(5000)
  expect(statusOf(sec()).textContent).toBe(en('api-hf-flow-denied'))
})

test('33 E2.8: an ended own flow with an unknown key says the generic failed words', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(ended('failed', 'hf-no-such-key')),
    ),
  })
  await tick(5000)
  expect(statusOf(sec()).textContent).toBe(en('api-hf-flow-failed'))
})

test('33 E2.8: a poll that finds no flow and no account connected says the flow ended', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(null),
    ),
  })
  await tick(5000)
  expect(statusOf(sec()).textContent).toBe(en('api-hf-flow-ended'))
})

test('33 E2.8: another session’s flow that ends says nothing in the status', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(OTHER),
      () => acct(null),
    ),
  })
  await tick(5000)
  expect(statusOf(sec()).textContent).toBe('')
})

test('33 E2.8: an own flow that ended before the arrival shows its words as a paragraph, not in the status, and Connect is back', async () => {
  const { main } = await open({
    hfAccount: () => acct(ended('expired', 'hf-flow-expired')),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  getText(s, en('api-hf-flow-expired'))
  expect(statusOf(s).textContent).toBe('')
  expect(connectOf(s)).toBeTruthy()
})

// ── 33 E2.9: the Cancel ───────────────────────────────────────────────────

test('33 E2.9: Cancel sends the DELETE of the flow; while it runs the status says cancelling, Cancel is inert and a second press sends nothing', async () => {
  const d = deferred()
  const { bff, main } = await open({
    hfAccount: () => acct(pending()),
    hfCancel: () => d.promise,
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(cancelOf(s))
  fireEvent.click(cancelOf(s))
  expect(bff.to('DELETE', '/api/hf/account/flow').length).toBe(1)
  expect(cancelOf(s).getAttribute('aria-disabled')).toBe('true')
  expect(statusOf(s).textContent).toBe(en('hf-cancelling'))
  d.resolve(reply(204))
  await flush()
})

test('33 E2.9: a 204 closes the panel, says the cancelled words, reads again, and moves the focus to Connect', async () => {
  const { bff, main, rerender } = await open({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(null),
    ),
    hfCancel: () => reply(204),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  cancelOf(s).focus()
  fireEvent.click(cancelOf(s))
  await within(s).findByRole('button', { name: en('hf-connect') })
  expect(statusOf(s).textContent).toBe(en('hf-cancelled'))
  expect(bff.to('GET', '/api/hf/account').length, 'the re-read').toBe(2)
  await settled(rerender, () =>
    expect(document.activeElement).toBe(connectOf(s)),
  )
  expect(
    within(s).queryByRole('group', { name: en('hf-wait-title') }),
  ).toBeNull()
})

test('33 E2.9: with no Connect button after a cancel the focus goes to the section h2', async () => {
  const { main, rerender } = await open({
    hfAccount: seq(
      () => acct(pending(), { configured: false }),
      () => acct(null, { configured: false }),
    ),
    hfCancel: () => reply(204),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(cancelOf(s))
  await within(s).findByText(en('hf-not-configured'))
  await settled(rerender, () =>
    expect(document.activeElement).toBe(headingOf(s)),
  )
})

test('33 E2.9: when the re-read after a cancel says the account is connected, the connected words replace the cancelled words', async () => {
  const { main } = await open({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(null, { state: 'ok', account: 'alice', connected: true }),
    ),
    hfCancel: () => reply(204),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(cancelOf(s))
  await within(s).findByText(en('hf-now-connected'))
  expect(statusOf(s).textContent).toBe(en('hf-now-connected'))
})

test('33 E2.9: a 409 hf-flow-running on Cancel re-reads and says the running words in the status', async () => {
  const { bff, main } = await open({
    hfAccount: () => acct(pending()),
    hfCancel: () => reply(409, { key: 'hf-flow-running', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(cancelOf(s))
  await within(s).findByText(en('api-hf-flow-running'))
  expect(statusOf(s).textContent).toBe(en('api-hf-flow-running'))
  expect(bff.to('GET', '/api/hf/account').length).toBe(2)
})

test('33 E2.9: any other refusal of Cancel shows the request-failed words in an alert, and the panel stays', async () => {
  const { main } = await open({
    hfAccount: () => acct(pending()),
    hfCancel: () => reply(500, { key: 'hf-no-such-key', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(cancelOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(en('request-failed'))
  expect(getText(panelOf(s), CODE)).toBeTruthy()
})

test('33 E2.9: a Cancel whose request fails at the network shows the request-failed words in an alert, and the panel stays', async () => {
  const { main } = await open({
    hfAccount: () => acct(pending()),
    hfCancel: () => Promise.reject(new TypeError('network down')),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(cancelOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(en('request-failed'))
  expect(getText(panelOf(s), CODE)).toBeTruthy()
})

// ── 33 E2.10: another session's flow ──────────────────────────────────────

test('33 E2.10: another session flow shows its words, no Connect, no code and no address, and is polled', async () => {
  fakeClock()
  const bff = await openFake({ hfAccount: () => acct(OTHER) })
  const s = sec()
  getText(s, en('hf-flow-other'))
  expect(
    within(s).queryByRole('button', { name: en('hf-connect') }),
    'no Connect',
  ).toBeNull()
  expect(s.querySelector('strong'), 'no code').toBeNull()
  expect(within(s).queryByRole('link'), 'no address').toBeNull()
  await tick(5000)
  expect(bff.to('GET', '/api/hf/account').length).toBe(2)
})

test('33 E2.10: another session flow with a connected account shows the facts and Disconnect', async () => {
  const { main } = await open({
    hfAccount: () =>
      acct(OTHER, { state: 'ok', account: 'alice', connected: true }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  getText(s, en('hf-flow-other'))
  getText(s, en('hf-connected', 'alice'))
  expect(
    within(s).getByRole('button', { name: en('hf-disconnect') }),
  ).toBeTruthy()
})

// ── 33 E2.11: the panel's box (its wrapping is the UX check's) ───────────

test('33 E2.11: the panel is a bordered box: its own hf-wait class and no confirm-group', async () => {
  const { main } = await open({ hfAccount: () => acct(pending()) })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  expect(panel.classList.contains('hf-wait')).toBe(true)
  expect(panel.classList.contains('confirm-group'), 'no confirm-group').toBe(
    false,
  )
})

test('33 E2.16: the code and Copy code are one span.hf-code on a line of their own', async () => {
  const { main } = await open({ hfAccount: () => acct(pending()) })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const panel = await within(s).findByRole('group', {
    name: en('hf-wait-title'),
  })
  const row = panel.querySelector('span.hf-code') as HTMLElement | null
  expect(row, 'the code row').not.toBeNull()
  expect(within(row!).getByText(CODE).tagName).toBe('STRONG')
  expect(within(row!).getByRole('button', { name: en('hf-code-copy') })).toBe(
    copyOf(s),
  )
})

test('33 E2.11: the code is text, not an image, so it can be pasted', async () => {
  const { main } = await open({ hfAccount: () => acct(pending()) })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  const code = within(panelOf(s)).getByText(CODE)
  expect(code.querySelector('img, svg'), 'no image in the code').toBeNull()
  expect(code.textContent).toBe(CODE)
})

test('33 E1.12 (E2 check): the disconnect words stay over the none read and go at the next connected read', async () => {
  const { main } = await open({
    hfAccount: seq(
      () => acct(null, { state: 'ok', account: 'alice', connected: true }),
      () => acct(null),
      () => acct(null, { state: 'ok', account: 'alice', connected: true }),
    ),
    hfDisconnect: () => reply(200, { revoked: false }),
    hfConnect: () => reply(409, { key: 'hf-flow-running', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(within(s).getByRole('button', { name: en('hf-disconnect') }))
  const group = await within(s).findByRole('group')
  fireEvent.click(
    within(group).getByRole('button', { name: en('hf-disconnect') }),
  )
  await within(s).findByRole('button', { name: en('hf-connect') })
  expect(statusOf(s).textContent, 'the none read keeps the words').toBe(
    en('hf-disconnected-not-revoked'),
  )
  fireEvent.click(connectOf(s))
  await waitFor(() => getText(s, en('hf-connected', 'alice')))
  expect(statusOf(s).textContent, 'a connected read clears them').toBe('')
})

// ── A minute announcement survives a poll ────────────────────────────────

test('33 E2.6: the minute words stay in the status when a poll lands', async () => {
  fakeClock()
  const bff = await openFake({
    hfAccount: seq(
      () => acct(pending({ expiresIn: 61 })),
      () => acct(pending({ expiresIn: 56 })),
    ),
  })
  await tick(1000)
  expect(statusOf(sec()).textContent).toBe(en('hf-code-minute'))
  await tick(4000)
  expect(bff.to('GET', '/api/hf/account').length, 'the poll landed').toBe(2)
  expect(statusOf(sec()).textContent, 'the poll keeps the announcement').toBe(
    en('hf-code-minute'),
  )
})

// ── Confirm and flow ends: no confirm comes back, the focus does not move ──

test('33 E2.6 review: a confirm open in expired, then Connect again (202), then a poll ends the flow: no confirm, the focus does not move', async () => {
  fakeClock()
  const bff = await openFake({
    hfAccount: seq(
      () =>
        acct(null, { state: 'expired', account: 'alice', connected: false }),
      () =>
        acct(null, { state: 'expired', account: 'alice', connected: false }),
    ),
    hfConnect: () => reply(202, pending()),
  })
  fireEvent.click(
    within(sec()).getByRole('button', { name: en('hf-disconnect') }),
  )
  expect(
    queryText(sec(), en('hf-disconnect-ask')),
    'the confirm opens',
  ).not.toBeNull()
  fireEvent.click(connectAgainOf(sec()))
  await flush()
  const outside = screen.getByRole('main').querySelector('h1') as HTMLElement
  outside.focus()
  await tick(5000)
  expect(bff.to('GET', '/api/hf/account').length, 'the poll read').toBe(2)
  expect(
    queryText(sec(), en('hf-disconnect-ask')),
    'no confirm after the flow ends',
  ).toBeNull()
  expect(document.activeElement, 'the focus did not move').toBe(outside)
})

test('33 E2.6 review: a poll that reads no account (none) closes a confirm open over another session’s flow, and moves no focus', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(OTHER, { state: 'ok', account: 'alice', connected: true }),
      () => acct(null),
    ),
  })
  fireEvent.click(
    within(sec()).getByRole('button', { name: en('hf-disconnect') }),
  )
  expect(queryText(sec(), en('hf-disconnect-ask'))).not.toBeNull()
  const outside = screen.getByRole('main').querySelector('h1') as HTMLElement
  outside.focus()
  await tick(5000)
  expect(
    queryText(sec(), en('hf-disconnect-ask')),
    'no confirm once the read shows no account',
  ).toBeNull()
  expect(document.activeElement, 'the focus did not move').toBe(outside)
})

test('33 E2.1 review: the page Read again brings this session’s pending flow while a confirm is open: the confirm closes and the focus goes to the h2 (E1.10, E1.11)', async () => {
  fakeClock()
  const bff = await openFake({
    hfAccount: seq(
      () =>
        acct(null, { state: 'expired', account: 'alice', connected: false }),
      () => acct(pending()),
    ),
  })
  fireEvent.click(
    within(sec()).getByRole('button', { name: en('hf-disconnect') }),
  )
  const confirm = within(sec()).getByRole('group')
  within(confirm)
    .getByRole('button', { name: en('hf-cancel') })
    .focus()
  const pageRead = within(screen.getByRole('main'))
    .getAllByRole('button', { name: en('read-again') })
    .find((b) => !sec().contains(b))
  expect(pageRead, 'the page Read again').toBeDefined()
  fireEvent.click(pageRead!)
  await flush(10)
  expect(bff.to('GET', '/api/hf/account').length, 'the Read again read').toBe(2)
  expect(
    queryText(sec(), en('hf-disconnect-ask')),
    'the confirm is closed',
  ).toBeNull()
  expect(document.activeElement, 'the focus goes to the h2').toBe(
    headingOf(sec()),
  )
})

test('33 E2.10 review: the page Read again brings this session’s pending flow while Disconnect has the focus: Disconnect goes, the focus goes to the h2', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () =>
        acct(null, { state: 'expired', account: 'alice', connected: false }),
      () => acct(pending()),
    ),
  })
  const disconnect = within(sec()).getByRole('button', {
    name: en('hf-disconnect'),
  })
  disconnect.focus()
  const pageRead = within(screen.getByRole('main'))
    .getAllByRole('button', { name: en('read-again') })
    .find((b) => !sec().contains(b))
  expect(pageRead, 'the page Read again').toBeDefined()
  fireEvent.click(pageRead!)
  await flush(10)
  expect(
    within(sec()).queryByRole('button', { name: en('hf-disconnect') }),
    'no Disconnect while the flow is pending',
  ).toBeNull()
  expect(document.activeElement, 'the focus goes to the h2').toBe(
    headingOf(sec()),
  )
})

test('33 E2.12 review: the status keeps the 409 words while the other flow shows, and a poll that finds it gone empties the status', async () => {
  fakeClock()
  const bff = await openFake({
    hfAccount: seq(
      () => acct(null),
      () => acct(OTHER),
      () => acct(null),
    ),
    hfConnect: () => reply(409, { key: 'hf-flow-running', args: [] }),
  })
  fireEvent.click(connectOf(sec()))
  await flush(10)
  expect(statusOf(sec()).textContent).toBe(en('api-hf-flow-running'))
  await tick(5000)
  expect(bff.to('GET', '/api/hf/account').length, 'the poll read').toBe(3)
  expect(
    statusOf(sec()).textContent,
    'the poll that finds it gone empties the status',
  ).toBe('')
})

test('33 E2.13 review: a read that shows this session’s pending flow while a confirm has the focus on Cancel closes the confirm and moves the focus to the h2', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () =>
        acct(null, { state: 'expired', account: 'alice', connected: false }),
      () =>
        acct(pending(), {
          state: 'expired',
          account: 'alice',
          connected: false,
        }),
    ),
  })
  fireEvent.click(
    within(sec()).getByRole('button', { name: en('hf-disconnect') }),
  )
  const cancel = within(within(sec()).getByRole('group')).getByRole('button', {
    name: en('hf-cancel'),
  })
  cancel.focus()
  const pageRead = within(screen.getByRole('main'))
    .getAllByRole('button', { name: en('read-again') })
    .find((b) => !sec().contains(b))
  expect(pageRead, 'the page Read again').toBeDefined()
  fireEvent.click(pageRead!)
  await flush(10)
  expect(
    queryText(sec(), en('hf-disconnect-ask')),
    'the confirm is closed',
  ).toBeNull()
  expect(document.activeElement, 'the focus goes to the h2').toBe(
    headingOf(sec()),
  )
})

// ── A code already in its last minute on arrival says nothing ─────────────

test('33 E2.6 review: a page that opens with the code in its last minute says nothing in the status', async () => {
  fakeClock()
  await openFake({ hfAccount: () => acct(pending({ expiresIn: 30 })) })
  getText(panelOf(sec()), en('hf-code-minute'))
  await tick(2000)
  getText(panelOf(sec()), en('hf-code-minute'))
  expect(statusOf(sec()).textContent, 'the status is silent on arrival').toBe(
    '',
  )
})

// ── 33 E2.13 to E2.15: a read that removes the focused control, the ended words ──

/** The page's own Read again (NodePage), outside the section. */
function pageReadAgain(): HTMLElement {
  const found = within(screen.getByRole('main'))
    .getAllByRole('button', { name: en('read-again') })
    .find((b) => !sec().contains(b))
  expect(found, 'the page Read again').toBeDefined()
  return found!
}

test('33 E2.13: a poll whose read removes Disconnect while it has the focus moves the focus to the h2', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(OTHER, { state: 'ok', account: 'alice', connected: true }),
      () => acct(null),
    ),
  })
  const disconnect = within(sec()).getByRole('button', {
    name: en('hf-disconnect'),
  })
  disconnect.focus()
  await tick(5000)
  expect(
    within(sec()).queryByRole('button', { name: en('hf-disconnect') }),
  ).toBeNull()
  expect(document.activeElement, 'the focus goes to the h2').toBe(
    headingOf(sec()),
  )
})

test('33 E2.13: a read that keeps the focused Disconnect keeps its DOM node and the focus', async () => {
  fakeClock()
  await openFake({
    hfAccount: () =>
      acct(null, { state: 'expired', account: 'alice', connected: false }),
  })
  const disconnect = within(sec()).getByRole('button', {
    name: en('hf-disconnect'),
  })
  disconnect.focus()
  fireEvent.click(pageReadAgain())
  await flush(10)
  expect(
    within(sec()).getByRole('button', { name: en('hf-disconnect') }),
    'the same node',
  ).toBe(disconnect)
  expect(document.activeElement).toBe(disconnect)
})

test('33 E2.14: a read that shows an ended flow again while the status holds its words adds no paragraph: the words are said once', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(ended('denied', 'hf-flow-denied')),
      () => acct(ended('denied', 'hf-flow-denied')),
    ),
  })
  await tick(5000)
  expect(statusOf(sec()).textContent).toBe(en('api-hf-flow-denied'))
  fireEvent.click(pageReadAgain())
  await flush(10)
  expect(
    within(sec()).queryAllByText(en('api-hf-flow-denied')),
    'the words once, in the status',
  ).toHaveLength(1)
})

test('33 E2.14: with state ok an ended flow is never shown', async () => {
  fakeClock()
  await openFake({
    hfAccount: () =>
      acct(ended('denied', 'hf-flow-denied'), {
        state: 'ok',
        account: 'alice',
        connected: true,
      }),
  })
  expect(
    within(sec()).queryAllByText(en('api-hf-flow-denied')),
    'the words are not shown',
  ).toHaveLength(0)
})

test('33 E2.14: a press of Connect again drops the arrival paragraph of an ended flow', async () => {
  const { main } = await open({
    hfAccount: () =>
      acct(ended('expired', 'hf-flow-expired'), {
        state: 'expired',
        account: 'alice',
        connected: false,
      }),
    hfConnect: () => reply(202, HF_FLOW),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  getText(s, en('api-hf-flow-expired'))
  fireEvent.click(connectAgainOf(s))
  await within(s).findByRole('group', { name: en('hf-wait-title') })
  expect(
    within(s).queryAllByText(en('api-hf-flow-expired')),
    'the paragraph is gone',
  ).toHaveLength(0)
})

test('33 E2.15: a press refused hf-tool-missing shows the api-hf-tool-missing words in an alert', async () => {
  const { main } = await open({
    hfAccount: () => acct(null),
    hfConnect: () => reply(503, { key: 'hf-tool-missing', args: [] }),
  })
  const s = await within(main).findByRole('region', { name: en('hf-title') })
  fireEvent.click(connectOf(s))
  await within(s).findByRole('alert')
  expect(within(s).getByRole('alert').textContent).toBe(
    en('api-hf-tool-missing'),
  )
})

test('33 E2.15: an ended flow with the key hf-tool-missing says the api-hf-tool-missing words', async () => {
  fakeClock()
  await openFake({
    hfAccount: seq(
      () => acct(pending()),
      () => acct(ended('failed', 'hf-tool-missing')),
    ),
  })
  await tick(5000)
  expect(statusOf(sec()).textContent).toBe(en('api-hf-tool-missing'))
})
