// Brief 50 (fe/briefs/50-download-and-picker-polish.md), slice CM7f, section 2:
// the two held-key lines of the page. "50.8" names the criterion. The texts are
// read from the strings file itself, so the test holds whatever the file says.
import { expect, test } from 'vitest'
import strings from './strings/en_US.json'

const table: Record<string, string> = strings

test('50.8: mmproj-download-dropped is the brief 50 sentence, with the URL in {0}', () => {
  expect(table['mmproj-download-dropped']).toBe(
    'Save removes the download mmproj-url = {0}. Pick a projector file to keep a projector.',
  )
})

test('50.8: draft-download-dropped is the brief 50 sentence, with the repo in {0}', () => {
  expect(table['draft-download-dropped']).toBe(
    'Save removes the download hf-repo-draft = {0} and its file. Pick a drafter file to keep a draft model.',
  )
})
