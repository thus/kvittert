import { expect, it } from 'vitest'

import { yearFileName } from './yearFile'

it('has the year in the name of a file, however long the rest is', () => {
  expect(yearFileName('FAU Solbakken', '2026/27', 'zip')).toBe('FAU Solbakken 2026-27.zip')
  expect(yearFileName('F'.repeat(100), '2026/27', 'zip')).toMatch(/^F{60} 2026-27\.zip$/)
})
