// The page the bff serves under its Content-Security-Policy (fe/ux/stub.py sends
// it): no inline script, no inline style and no style attribute, and no address
// outside the built assets but the data: icon. Read from index.html, the source
// of the built page; the build rewrites the module entry to /assets.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const HTML = readFileSync(join(import.meta.dirname, '..', 'index.html'), 'utf8')

test('the page has no inline script, no style element, no style or event attribute', () => {
  expect(
    HTML.match(/<script(?![^>]*\ssrc=)[^>]*>/g) ?? [],
    'inline scripts',
  ).toEqual([])
  expect(HTML.match(/<style[\s>]/g) ?? [], 'style elements').toEqual([])
  expect(HTML.match(/\sstyle\s*=/g) ?? [], 'style attributes').toEqual([])
  expect(HTML.match(/\son[a-z]+\s*=/gi) ?? [], 'event attributes').toEqual([])
})

test('the page names no address outside /assets, but the data: icon (and the module entry of the source)', () => {
  const urls = [...HTML.matchAll(/\s(?:href|src)="([^"]*)"/g)].map((m) => m[1]!)
  expect(urls.length, 'the page names its icon and its entry').toBeGreaterThan(
    0,
  )
  expect(
    urls.filter(
      (u) =>
        !(
          u.startsWith('/assets/') ||
          u.startsWith('data:') ||
          u === '/src/main.tsx'
        ),
    ),
    'addresses the policy would refuse',
  ).toEqual([])
})
