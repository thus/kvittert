import { expect, it } from 'vitest'

import type { BankLine } from './matching'
import { latestBalance, reconcile } from './reconcile'
import { bank, entry } from './testing'

const line = (id: string, amount: number, number?: number, day = '2026-10-12'): BankLine => ({
  id,
  account: 'bank',
  day,
  description: 'Kiwi',
  amount,
  entry: number ? { id: `entry-${String(number)}`, number } : null,
  skipped: false,
})
const account = { ...bank, opening: 1_000 }

it('takes the latest day, and of that the latest file', () => {
  const of = (day: string, amount: number, account = 'bank') => ({
    account,
    balance: { day, amount },
  })
  const imports = [
    of('2026-10-10', 1),
    of('2026-10-12', 2),
    of('2026-10-12', 3),
    of('2026-11-01', 4, 'x'),
  ]
  expect(latestBalance(imports, 'bank')).toEqual({ day: '2026-10-12', amount: 2 })
  expect(latestBalance([{ account: 'bank', balance: null }], 'bank')).toBeUndefined()
})

it('is as the bank once all is recorded', () => {
  const entries = [entry(1, 'expense', -75), entry(2, 'income', 200)]
  const lines = [line('a', -75, 1), line('b', 200, 2), line('c', -5, undefined, '2026-10-20')]
  const told = reconcile(account, { day: '2026-10-12', amount: 1_125 }, lines, entries)
  expect(told).toMatchObject({ books: 1_125, bank: 1_125, rest: 0 })
  expect(told.open.count + told.skipped.count + told.unseen.entries.length).toBe(0)
})

it('tells all that sets them apart', () => {
  const entries = [
    entry(1, 'expense', -75),
    { ...entry(2, 'expense', -10), day: '2026-10-14' },
    entry(3, 'expense', -30),
    { ...entry(4, 'expense', -7), reversedBy: { id: 'entry-5', number: 5 } },
    { ...entry(5, 'income', 7), kind: 'reversal' as const },
    entry(6, 'expense', -3),
  ]
  const lines = [
    line('a', -75, 1),
    line('b', -10, 2),
    line('c', -20),
    { ...line('d', 1), skipped: true },
    line('e', -3, 6, '2026-10-13'),
  ]
  const told = reconcile(account, { day: '2026-10-12', amount: 900 }, lines, entries)
  expect(told).toMatchObject({
    books: 892,
    open: { count: 1, sum: -20 },
    skipped: { count: 1, sum: 1 },
    later: { count: 1, sum: -10 },
    ahead: { count: 1, sum: -3 },
    rest: 4,
  })
  expect(told.unseen.entries.map(({ number }) => number)).toEqual([3])
  const { open, skipped, later, ahead, unseen, rest } = told
  const apart = open.sum + skipped.sum + later.sum - ahead.sum - unseen.sum + rest
  expect(told.books + apart).toBe(told.bank)
})
