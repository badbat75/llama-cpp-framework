// Brief 51 (fe/briefs/51-remove-held-source.md), slice CM7h-b, the reviewer's
// two gaps: (a) a pending Remove that a rebase (brief 41, CM7g: a 409 on Save
// reads the profile again) overtakes, and (b) both held keys with Remove then
// Discard. "51.n" is the brief's criterion n; the rebase is driven as
// Rebase41.test.tsx drives it, a 409 on the first save and a fresh read.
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
  MODELS_DIR,
  MODEL_FILES,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const URL_MODEL = 'https://example.test/model.gguf'
const DOCKER = 'ai/gemma3-1b'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
})

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** GET answers in order, the last one repeated. */
function reads(...answers: Array<() => Response>) {
  let n = 0
  return () => {
    const answer = answers[Math.min(n, answers.length - 1)]!
    n += 1
    return answer()
  }
}

/** Opens the page; `options` answers the reads and the saves. */
async function page(options: Parameters<typeof fakeBff>[0]) {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({ modelFiles: MODEL_FILES, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-assets-body')).not.toBeNull(),
  )
  await flush()
  return { bff, main }
}

const body = () => document.getElementById('model-profile-assets-body')!
const pickerBox = () =>
  within(body())
    .getByRole('combobox', { name: en('model-profile-model-file') })
    .closest('div.source-picker') as HTMLElement
const notice = () => pickerBox().querySelector<HTMLElement>('p.notice')
const removeFor = (key: string) =>
  within(body()).getByRole('button', {
    name: en('model-source-other-remove', key),
  })
const noRemove = () =>
  within(body()).queryByRole('button', { name: /^Remove / })
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const discardButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-discard') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'
const puts = (bff: ReturnType<typeof fakeBff>) =>
  bff.calls.filter((c) => c.method === 'PUT')
const sentValues = (bff: ReturnType<typeof fakeBff>, n: number) =>
  (puts(bff)[n - 1]!.body as { values: Record<string, unknown> }).values

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

// ── Gap 1: a rebase overtakes a pending Remove ──────────────────────────────

test('51.3 (rebase): a Remove pending when a 409 rebase lands leaves the box unmarked and sends no key for the gone model-url', async () => {
  const { bff, main } = await page({
    modelProfile: reads(
      // The read the page holds: the model saved, the download held.
      () =>
        reply(
          200,
          modelProfileDoc(
            { model: LISTED, 'model-url': URL_MODEL },
            { revision: 'r1' },
          ),
        ),
      // The read after the 409: a version saved meanwhile without the download.
      () => reply(200, modelProfileDoc({ model: LISTED }, { revision: 'r2' })),
    ),
    modelProfileSave: (_body, _id, n) =>
      n === 1
        ? reply(409, { key: 'model-profile-changed-elsewhere', args: [] })
        : reply(200, { revision: 'r3', running: false }),
  })
  press(removeFor('model-url'))
  expect(
    pickerBox().classList.contains('changed'),
    'marked by the Remove',
  ).toBe(true)
  // A top-k edit gives the Save a request to send.
  untickTopK()
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-k' }), {
    target: { value: '7' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(
    sentValues(bff, 1)['model-url'],
    'the first save removes it',
  ).toBeNull()
  await waitFor(() => expect(notice(), 'the rebase landed').toBeNull())
  await flush()
  expect(
    pickerBox().classList.contains('changed'),
    'not marked after the rebase',
  ).toBe(false)
  expect(noRemove(), 'no Remove for the gone key').toBeNull()
  // The next save sends the edit only: nothing for the gone key.
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect('model-url' in sentValues(bff, 2), 'the gone key is not sent').toBe(
    false,
  )
  expect('docker-repo' in sentValues(bff, 2), 'no docker-repo sent').toBe(false)
})

// ── Gap 2: both keys held, Remove then Discard ──────────────────────────────

test('51.5 (both held): Remove then Discard brings back both held keys and the page is clean (guard)', async () => {
  const { bff, main } = await page({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { model: '', 'model-url': URL_MODEL, 'docker-repo': DOCKER },
          { revision: 'r1' },
        ),
      ),
  })
  press(removeFor('model-url'))
  expect(isClean(main), 'dirty after Remove').toBe(false)
  press(discardButton(main))
  await flush()
  expect(isClean(main), 'clean after Discard').toBe(true)
  expect(pickerBox().classList.contains('changed'), 'unmarked').toBe(false)
  expect(notice(), 'the notice is back').not.toBeNull()
  removeFor('model-url')
  // Both keys are held again: a save with a top-k edit and no pick sends neither
  // key (their nulls come only from a pending Remove).
  untickTopK()
  fireEvent.change(within(main).getByRole('textbox', { name: 'Top-k' }), {
    target: { value: '7' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect('model-url' in sentValues(bff, 1), 'model-url not sent').toBe(false)
  expect('docker-repo' in sentValues(bff, 1), 'docker-repo not sent').toBe(
    false,
  )
})

/** 108e.4b: a ticked Top-k draws its default words, no input: untick it first. */
function untickTopK() {
  const box = document.getElementById(
    'model-profile-top-k-box',
  ) as HTMLInputElement | null
  if (box?.checked) fireEvent.click(box)
}
