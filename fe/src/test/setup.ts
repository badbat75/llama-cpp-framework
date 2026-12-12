// Vitest setup (vite.config.ts `setupFiles`): Testing Library's async utils
// (waitFor, findBy*) wait up to `asyncUtilTimeout`, 1000 ms by default
// (node_modules/@testing-library/dom/types/config.d.ts); a loaded full run
// needs longer (vite.config.ts raises testTimeout above it). A green test still returns the moment its condition holds.
import { configure } from '@testing-library/react'

configure({ asyncUtilTimeout: 5000 })
