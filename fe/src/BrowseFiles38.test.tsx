// Brief 38 (fe/briefs/38-file-pickers.md), slice 38B: the Browse dialog on the
// main model file field, on both hosts (the New model profile form and the
// model profile page's Assets card). 38 B.12 is the designer's review; its
// dialog states are `model-browse` and `model-profile-browse` of fe/ux/check.js.
// The new texts are the brief's section 4 English, written as literals here (the
// strings file is the coder's): a pin that read them through the file would be
// a tautology.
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
  deferred,
  en,
  fakeBff,
  modelFilesBody,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelFileRow,
} from './test/bff.ts'

const T = {
  browse: 'Browse files for Model file',
  title: 'Choose the model file',
  filter: 'Filter',
  showAll: 'Show every .gguf file',
  top: 'Top of the models folder',
  pickOne: 'Pick a file, then Choose.',
  choose: 'Choose',
  cancel: 'Cancel',
}

const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const OTHER = `${MODELS_DIR}/gemma/gemma-3-12b-it-Q4_K_M.gguf`
const OUTSIDE = '/elsewhere/odd-model.gguf'
const ID = 'Qwen3-27B'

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

type Bff = ReturnType<typeof fakeBff>
type Opened = { bff: Bff; root: HTMLElement; main: HTMLElement }
type Host = {
  name: string
  open: (options?: BffOptions, saved?: string) => Promise<Opened>
  /** What the host sends for a change: the create or the save. */
  sent: (bff: Bff) => unknown[]
  changed: (o: Opened) => boolean
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

const folderReads = (bff: Bff) => bff.to('GET', '/api/node/model-files')

const create: Host = {
  name: 'create form',
  async open(options = {}) {
    startAt('#/profiles/model')
    const bff = fakeBff(options)
    render(<App />)
    const main = screen.getByRole('main')
    await within(main).findByRole('table', { name: en('model-profiles-title') })
    press(within(main).getByRole('button', { name: en('model-profiles-new') }))
    const root = await within(main).findByRole('form', {
      name: en('model-profiles-new-title'),
    })
    return { bff, root, main }
  },
  sent: (bff) => bff.to('POST', '/api/profiles/model'),
  changed: () => true,
}

const assets: Host = {
  name: 'Assets card',
  async open(options = {}, saved = OUTSIDE) {
    startAt(`#/profiles/model/${ID}`)
    localStorage.setItem('pai-cards:model-profile', '[]')
    const bff = fakeBff({
      modelProfile: () =>
        reply(200, modelProfileDoc({ model: saved }, { revision: 'r1' })),
      ...options,
    })
    render(<App />)
    const main = screen.getByRole('main')
    await within(main).findByRole('heading', { level: 1, name: ID })
    await waitFor(() =>
      expect(
        document.getElementById('model-profile-assets-body'),
      ).not.toBeNull(),
    )
    return {
      bff,
      root: document.getElementById('model-profile-assets-body')!,
      main,
    }
  },
  sent: (bff) => bff.to('PUT', `/api/profiles/model/${ID}`),
  changed: (o) =>
    within(o.main)
      .getByRole('button', { name: en('save-button') })
      .getAttribute('aria-disabled') !== 'true',
}

const HOSTS = [create, assets]

const browseButton = (root: HTMLElement) =>
  within(root).getByRole('button', { name: T.browse })
const fileBox = (root: HTMLElement) =>
  within(root).getByRole('combobox', {
    name: en('model-profile-model-file'),
  }) as HTMLInputElement
const dlg = () => screen.getByRole('dialog', { name: T.title })
const radios = (d: HTMLElement) =>
  within(d).getAllByRole('radio') as HTMLInputElement[]
const radioNames = (d: HTMLElement) =>
  radios(d).map((r) => r.labels?.[0]?.textContent?.trim())
const filterBox = (d: HTMLElement) =>
  within(d).getByRole('searchbox', { name: T.filter }) as HTMLInputElement
const chooseBtn = (d: HTMLElement) =>
  within(d).getByRole('button', { name: T.choose })

/** The folder read landed (the field's own read), then Browse pressed. */
async function openBrowse(h: Host, options?: BffOptions, saved?: string) {
  const o = await h.open(options, saved)
  await waitFor(() => expect(folderReads(o.bff)).toHaveLength(1))
  await flush()
  press(browseButton(o.root))
  await screen.findByRole('dialog', { name: T.title })
  return { ...o, d: dlg() }
}

function row(rel: string, size: number, shards = 1): ModelFileRow {
  return {
    path: `${MODELS_DIR}/${rel}`,
    size,
    shards,
    category: rel.includes('/') ? rel.split('/')[0]! : null,
  }
}

function pickRadio(d: HTMLElement, name: RegExp) {
  press(within(d).getByRole('radio', { name }))
}

for (const h of HOSTS) {
  test(`38 B.1: the ${h.name} file choice has a button named "${T.browse}" after the combobox, opening a modal dialog "${T.title}" rendered in document.body`, async () => {
    const o = await h.open()
    const box = fileBox(o.root)
    const b = browseButton(o.root)
    expect(
      box.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING,
      'after the combobox',
    ).toBeTruthy()
    expect(b.textContent).toContain('Browse')
    expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
    await waitFor(() => expect(folderReads(o.bff)).toHaveLength(1))
    press(b)
    const d = await screen.findByRole('dialog', { name: T.title })
    expect(dialogs.opened, 'opened with showModal()').toContain(d)
    expect(d.parentElement, 'portalled into body').toBe(document.body)
    expect(d.querySelector('h2')?.textContent).toBe(T.title)
  })

  test(`38 B.2: the ${h.name} dialog groups the offered files in one fieldset per folder, Top first, files by name, a split model once`, async () => {
    const { d } = await openBrowse(h)
    const files = within(d).getByRole('group', { name: 'Files' })
    const inner = [...files.querySelectorAll('fieldset')]
    const legends = inner.map((f) => f.querySelector('legend')?.textContent)
    // The fixture's top-level file is the projector, which model kind hides.
    expect(legends).toEqual(['deepseek', 'gemma', 'models', 'qwen', 'tiny'])
    expect(radioNames(d)).toEqual([
      'DeepSeek-R1-Q4_K_M.gguf, 4.7 GiB, 4 parts',
      'gemma-3-12b-it-Q4_K_M.gguf, 7.5 GiB',
      'plain-model.gguf, 2.8 GiB',
      'Qwen3-27B-Q8_0.gguf, 16.2 GiB',
      'qwen2.5-coder-7b-q5_k_m.gguf, 4.9 GiB',
      'tiny-openai-f16.gguf, 50 MiB',
    ])
  })

  test(`38 B.2: the ${h.name} Top legend comes first when a file sits in the folder itself`, async () => {
    const { d } = await openBrowse(h, {
      modelFiles: [row('zeta/z.gguf', 1e9), row('top.gguf', 2e9)],
    })
    const legends = [...d.querySelectorAll('fieldset fieldset legend')].map(
      (l) => l.textContent,
    )
    expect(legends).toEqual([T.top, 'zeta'])
  })

  test(`38 B.3: the ${h.name} dialog focuses Filter; typing narrows by the path under dir, case aside, and the status counts`, async () => {
    const { d } = await openBrowse(h)
    expect(document.activeElement).toBe(filterBox(d))
    const status = () => d.querySelector('[role="status"]')?.textContent
    await waitFor(() => expect(status()).toContain('6 files.'))
    fireEvent.change(filterBox(d), { target: { value: 'QWEN' } })
    await waitFor(() => expect(radios(d)).toHaveLength(2))
    expect(status()).toContain('2 files.')
    fireEvent.change(filterBox(d), { target: { value: 'tiny/tiny-openai' } })
    await waitFor(() => expect(radios(d)).toHaveLength(1))
    expect(status()).toContain('1 file.')
    fireEvent.change(filterBox(d), { target: { value: 'zzz' } })
    await waitFor(() =>
      expect(within(d).queryAllByRole('radio')).toHaveLength(0),
    )
    expect(status()).toContain('No file matches the filter.')
  })

  test(`38 B.3: the ${h.name} dialog shows at most 200 rows and says how many there are`, async () => {
    const many = Array.from({ length: 250 }, (_, i) =>
      row(`pool/m${String(i).padStart(3, '0')}.gguf`, 1e9),
    )
    const { d } = await openBrowse(h, { modelFiles: many })
    await waitFor(() => expect(radios(d)).toHaveLength(200))
    expect(d.querySelector('[role="status"]')?.textContent).toContain(
      'Showing 200 of 250 files: type part of the name to narrow the list.',
    )
  })

  test(`38 B.4: the ${h.name} Show every .gguf file lists the hidden files and unchecking hides them again`, async () => {
    const { d } = await openBrowse(h)
    const all = within(d).getByRole('checkbox', { name: T.showAll })
    expect((all as HTMLInputElement).checked).toBe(false)
    expect(radioNames(d).join('|')).not.toContain('mmproj')
    press(all)
    await waitFor(() => expect(radios(d)).toHaveLength(12))
    const names = radioNames(d).join('|')
    for (const hidden of [
      'mmproj',
      'imatrix',
      'mtp-draft',
      'eagle3',
      'dflash',
      'dspark',
    ])
      expect(names, hidden).toContain(hidden)
    press(all)
    await waitFor(() => expect(radios(d)).toHaveLength(6))
  })

  test(`38 B.5: the ${h.name} dialog opens with no pick: Choose is aria-disabled, pressing it does nothing and the status says to pick`, async () => {
    const { d } = await openBrowse(h)
    expect(radios(d).filter((r) => r.checked)).toHaveLength(0)
    expect(chooseBtn(d).getAttribute('aria-disabled')).toBe('true')
    expect(d.querySelector('[role="status"]')?.textContent).toContain(T.pickOne)
    press(chooseBtn(d))
    await flush()
    expect(screen.queryByRole('dialog', { name: T.title })).not.toBeNull()
    expect(d.hasAttribute('open')).toBe(true)
  })

  test(`38 B.6: the ${h.name} Choose sets the combobox to the file, closes, focuses Browse and says it is picked`, async () => {
    const { bff, root, main, d } = await openBrowse(h)
    pickRadio(d, /^gemma-3-12b/)
    expect(fileBox(root).value, 'nothing changes before Choose').not.toBe(OTHER)
    press(chooseBtn(d))
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: T.title })).toBeNull(),
    )
    expect(fileBox(root).value).toBe(OTHER)
    expect(document.activeElement).toBe(browseButton(root))
    const lines = [...root.querySelectorAll('[role="status"]')].map(
      (s) => s.textContent ?? '',
    )
    expect(
      lines.some((l) => /gemma-3-12b-it-Q4_K_M\.gguf picked\./.test(l)),
    ).toBe(true)
    expect(h.changed({ bff, root, main })).toBe(true)
    if (h === create) {
      fireEvent.change(
        within(root).getByRole('textbox', { name: en('model-profile-name') }),
        {
          target: { value: 'New-Model' },
        },
      )
      press(within(root).getByRole('button', { name: en('create-button') }))
      await waitFor(() => expect(h.sent(bff)).toHaveLength(1))
      expect(
        (h.sent(bff)[0] as unknown as { body: { values: { model: string } } })
          .body.values.model,
      ).toBe(OTHER)
    } else {
      press(within(main).getByRole('button', { name: en('save-button') }))
      await waitFor(() => expect(h.sent(bff)).toHaveLength(1))
      expect(JSON.stringify(h.sent(bff)[0])).toContain(OTHER)
    }
  })

  test(`38 B.7: the ${h.name} Cancel and Escape close the dialog with the field unchanged and the focus on Browse`, async () => {
    const { root, d } = await openBrowse(h)
    const before = fileBox(root).value
    pickRadio(d, /^gemma-3-12b/)
    press(within(d).getByRole('button', { name: T.cancel }))
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: T.title })).toBeNull(),
    )
    expect(fileBox(root).value).toBe(before)
    expect(document.activeElement).toBe(browseButton(root))
    press(browseButton(root))
    const d2 = await screen.findByRole('dialog', { name: T.title })
    fireEvent.keyDown(d2, { key: 'Escape', code: 'Escape' })
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: T.title })).toBeNull(),
    )
    expect(fileBox(root).value).toBe(before)
    expect(document.activeElement).toBe(browseButton(root))
  })

  test(`38 B.8: the ${h.name} folder is read once for the field and the dialog: opening Browse sends no request`, async () => {
    const o = await h.open()
    await waitFor(() => expect(folderReads(o.bff)).toHaveLength(1))
    await flush()
    const all = o.bff.calls.length
    press(browseButton(o.root))
    await screen.findByRole('dialog', { name: T.title })
    await flush()
    expect(o.bff.calls).toHaveLength(all)
    expect(folderReads(o.bff)).toHaveLength(1)
  })

  test(`38 B.9: the ${h.name} dialog shows the loading text while the folder is read`, async () => {
    const gate = deferred()
    const o = await h.open({ modelFiles: () => gate.promise })
    press(browseButton(o.root))
    const d = await screen.findByRole('dialog', { name: T.title })
    expect(d.textContent).toContain(en('model-files-loading'))
    await act(async () => gate.resolve(reply(200, modelFilesBody())))
    await waitFor(() => expect(radios(d).length).toBeGreaterThan(0))
    expect(d.textContent).not.toContain(en('model-files-loading'))
  })

  const FAILURES: [string, () => Response, string][] = [
    [
      'empty',
      () => reply(200, modelFilesBody([])),
      en('model-files-empty', MODELS_DIR),
    ],
    [
      'unreadable',
      () =>
        reply(
          200,
          modelFilesBody([], {
            error: { key: 'models-dir-unreadable', args: [MODELS_DIR] },
          }),
        ),
      en('model-files-unreadable', MODELS_DIR),
    ],
    [
      'failed',
      () => reply(503, { key: 'client-unavailable', args: [] }),
      en('model-files-failed'),
    ],
  ]
  for (const [what, first, text] of FAILURES) {
    test(`38 B.9: the ${h.name} dialog shows 22P's ${what} text with Read the folder again, which re-reads once and updates field and dialog`, async () => {
      let n = 0
      const { bff, root, d } = await openBrowse(h, {
        modelFiles: () => {
          n += 1
          return n === 1 ? first() : reply(200, modelFilesBody())
        },
      })
      expect(d.textContent).toContain(text)
      const retry = within(d).getByRole('button', {
        name: en('model-files-retry'),
      })
      press(retry)
      await waitFor(() => expect(folderReads(bff)).toHaveLength(2))
      await waitFor(() => expect(radios(d)).toHaveLength(6))
      expect(d.textContent).not.toContain(text)
      expect(
        root.textContent,
        'the field shows no failure either',
      ).not.toContain(text)
      await flush()
      expect(folderReads(bff), 'one re-read').toHaveLength(2)
    })
  }

  test(`38 B.9: the ${h.name} dialog says the folder was truncated after the count`, async () => {
    const { d } = await openBrowse(h, {
      modelFiles: () =>
        reply(200, modelFilesBody(undefined, { truncated: true })),
    })
    const s = d.querySelector('[role="status"]')?.textContent ?? ''
    expect(s).toContain('6 files.')
    expect(s).toContain(en('model-files-truncated'))
    expect(s.indexOf('6 files.')).toBeLessThan(
      s.indexOf(en('model-files-truncated')),
    )
  })

  test(`38 B.10: the ${h.name} 401 on Read again closes the dialog; the field shows session-ended-retry with Sign in focused`, async () => {
    let n = 0
    const { root, d } = await openBrowse(h, {
      modelFiles: () => {
        n += 1
        return n === 1
          ? reply(503, { key: 'client-unavailable', args: [] })
          : reply(401, { key: 'session-required', args: [] })
      },
    })
    press(within(d).getByRole('button', { name: en('model-files-retry') }))
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: T.title })).toBeNull(),
    )
    await within(root).findByText(en('session-ended-retry'))
    const signIn = within(root).getByRole('button', {
      name: en('session-sign-in'),
    })
    await waitFor(() => expect(document.activeElement).toBe(signIn))
  })

  test(`38 B.11: the ${h.name} Enter in Filter submits neither the dialog nor the host form`, async () => {
    const { bff, root, d } = await openBrowse(h)
    const f = filterBox(d)
    fireEvent.keyDown(f, { key: 'Enter', code: 'Enter' })
    // Enter in a form's field submits it: dispatch what a browser would, from
    // the filter, so it bubbles through the React tree to the host's form.
    fireEvent.submit(f)
    await flush()
    expect(h.sent(bff)).toHaveLength(0)
    expect(screen.queryByRole('dialog', { name: T.title })).not.toBeNull()
    expect(d.hasAttribute('open')).toBe(true)
    expect(fileBox(root).value).not.toBe(LISTED)
  })
}

test('38 B.5: on the Assets card the saved model the folder lists is checked on open and Choose is enabled', async () => {
  const { d } = await openBrowse(assets, undefined, LISTED)
  const checked = radios(d).filter((r) => r.checked)
  expect(checked.map((r) => r.labels?.[0]?.textContent)).toEqual([
    'Qwen3-27B-Q8_0.gguf, 16.2 GiB',
  ])
  expect(chooseBtn(d).getAttribute('aria-disabled')).not.toBe('true')
})

const NONE_OF_KIND =
  'No file in the models folder looks like one for this field. Show every .gguf file to pick another.'
const statusOf = (d: HTMLElement) =>
  d.querySelector('[role="status"]') as HTMLElement

test('38 B.12a: the outer Files fieldset sits directly in a div.browse-list, the list box', async () => {
  const { d } = await openBrowse(create)
  const files = within(d).getByRole('group', { name: 'Files' })
  expect(files.parentElement?.tagName).toBe('DIV')
  expect(files.parentElement?.classList.contains('browse-list')).toBe(true)
})

for (const h of HOSTS) {
  test(`38 B.3a: the ${h.name} dialog of a folder holding only projector files says none of the folder looks like one, not no match`, async () => {
    const { d } = await openBrowse(h, {
      modelFiles: [
        row('x-mmproj-BF16.gguf', 1e8),
        row('v/other-mmproj.gguf', 1e8),
      ],
    })
    expect(filterBox(d).value).toBe('')
    expect(
      (within(d).getByRole('checkbox', { name: T.showAll }) as HTMLInputElement)
        .checked,
    ).toBe(false)
    expect(within(d).queryAllByRole('radio')).toHaveLength(0)
    expect(statusOf(d).textContent).toContain(NONE_OF_KIND)
    expect(statusOf(d).textContent).not.toContain('No file matches the filter.')
  })

  test(`38 B.5a: the ${h.name} pick filtered out leaves Choose aria-disabled and does nothing; clearing the filter checks it again and Choose works`, async () => {
    const { root, d } = await openBrowse(h)
    const before = fileBox(root).value
    pickRadio(d, /^gemma-3-12b/)
    fireEvent.change(filterBox(d), { target: { value: 'qwen' } })
    await waitFor(() => expect(radios(d)).toHaveLength(2))
    expect(chooseBtn(d).getAttribute('aria-disabled')).toBe('true')
    press(chooseBtn(d))
    await flush()
    expect(screen.queryByRole('dialog', { name: T.title })).not.toBeNull()
    expect(fileBox(root).value).toBe(before)
    expect(statusOf(d).textContent?.endsWith(T.pickOne)).toBe(true)
    fireEvent.change(filterBox(d), { target: { value: '' } })
    await waitFor(() => expect(radios(d)).toHaveLength(6))
    expect(
      radios(d)
        .filter((r) => r.checked)
        .map((r) => r.labels?.[0]?.textContent),
    ).toEqual(['gemma-3-12b-it-Q4_K_M.gguf, 7.5 GiB'])
    expect(chooseBtn(d).getAttribute('aria-disabled')).not.toBe('true')
    press(chooseBtn(d))
    await waitFor(() => expect(fileBox(root).value).toBe(OTHER))
  })

  test(`38 B.5b: the ${h.name} pick beyond the 200 rows shown leaves Choose aria-disabled until the filter shows it again`, async () => {
    const many = Array.from({ length: 250 }, (_, i) =>
      row(`pool/m${String(i).padStart(3, '0')}.gguf`, 1e9),
    )
    const { root, d } = await openBrowse(h, { modelFiles: many })
    const before = fileBox(root).value
    fireEvent.change(filterBox(d), { target: { value: 'm240' } })
    await waitFor(() => expect(radios(d)).toHaveLength(1))
    press(radios(d)[0]!)
    fireEvent.change(filterBox(d), { target: { value: '' } })
    await waitFor(() => expect(radios(d)).toHaveLength(200))
    expect(chooseBtn(d).getAttribute('aria-disabled')).toBe('true')
    press(chooseBtn(d))
    await flush()
    expect(screen.queryByRole('dialog', { name: T.title })).not.toBeNull()
    expect(fileBox(root).value).toBe(before)
    expect(statusOf(d).textContent?.endsWith(T.pickOne)).toBe(true)
    fireEvent.change(filterBox(d), { target: { value: 'm240' } })
    await waitFor(() => expect(radios(d)).toHaveLength(1))
    expect(radios(d)[0]!.checked).toBe(true)
    expect(chooseBtn(d).getAttribute('aria-disabled')).not.toBe('true')
    press(chooseBtn(d))
    await waitFor(() =>
      expect(fileBox(root).value).toBe(`${MODELS_DIR}/pool/m240.gguf`),
    )
  })

  test(`38 B.5c: the ${h.name} Choose names the status line in aria-describedby while it is aria-disabled and has none once enabled`, async () => {
    const { d } = await openBrowse(h)
    const status = statusOf(d)
    expect(status.id, 'the status line has an id').not.toBe('')
    expect(chooseBtn(d).getAttribute('aria-disabled')).toBe('true')
    expect(chooseBtn(d).getAttribute('aria-describedby')).toBe(status.id)
    pickRadio(d, /^gemma-3-12b/)
    await waitFor(() =>
      expect(chooseBtn(d).getAttribute('aria-disabled')).not.toBe('true'),
    )
    expect(chooseBtn(d).hasAttribute('aria-describedby')).toBe(false)
  })
}
