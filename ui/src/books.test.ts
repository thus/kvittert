import { expect, test } from 'vitest'

import { idOf, yearName, yearOf, years, type Books } from './books'

const books: Books = {
  prefix: 'FAU',
  begins: '2026-08-01',
  used: true,
  today: '2027-08-03',
  accounts: [],
  categories: [],
  events: [],
}

test('a school year goes from August to July', () => {
  expect(yearOf(books, '2027-07-31')).toBe(2026)
  expect(yearOf(books, '2027-08-01')).toBe(2027)
  expect(yearName(books, 2026)).toBe('2026/27')
  expect(yearName(books, 2099)).toBe('2099/00')
  expect(years(books)).toEqual([2027, 2026])
  // Before the accounts begin, there is the year that is to come.
  expect(years({ ...books, today: '2026-06-01' })).toEqual([2026])
})

test('a calendar year is only itself', () => {
  const calendar = { ...books, begins: '2027-01-01' }
  expect(yearOf(calendar, '2027-12-31')).toBe(2027)
  expect(yearName(calendar, 2027)).toBe('2027')
})

test('an entry is known by its ID', () => {
  expect(idOf(books, { number: 142 })).toBe('FAU-142')
})
