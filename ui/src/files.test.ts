import { expect, test } from 'vitest'

import { formatSize } from './files'

test('sizes are in the unit that suits them', () => {
  const sizes = [0, 830 * 1024, 1.25 * 1024 ** 2, 86 * 1024 ** 2, 2.5 * 1024 ** 3]
  expect(sizes.map((size) => formatSize(size, 'en'))).toEqual([
    '1 kB',
    '830 kB',
    '1.3 MB',
    '86 MB',
    '2.5 GB',
  ])
  expect(formatSize(1.25 * 1024 ** 2, 'nb-NO')).toBe('1,3 MB')
})
