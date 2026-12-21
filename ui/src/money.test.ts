import { expect, test } from 'vitest'

import { formatAmount, parseAmount, writeAmount } from './money'

test('amounts are read as people write them', () => {
  for (const [text, amount] of [
    ['120', 12_000],
    ['120,5', 12_050],
    ['120.50', 12_050],
    [' 1 234,50 ', 123_450],
    ['1\u00a0234,50', 123_450],
    ['1.234,50', 123_450],
    ['1,234.50', 123_450],
    ['1.234', 123_400],
    ['120 kr', 12_000],
    ['120,-', 12_000],
    ['kr 120', 12_000],
    ['120,- kr', 12_000],
    ['200.-', 20_000],
    ['0', 0],
    ['0,50', 50],
  ] as const) {
    expect(parseAmount(text), text).toBe(amount)
  }
  for (const text of [
    '',
    'ti',
    '-5',
    '1,2,3',
    '12,345,6',
    '1.23.456',
    '1,234,',
    '999999999999',
    '0,500',
    '12 50',
    '12kr50',
    '007',
  ]) {
    expect(parseAmount(text), text).toBeUndefined()
  }
})

test('amounts are written with their øre', () => {
  expect(formatAmount(-123_450).replace(/\s/g, ' ')).toBe('−1 234,50')
  expect(formatAmount(-0)).toBe('0,00')
  expect(writeAmount(123_450)).toBe('1234,50')
  expect(parseAmount(writeAmount(7))).toBe(7)
})
