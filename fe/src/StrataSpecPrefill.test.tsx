import { expect, test } from 'vitest'
import strings from './strings/en_US.json'

// The manager refuses a Strata configuration that sets speculative decoding (spec, in the model
// profile) with no prefill chunk, `strata-spec-needs-prefill` with no args (the engine would exit
// at start). The page shows a refusal through its `api-<key>` text, so that text must exist.
test('SP: the web UI has the text of the strata-spec-needs-prefill refusal', () => {
  const text = (strings as Record<string, string>)[
    'api-strata-spec-needs-prefill'
  ]
  expect(
    text,
    'api-strata-spec-needs-prefill is missing from en_US.json',
  ).toBeTruthy()
  // The page's own label of the key, what the user looks for.
  expect(text).toContain(strings['strata-entry-prefill'])
  expect(text).not.toContain('{0}')
  expect(text).not.toContain('\u2014')
})
