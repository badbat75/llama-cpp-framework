// Brief 99 (S8d6a, fe/briefs/99-strata-prepare.md): the fixtures and the openers the
// three prepare suites share. The scan is GET /api/strata/scan?profile=<id> and the
// start POST /api/strata/prepare (fe/briefs/api-contract.md); their routes are the
// harness's `strataScan` and `strataPrepare` options (bff.ts).
import { fireEvent, render, screen, within } from '@testing-library/react'
import App from '../App.tsx'
import { instanceProfileHref, modelProfileHref } from '../route.ts'
import {
  ENGINES_ONE,
  ENGINES_TWO,
  en,
  fakeBff,
  modelProfileDoc,
  MODEL_PROFILE_ID,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './bff.ts'

/** The Strata instance profile of the Add form, and its server profile. */
export const PROFILE = 'strata-ip'
export const SERVER = 'strata-edge'
/** A Strata model profile no instance profile lists yet (group 1 of the Add form). */
export const READY = 'strata-a'
/** Two llama.cpp model profiles (group 2): one named, one unnamed (its id shows). */
export const LLAMA = 'qwen-llama'
export const LLAMA_RAW = 'qwen-raw'
export const LLAMA_NAME = 'Qwen llama'

export const NAMES: ProfileNamesBody = {
  server: { [SERVER]: 'Edge' },
  instance: { [PROFILE]: 'Strata' },
  model: { [READY]: 'strata-a', [LLAMA]: LLAMA_NAME },
}

export const SERVERS: ServerProfile[] = [
  { id: SERVER, engine: 'strata', engineAvailable: true, tags: [], port: 8081 },
]

export const POOL: InstanceProfile[] = [
  {
    id: PROFILE,
    engine: 'strata',
    engineAvailable: true,
    server: SERVER,
    models: [],
    usedBy: [],
  },
]

/** The node's model profiles: one Strata, two llama.cpp (one of them unnamed). */
export const MODEL_POOL: ModelProfile[] = [
  { id: READY, engine: 'strata', engineAvailable: true, usedBy: [], model: '' },
  {
    id: LLAMA,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: '/var/lib/private-ai/models/qwen.gguf',
  },
  {
    id: LLAMA_RAW,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: '/var/lib/private-ai/models/raw.gguf',
  },
]

/** The GET /api/strata/scan answer's shapes (api-contract.md). */
export type Found = {
  role: string
  name: string
  path: string
  bytes: number | null
}
export type Missing = { name: string; role: string; bytes: number | null }
export type Build = {
  family: string
  model: string
  title: string
  custom: boolean
  canStart: boolean
  files: Found[]
  missing: Missing[]
  optionalMissing: Missing[]
  prepared: Array<{ what: string; name: string; bytes: number | null }>
}

/** One build Strata found: the model file, the draft layer not on disk yet. */
export function build(over: Partial<Build> = {}): Build {
  return {
    family: 'qwen3',
    model: 'qwen3-27b',
    title: 'Qwen 3 27B',
    custom: false,
    canStart: true,
    files: [
      {
        role: 'model',
        name: 'qwen.gguf',
        path: '/var/lib/private-ai/models/qwen.gguf',
        bytes: 1000,
      },
    ],
    missing: [],
    optionalMissing: [{ name: 'draft.gguf', role: 'mtp', bytes: null }],
    prepared: [{ what: 'Pack', name: 'qwen-pack', bytes: 5000 }],
    ...over,
  }
}

/** The 200 body of a scan. */
export function scanBody(
  builds: Build[],
  problems: string[] = [],
  catalog?: unknown,
) {
  return reply(200, {
    builds,
    problems,
    ...(catalog === undefined ? {} : { catalog }),
  })
}

/** A Strata instance profile's document as GET /api/profiles/instance/{id} reads it. */
export function instanceDoc(models: unknown[] = []) {
  return { id: PROFILE, server: SERVER, models, usedBy: [], revision: 'r1' }
}

/** The options every suite starts from: two engines, the pools above. */
export function base(options: BffOptions = {}): BffOptions {
  return {
    engines: ENGINES_TWO,
    serverProfiles: SERVERS,
    instanceProfiles: POOL,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    instanceProfile: () => reply(200, instanceDoc()),
    ...options,
  }
}

/**
 * The Strata instance profile page with its Add form open, the Add button of the
 * form drawn. Returns the page, the form and its select (the select of 99.1).
 */
export async function addForm(options: BffOptions = {}) {
  startAt(instanceProfileHref(PROFILE))
  const bff = fakeBff(base(options))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  const form = await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  // No select when the node lists no model profile: the form says none instead.
  const select = within(form).queryByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  }) as HTMLSelectElement | null
  return { bff, main, form, select }
}

/**
 * The llama.cpp model profile page of a node with two engines (99.2): the
 * model's document is the harness's llama.cpp one, named for the page.
 */
export async function modelPage(options: BffOptions = {}) {
  startAt(modelProfileHref(MODEL_PROFILE_ID))
  const bff = fakeBff({
    engines: ENGINES_TWO,
    modelProfile: () => reply(200, modelProfileDoc({}, { name: 'Qwen 27B' })),
    profileNames: {
      ...NAMES,
      model: { ...NAMES.model, [MODEL_PROFILE_ID]: 'Qwen 27B' },
    },
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: /Assets/ },
    { timeout: 1500 },
  )
  return { bff, main }
}

export { ENGINES_ONE, ENGINES_TWO }

/**
 * The Add form with the card open on `value` (a llama.cpp profile of group 2), the
 * scan answered. Returns the page too: the card sits in the form's place.
 */
export async function addCard(options: BffOptions = {}, value = LLAMA) {
  const page = await addForm(options)
  if (!page.select) throw new Error('the Add form has no select')
  fireEvent.change(page.select, { target: { value } })
  await within(page.main).findByRole('heading', {
    level: 3,
    name: en('prepare-title', value === LLAMA ? LLAMA_NAME : LLAMA_RAW),
  })
  return page
}

/** The hint of a control: the texts its aria-describedby names, joined. */
export function hintOf(el: Element): string {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

/** Whether a switch is on: native checkbox or aria-checked. */
export function isOn(el: Element): boolean {
  return (
    (el as HTMLInputElement).checked === true ||
    el.getAttribute('aria-checked') === 'true'
  )
}
