// Vitest setup (vite.config.ts `setupFiles`): Testing Library's async utils
// (waitFor, findBy*) wait up to `asyncUtilTimeout`, 1000 ms by default
// (node_modules/@testing-library/dom/types/config.d.ts); a loaded full run
// needs longer (vite.config.ts raises testTimeout above it). A green test still returns the moment its condition holds.
import { configure } from '@testing-library/react'

configure({ asyncUtilTimeout: 5000 })

// The pages write numbers in the reader's locale, the tests expect English
// ones. Node on Windows takes the locale from the system and ignores LC_ALL,
// so an Italian machine would write `41,7`: the default is set here.
const toLocaleString = Number.prototype.toLocaleString
Number.prototype.toLocaleString = function (locales, options) {
  return toLocaleString.call(this, locales ?? 'en-US', options)
}
