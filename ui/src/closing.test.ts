import { expect, test } from 'vitest'

import { checksOf, type Remains } from './closing'
import { books } from './testing'

const seen = { day: '2027-07-31', unseen: [], later: 0, aside: false }

const none: Remains = { unrecorded: 0, unpaid: 0, withoutReceipt: 0, accounts: [] }

test('nothing is told of what is in order', () => {
  const accounts = [
    { id: 'bank', balance: 500, apart: 0, ...seen },
    { id: 'vipps', balance: 0, apart: null, ...seen },
  ]
  expect(checksOf(books, 2026, '2027-07-31', { ...none, accounts })).toEqual([])
})

test('what stops the closing comes first', () => {
  const checks = checksOf(books, 2026, '2027-07-31', {
    unrecorded: 2,
    unpaid: 1,
    withoutReceipt: 3,
    accounts: [
      { id: 'vipps', balance: 900, apart: null, ...seen },
      { id: 'bank', balance: 500, apart: -40, ...seen },
    ],
  })
  expect(checks.map(({ key, stops, amount }) => [key, stops, amount])).toEqual([
    ['unrecorded', true, undefined],
    ['bank', true, 40],
    ['vipps', false, 900],
    ['unpaid', false, undefined],
    ['receipts', false, undefined],
  ])
})

test('an account that the bank told nothing of is told, but does not stop it', () => {
  const accounts = [{ id: 'bank', balance: 500, apart: null, ...seen }]
  expect(checksOf(books, 2026, '2027-07-31', { ...none, accounts })).toMatchObject([
    { key: 'bank', stops: false },
  ])
})

test('an account that does not match is told of with why, as far as it is known', () => {
  const unseen = [{ id: 'a', number: 4, amount: -30 }]
  const account = { id: 'bank', balance: 500, apart: 30, ...seen, unseen }
  const told = (apart: number) =>
    checksOf(books, 2026, '2027-07-31', { ...none, accounts: [{ ...account, apart }] })[0]
  expect(told(30)).toMatchObject({ unseen, amount: 30, stops: true })
  expect(told(30)?.hint).toMatch(/^Knytt/)
  expect(told(50)?.hint).toMatch(/^0,20 kr er uforklart/)
})

test('one that matched on an earlier day is told of, as more may have come after', () => {
  const account = { id: 'bank', balance: 500, apart: 0, ...seen, day: '2027-07-20' }
  const checks = (later: number) =>
    checksOf(books, 2026, '2027-07-31', { ...none, accounts: [{ ...account, later }] })
  expect(checks(0)).toMatchObject([{ key: 'bank', stops: false }])
  expect(checks(0)[0]?.hint).not.toBe(checks(2)[0]?.hint)
  expect(checks(2)).toMatchObject([{ key: 'bank', stops: false }])
})
