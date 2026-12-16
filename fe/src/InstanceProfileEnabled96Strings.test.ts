// Brief 96, sub-slice B, criterion 96.24 (fe/briefs/96-configuration-enabled.md
// section 2): every text of the enabled flag is a key of en_US.json with the
// brief's words; no such text sits in production code; no text holds an em-dash.
// The presence pins are the positive control of the absence guards.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import strings from './strings/en_US.json'

const WORDS: Array<[string, string]> = [
  ['instance-profile-models-column-enabled', 'Enabled'],
  ['instance-profile-model-enabled-switch', 'Serve {0}'],
  ['instance-profile-model-enabled-on', 'On'],
  ['instance-profile-model-enabled-off', 'Off'],
  [
    'instance-profile-model-enabled-hint',
    'A disabled configuration is not served: llama-server does not load it and the gateway does not list it. Its settings are kept. A change applies when the instance starts again.',
  ],
  ['instance-profile-model-enabling', 'Enabling {0}…'],
  ['instance-profile-model-disabling', 'Disabling {0}…'],
  ['instance-profile-model-enabled-done', '{0} is enabled.'],
  ['instance-profile-model-disabled-done', '{0} is disabled.'],
  [
    'instance-profile-models-all-disabled',
    'Every configuration here is disabled: clients see no model from this instance profile.',
  ],
  ['instance-profile-model-disabled-tag', '(disabled)'],
  ['instance-profile-entry-enabled-label', 'Enabled'],
  [
    'instance-profile-entry-enabled-note',
    'Written at once, not with Save changes.',
  ],
]

const table: Record<string, string> = strings

describe('96.24: the strings of the enabled flag', () => {
  test.each(WORDS)(
    '96.24: en_US.json holds the brief words of %s',
    (key, words) => {
      expect(table[key], 'the words of the brief').toBe(words)
    },
  )
})

/** Every production .ts and .tsx file of src, the tests and the strings excluded. */
function productionSources(): string[] {
  const src = join(import.meta.dirname)
  return readdirSync(src, { recursive: true })
    .map(String)
    .filter((p) => /\.tsx?$/.test(p))
    .filter((p) => !/\.test\.tsx?$/.test(p))
    .filter((p) => !/(^|[\\/])(strings|test)[\\/]/.test(p))
    .map((p) => readFileSync(join(src, p), 'utf8'))
}

describe('96.24: the strings are not in code, and hold no em-dash', () => {
  // A day-one guard: the presence test above is the positive control, red
  // until the keys are in en_US.json. The texts are the long ones; a short
  // word such as On or Off is common to other code.
  const LONG = WORDS.map(([, w]) => w).filter((w) => w.length > 20)
  test.each(LONG)('96.24: the text "%s" is in no production file', (text) => {
    const hits = productionSources().filter((s) => s.includes(text))
    expect(hits, 'no production source holds the text').toHaveLength(0)
  })

  test('96.24: no text of the enabled flag holds an em-dash', () => {
    for (const [, words] of WORDS) {
      expect(words, words).not.toContain('\u2014')
    }
  })
})
